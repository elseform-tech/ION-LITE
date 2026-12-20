// Only the visual-oracle runner links the native snapshot helper.
#![allow(unexpected_cfgs)]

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
