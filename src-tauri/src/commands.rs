//! Commands invoked by the popup frontend.

use clipwraith_core::{EntryView, Filter};
use tauri::{AppHandle, Emitter, State};

use crate::state::{AppState, now_ms};
use crate::{EVENT_HISTORY_CHANGED, platform, popup};

/// Maximum rows returned to the popup.
const RESULT_LIMIT: usize = 200;

#[tauri::command]
pub fn search_history(state: State<'_, AppState>, query: String, filter: Filter) -> Vec<EntryView> {
    state.history().search(&query, filter, RESULT_LIMIT)
}

/// Puts the entry on the clipboard, gives the focus back to the previous app
/// and sends Ctrl+V. Without a previous app (popup opened from the tray) the
/// entry is only copied.
#[tauri::command]
pub async fn paste_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    plain_text: bool,
) -> Result<(), String> {
    // Milestone 1 only records plain text, so `plain_text` changes nothing
    // yet. It is part of the API for rich text in later milestones.
    let _ = plain_text;
    let text = {
        let mut history = state.history();
        let text = history
            .get(id)
            .map(|e| e.text.clone())
            .ok_or("Eintrag nicht gefunden")?;
        history.touch(id, now_ms());
        text
    };
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());

    platform::write_clipboard_text(&text)?;
    let target = state.previous_window();
    let focused = target.map(platform::focus_window).unwrap_or(false);
    popup::hide(&app);
    if focused {
        if let Some(hwnd) = target {
            platform::send_paste(hwnd)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn delete_entry(app: AppHandle, state: State<'_, AppState>, id: u64) {
    if state.history().remove(id) {
        let _ = app.emit(EVENT_HISTORY_CHANGED, ());
    }
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, AppState>) {
    state.history().clear();
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
}

/// Closes the popup (Esc) and returns the focus to the previous app.
#[tauri::command]
pub fn hide_popup(app: AppHandle, state: State<'_, AppState>) {
    if let Some(hwnd) = state.previous_window() {
        platform::focus_window(hwnd);
    }
    popup::hide(&app);
}
