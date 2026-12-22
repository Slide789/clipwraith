//! Encrypted history on disk (Milestone 3). The database key is random,
//! protected with Windows DPAPI and stored next to the database in
//! `%LOCALAPPDATA%\io.github.slide789.clipwraith`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use clipwraith_core::crypto::{KEY_LEN, generate_key};
use clipwraith_core::{Store, StoreError};
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

use crate::platform;
use crate::state::{AppState, now_ms};

const DB_FILE: &str = "history.db";
const KEY_FILE: &str = "history.key";

pub fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok()
}

fn load_or_create_key(path: &Path) -> Result<(Zeroizing<[u8; KEY_LEN]>, bool), String> {
    match fs::read(path) {
        Ok(blob) => match platform::unprotect(&blob) {
            Ok(plain) if plain.len() == KEY_LEN => {
                let mut key = Zeroizing::new([0u8; KEY_LEN]);
                key.copy_from_slice(&plain);
                return Ok((key, false));
            }
            _ => eprintln!("history key cannot be unlocked for this Windows user; creating a new one"),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        // The key exists but cannot be read right now (locked by another
        // program, for example). Replacing it would lose the whole history.
        Err(e) => return Err(e.to_string()),
    }
    let key = generate_key()?;
    let blob = platform::protect(&*key)?;
    fs::write(path, blob).map_err(|e| e.to_string())?;
    Ok((key, true))
}

/// Moves an unreadable database aside instead of deleting it.
fn move_aside(db: &Path) {
    let target = db.with_file_name(format!("history-unreadable-{}.db", now_ms()));
    let _ = fs::rename(db, &target);
    for ext in ["db-wal", "db-shm"] {
        let _ = fs::remove_file(db.with_extension(ext));
    }
    eprintln!("moved unreadable history to {}", target.display());
}

/// Opens (or creates) the database and loads the history into memory
/// (at start). Does nothing when saving is switched off.
pub fn open(app: &AppHandle) {
    open_inner(app, true);
}

/// Opens the database while the app runs (saving switched on again) and
/// writes the current history into it instead of loading.
pub fn open_and_save_current(app: &AppHandle) {
    open_inner(app, false);
    sync_all(app);
}

fn open_inner(app: &AppHandle, load: bool) {
    let state = app.state::<AppState>();
    if !state.settings().save_history {
        return;
    }
    let Some(dir) = data_dir(app) else { return };
    if let Err(e) = fs::create_dir_all(&dir) {
        eprintln!("cannot create data folder: {e}");
        return;
    }
    let db_path = dir.join(DB_FILE);
    let (key, new_key) = match load_or_create_key(&dir.join(KEY_FILE)) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("history key unavailable, history stays in memory: {e}");
            return;
        }
    };
    if new_key && db_path.exists() {
        move_aside(&db_path);
    }
    let store = match Store::open(&db_path, &key) {
        Ok(s) => s,
        Err(StoreError::WrongKey) | Err(StoreError::Other(_)) => {
            move_aside(&db_path);
            match Store::open(&db_path, &key) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("history database unavailable: {e}");
                    return;
                }
            }
        }
    };
    if !load {
        *state.store() = Some(store);
        return;
    }
    match store.load() {
        Ok((entries, broken)) => {
            if broken > 0 {
                eprintln!("{broken} history entries could not be read and were skipped");
            }
            let mut history = state.history();
            history.restore(entries);
            let evicted = history.take_evicted();
            drop(history);
            let _ = store.delete(&evicted);
        }
        Err(e) => eprintln!("history could not be loaded: {e}"),
    }
    *state.store() = Some(store);
}

