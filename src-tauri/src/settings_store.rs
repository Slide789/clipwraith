//! Loads and saves `settings.json` in the app's config folder
//! (`%APPDATA%\io.github.slide789.clipwraith`).

use std::fs;
use std::path::PathBuf;

use clipwraith_core::Settings;
use tauri::{AppHandle, Manager};

use crate::state::AppState;

const FILE_NAME: &str = "settings.json";

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join(FILE_NAME))
}

/// Loads the settings at start. A missing file is created with defaults; a
/// broken file is left alone (so manual edits are not lost) and defaults
/// are used.
pub fn load(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(path) = settings_path(app) else { return };
    state.settings_file().path = Some(path.clone());
    match fs::read_to_string(&path) {
        Ok(json) => match Settings::from_json(&json) {
            Ok(s) => *state.settings() = s,
            Err(e) => eprintln!("settings.json is invalid, using defaults: {e}"),
        },
        Err(_) => save(app),
    }
    state.settings_file().modified = modified(&path);
}

/// Writes the current settings.
pub fn save(app: &AppHandle) {
    let state = app.state::<AppState>();
    let json = state.settings().to_json();
    let mut file = state.settings_file();
    let Some(path) = file.path.clone() else { return };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Err(e) = fs::write(&path, json) {
        eprintln!("could not save settings: {e}");
    }
    file.modified = modified(&path);
}

/// Re-reads the file if it changed on disk since the last load or save.
/// Returns the old settings if new ones were applied.
pub fn reload_if_changed(app: &AppHandle) -> Option<Settings> {
    let state = app.state::<AppState>();
    let path = {
        let file = state.settings_file();
        let path = file.path.clone()?;
        let now = modified(&path);
        if now.is_none() || now == file.modified {
            return None;
        }
        path
    };
    let new_modified = modified(&path);
    state.settings_file().modified = new_modified;
    let json = fs::read_to_string(&path).ok()?;
    match Settings::from_json(&json) {
        Ok(new) => {
            let mut current = state.settings();
            if *current == new {
                return None;
            }
            Some(std::mem::replace(&mut *current, new))
        }
        Err(e) => {
            eprintln!("settings.json is invalid, keeping current settings: {e}");
            None
        }
    }
}

pub fn path(app: &AppHandle) -> Option<PathBuf> {
    app.state::<AppState>().settings_file().path.clone()
}

fn modified(path: &PathBuf) -> Option<std::time::SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}
