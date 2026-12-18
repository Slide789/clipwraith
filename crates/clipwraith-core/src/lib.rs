//! Platform-independent core of Clipwraith.
//!
//! Everything in here compiles and is tested on every platform. The Windows
//! specific parts (clipboard listener, paste, tray) live in the Tauri crate
//! behind `#[cfg(windows)]` and only feed plain data into this crate.

pub mod entry;
pub mod history;
pub mod search;

pub use entry::{Entry, EntryKind, EntryView};
pub use history::{History, HistoryConfig, PushOutcome};
pub use search::{Filter, fuzzy_score};
