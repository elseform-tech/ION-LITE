#[cfg(all(
    feature = "v3-package",
    any(not(unix), feature = "slim", feature = "recovery-package")
))]
compile_error!("V3 Lab requires a separate Full Unix build.");

#[cfg(all(debug_assertions, target_os = "macos"))]
mod capture;
mod connection;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod dictation;
mod dispatch;
#[cfg(all(unix, any(debug_assertions, feature = "recovery-package")))]
mod effects;
#[cfg(test)]
mod flows;
#[cfg(any(
    debug_assertions,
    all(unix, any(feature = "recovery-package", feature = "v3-package"))
))]
mod history;
#[cfg(debug_assertions)]
pub mod hybrid;
#[cfg(any(
    debug_assertions,
    all(unix, any(feature = "v3-package", feature = "recovery-package"))
))]
mod lab;
mod media;
#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
mod memory;
#[cfg(any(
    debug_assertions,
    all(unix, any(feature = "recovery-package", feature = "v3-package"))
))]
mod migration_scope;
#[cfg(all(test, debug_assertions))]
mod paged_tests;
#[cfg(test)]
mod performance;
mod state;
mod team;
mod turns;
mod updates;
#[cfg(test)]
mod v3_rehearsal;

use serde_json::{Value, json};
use state::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

