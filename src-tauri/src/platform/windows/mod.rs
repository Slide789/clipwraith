//! Windows implementation (windows-rs).

mod autostart;
mod clipboard;
mod dpapi;
mod focus;
mod history;
mod toast;
mod webview;

pub use autostart::autostart_entry_missing;
pub use clipboard::{
    ClipContent, clear_clipboard_if, start_clipboard_listener, write_clipboard_files, write_clipboard_image,
    write_clipboard_text,
};
pub use dpapi::{protect, unprotect};
pub use focus::{confirm, focus_window, foreground_window, send_paste};
pub use history::remove_from_windows_history;
pub use toast::show_toast;
pub use webview::set_webview_low_memory;

/// Encodes a Rust string as a NUL-terminated UTF-16 buffer.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
