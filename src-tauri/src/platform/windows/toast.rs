//! Native Windows toast with action buttons (WinRT, via
//! `tauri-winrt-notification`).

use tauri_winrt_notification::{Duration, Toast};

/// A button: label and the action string passed back to `on_action`.
pub type ToastButton<'a> = (&'a str, &'a str);

/// Shows a toast. `on_action` gets the action of the clicked button, or
/// `None` when the toast body was clicked.
pub fn show_toast<F>(app_id: &str, title: &str, body: &str, buttons: &[ToastButton<'_>], on_action: F)
where
    F: Fn(Option<String>) + Send + 'static,
{
    // Installed builds have a Start menu shortcut with our AppUserModelID.
    // `tauri dev` has none, so toasts are borrowed from PowerShell there.
    let app_id = if cfg!(debug_assertions) {
        Toast::POWERSHELL_APP_ID
    } else {
        app_id
    };
    let mut toast = Toast::new(app_id)
        .title(title)
        .text1(body)
        .sound(None)
        .duration(Duration::Short);
    for (label, action) in buttons {
        toast = toast.add_button(label, action);
    }
    let result = toast
        .on_activated(move |action| {
            on_action(action);
            Ok(())
        })
        .show();
    if let Err(e) = result {
        eprintln!("toast failed: {e}");
    }
}
