use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use clipwraith_core::{History, HistoryConfig, NotSecretList, Settings, Store};

/// Shared application state.
pub struct AppState {
    history: Mutex<History>,
    settings: Mutex<Settings>,
    /// Texts marked "Kein Secret" (keyed hashes, RAM only).
    not_secret: Mutex<NotSecretList>,
    /// `settings.json` and its last seen modification time, so manual edits
    /// are picked up while the app runs.
    settings_file: Mutex<SettingsFile>,
    /// Window that had the focus before the popup opened (raw HWND on
    /// Windows). Enter pastes into it.
    previous_window: Mutex<Option<isize>>,
    /// Encrypted database; `None` while saving is off or unavailable.
    store: Mutex<Option<Store>>,
}

#[derive(Default)]
pub struct SettingsFile {
    pub path: Option<PathBuf>,
    pub modified: Option<SystemTime>,
}

/// Locks a mutex, recovering from poisoning instead of crashing: the guarded
/// values are plain data and stay consistent between operations.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl AppState {
    pub fn new() -> Self {
        Self {
            history: Mutex::new(History::new(HistoryConfig::default())),
            settings: Mutex::new(Settings::default()),
            not_secret: Mutex::new(NotSecretList::new()),
            settings_file: Mutex::new(SettingsFile::default()),
            previous_window: Mutex::new(None),
            store: Mutex::new(None),
        }
    }

    pub fn history(&self) -> MutexGuard<'_, History> {
        lock(&self.history)
    }

    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        lock(&self.settings)
    }

    pub fn not_secret(&self) -> MutexGuard<'_, NotSecretList> {
        lock(&self.not_secret)
    }

    pub fn settings_file(&self) -> MutexGuard<'_, SettingsFile> {
        lock(&self.settings_file)
    }

    pub fn store(&self) -> MutexGuard<'_, Option<Store>> {
        lock(&self.store)
    }

    pub fn previous_window(&self) -> Option<isize> {
        *lock(&self.previous_window)
    }

    pub fn set_previous_window(&self, hwnd: Option<isize>) {
        *lock(&self.previous_window) = hwnd;
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
