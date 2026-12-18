//! The global popup hotkey (configurable).

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::state::AppState;
use crate::{popup, tray};

/// Registers the hotkey from the settings. `previous` is unregistered first.
/// Returns an error text if the hotkey is invalid or taken.
pub fn register(app: &AppHandle, previous: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    if !previous.is_empty() {
        let _ = gs.unregister(previous);
    }
    let hotkey = app.state::<AppState>().settings().popup_hotkey.clone();
    let result = gs
        .on_shortcut(hotkey.as_str(), |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                popup::toggle(app);
            }
        })
        .map_err(|e| e.to_string());
    match &result {
        Ok(()) => tray::set_tooltip(app, "Clipwraith"),
        Err(err) => {
            // Another program owns the hotkey. The tray icon still opens the
            // popup, so keep running.
            eprintln!("could not register hotkey {hotkey}: {err}");
            tray::set_tooltip(
                app,
                &format!("Clipwraith · Hotkey {} ist belegt", display(&hotkey)),
            );
        }
    }
    result
}

/// "ctrl+shift+v" -> "Strg+Umschalt+V".
pub fn display(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(|part| match part.trim().to_lowercase().as_str() {
            "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => "Strg".to_string(),
            "shift" => "Umschalt".to_string(),
            "alt" | "option" => "Alt".to_string(),
            "super" | "meta" | "win" | "cmd" | "command" => "Win".to_string(),
            "space" => "Leertaste".to_string(),
            other => other.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}
