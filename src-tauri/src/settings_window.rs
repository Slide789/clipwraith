//! The settings window, created on demand.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "settings";

pub fn show(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    let result = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#settings".into()))
        .title("Clipwraith · Einstellungen")
        .inner_size(900.0, 600.0)
        .min_inner_size(720.0, 480.0)
        .center()
        .focused(true)
        .build();
    if let Err(e) = result {
        eprintln!("settings window failed: {e}");
    }
}
