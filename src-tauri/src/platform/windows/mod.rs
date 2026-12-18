//! Windows implementation (windows-rs).

mod clipboard;
mod focus;

pub use clipboard::{start_clipboard_listener, write_clipboard_text};
pub use focus::{confirm, focus_window, foreground_window, send_paste};

/// Encodes a Rust string as a NUL-terminated UTF-16 buffer.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
