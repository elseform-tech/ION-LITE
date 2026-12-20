use serde_json::{Value, json};
use std::cell::RefCell;
#[cfg(target_os = "macos")]
use std::ffi::{CStr, c_char};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;
use tauri::{WebviewWindow, ipc::Channel};

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn ion_dictation_start(emit: extern "C" fn(*const c_char, *const c_char));
    fn ion_dictation_stop(cancel: bool);
}

struct Session {
    stream: Channel<Value>,
    heartbeat: Sender<()>,
    #[cfg(target_os = "linux")]
    child: std::process::Child,
}

#[cfg(target_os = "linux")]
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// All state transitions, including callbacks from the Linux reader, run on the main thread.
thread_local! {
    static ACTIVE: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn current(id: u32) -> bool {
    ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|s| s.stream.id() == id))
}

fn send(state: &str, text: &str) {
    let terminal = matches!(state, "final" | "cancelled" | "error");
    let stream = ACTIVE.with_borrow_mut(|slot| {
        if terminal {
            slot.take().map(|session| session.stream.clone())
        } else {
            slot.as_ref().map(|session| session.stream.clone())
        }
    });
    if let Some(stream) = stream
        && stream.send(json!({"state":state,"text":text})).is_err()
        && !terminal
    {
        cancel_on_main_thread();
    }
}

#[cfg(target_os = "macos")]
extern "C" fn emit(state: *const c_char, text: *const c_char) {
    // SAFETY: dictation.m supplies NUL-terminated UTF-8 for this callback's lifetime.
    unsafe {
        send(
            &CStr::from_ptr(state).to_string_lossy(),
            &CStr::from_ptr(text).to_string_lossy(),
        )
    }
}

#[cfg(target_os = "linux")]
fn linux_recorder(window: &WebviewWindow, id: u32) -> Result<std::process::Child, &'static str> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use tauri::Manager;
    let root = super::runtime(window.app_handle()).join("dictation");
    // Keep an existing language model, but always use the packaged executable.
    let model = std::env::home_dir()
        .map(|home| home.join(".local/share/ion-lite/dictation/model"))
        .filter(|path| path.is_absolute() && path.is_dir())
        .unwrap_or_else(|| root.join("model"));
    let mut child = Command::new(root.join("ion-dictation"))
        .arg(model)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start dictation. Check your ION-Lite installation.")?;
    let output = child.stdout.take().expect("piped recorder output");
    let window = window.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            let Ok((state, text)) = serde_json::from_str::<(String, String)>(&line) else {
                break;
            };
            if window
                .run_on_main_thread(move || {
                    if current(id) {
                        send(&state, &text);
                    }
                })
                .is_err()
            {
                return;
            }
        }
        let _ = window.run_on_main_thread(move || {
            if current(id) {
                send(
                    "error",
                    "Dictation stopped. Check your microphone and try again.",
                );
            }
        });
    });
    Ok(child)
}

#[tauri::command]
pub fn dictate(window: WebviewWindow, stream: Channel<Value>) -> Result<(), String> {
    super::allowed(&window)?;
    #[cfg(debug_assertions)]
    {
        use tauri::Manager;
        if window.state::<super::Shared>().lock().unwrap().connection["reviewed"] == true {
            return Err("Dictation is unavailable in recovered history.".into());
        }
    }
    let view = window.clone();
    window
        .run_on_main_thread(move || {
            if ACTIVE.with_borrow(Option::is_some) {
                let _ = stream.send(json!({"state":"error","text":"Dictation is already active."}));
                return;
            }
            let id = stream.id();
            #[cfg(target_os = "linux")]
            let child = match linux_recorder(&view, id) {
                Ok(child) => child,
                Err(message) => {
                    let _ = stream.send(json!({"state":"error","text":message}));
                    return;
                }
            };
            let (heartbeat, pulses) = mpsc::channel();
            ACTIVE.set(Some(Session {
                stream,
                heartbeat,
                #[cfg(target_os = "linux")]
                child,
            }));
            // Stop an orphaned microphone if the webview crashes without a page-load event.
            std::thread::spawn(move || {
                loop {
                    match pulses.recv_timeout(Duration::from_secs(20)) {
                        Ok(()) => continue,
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => break,
                    }
                }
                let _ = view.run_on_main_thread(move || {
                    if current(id) {
                        cancel_on_main_thread();
                    }
                });
            });
            #[cfg(target_os = "macos")]
            // SAFETY: main thread, one active session, static callback.
            unsafe {
                ion_dictation_start(emit)
            }
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn keep_dictating(window: WebviewWindow) -> Result<(), String> {
    super::allowed(&window)?;
    window
        .run_on_main_thread(|| {
            ACTIVE.with_borrow(|slot| {
                if let Some(session) = slot {
                    let _ = session.heartbeat.send(());
                }
            })
        })
        .map_err(|error| error.to_string())
}

pub fn cancel_on_main_thread() {
    stop(true);
}

fn stop(cancel: bool) {
    #[cfg(target_os = "macos")]
    // SAFETY: main thread, stopping an inactive recognizer is a no-op.
    unsafe {
        ion_dictation_stop(cancel)
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        if cancel {
            send("cancelled", "");
        } else if ACTIVE.with_borrow_mut(|slot| {
            slot.as_mut()
                .and_then(|s| s.child.stdin.take())
                .is_some_and(|mut pipe| pipe.write_all(b"stop\n").is_err())
        }) {
            send("error", "Could not finish dictation.");
        }
    }
}

#[tauri::command]
pub fn end_dictation(window: WebviewWindow, cancel: bool) -> Result<(), String> {
    super::allowed(&window)?;
    window
        .run_on_main_thread(move || stop(cancel))
        .map_err(|error| error.to_string())
}
