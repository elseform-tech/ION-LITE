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

pub fn config(home: &Path, runtime: &Path) -> Value {
    let mut c = json!({"cwd":home,"executable":runtime.join("node"),
        "args":[runtime.join("codex-acp.mjs")],"codexPath":default_codex(runtime),
        "codexConfig":{"features":{"multi_agent":false,"multi_agent_v2":false,"apps":false},"web_search":"disabled"}});
    if let Ok(path) = std::env::var("ION_ACP_EXECUTABLE") {
        c = json!({"cwd":home,"executable":path,"args":[]});
    } else if let Ok(raw) = fs::read(home.join("v2/connection.json"))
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

pub fn setup(state: &Shared, action: &str, chosen: Option<PathBuf>, runtime: &Path) -> Reply {
    let (mut c, home) = {
        let d = state.lock().unwrap();
        if action != "status" && !d.runs.is_empty() {
            return Err("Stop active tasks before changing the connection.".into());
        }
        (d.connection.clone(), d.home.clone())
    };
    match action {
        "choose" | "auto" => {
            let Some(path) = chosen.or_else(|| (action == "auto").then(|| default_codex(runtime)))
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
            .args(["login", "status"])
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success();
    let catalog = if signed_in {
        models(&ion_acp::catalog(&c)?)
    } else {
        json!([])
    };
    let display = json!({"executable":binary,"version":if codex{"· ACP"}else{"· Custom ACP"},"custom":c["custom"],"signedIn":signed_in,"requiresOpenaiAuth":codex,"models":catalog});
    let mut d = state.lock().unwrap();
    if matches!(action, "choose" | "auto") {
        if !d.runs.is_empty() {
            return Err("A turn is running.".into());
        }
        let settings = home.join("v2/connection.json");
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
    d.models = catalog;
    Ok(display)
}
