//! Non-Windows stand-ins. Clipwraith only supports Windows; these exist so
//! the crate builds on other systems during development.

pub fn start_clipboard_listener<F>(_on_text: F) -> Result<(), String>
where
    F: Fn(String, Option<String>, bool) + Send + 'static,
{
    Ok(())
}

pub fn write_clipboard_text(_text: &str, _sensitive: bool) -> Result<(), String> {
    Err("Zwischenablage wird nur unter Windows unterstützt".into())
}

pub fn clear_clipboard_if(_text: &str) -> bool {
    false
}

pub fn remove_from_windows_history(_text: zeroize::Zeroizing<String>) {}

pub type ToastButton<'a> = (&'a str, &'a str);

pub fn show_toast<F>(_app_id: &str, _title: &str, _body: &str, _buttons: &[ToastButton<'_>], _on_action: F)
where
    F: Fn(Option<String>) + Send + 'static,
{
}

pub fn open_in_editor(_path: &std::path::Path) {}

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
