//! Windows implementation (windows-rs).

mod clipboard;
mod focus;
mod history;
mod toast;

pub use clipboard::{clear_clipboard_if, start_clipboard_listener, write_clipboard_text};
pub use focus::{confirm, focus_window, foreground_window, send_paste};
pub use history::remove_from_windows_history;
pub use toast::show_toast;

/// Opens a text file in Notepad (used for `settings.json` until the settings
/// window of Milestone 3 exists).
pub fn open_in_editor(path: &std::path::Path) {
    if let Err(e) = std::process::Command::new("notepad.exe").arg(path).spawn() {
        eprintln!("could not open editor: {e}");
    }
}

/// Encodes a Rust string as a NUL-terminated UTF-16 buffer.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
