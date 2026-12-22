//! Clipwraith desktop app (Tauri 2).

mod autostart;
mod commands;
mod hotkey;
mod platform;
mod popup;
mod secrets;
mod settings_store;
mod settings_window;
mod state;
mod storage;
mod tray;

use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::state::AppState;

/// Event sent to the popup whenever the history changes.
pub const EVENT_HISTORY_CHANGED: &str = "history-changed";

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second start just opens the popup of the running instance.
            popup::show(app, false);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::search_history,
            commands::paste_entry,
            commands::paste_transformed,
            commands::delete_entry,
            commands::clear_history,
            commands::hide_popup,
            commands::popup_ready,
            commands::toggle_pin,
            commands::reveal_secret,
            commands::keep_secret,
            commands::mark_not_secret,
            commands::exclude_source_app,
            commands::get_status,
            commands::set_incognito,
            commands::get_settings,
            commands::save_settings,
            commands::get_app_info,
            commands::open_settings,
            commands::delete_stored_history,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            settings_store::load(&handle);
            {
                let state = handle.state::<AppState>();
                let config = state.settings().history_config();
                state.history().set_config(config);
                let autostart_wanted = state.settings().autostart;
                autostart::restore_after_update(&handle, autostart_wanted);
                // The registry entry is the truth for autostart.
                state.settings().autostart = autostart::is_enabled(&handle);
            }
            storage::open(&handle);
            popup::init(&handle)?;
            tray::create(&handle)?;
            let _ = hotkey::register(&handle, "");

            let listener_handle = handle.clone();
            platform::start_clipboard_listener(move |content, source_app, marked_sensitive| {
                secrets::on_copy(&listener_handle, content, source_app, marked_sensitive);
            })?;
            secrets::start_timer(&handle);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Clipwraith");

    app.run(|app, event| match event {
        // The app lives in the tray: closing windows must not quit it. Only
        // an explicit exit (tray menu "Beenden") carries an exit code.
        RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
        RunEvent::Exit => secrets::wipe_pending_on_exit(app),
        _ => {}
    });
}
