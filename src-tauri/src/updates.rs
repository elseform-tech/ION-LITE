// The renderer can select a version, never an endpoint, key or installer path.
use crate::{Shared, allowed};
use serde_json::{Value, json};
use std::time::Duration;
use tauri::{Manager, WebviewWindow, async_runtime::Mutex, ipc::Channel};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_updater::{Update, UpdaterExt};

static INSTALLED: Mutex<Option<String>> = Mutex::const_new(None);

pub fn installing() -> bool {
    INSTALLED.try_lock().is_err()
}

fn target() -> Option<&'static str> {
    match (
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(feature = "slim"),
    ) {
        ("macos", "aarch64", false) => Some("darwin-aarch64"),
        ("macos", "aarch64", true) => Some("darwin-aarch64-slim"),
        ("linux", "x86_64", false) => Some("linux-x86_64"),
        _ => None,
    }
}

fn idle(window: &WebviewWindow) -> Result<(), String> {
    let state = window.state::<Shared>();
    let desktop = state.lock().unwrap();
    if !desktop.runs.is_empty() || desktop.has_unsaved_reply() {
        return Err("Finish running tasks and save replies before updating.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn restart_after_update(window: WebviewWindow) -> Result<(), String> {
    allowed(&window)?;
    if INSTALLED
        .try_lock()
        .map_err(|_| "Update in progress.")?
        .is_none()
    {
        return Err("No installed update to restart into.".into());
    }
    idle(&window)?;
    window.app_handle().request_restart();
    Ok(())
}

async fn install(
    window: WebviewWindow,
    update: Update,
    progress: Channel<String>,
) -> Result<Option<String>, String> {
    idle(&window)?;
    let mut installed = INSTALLED.try_lock().map_err(|_| "Update in progress.")?;
    if installed.is_some() {
        return Ok(installed.clone());
    }
    let prompt = window
        .dialog()
        .message(format!(
            "Install ION-Lite {}? You can restart when you're ready.",
            update.version
        ))
        .parent(&window)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Install".into(),
            "Cancel".into(),
        ));
    let accepted = tauri::async_runtime::spawn_blocking(move || prompt.blocking_show())
        .await
        .map_err(|e| e.to_string())?;
    if !accepted {
        return Ok(None);
    }
    let mut received = 0u64;
    let mut last = None;
    let _ = progress.send("Downloading…".into());
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                if let Some(size) = total.filter(|n| *n > 0) {
                    let percent = (received.saturating_mul(100) / size).min(100);
                    if last != Some(percent) {
                        last = Some(percent);
                        let _ = progress.send(format!("{percent}%"));
                    }
                }
            },
            || {
                let _ = progress.send("Verifying…".into());
            },
        )
        .await
        .map_err(|_| "Could not download or verify the update.")?;
    idle(&window)?;
    let _ = progress.send("Installing…".into());
    tauri::async_runtime::spawn_blocking(move || {
        update
            .install(bytes)
            .map_err(|_| "Installation failed. Check permissions and disk space.")?;
        *installed = Some(update.version);
        Ok(installed.clone())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn release(
    window: WebviewWindow,
    check: bool,
    install_version: Option<String>,
    progress: Channel<String>,
) -> Result<Value, String> {
    allowed(&window)?;
    let mut result = json!({"version":window.package_info().version.to_string(),"enabled":false});
    let Some(platform) = target() else {
        return Ok(result);
    };
    if cfg!(any(
        feature = "v3-package",
        feature = "recovery-package",
        debug_assertions
    )) {
        return Ok(result);
    }
    #[cfg(target_os = "linux")]
    if !matches!(
        tauri::utils::platform::bundle_type(),
        Some(tauri::utils::config::BundleType::Deb)
    ) {
        return Ok(result);
    }
    result["enabled"] = json!(true);
    result["installed"] = json!(*INSTALLED.try_lock().map_err(|_| "Update in progress.")?);
    if !check || !result["installed"].is_null() {
        return Ok(result);
    }
    let updater = window
        .updater_builder()
        .target(platform)
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Update configuration unavailable.")?;
    let Some(mut update) = updater
        .check()
        .await
        .map_err(|_| "Could not check GitHub for updates.")?
    else {
        return Ok(result);
    };
    let ext = if cfg!(target_os = "macos") {
        "app.tar.gz"
    } else {
        "deb"
    };
    let version = &update.version;
    let expected = format!(
        "https://github.com/elseform-tech/ION-LITE/releases/download/v{version}/ion-lite-{version}-{platform}.{ext}"
    );
    if update.download_url.as_str() != expected {
        return Err("Unexpected update package.".into());
    }
    result["available"] = json!(version);
    if install_version.as_ref() == Some(version) {
        update.timeout = Some(Duration::from_secs(900));
        result["installed"] = json!(install(window, update, progress).await?);
    }
    Ok(result)
}
