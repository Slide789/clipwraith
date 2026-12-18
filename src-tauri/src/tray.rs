//! Tray icon and its menu.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::{EVENT_HISTORY_CHANGED, platform, popup};

const TRAY_ID: &str = "clipwraith";
const MENU_OPEN: &str = "open";
const MENU_CLEAR: &str = "clear";
const MENU_QUIT: &str = "quit";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(
        app,
        MENU_OPEN,
        "Historie öffnen\tStrg+Umschalt+V",
        true,
        None::<&str>,
    )?;
    let clear = MenuItem::with_id(app, MENU_CLEAR, "Historie leeren…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Beenden", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &clear, &separator, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
        .tooltip("Clipwraith")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => popup::show(app, false),
            MENU_CLEAR => {
                if platform::confirm(
                    "Historie leeren",
                    "Alle Einträge im Verlauf löschen? Das lässt sich nicht rückgängig machen.",
                ) {
                    app.state::<AppState>().history().clear();
                    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
                }
            }
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                popup::show(tray.app_handle(), false);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(text));
    }
}
