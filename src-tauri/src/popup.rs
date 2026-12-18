//! The popup window: shown at the mouse cursor, hidden on Esc or focus loss.

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent};

use crate::platform;
use crate::state::AppState;

pub const LABEL: &str = "popup";
/// Event that tells the frontend to reset search and selection.
pub const EVENT_SHOWN: &str = "popup-shown";
/// Gap between the cursor and the popup, in physical pixels.
const CURSOR_GAP: i32 = 8;

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Wires up the popup window created from `tauri.conf.json`.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let Some(win) = window(app) else {
        return Err(tauri::Error::WindowNotFound);
    };
    let handle = app.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => hide(&handle),
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&handle);
        }
        _ => {}
    });
    Ok(())
}

pub fn is_visible(app: &AppHandle) -> bool {
    window(app).and_then(|w| w.is_visible().ok()).unwrap_or(false)
}

pub fn toggle(app: &AppHandle) {
    if is_visible(app) {
        hide(app);
    } else {
        show(app, true);
    }
}

/// Shows the popup at the mouse cursor. With `remember_focus` the currently
/// focused window becomes the paste target (hotkey); from the tray there is
/// no meaningful target.
pub fn show(app: &AppHandle, remember_focus: bool) {
    let Some(win) = window(app) else { return };
    let target = if remember_focus {
        platform::foreground_window()
    } else {
        None
    };
    app.state::<AppState>().set_previous_window(target);

    if app.state::<AppState>().settings().popup_position == clipwraith_core::PopupPosition::Center {
        let _ = win.center();
    } else {
        place_at_cursor(app, &win);
    }
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    let _ = win.emit(EVENT_SHOWN, ());
}

pub fn hide(app: &AppHandle) {
    if let Some(win) = window(app) {
        let _ = win.hide();
    }
}

/// Places the window next to the cursor and keeps it fully on the cursor's
/// monitor (work area, so it never covers the taskbar).
fn place_at_cursor(app: &AppHandle, win: &WebviewWindow) {
    let Ok(cursor) = app.cursor_position() else {
        let _ = win.center();
        return;
    };
    let Ok(size) = win.outer_size() else { return };
    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        let _ = win.center();
        return;
    };
    let area = monitor.work_area();
    let (x, y) = place(
        (cursor.x.round() as i32, cursor.y.round() as i32),
        (size.width as i32, size.height as i32),
        (area.position.x, area.position.y),
        (area.size.width as i32, area.size.height as i32),
    );
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

/// Pure placement math: below-right of the cursor, flipped above/left when it
/// would leave the work area, then clamped into it.
fn place(cursor: (i32, i32), size: (i32, i32), area_pos: (i32, i32), area_size: (i32, i32)) -> (i32, i32) {
    let (cx, cy) = cursor;
    let (w, h) = size;
    let (ax, ay) = area_pos;
    let (aw, ah) = area_size;
    let mut x = cx + CURSOR_GAP;
    let mut y = cy + CURSOR_GAP;
    if x + w > ax + aw {
        x = cx - CURSOR_GAP - w;
    }
    if y + h > ay + ah {
        y = cy - CURSOR_GAP - h;
    }
    let x = x.clamp(ax, (ax + aw - w).max(ax));
    let y = y.clamp(ay, (ay + ah - h).max(ay));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::place;

    const AREA: ((i32, i32), (i32, i32)) = ((0, 0), (1920, 1040));

    #[test]
    fn below_right_of_cursor() {
        assert_eq!(place((100, 100), (380, 480), AREA.0, AREA.1), (108, 108));
    }

    #[test]
    fn flips_near_right_and_bottom_edge() {
        assert_eq!(place((1900, 1000), (380, 480), AREA.0, AREA.1), (1512, 512));
    }

    #[test]
    fn stays_on_secondary_monitor_with_negative_origin() {
        assert_eq!(
            place((-1910, 5), (380, 480), (-1920, 0), (1920, 1040)),
            (-1902, 13)
        );
    }
}
