#[cfg(all(debug_assertions, target_os = "macos"))]
mod capture;
mod connection;
mod dispatch;
#[cfg(test)]
mod flows;
mod media;
#[cfg(test)]
mod performance;
mod state;
mod team;
mod turns;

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
        .expect("application resources")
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
    Ok(s.lock().unwrap().snapshot(etag))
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
    match route.as_str() {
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
            return connection::setup(s, action, choice, &runtime(app));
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
                .import_legacy(&source.into_path().map_err(|e| e.to_string())?)?;
            d.notify();
            return Ok(d.projects[0]["id"].clone());
        }
        _ => {}
    }
    let mut d = s.lock().unwrap();
    let result = d.command(&route, &data)?;
    if route == "/api/turn" {
        let run = Run::begin(s, &mut d, text(&data["project"]), text(&result))?;
        std::thread::spawn(move || {
            let answer =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| turns::execute(&run)))
                    .unwrap_or_else(|_| Err("The agent stopped unexpectedly.".to_string()));
            run.finish(answer)
        });
    }
    Ok(result)
}
fn main() {
    if std::env::args_os().nth(1).is_some_and(|x| x == "--ion-mcp") {
        if ion_mcp::stdio().is_err() {
            std::process::exit(1)
        }
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            snapshot, subscribe, update, external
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
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let home = std::env::var_os("ION_HOME")
                .map(PathBuf::from)
                .unwrap_or(app.path().home_dir()?.join(".ion-lite"));
            let c = connection::config(&home, &runtime(app.handle()));
            let mut state = Desktop::open(&home, c)?;
            if let Some(path) =
                std::env::args().find_map(|s| s.strip_prefix("--project=").map(str::to_owned))
            {
                let selected = state.command("/api/project", &json!({"cwd":path}))?;
                state.selected = Some(selected);
            }
            app.manage(Arc::new(Mutex::new(state)));
            #[cfg(all(debug_assertions, target_os = "macos"))]
            capture::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let Some(state) = window.try_state::<Shared>() else {
                    return;
                };
                if state.lock().unwrap().runs.is_empty() {
                    return;
                }
                api.prevent_close();
                let w = window.clone();
                window
                    .dialog()
                    .message("Stop running tasks and quit Ion?")
                    .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancel)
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
                            let _ = w.destroy();
                        });
                    });
            }
        })
        .run(tauri::generate_context!())
        .expect("Could not start Ion Lite");
}
