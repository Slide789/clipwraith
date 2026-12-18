//! Clipwraith desktop app (Tauri 2).

mod commands;
mod platform;
mod popup;
mod state;
mod tray;

use tauri::{Emitter, Manager, RunEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::state::{AppState, now_ms};

/// Default hotkey for the popup. Configurable in Milestone 3.
pub const POPUP_HOTKEY: &str = "ctrl+shift+v";

/// Event sent to the popup whenever the history changes.
pub const EVENT_HISTORY_CHANGED: &str = "history-changed";

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second start just opens the popup of the running instance.
            popup::show(app, false);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::search_history,
            commands::paste_entry,
            commands::delete_entry,
            commands::clear_history,
            commands::hide_popup,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            popup::init(&handle)?;
            tray::create(&handle)?;

            if let Err(err) = app
                .global_shortcut()
                .on_shortcut(POPUP_HOTKEY, |app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        popup::toggle(app);
                    }
                })
            {
                // Another program owns the hotkey. The tray icon still opens
                // the popup, so keep running.
                eprintln!("could not register hotkey {POPUP_HOTKEY}: {err}");
                tray::set_tooltip(&handle, "Clipwraith · Hotkey Strg+Umschalt+V ist belegt");
            }

            let listener_handle = handle.clone();
            platform::start_clipboard_listener(move |text, source_app| {
                let state = listener_handle.state::<AppState>();
                let changed = state.history().push(text, source_app, now_ms()).changed();
                if changed {
                    let _ = listener_handle.emit(EVENT_HISTORY_CHANGED, ());
                }
            })?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Clipwraith");

    app.run(|_app, event| {
        // The app lives in the tray: hiding the popup must not quit it. Only
        // an explicit exit (tray menu "Beenden") carries an exit code.
        if let RunEvent::ExitRequested { api, code: None, .. } = event {
            api.prevent_exit();
        }
    });
}
