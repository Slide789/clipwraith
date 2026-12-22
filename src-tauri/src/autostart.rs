//! Start with Windows (registry Run key via tauri-plugin-autostart).

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use crate::platform;

pub fn set(app: &AppHandle, on: bool) {
    let manager = app.autolaunch();
    let result = if on { manager.enable() } else { manager.disable() };
    if let Err(e) = result {
        eprintln!("autostart could not be changed: {e}");
    }
}

/// Creates the entry again if the settings say "on" but it is gone: updating
/// with the setup `.exe` uninstalls the old version first, which removes it.
/// An entry turned off in the Task Manager is left alone.
pub fn restore_after_update(app: &AppHandle, wanted: bool) {
    if wanted && platform::autostart_entry_missing(&app.package_info().name) {
        set(app, true);
    }
}

pub fn is_enabled(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}