fn runtime(app: &AppHandle) -> PathBuf {
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime");
    }
    app.path()
        .resource_dir()
        .unwrap_or_else(|_| {
            eprintln!("Ion could not locate its resources. Launch it from the original app path.");
            std::process::exit(1)
        })
        .join("runtime")
}
fn allowed(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Untrusted window".into());
    }
    Ok(())
}
#[tauri::command]
fn snapshot(window: tauri::WebviewWindow, s: tauri::State<Shared>, etag: Option<String>) -> Reply {
    allowed(&window)?;
    let mut desktop = s.lock().unwrap();
    let result = desktop.snapshot(etag);
    #[cfg(feature = "v3-package")]
    if desktop.channel.is_some() && result["projects"][0]["tasks"][0].is_object() {
        println!("ION_V3_READY");
    }
    Ok(result)
}
#[tauri::command]
fn subscribe(
    window: tauri::WebviewWindow,
    s: tauri::State<Shared>,
    stream: Channel<u64>,
) -> Result<(), String> {
    allowed(&window)?;
    s.lock().unwrap().channel = Some(stream);
    Ok(())
}
#[tauri::command]
fn external(window: tauri::WebviewWindow, app: AppHandle, url: String) -> Result<(), String> {
    allowed(&window)?;
    #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
    if app.state::<Shared>().lock().unwrap().connection["reviewed"] == true {
        return Err("Links are disabled in recovered history.".into());
    }
    let link = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(link.scheme(), "https" | "http") {
        return Err("Unsupported link".into());
    }
    app.opener()
        .open_url(link.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn update(window: tauri::WebviewWindow, app: AppHandle, route: String, data: Value) -> Reply {
    allowed(&window)?;
    tauri::async_runtime::spawn_blocking(move || apply(&app, route, data))
        .await
        .map_err(|e| e.to_string())?
}
fn apply(app: &AppHandle, route: String, mut data: Value) -> Reply {
    let shared = app.state::<Shared>();
    let s = shared.inner();
    if data.to_string().len() > 200000 {
        return Err("Request too large.".into());
    }
    #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
    if (matches!(
        route.as_str(),
        "/api/project" | "/api/import" | "/api/reveal"
    ) || (route == "/api/server" && data["action"] != "status"))
        && s.lock().unwrap().connection["reviewed"] == true
    {
        return Err("This action is unavailable in recovered history.".into());
    }
    match route.as_str() {
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        "/api/memory" => return memory::manage(s, &data),
        "/api/reveal" => {
            let file = {
                let d = s.lock().unwrap();
                let p = d.project(text(&data["project"]))?;
                media::file(text(&p["cwd"]), text(&data["path"]))?
            };
            app.opener()
                .reveal_item_in_dir(file)
                .map_err(|e| e.to_string())?;
            return Ok(Value::Null);
        }
        "/api/project" => {
            let Some(folder) = app
                .dialog()
                .file()
                .set_title("Open project")
                .blocking_pick_folder()
            else {
                return Ok(Value::Null);
            };
            data = json!({"cwd":folder.into_path().map_err(|e|e.to_string())?})
        }
        "/api/server" => {
            let action = text(&data["action"]);
            let choice = if action == "choose" {
                app.dialog()
                    .file()
                    .set_title("Choose a trusted Codex executable")
                    .blocking_pick_file()
                    .and_then(|f| f.into_path().ok())
            } else {
                None
            };
            let result = connection::setup(s, action, choice, || runtime(app));
            #[cfg(feature = "recovery-package")]
            if result.as_ref().is_ok_and(|value| value["offline"] == true) {
                println!("ION_RECOVERY_OFFLINE");
            }
            return result;
        }
        "/api/import" => {
            let Some(source) = app
                .dialog()
                .file()
                .set_title("Import Electron 0.1.0 history after closing Ion")
                .add_filter("Ion history", &["json"])
                .blocking_pick_file()
            else {
                return Ok(Value::Null);
            };
            let mut d = s.lock().unwrap();
            if !d.runs.is_empty() || !list(&d.projects).is_empty() {
                return Err("Import needs an empty Ion profile.".into());
            }
            d.projects = d
                .store
                .legacy()
                .ok_or("The disposable v3 sandbox cannot import history.")?
                .import_legacy(&source.into_path().map_err(|e| e.to_string())?)?;
            d.notify();
            return Ok(d.projects[0]["id"].clone());
        }
        _ => {}
    }
    let mut d = s.lock().unwrap();
    if route != "/api/turn" {
        let result = d.command(&route, &data);
        #[cfg(feature = "recovery-package")]
        if route == "/api/history" && d.channel.is_some() && result.is_ok() {
            println!("ION_RECOVERY_READY");
        }
        return result;
    }
    let (result, run) = d.send(s, &data)?;
    if let Some(run) = run {
        std::thread::spawn(move || {
            let answer =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| turns::execute(&run)))
                    .unwrap_or_else(|_| Err("The agent stopped unexpectedly.".to_string()));
            run.finish(answer)
        });
    }
    Ok(result)
}
fn recovery_flag() -> Option<&'static str> {
    std::env::args_os().skip(1).find_map(|arg| {
        let name = arg.as_encoded_bytes().split(|b| *b == b'=').next()?;
        [
            "--prepare-recovery",
            "--capture-recovery",
            "--restore-checkpoint",
            "--edit-restored-chat",
            "--recover-offline",
            "--verify-recovery",
            "--inspect-effects",
        ]
        .into_iter()
        .find(|flag| name == flag.as_bytes())
    })
}

#[cfg(all(unix, feature = "recovery-package"))]
fn edit_restored_chat(lab: &std::path::Path, custody: &std::path::Path) -> Option<()> {
    use std::io::Read;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Edit {
        project: String,
        task: String,
        title: String,
        pinned: bool,
        archived: bool,
    }

    const LIMIT: u64 = 8192;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    // Serde also accepts positional arrays for structs. Require a named object.
    if bytes.len() > LIMIT as usize || bytes.trim_ascii_start().first() != Some(&b'{') {
        return None;
    }
    let edit: Edit = serde_json::from_slice(&bytes).ok()?;
    if (edit.pinned && edit.archived)
        || edit.title.encode_utf16().count() > 120
        || [&edit.project, &edit.task, &edit.title].iter().any(|s| {
            s.trim().is_empty() || s.trim() != s.as_str() || s.chars().any(char::is_control)
        })
    {
        return None;
    }
    let mut writer = ion_storage::v3::recovery::reopen_with_custody(lab, custody).ok()?;
    writer
        .edit_chat(
            &edit.project,
            &json!({
                "id":edit.task, "title":edit.title, "pinned":edit.pinned, "archived":edit.archived
            }),
        )
        .ok()
}

