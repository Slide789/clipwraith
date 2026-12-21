//! The popup window: shown at the mouse cursor, hidden on Esc or focus loss.
//!
//! While hidden, WebView2 is asked to use as little memory as possible. With
//! the memory saver on, the window is closed completely after a few minutes
//! hidden and created again (from `tauri.conf.json`) when it is needed.

use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use clipwraith_core::MEMORY_SAVER_IDLE_SECS;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::platform;
use crate::state::AppState;

pub const LABEL: &str = "popup";
/// Event that tells the frontend to reset search and selection.
pub const EVENT_SHOWN: &str = "popup-shown";
/// Event that tells the frontend to stop all work until it is shown again.
pub const EVENT_HIDDEN: &str = "popup-hidden";
/// Gap between the cursor and the popup, in physical pixels.
const CURSOR_GAP: i32 = 8;

/// Where the popup window is in its life.
struct Lifecycle {
    /// Since when the popup is hidden (for the memory saver).
    hidden_since: Option<Instant>,
    /// The window is being created; show it once the page is ready.
    pending_show: bool,
    creating: bool,
    /// The page of the current window has loaded (see `on_ready`).
    page_ready: bool,
}

static LIFECYCLE: Mutex<Lifecycle> = Mutex::new(Lifecycle {
    hidden_since: None,
    pending_show: false,
    creating: false,
    page_ready: false,
});

fn lifecycle() -> MutexGuard<'static, Lifecycle> {
    LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner())
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Wires up the popup window created from `tauri.conf.json` at start.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let Some(win) = window(app) else {
        return Err(tauri::Error::WindowNotFound);
    };
    wire(app, &win);
    // It starts hidden.
    platform::set_webview_low_memory(&win, true);
    lifecycle().hidden_since = Some(Instant::now());
    Ok(())
}

fn wire(app: &AppHandle, win: &WebviewWindow) {
    let handle = app.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => hide(&handle),
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&handle);
        }
        _ => {}
    });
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
    let target = if remember_focus {
        platform::foreground_window()
    } else {
        None
    };
    app.state::<AppState>().set_previous_window(target);

    match window(app) {
        Some(win) => present(app, &win),
        None => {
            // Closed by the memory saver: create it again and show it as
            // soon as the window exists (its page may still be loading, see
            // `on_ready`).
            let mut l = lifecycle();
            l.pending_show = true;
            if !l.creating {
                l.creating = true;
                l.page_ready = false;
                drop(l);
                create(app);
                show_when_created(app);
            }
        }
    }
}

/// Creates the popup window from its `tauri.conf.json` entry, off the main
/// thread (creating a WebView2 window there blocks on Windows).
fn create(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let config = app
            .config()
            .app
            .windows
            .iter()
            .find(|w| w.label == LABEL)
            .cloned();
        let result = match config {
            Some(config) => WebviewWindowBuilder::from_config(&app, &config).and_then(|b| b.build()),
            None => Err(tauri::Error::WindowNotFound),
        };
        match result {
            Ok(win) => wire(&app, &win),
            Err(e) => {
                eprintln!("popup window could not be created: {e}");
                let mut l = lifecycle();
                l.pending_show = false;
                l.creating = false;
            }
        }
    });
}

/// Shows a window created by the memory saver. While its webview is still
/// being set up, Windows/WebView2 may hide the window again, so this keeps
/// showing it (from a helper thread, on the main thread) until it is visible
/// and its page has loaded, or the user hid it in the meantime.
fn show_when_created(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let started = Instant::now();
        while started.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            let Some(win) = window(&app) else { continue };
            let (pending, ready) = {
                let l = lifecycle();
                (l.pending_show, l.page_ready)
            };
            if !pending {
                break;
            }
            let visible = win.is_visible().unwrap_or(false);
            if visible && ready {
                lifecycle().pending_show = false;
                break;
            }
            if !visible {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if let Some(win) = window(&handle) {
                        present(&handle, &win);
                    }
                });
            }
        }
        let mut l = lifecycle();
        l.creating = false;
        l.pending_show = false;
    });
}

/// The popup's page has its listeners ready. Returns whether the window is
/// already visible: a popup created by the memory saver is shown before its
/// page has loaded, so the page missed the "shown" event.
pub fn on_ready(app: &AppHandle) -> bool {
    lifecycle().page_ready = true;
    is_visible(app)
}

fn present(app: &AppHandle, win: &WebviewWindow) {
    platform::set_webview_low_memory(win, false);
    lifecycle().hidden_since = None;
    if app.state::<AppState>().settings().popup_position == clipwraith_core::PopupPosition::Center {
        let _ = win.center();
    } else {
        place_at_cursor(app, win);
    }
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    let _ = win.emit(EVENT_SHOWN, ());
}

pub fn hide(app: &AppHandle) {
    let Some(win) = window(app) else { return };
    if !win.is_visible().unwrap_or(false) {
        return;
    }
    lifecycle().pending_show = false;
    let _ = win.hide();
    let _ = win.emit(EVENT_HIDDEN, ());
    platform::set_webview_low_memory(&win, true);
    lifecycle().hidden_since = Some(Instant::now());
}

/// Memory saver: closes the popup completely once it has been hidden for
/// [`MEMORY_SAVER_IDLE_SECS`]. Called every second.
pub fn release_if_idle(app: &AppHandle) {
    if !app.state::<AppState>().settings().memory_saver {
        return;
    }
    let idle = {
        let l = lifecycle();
        !l.creating
            && !l.pending_show
            && l.hidden_since
                .is_some_and(|t| t.elapsed().as_secs() >= MEMORY_SAVER_IDLE_SECS)
    };
    if !idle {
        return;
    }
    let Some(win) = window(app) else { return };
    if win.is_visible().unwrap_or(false) {
        return;
    }
    lifecycle().hidden_since = None;
    if let Err(e) = win.destroy() {
        eprintln!("popup could not be closed: {e}");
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
