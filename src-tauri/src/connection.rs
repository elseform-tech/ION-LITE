use crate::state::*;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// Never resolve executables through the project directory or a shell.
fn default_codex(runtime: &Path) -> PathBuf {
    if !cfg!(feature = "slim") {
        return runtime.join("bin/codex");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let local = home.iter().flat_map(|dir| {
        [
            dir.join(".local/bin/codex"),
            dir.join(".codex/packages/standalone/current/bin/codex"),
            dir.join("Applications/Codex.app/Contents/Resources/codex"),
        ]
    });
    local
        .chain(
            [
                "/opt/homebrew/bin/codex",
                "/usr/local/bin/codex",
                "/usr/bin/codex",
                "/Applications/Codex.app/Contents/Resources/codex",
            ]
            .map(PathBuf::from),
        )
        .find(|path| {
            path.is_absolute()
                && path.is_file()
                && rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok()
        })
        .unwrap_or_default()
}

fn settings_path(home: &Path) -> PathBuf {
    #[cfg(debug_assertions)]
    if home.join("v3/sandbox").is_dir() {
        return home.join("v3/sandbox/connection.json");
    }
    home.join("v2/connection.json")
}

pub fn config(home: &Path, runtime: &Path) -> Value {
    let c = json!({"cwd":home,"executable":runtime.join("node"),
        "args":[runtime.join("codex-acp.mjs")],"codexPath":default_codex(runtime),
        "codexConfig":{"features":{"multi_agent":false,"multi_agent_v2":false,"apps":false},"web_search":"disabled"}});
    #[cfg(not(feature = "v3-package"))]
    let mut c = c;
    #[cfg(not(feature = "v3-package"))]
    if let Ok(path) = std::env::var("ION_ACP_EXECUTABLE") {
        c = json!({"cwd":home,"executable":path,"args":[]});
    } else if std::env::var_os("ION_V3_MIGRATE_FROM").is_none()
        && let Ok(raw) = fs::read(settings_path(home))
        && let Ok(cfg) = serde_json::from_slice::<Value>(&raw)
        && cfg["codexPath"].is_string()
    {
        c["codexPath"] = cfg["codexPath"].clone();
        c["custom"] = json!(true)
    }
    c
}
fn choices(data: &Value, id: &str) -> Vec<Value> {
    let Some(option) = list(&data["configOptions"]).iter().find(|x| x["id"] == id) else {
        return vec![];
    };
    list(&option["options"])
        .iter()
        .flat_map(|x| {
            if x["options"].is_array() {
                list(&x["options"]).to_vec()
            } else {
                vec![x.clone()]
            }
        })
        .collect()
}
fn models(data: &Value) -> Value {
    let efforts: Vec<_> = choices(data, "reasoning_effort")
        .into_iter()
        .filter_map(|x| x["value"].as_str().map(str::to_string))
        .collect();
    let mut models: Vec<_> = choices(data, "model")
        .iter()
        .filter_map(|m| {
            let id = m["value"].as_str()?;
            Some(json!({"id":id,"name":m["name"].as_str().unwrap_or(id),"efforts":efforts}))
        })
        .collect();
    if models.is_empty() {
        for m in list(&data["models"]["availableModels"]) {
            if let Some(id) = m["modelId"].as_str() {
                models.push(
                    json!({"id":id,"name":m["name"].as_str().unwrap_or(id),"efforts":efforts}),
                )
            }
        }
    }
    Value::Array(models)
}

pub fn setup(
    state: &Shared,
    action: &str,
    chosen: Option<PathBuf>,
    runtime: impl FnOnce() -> PathBuf,
) -> Reply {
    let (mut c, home) = {
        let d = state.lock().unwrap();
        #[cfg(any(
            debug_assertions,
            all(unix, any(feature = "recovery-package", feature = "v3-package"))
        ))]
        if (d.migration_source.is_some() && matches!(action, "choose" | "auto"))
            || (d.connection["reviewed"] == true && action != "status")
        {
            return Err("Connection changes are unavailable during migration rehearsal.".into());
        }
        // Opening a recovered transcript must not start a provider or load its tools.
        #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
        if d.connection["reviewed"] == true && d.reviewed_prompt.is_none() {
            return Ok(json!({"models":[],"offline":true}));
        }
        if action != "status" && !d.runs.is_empty() {
            return Err("Stop active tasks before changing the connection.".into());
        }
        (d.connection.clone(), d.home.clone())
    };
    match action {
        "choose" | "auto" => {
            let Some(path) =
                chosen.or_else(|| (action == "auto").then(|| default_codex(&runtime())))
            else {
                return Ok(Value::Null);
            };
            c["codexPath"] = json!(path);
            c["custom"] = json!(action == "choose");
        }
        "login" | "status" => {}
        _ => return Err("Unsupported setup action.".into()),
    }
    let codex = c["codexPath"].is_string();
    let binary = if codex {
        &c["codexPath"]
    } else {
        &c["executable"]
    };
    if (action == "login" && !codex) || (codex && !Path::new(text(binary)).is_absolute()) {
        return Err("Choose an installed Codex executable in Settings → Codex, or use the full ION-Lite build.".into());
    }
    if action == "login" {
        let ok = Command::new(text(binary))
            .arg("login")
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !ok.success() {
            return Err("Sign-in did not finish.".into());
        }
    }
    let signed_in = !codex
        || Command::new(text(binary))
            .env_remove("ION_RECOVERY_CUSTODY")
            .env_remove("ION_REVIEWED_PROMPT")
            .args(["login", "status"])
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success();
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    let check_account = state.lock().unwrap().has_memory();
    #[cfg(not(any(debug_assertions, all(unix, feature = "v3-package"))))]
    let check_account = false;
    let (catalog, _account) = if signed_in {
        let (catalog, account) = ion_acp::catalog_with_account(&c, check_account)?;
        (models(&catalog), account)
    } else {
        (json!([]), None)
    };
    let display = json!({"executable":binary,"version":if codex{"· ACP"}else{"· Custom ACP"},"custom":c["custom"],"signedIn":signed_in,"requiresOpenaiAuth":codex,"models":catalog});
    let mut d = state.lock().unwrap();
    if matches!(action, "choose" | "auto") {
        if !d.runs.is_empty() {
            return Err("A turn is running.".into());
        }
        let settings = settings_path(&home);
        if action == "choose" {
            let tmp = settings.with_extension("tmp");
            fs::write(&tmp, json!({"codexPath":binary}).to_string())
                .and_then(|_| fs::rename(tmp, settings))
                .map_err(|e| e.to_string())?;
        } else if settings.is_file() {
            fs::remove_file(settings).map_err(|e| e.to_string())?
        }
    }
    if d.connection != c || action == "login" || !signed_in {
        d.full.clear();
    }
    d.connection = c;
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    {
        d.memory_account = _account;
    }
    d.models = catalog;
    Ok(display)
}
