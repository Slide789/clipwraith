//! Non-Windows stand-ins. Clipwraith only supports Windows; these exist so
//! the crate builds on other systems during development.

pub fn start_clipboard_listener<F>(_on_text: F) -> Result<(), String>
where
    F: Fn(String, Option<String>) + Send + 'static,
{
    Ok(())
}

pub fn write_clipboard_text(_text: &str) -> Result<(), String> {
    Err("Zwischenablage wird nur unter Windows unterstützt".into())
}

pub fn foreground_window() -> Option<isize> {
    None
}

pub fn focus_window(_hwnd: isize) -> bool {
    false
}

pub fn send_paste(_hwnd: isize) -> Result<(), String> {
    Ok(())
}

pub fn confirm(_title: &str, _text: &str) -> bool {
    true
}
