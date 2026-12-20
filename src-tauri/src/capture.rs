// Only the visual-oracle runner links the native snapshot helper.

pub fn start(_app: &tauri::AppHandle) {
    #[cfg(ion_visual_oracle)]
    {
        use tauri::Manager;
        unsafe extern "C" {
            fn ion_capture(view: *mut std::ffi::c_void);
        }
        if std::env::var_os("ION_CAPTURE_DIR").is_some() {
            _app.get_webview_window("main")
                .expect("main webview")
                .with_webview(|view| {
                    // Tauri supplies a WKWebView on the main thread. The helper
                    // retains it through the asynchronous snapshot callbacks.
                    unsafe { ion_capture(view.inner()) }
                })
                .expect("schedule visual capture");
        }
    }
}

// Run before Tauri setup. Only the offline probe receives an independent custody directory.
#[cfg(ion_visual_oracle)]
pub fn recovery_probe() -> Result<(), String> {
    use ion_storage::v3::{Source, activation, desktop_read, recovery};

    let crate::effects::Lab {
        home,
        path,
        custody,
    } = crate::effects::Lab::from_env()?;
    let lab = home.parent().ok_or("Missing lab")?;
    // Lab::from_env restricts the source to these two files inside the private lab.
    let source = if path.ends_with("projects.json") {
        Source::Electron(&path)
    } else {
        Source::Sqlite(&path)
    };
    let check =
        |projects: &serde_json::Value| crate::migration_scope::validate(&home, &path, projects);
    check(&serde_json::json!([]))?;
    let open = || activation::open_checked(&home, source, check);
    let revision = |profile: &ion_storage::v3::desktop_profile::Profile| {
        profile
            .db
            .query_row("SELECT revision FROM profile", [], |r| r.get::<_, i64>(0))
            .map_err(|_| "Missing revision")
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        phase: String,
        title: Option<String>,
        task_id: Option<String>,
        retry: Option<serde_json::Value>,
    }
    let request: Request =
        serde_json::from_reader(std::io::stdin()).map_err(|_| "Invalid recovery request")?;
    let phase = request.phase.as_str();
    let (head, seal) = if matches!(phase, "reopen" | "independent") {
        let (head, seal) = recovery::custody::restored(&custody, lab)?;
        (head, Some(seal))
    } else {
        recovery::custody::load(&custody, lab)?
    };
    if phase == "interrupted" && seal.is_none() {
        let mut desktop = crate::state::Desktop::migrated(&home, serde_json::json!({}), &path)?;
        let crate::state::Database::V3(profile) = &mut desktop.store else {
            return Err("Missing migrated profile".into());
        };
        let prior = profile.submit(&request.retry.ok_or("Missing retry")?, None)?;
        if prior.is_none() || prior != request.task_id {
            return Err("Missing original receipt".into());
        }
        println!("verified");
        return Ok(());
    }
    let seal = seal.ok_or("Missing checkpoint seal")?;
    let title = request.title.ok_or("Missing recovery title")?;
    if phase == "independent" {
        if lab
            .join("recovery")
            .try_exists()
            .map_err(|_| "Checkpoint state unknown")?
        {
            return Err("Expected detached checkpoint".into());
        }
        let history = recovery::reopen_with_custody(lab, &custody)?.history()?;
        check(&history)?;
        let matches = history[0]["tasks"]
            .as_array()
            .ok_or("Missing chats")?
            .iter()
            .filter(|t| t["title"] == title && t["pinned"] == true && t["archived"] == false)
            .count();
        if matches != 1 {
            return Err("Cold edit missing".into());
        }
    } else if matches!(phase, "restore" | "reopen") {
        // Drop the read-only preview and its journal lock before taking the writer.
        let mut expected = recovery::open(lab, &seal, &head)?.history()?;
        check(&expected)?;
        let mut restored = if phase == "restore" {
            let restored = recovery::restore_with_custody(lab, &custody)?;
            if restored.history()? != expected {
                return Err("Restored history mismatch".into());
            }
            restored
        } else {
            recovery::reopen_with_custody(lab, &custody)?
        };
        let project = expected[0]["id"]
            .as_str()
            .ok_or("Missing project")?
            .to_owned();
        let chat = expected[0]["tasks"]
            .as_array_mut()
            .and_then(|tasks| {
                tasks
                    .iter_mut()
                    .find(|t| t["archived"] == false && t["pinned"] == false)
            })
            .ok_or("Missing unpinned chat")?;
        chat["title"] = title.into();
        chat["pinned"] = true.into();
        if phase == "restore" {
            restored.edit_chat(&project, chat)?;
        }
        if restored.history()? != expected {
            return Err("Recovered edit mismatch".into());
        }
    } else {
        let profile = open()?;
        if revision(&profile)? <= 0 {
            return Err("Expected desktop writes".into());
        }
        let expected = desktop_read::load(&profile.db)?;
        check(&expected)?;
        if phase != "preview" || recovery::open(lab, &seal, &head)?.history()? != expected {
            return Err("Recovered history mismatch".into());
        }
    }
    println!("verified");
    Ok(())
}
