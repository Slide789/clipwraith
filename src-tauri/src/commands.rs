//! Commands invoked by the popup frontend.

use clipwraith_core::{EntryView, Filter};
use tauri::{AppHandle, Emitter, State};

use crate::secrets::{self, Status};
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
/// entry is only copied. Secrets are written with the flags that keep them
/// out of Win+V and the cloud clipboard.
#[tauri::command]
pub async fn paste_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    plain_text: bool,
) -> Result<(), String> {
    // Only plain text is recorded so far, so `plain_text` changes nothing
    // yet. It is part of the API for rich text in later milestones.
    let _ = plain_text;
    let (text, sensitive) = {
        let mut history = state.history();
        let entry = history.get(id).ok_or("Eintrag nicht gefunden")?;
        if entry.is_wiped() {
            return Err("Dieses Secret wurde bereits gelöscht".into());
        }
        let data = (zeroize::Zeroizing::new(entry.text.clone()), entry.is_secret());
        history.touch(id, now_ms());
        data
    };
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());

    platform::write_clipboard_text(&text, sensitive)?;
    drop(text);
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

/// Plain text of a secret while the user holds the row ("hold to reveal").
#[tauri::command]
pub fn reveal_secret(state: State<'_, AppState>, id: u64) -> Result<String, String> {
    state
        .history()
        .secret_text(id)
        .map(str::to_string)
        .ok_or_else(|| "Secret nicht mehr verfügbar".into())
}

#[tauri::command]
pub fn keep_secret(app: AppHandle, id: u64) -> bool {
    secrets::keep(&app, id)
}

#[tauri::command]
pub fn mark_not_secret(app: AppHandle, id: u64) -> bool {
    secrets::mark_not_secret(&app, id)
}

/// Adds the source app of an entry to the exclusion list (after asking) and
/// removes its entries. Returns the excluded app, if any.
#[tauri::command]
pub fn exclude_source_app(app: AppHandle, state: State<'_, AppState>, id: u64) -> Option<String> {
    let source = state.history().get(id).and_then(|e| e.source_app.clone())?;
    let question = format!(
        "Kopien aus {source} künftig nicht mehr aufzeichnen? Vorhandene Einträge dieser App werden entfernt."
    );
    if !platform::confirm("App ausschließen", &question) {
        return None;
    }
    let name = source.clone();
    secrets::update_settings(&app, move |s| {
        s.exclude_app(&name);
    });
    Some(source)
}

#[tauri::command]
pub fn get_status(app: AppHandle) -> Status {
    secrets::status(&app)
}

#[tauri::command]
pub fn set_incognito(app: AppHandle, on: bool) {
    secrets::update_settings(&app, |s| s.incognito = on);
}
