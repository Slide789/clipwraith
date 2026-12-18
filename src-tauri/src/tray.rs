//! Tray icon and its menu.

use clipwraith_core::SecretTimeout;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::state::AppState;
use crate::{EVENT_HISTORY_CHANGED, hotkey, platform, popup, secrets, settings_window, storage};

const TRAY_ID: &str = "clipwraith";
const MENU_OPEN: &str = "open";
const MENU_INCOGNITO: &str = "incognito";
const MENU_NOTIFY: &str = "notify";
const MENU_CLEAR: &str = "clear";
const MENU_SETTINGS: &str = "settings";
const MENU_QUIT: &str = "quit";
const TIMEOUT_PREFIX: &str = "timeout:";

const ICON: &[u8] = include_bytes!("../icons/tray.png");
const ICON_INCOGNITO: &[u8] = include_bytes!("../icons/tray-incognito.png");

/// Menu items whose check marks follow the settings.
struct TrayItems {
    open: MenuItem<Wry>,
    incognito: CheckMenuItem<Wry>,
    notify: CheckMenuItem<Wry>,
    timeouts: Vec<(SecretTimeout, CheckMenuItem<Wry>)>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().settings().clone();
    let open = MenuItem::with_id(
        app,
        MENU_OPEN,
        open_label(&settings.popup_hotkey),
        true,
        None::<&str>,
    )?;
    let incognito = CheckMenuItem::with_id(
        app,
        MENU_INCOGNITO,
        "Inkognito-Modus",
        true,
        settings.incognito,
        None::<&str>,
    )?;
    let timeouts = SecretTimeout::ALL
        .into_iter()
        .map(|t| {
            CheckMenuItem::with_id(
                app,
                format!("{TIMEOUT_PREFIX}{}", t.id()),
                t.label(),
                true,
                settings.secret_timeout == t,
                None::<&str>,
            )
            .map(|item| (t, item))
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let notify = CheckMenuItem::with_id(
        app,
        MENU_NOTIFY,
        "Benachrichtigung bei Secrets",
        true,
        settings.notify_on_secret,
        None::<&str>,
    )?;
    let timeout_refs: Vec<&dyn tauri::menu::IsMenuItem<Wry>> = timeouts
        .iter()
        .map(|(_, item)| item as &dyn tauri::menu::IsMenuItem<Wry>)
        .collect();
    let timeout_menu = Submenu::with_items(app, "Secrets löschen nach", true, &timeout_refs)?;
    let clear = MenuItem::with_id(app, MENU_CLEAR, "Historie leeren…", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, MENU_SETTINGS, "Einstellungen…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Beenden", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &incognito,
            &PredefinedMenuItem::separator(app)?,
            &timeout_menu,
            &notify,
            &PredefinedMenuItem::separator(app)?,
            &clear,
            &settings_item,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    app.manage(TrayItems {
        open: open.clone(),
        incognito,
        notify,
        timeouts,
    });

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(ICON)?)
        .tooltip("Clipwraith")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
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
    sync(app);
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        MENU_OPEN => popup::show(app, false),
        MENU_INCOGNITO => secrets::update_settings(app, |s| s.incognito = !s.incognito),
        MENU_NOTIFY => secrets::update_settings(app, |s| s.notify_on_secret = !s.notify_on_secret),
        MENU_CLEAR => {
            if platform::confirm(
                "Historie leeren",
                "Alle Einträge im Verlauf löschen? Angeheftete Einträge bleiben. Das lässt sich nicht rückgängig machen.",
            ) {
                app.state::<AppState>().history().clear();
                storage::clear_unpinned(app);
                let _ = app.emit(EVENT_HISTORY_CHANGED, ());
            }
        }
        MENU_SETTINGS => {
            // Create the window off the main thread (see commands::open_settings).
            let app = app.clone();
            tauri::async_runtime::spawn(async move { settings_window::show(&app) });
        }
        MENU_QUIT => app.exit(0),
        other => {
            if let Some(t) = other
                .strip_prefix(TIMEOUT_PREFIX)
                .and_then(SecretTimeout::from_id)
            {
                secrets::update_settings(app, |s| s.secret_timeout = t);
            }
        }
    }
}

/// Brings check marks, icon and tooltip in line with the settings.
pub fn sync(app: &AppHandle) {
    let settings = app.state::<AppState>().settings().clone();
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.open.set_text(open_label(&settings.popup_hotkey));
        let _ = items.incognito.set_checked(settings.incognito);
        let _ = items.notify.set_checked(settings.notify_on_secret);
        for (t, item) in &items.timeouts {
            let _ = item.set_checked(settings.secret_timeout == *t);
        }
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let (icon, tooltip) = if settings.incognito {
            (ICON_INCOGNITO, "Clipwraith · Inkognito (Aufzeichnung pausiert)")
        } else {
            (ICON, "Clipwraith")
        };
        if let Ok(image) = Image::from_bytes(icon) {
            let _ = tray.set_icon(Some(image));
        }
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

fn open_label(hotkey: &str) -> String {
    format!("Historie öffnen\t{}", hotkey::display(hotkey))
}

pub fn set_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(text));
    }
}