// Never construct a provider, default profile, media protocol or opener plugin.
#[cfg(all(unix, feature = "recovery-package"))]
fn offline_package() {
    let command = recovery_flag().unwrap_or("--recover-offline");
    let source_command = matches!(
        command,
        "--prepare-recovery" | "--inspect-effects" | "--capture-recovery"
    );
    let open = || {
        if std::env::args_os().skip(1).ne([command])
            || std::env::vars_os().any(|(key, _)| {
                key.as_encoded_bytes().starts_with(b"ION_")
                    && key != "ION_HOME"
                    && key != "ION_RECOVERY_CUSTODY"
                    && !(source_command
                        && (key == "ION_V3_SANDBOX" || key == "ION_V3_MIGRATE_FROM"))
            })
        {
            return None;
        }
        if source_command {
            effects::run(command).ok()?;
            return Some(None);
        }
        let home = PathBuf::from(std::env::var_os("ION_HOME")?);
        let custody = PathBuf::from(std::env::var_os("ION_RECOVERY_CUSTODY")?);
        if command == "--recover-offline" {
            return Desktop::offline(&home, &custody).ok().map(Some);
        }
        let lab = migration_scope::recovery_lab(&home, &custody).ok()?;
        match command {
            "--restore-checkpoint" => {
                drop(ion_storage::v3::recovery::restore_with_custody(lab, &custody).ok()?);
                println!("restored");
            }
            "--edit-restored-chat" => {
                edit_restored_chat(lab, &custody)?;
                println!("edited");
            }
            _ => return None,
        }
        Some(None)
    };
    let state = match open() {
        Some(Some(state)) => state,
        Some(None) => return,
        None => {
            if command == "--recover-offline" {
                eprintln!(
                    "Offline recovery refused. Supply --recover-offline, a restored ION_HOME and independent ION_RECOVERY_CUSTODY."
                );
            } else {
                eprintln!("{command} refused");
            }
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .manage(Arc::new(Mutex::new(state)))
        .invoke_handler(tauri::generate_handler![snapshot, subscribe, update])
        .run(tauri::generate_context!())
        .expect("Could not start Ion Lite Recovery");
}

#[cfg(all(unix, feature = "v3-package"))]
fn lab_requested() -> Option<()> {
    let home = PathBuf::from(std::env::var_os("ION_HOME")?);
    let source = PathBuf::from(std::env::var_os("ION_V3_MIGRATE_FROM")?);
    let lab = home.parent()?;
    if std::env::args_os().len() != 1
        || std::env::var("ION_V3_SANDBOX").as_deref() != Ok("1")
        || std::env::vars_os().any(|(key, _)| {
            key.as_encoded_bytes().starts_with(b"ION_")
                && !matches!(
                    key.to_str(),
                    Some("ION_HOME" | "ION_V3_MIGRATE_FROM" | "ION_V3_SANDBOX")
                )
        })
        || home != lab.join("profile")
        || (source != lab.join("projects.json") && source != lab.join("closed.sqlite3"))
    {
        return None;
    }
    migration_scope::validate(&home, &source, &json!([])).ok()
}

// The predefined macOS Quit action sends terminate: directly, bypassing CloseRequested.
#[cfg(all(target_os = "macos", any(debug_assertions, feature = "v3-package")))]
fn guard_quit(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let menu = app.menu().ok_or("Missing application menu")?;
    let items = menu.items()?;
    let application = items
        .first()
        .and_then(|item| item.as_submenu())
        .ok_or("Missing app submenu")?;
    // Tauri's default application submenu ends with the predefined Quit item.
    let entries = application.items()?;
    let quit = entries
        .last()
        .and_then(|item| item.as_predefined_menuitem())
        .ok_or("Missing Quit item")?;
    let guarded = tauri::menu::MenuItem::new(app, quit.text()?, true, Some("Cmd+Q"))?;
    application.remove(quit)?;
    application.append(&guarded)?;
    let id = guarded.id().clone();
    app.on_menu_event(move |app, event| {
        if event.id() == &id
            && let Some(window) = app.get_webview_window("main")
        {
            let _ = window.close();
        }
    });
    Ok(())
}

#[cfg(all(debug_assertions, target_os = "macos", ion_visual_oracle))]
fn reviewed_mode() -> Result<Recovery, Box<dyn std::error::Error>> {
    let mode = match std::env::var("ION_REVIEWED_RESTORE").as_deref() {
        Ok("activate") => Recovery::Activate(std::env::var("ION_REVIEWED_PROMPT")?),
        Ok("renew") => Recovery::Renew {
            prompt: std::env::var("ION_REVIEWED_PROMPT")?,
            previous: std::env::var("ION_REVIEWED_PREVIOUS")?,
        },
        Ok("offline") if std::env::var_os("ION_REVIEWED_PROMPT").is_none() => Recovery::Offline,
        Ok("reopen") if std::env::var_os("ION_REVIEWED_PROMPT").is_none() => Recovery::Reopen,
        _ => return Err("Unknown recovery exercise".into()),
    };
    Ok(mode)
}

fn sandbox_requested(hybrid: bool, migrating: bool) -> Result<bool, &'static str> {
    if !hybrid && !migrating && std::env::var_os("ION_V3_SANDBOX").is_none() {
        return Ok(false);
    }
    if hybrid && (!cfg!(debug_assertions) || migrating) {
        return Err("Hybrid memory requires a separate debug sandbox.");
    }
    if std::env::var("ION_V3_SANDBOX").as_deref() != Ok("1")
        || std::env::var_os("ION_HOME").is_none()
    {
        return Err("Supply ION_V3_SANDBOX=1 and an explicit disposable ION_HOME.");
    }
    Ok(true)
}

#[cfg(debug_assertions)]
fn mark_memory_clean(window: &tauri::Window) {
    if let Some(state) = window.try_state::<Shared>()
        && let Ok(mut d) = state.lock()
        && d.runs.is_empty()
        && let Database::V3(lab::Lab::Hybrid(s)) = &mut d.store
        && s.mark_clean().is_err()
    {
        eprintln!("Memory paused. Choose a mode on next open.");
    }
}

fn main() {
    if cfg!(feature = "recovery-package") {
        #[cfg(all(unix, feature = "recovery-package"))]
        offline_package();
        return;
    }
    #[cfg(all(unix, feature = "v3-package"))]
    if !(std::env::args_os().len() == 2
        && std::env::args_os().nth(1).is_some_and(|s| s == "--ion-mcp"))
        && lab_requested().is_none()
    {
        eprintln!("V3 Lab refused. Supply a private migration lab.");
        std::process::exit(1);
    }
    if let Some(flag) = recovery_flag() {
        #[cfg(all(debug_assertions, unix))]
        if std::env::args_os().skip(1).eq([flag]) {
            match flag {
                #[cfg(all(target_os = "macos", ion_visual_oracle))]
                "--verify-recovery" if capture::recovery_probe().is_ok() => return,
                "--inspect-effects" | "--prepare-recovery" | "--capture-recovery"
                    if effects::run(flag).is_ok() =>
                {
                    return;
                }
                _ => {}
            }
        }
        if flag == "--recover-offline" {
            eprintln!("Use the separate Ion Lite Recovery package.");
        } else {
            eprintln!("{flag} refused");
        }
        std::process::exit(1);
    }
    // A partial recovery request must never fall back to the default profile.
    let present = |name| std::env::var_os(name).is_some();
    if [
        "ION_REVIEWED_RESTORE",
        "ION_REVIEWED_PROMPT",
        "ION_REVIEWED_PREVIOUS",
        "ION_RECOVERY_CUSTODY",
    ]
    .into_iter()
    .any(present)
        && (!cfg!(all(
            debug_assertions,
            target_os = "macos",
            ion_visual_oracle,
            not(feature = "slim")
        )) || !present("ION_REVIEWED_RESTORE")
            || present("ION_REVIEWED_PREVIOUS")
                != (std::env::var("ION_REVIEWED_RESTORE").as_deref() == Ok("renew"))
            || !present("ION_CAPTURE_DIR")
            || !present("ION_CAPTURE_SCRIPT")
            || !present("ION_V3_MIGRATE_FROM")
            || !present("ION_RECOVERY_CUSTODY")
            || present("ION_ACP_EXECUTABLE")
            || std::env::args_os().nth(1).is_some())
    {
        eprintln!("Reviewed recovery requires the full native rehearsal runner.");
        std::process::exit(1);
    }
    if std::env::args_os().nth(1).is_some_and(|x| x == "--ion-mcp") {
        if ion_mcp::stdio().is_err() {
            std::process::exit(1)
        }
        return;
    }
    desktop_builder().invoke_handler(tauri::generate_handler![
            snapshot, subscribe, update, external, updates::release, updates::restart_after_update,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            dictation::dictate,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            dictation::keep_dictating,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            dictation::end_dictation
        ])
        .register_asynchronous_uri_scheme_protocol("ion-media", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || {
                let path = request.uri().path().trim_start_matches('/');
                let response = (|| {
                    if request.method() != "GET" || request.uri().host() != Some("localhost") {
                        return None;
                    }
                    let (project, file) = path.split_once('/')?;
                    let file = percent_encoding::percent_decode_str(file)
                        .decode_utf8()
                        .ok()?;
                    let cwd = {
                        let s = app.try_state::<Shared>()?;
                        let d = s.lock().ok()?;
                        #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
                        if d.connection["reviewed"] == true {
                            return None;
                        }
                        text(&d.project(project).ok()?["cwd"]).to_owned()
                    };
                    Some(media::serve(
                        &cwd,
                        &file,
                        request.headers().get("range").and_then(|v| v.to_str().ok()),
                    ))
                })();
                responder.respond(response.unwrap_or_else(|| {
                    tauri::http::Response::builder()
                        .status(404)
                        .body(vec![])
                        .unwrap()
                }))
            });
        })
        .setup(|app| {
            let home = std::env::var_os("ION_HOME")
                .map(PathBuf::from)
                .unwrap_or(app.path().home_dir()?.join(".ion-lite"));
            let c = connection::config(&home, &runtime(app.handle()));
            let source = std::env::var_os("ION_V3_MIGRATE_FROM").map(PathBuf::from);
            let hybrid = std::env::var_os("ION_V5_SANDBOX");
            let mut state = if sandbox_requested(hybrid.is_some(), source.is_some())? {
                #[cfg(debug_assertions)]
                {
                    match source {
                        #[cfg(all(target_os = "macos", ion_visual_oracle))]
                        Some(path) if std::env::var_os("ION_REVIEWED_RESTORE").is_some() => {
                            let custody = PathBuf::from(
                                std::env::var_os("ION_RECOVERY_CUSTODY")
                                    .ok_or("Missing custody")?,
                            );
                            let mode = reviewed_mode()?;
                            Desktop::reviewed(&home, c, &path, &custody, mode)?
                        }
                        #[cfg(all(target_os = "macos", ion_visual_oracle, not(feature = "slim")))]
                        Some(path) if std::env::var_os("ION_INTERRUPT_DISPATCH").is_some() => {
                            let out = PathBuf::from(
                                std::env::var_os("ION_CAPTURE_DIR")
                                    .ok_or("Missing capture directory")?,
                            );
                            let phase = std::env::var("ION_INTERRUPT_DISPATCH")?;
                            if !matches!(phase.as_str(), "claim" | "result" | "reply")
                                || std::env::var("ION_SMOKE").as_deref() != Ok("live-team")
                                || home != out.join("lab/profile")
                                || path != out.join("lab/projects.json")
                                || std::env::var_os("ION_CAPTURE_SCRIPT").is_none()
                                || std::env::var_os("ION_ACP_EXECUTABLE").is_some()
                            {
                                return Err(
                                    "Expected disposable live-team interruption exercise.".into()
                                );
                            }
                            let mut d = Desktop::migrated(&home, c, &path)?;
                            d.connection["interruptDispatch"] = json!(phase);
                            d
                        }
                        Some(path) => Desktop::migrated(&home, c, &path)?,
                        None if hybrid.is_some() => Desktop::hybrid(
                            &home, c, hybrid.as_deref().and_then(|v| v.to_str()).unwrap_or_default(),
                        )?,
                        None => Desktop::sandbox(&home, c)?,
                    }
                }
                #[cfg(all(not(debug_assertions), unix, feature = "v3-package"))]
                {
                    let Some(desktop) = source.and_then(|path| Desktop::migrated(&home, c, &path).ok()) else {
                        eprintln!("V3 Lab refused to open the migration. Preserve the source, lab and custody directory. Review is required before retrying.");
                        std::process::exit(1);
                    };
                    desktop
                }
                #[cfg(not(any(debug_assertions, all(unix, feature = "v3-package"))))]
                {
                    return Err("Database rehearsal requires a debug build.".into());
                }
            } else {
                Desktop::open(&home, c)?
            };
            if let Some(path) =
                std::env::args().find_map(|s| s.strip_prefix("--project=").map(str::to_owned))
            {
                let selected = state.command("/api/project", &json!({"cwd":path}))?;
                state.selected = Some(selected);
            }
            #[cfg(all(target_os = "macos", any(debug_assertions, feature = "v3-package")))]
            if matches!(state.store, Database::V3(_)) && state.connection["reviewed"] != true {
                guard_quit(app)?;
            }
            app.manage(Arc::new(Mutex::new(state)));
            #[cfg(all(debug_assertions, target_os = "macos"))]
            capture::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            if matches!(event, tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed) {
                let _ = window.run_on_main_thread(dictation::cancel_on_main_thread);
            }
            #[cfg(debug_assertions)]
            if matches!(event, tauri::WindowEvent::Destroyed) {
                mark_memory_clean(window);
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if updates::installing() {
                    api.prevent_close();
                    return;
                }
                let Some(state) = window.try_state::<Shared>() else {
                    return;
                };
                let discard = {
                    let desktop = state.lock().unwrap();
                    if desktop.runs.is_empty() && !desktop.has_unsaved_reply() {
                        return;
                    }
                    desktop.has_unsaved_reply() && desktop.runs.is_empty()
                };
                api.prevent_close();
                let w = window.clone();
                let (message, buttons) = if discard {
                    (
                        "Unsaved replies will be lost if you quit. Keep Ion open to retry saving.",
                        tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                            "Discard and quit".into(),
                            "Keep open".into(),
                        ),
                    )
                } else {
                    ("Stop running tasks and quit Ion?", tauri_plugin_dialog::MessageDialogButtons::OkCancel)
                };
                window
                    .dialog()
                    .message(message)
                    .parent(window)
                    .buttons(buttons)
                    .show(move |ok| {
                        if !ok {
                            return;
                        }
                        std::thread::spawn(move || {
                            let state = w.state::<Shared>();
                            {
                                let mut d = state.lock().unwrap();
                                for key in d.runs.keys().cloned().collect::<Vec<_>>() {
                                    let _ = d.cancel(&key);
                                }
                            }
                            while !state.lock().unwrap().runs.is_empty() {
                                std::thread::sleep(std::time::Duration::from_millis(50))
                            }
                            if !discard && state.lock().unwrap().has_unsaved_reply() {
                                let _ = w.close();
                                return;
                            }
                            let _ = w.destroy();
                        });
                    });
            }
        })
        .run(tauri::generate_context!())
        .expect("Could not start Ion Lite");
}

fn desktop_builder() -> tauri::Builder<tauri::Wry> {
    let builder = tauri::Builder::default();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let builder = builder.on_page_load(|view, payload| {
        if view.label() == "main"
            && matches!(payload.event(), tauri::webview::PageLoadEvent::Started)
        {
            let _ = view.run_on_main_thread(dictation::cancel_on_main_thread);
        }
    });
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
}
