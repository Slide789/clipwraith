//! Commands invoked by the frontend (popup and settings window).

use clipwraith_core::image::{build_dropfiles, decode_png, rgba_to_dib};
use clipwraith_core::{EntryKind, EntryView, Filter, Settings, Transform};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use zeroize::Zeroizing;

use crate::secrets::{self, Status};
use crate::state::{AppState, now_ms};
use crate::{EVENT_HISTORY_CHANGED, hotkey, platform, popup, settings_window, storage};

/// Maximum rows returned to the popup.
const RESULT_LIMIT: usize = 200;

#[tauri::command]
pub fn search_history(state: State<'_, AppState>, query: String, filter: Filter) -> Vec<EntryView> {
    state.history().search(&query, filter, RESULT_LIMIT)
}

/// What goes back on the clipboard for an entry.
enum Payload {
    Text(Zeroizing<String>, bool),
    Image(Vec<u8>),
    Files(Vec<String>),
}

fn take_payload(app: &AppHandle, id: u64) -> Result<Payload, String> {
    let state = app.state::<AppState>();
    let is_image = state.history().get(id).map(|e| e.kind) == Some(EntryKind::Image);
    // Read outside the history lock: the full image may come from disk.
    let image = if is_image {
        Some(storage::image_png(app, id)?)
    } else {
        None
    };
    let payload = {
        let mut history = state.history();
        let entry = history.get(id).ok_or("Eintrag nicht gefunden")?;
        if entry.is_wiped() {
            return Err("Dieses Secret wurde bereits gelöscht".into());
        }
        let payload = match (entry.kind, image) {
            (EntryKind::Image, Some(png)) => Payload::Image(png),
            (EntryKind::Image, None) => return Err("Bild fehlt".into()),
            (EntryKind::Files, _) => Payload::Files(entry.file_paths().map(str::to_string).collect()),
            (_, _) => Payload::Text(Zeroizing::new(entry.text.clone()), entry.is_secret()),
        };
        history.touch(id, now_ms());
        payload
    };
    storage::persist(app, id);
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
    Ok(payload)
}

fn write_payload(payload: &Payload) -> Result<(), String> {
    match payload {
        Payload::Text(text, sensitive) => platform::write_clipboard_text(text, *sensitive),
        Payload::Image(png) => {
            let rgba = decode_png(png)?;
            platform::write_clipboard_image(&rgba_to_dib(&rgba), png)
        }
        Payload::Files(paths) => {
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            platform::write_clipboard_files(&build_dropfiles(&refs))
        }
    }
}

/// Gives the focus back to the previous app and sends Ctrl+V. Without a
/// previous app (popup opened from the tray) the entry is only copied.
fn paste_into_previous(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let target = state.previous_window();
    let focused = target.map(platform::focus_window).unwrap_or(false);
    popup::hide(app);
    if focused {
        if let Some(hwnd) = target {
            platform::send_paste(hwnd)?;
        }
    }
    Ok(())
}

/// Puts the entry on the clipboard and pastes it. Secrets are written with
/// the flags that keep them out of Win+V and the cloud clipboard. With
/// `plain_text`, files are pasted as their paths.
#[tauri::command]
pub async fn paste_entry(app: AppHandle, id: u64, plain_text: bool) -> Result<(), String> {
    let mut payload = take_payload(&app, id)?;
    if plain_text {
        if let Payload::Files(paths) = &payload {
            payload = Payload::Text(Zeroizing::new(paths.join("\r\n")), false);
        }
    }
    write_payload(&payload)?;
    drop(payload);
    paste_into_previous(&app)
}

/// Transforms a text entry (JSON, Base64, case, trim) and pastes the result.
/// The result becomes a new history entry through the normal copy path.
#[tauri::command]
pub async fn paste_transformed(app: AppHandle, id: u64, transform: Transform) -> Result<(), String> {
    let text = match take_payload(&app, id)? {
        Payload::Text(text, false) => text,
        Payload::Text(_, true) => return Err("Secrets werden nicht umgewandelt".into()),
        _ => return Err("Nur Text lässt sich umwandeln".into()),
    };
    let result = Zeroizing::new(transform.apply(&text)?);
    // Record the result as a normal copy (it is our own write, so the
    // listener skips it).
    secrets::on_copy(&app, platform::ClipContent::Text(result.to_string()), None, false);
    platform::write_clipboard_text(&result, false)?;
    paste_into_previous(&app)
}

#[tauri::command]
pub fn delete_entry(app: AppHandle, state: State<'_, AppState>, id: u64) {
    if state.history().remove(id) {
        storage::delete(&app, &[id]);
        let _ = app.emit(EVENT_HISTORY_CHANGED, ());
    }
}

/// Clears the history (pinned entries stay).
#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, AppState>) {
    state.history().clear();
    storage::clear_unpinned(&app);
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
}

#[tauri::command]
pub fn toggle_pin(app: AppHandle, state: State<'_, AppState>, id: u64) -> Option<bool> {
    let pinned = state.history().toggle_pin(id)?;
    storage::persist(&app, id);
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
    Some(pinned)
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

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings().clone()
}

/// Saves settings from the settings window. Returns the normalized
/// settings, or an error if the hotkey could not be registered (then the
/// previous hotkey is restored).
#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let old_hotkey = app.state::<AppState>().settings().popup_hotkey.clone();
    secrets::update_settings(&app, move |s| *s = settings);
    let state = app.state::<AppState>();
    let new_hotkey = state.settings().popup_hotkey.clone();
    if new_hotkey != old_hotkey && !hotkey_works(&app) {
        secrets::update_settings(&app, |s| s.popup_hotkey = old_hotkey.clone());
        return Err(format!(
            "Das Tastenkürzel {} ist ungültig oder von einer anderen App belegt.",
            hotkey::display(&new_hotkey)
        ));
    }
    Ok(state.settings().clone())
}

fn hotkey_works(app: &AppHandle) -> bool {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let hk = app.state::<AppState>().settings().popup_hotkey.clone();
    app.global_shortcut().is_registered(hk.as_str())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: Option<String>,
    settings_file: Option<String>,
    stored: bool,
    entry_count: usize,
}

#[tauri::command]
pub fn get_app_info(app: AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: storage::db_path(&app).map(|p| p.display().to_string()),
        settings_file: crate::settings_store::path(&app).map(|p| p.display().to_string()),
        stored: state.store().is_some(),
        entry_count: state.history().len(),
    }
}

/// The popup's page is loaded and listening (see `popup::on_ready`).
#[tauri::command]
pub fn popup_ready(app: AppHandle) -> bool {
    popup::on_ready(&app)
}

/// Must be async: creating a window inside a synchronous command blocks the
/// main thread on Windows (WebView2), which left the window white.
#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    popup::hide(&app);
    settings_window::show(&app);
}

/// Deletes the database and the in-memory history (pinned included) after
/// asking. The database is recreated empty if saving is on.
#[tauri::command]
pub fn delete_stored_history(app: AppHandle, state: State<'_, AppState>) -> bool {
    if !platform::confirm(
        "Gespeicherte Historie löschen",
        "Die gesamte Historie inklusive angehefteter Einträge löschen? Das lässt sich nicht rückgängig machen.",
    ) {
        return false;
    }
    {
        let mut history = state.history();
        let ids: Vec<u64> = history.iter().map(|e| e.id).collect();
        for id in ids {
            history.remove(id);
        }
    }
    storage::disable(&app);
    if state.settings().save_history {
        storage::open_and_save_current(&app);
    }
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
    true
}
