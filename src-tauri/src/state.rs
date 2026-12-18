use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use clipwraith_core::{History, HistoryConfig};

/// Shared application state.
pub struct AppState {
    history: Mutex<History>,
    /// Window that had the focus before the popup opened (raw HWND on
    /// Windows). Enter pastes into it.
    previous_window: Mutex<Option<isize>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            history: Mutex::new(History::new(HistoryConfig::default())),
            previous_window: Mutex::new(None),
        }
    }

    /// Locks the history. A poisoned lock is recovered instead of crashing:
    /// the history is plain data and stays consistent between operations.
    pub fn history(&self) -> MutexGuard<'_, History> {
        self.history.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn previous_window(&self) -> Option<isize> {
        *self.previous_window.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_previous_window(&self, hwnd: Option<isize>) {
        *self.previous_window.lock().unwrap_or_else(|e| e.into_inner()) = hwnd;
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