/// Switches saving off: deletes the database and the key. Full images that
/// were only on disk are read back into memory first, so the history in
/// the popup stays complete.
pub fn disable(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(store) = state.store().take() {
        let ids = state.history().offloaded_images();
        for id in ids {
            match store.load_png(id) {
                Ok(png) => state.history().restore_image(id, png),
                Err(e) => eprintln!("image {id} could not be read back: {e}"),
            }
        }
        let _ = store.wipe_all();
    }
    if let Some(dir) = data_dir(app) {
        let db = dir.join(DB_FILE);
        let _ = fs::remove_file(&db);
        for ext in ["db-wal", "db-shm"] {
            let _ = fs::remove_file(db.with_extension(ext));
        }
        let _ = fs::remove_file(dir.join(KEY_FILE));
    }
}

/// Saves the entry (if it exists and is no secret) and removes entries the
/// size limit dropped. A saved image keeps only its preview in memory.
pub fn persist(app: &AppHandle, id: u64) {
    let state = app.state::<AppState>();
    let (entry, evicted) = {
        let mut history = state.history();
        let entry = history.get(id).filter(|e| !e.is_secret()).cloned();
        (entry, history.take_evicted())
    };
    let saved_image = {
        let store = state.store();
        let Some(store) = store.as_ref() else { return };
        if !evicted.is_empty() {
            let _ = store.delete(&evicted);
        }
        match entry {
            Some(entry) => match store.save(&entry) {
                Ok(()) => entry.image.is_some(),
                Err(e) => {
                    eprintln!("could not save entry: {e}");
                    false
                }
            },
            None => {
                // A secret or a removed entry must not stay on disk.
                let _ = store.delete(&[id]);
                false
            }
        }
    };
    if saved_image {
        state.history().offload_image(id);
    }
}

/// The full PNG of an image entry: from memory, or from the database when
/// only the preview is kept in memory.
pub fn image_png(app: &AppHandle, id: u64) -> Result<Vec<u8>, String> {
    let state = app.state::<AppState>();
    {
        let history = state.history();
        let entry = history.get(id).ok_or("Eintrag nicht gefunden")?;
        let image = entry.image.as_ref().ok_or("Bild fehlt")?;
        if let Some(png) = &image.png {
            return Ok(png.clone());
        }
    }
    let store = state.store();
    let store = store.as_ref().ok_or("Bild ist nicht mehr gespeichert")?;
    store.load_png(id).map_err(|e| e.to_string())
}

pub fn delete(app: &AppHandle, ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Some(store) = app.state::<AppState>().store().as_ref() {
        let _ = store.delete(ids);
    }
}

pub fn clear_unpinned(app: &AppHandle) {
    if let Some(store) = app.state::<AppState>().store().as_ref() {
        let _ = store.clear_unpinned();
    }
}

/// Saves every non-secret entry again (after a limit change, for example).
pub fn sync_all(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (entries, evicted): (Vec<_>, Vec<_>) = {
        let mut history = state.history();
        (
            history.iter().filter(|e| !e.is_secret()).cloned().collect(),
            history.take_evicted(),
        )
    };
    let mut saved_images = Vec::new();
    if let Some(store) = state.store().as_ref() {
        let _ = store.delete(&evicted);
        for e in &entries {
            if store.save(e).is_ok() && e.image.is_some() {
                saved_images.push(e.id);
            }
        }
    }
    let mut history = state.history();
    for id in saved_images {
        history.offload_image(id);
    }
}

pub fn is_not_secret(app: &AppHandle, text: &str) -> bool {
    let state = app.state::<AppState>();
    if state.not_secret().contains(text) {
        return true;
    }
    state
        .store()
        .as_ref()
        .is_some_and(|s| s.is_not_secret(text).unwrap_or(false))
}

pub fn add_not_secret(app: &AppHandle, text: &str) {
    let state = app.state::<AppState>();
    state.not_secret().insert(text);
    if let Some(store) = state.store().as_ref() {
        let _ = store.add_not_secret(text);
    }
}

/// Database location for the "Speicher" settings page.
pub fn db_path(app: &AppHandle) -> Option<PathBuf> {
    data_dir(app).map(|d| d.join(DB_FILE))
}
