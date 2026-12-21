//! Platform-independent core of Clipwraith.
//!
//! Everything in here compiles and is tested on every platform. The Windows
//! specific parts (clipboard listener, paste, tray, notifications) live in
//! the Tauri crate behind `#[cfg(windows)]` and only feed plain data into
//! this crate.

pub mod crypto;
pub mod entry;
pub mod history;
pub mod image;
pub mod policy;
pub mod search;
pub mod secret;
pub mod settings;
pub mod store;
pub mod transform;

pub use entry::{Entry, EntryKind, EntryView, ImageData, SecretState, SecretView};
pub use history::{History, HistoryConfig, PushOutcome, WIPED_LINGER_MS, WipedSecret};
pub use policy::{CopyInfo, IgnoreReason, NotSecretList, Verdict, evaluate};
pub use search::{Filter, fuzzy_score};
pub use secret::{Detection, DetectionSource, SecretKind, detect, detect_marked_sensitive};
pub use settings::{DEFAULT_HOTKEY, MEMORY_SAVER_IDLE_SECS, PopupPosition, SecretTimeout, Settings};
pub use store::{Store, StoreError};
pub use transform::{Transform, clean_url};
