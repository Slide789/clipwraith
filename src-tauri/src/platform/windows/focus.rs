//! Focus handling and synthetic Ctrl+V for "paste into the previous app".

use std::ffi::c_void;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IDYES, IsIconic,
    IsWindow, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MessageBoxW, SW_RESTORE, SetForegroundWindow,
    ShowWindow,
};
use windows::core::PCWSTR;

use super::wide;

/// How long to wait for the target window to become the foreground window.
const FOCUS_TIMEOUT: Duration = Duration::from_millis(500);

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn root(window: HWND) -> HWND {
    // SAFETY: GetAncestor accepts any window handle.
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    if root.is_invalid() { window } else { root }
}

fn class_name(window: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: buffer is valid for its length.
    let len = unsafe { GetClassNameW(window, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// The window that currently has the focus, unless it belongs to Clipwraith
/// itself or to the taskbar/desktop (no sensible paste target).
pub fn foreground_window() -> Option<isize> {
    // SAFETY: simple Win32 queries.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return None;
        }
        let window = root(window);
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        if matches!(
            class_name(window).as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
        ) {
            return None;
        }
        Some(window.0 as isize)
    }
}

/// Brings `raw` to the foreground and waits until Windows confirms it.
pub fn focus_window(raw: isize) -> bool {
    let target = hwnd(raw);
    // SAFETY: the handle is checked with IsWindow first.
    unsafe {
        if !IsWindow(Some(target)).as_bool() {
            return false;
        }
        if IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        }
        let _ = SetForegroundWindow(target);
    }
    let start = Instant::now();
    while start.elapsed() < FOCUS_TIMEOUT {
        // SAFETY: simple query.
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_invalid() && root(fg) == target {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: simple query. High bit set means "currently down".
    unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 }
}

/// Sends Ctrl+V to the focused window, which must be `raw`.
pub fn send_paste(raw: isize) -> Result<(), String> {
    // Give the target a moment to finish activating.
    thread::sleep(Duration::from_millis(30));
    // SAFETY: simple query.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() || root(fg) != hwnd(raw) {
        return Err(
            "Die Ziel-App hat den Fokus nicht bekommen. Der Eintrag liegt in der Zwischenablage.".into(),
        );
    }

    let mut inputs = Vec::with_capacity(8);
    // Still-held Shift (Shift+Enter) or Win would turn Ctrl+V into another
    // shortcut, e.g. our own Ctrl+Shift+V. Release them first.
    for vk in [VK_SHIFT, VK_LWIN, VK_RWIN] {
        if is_down(vk) {
            inputs.push(key(vk, true));
        }
    }
    inputs.extend([
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ]);
    // SAFETY: inputs is a valid slice of INPUT structs.
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err("Einfügen wurde von Windows blockiert. Der Eintrag liegt in der Zwischenablage.".into());
    }
    Ok(())
}

/// Native yes/no dialog.
pub fn confirm(title: &str, text: &str) -> bool {
    let title = wide(title);
    let text = wide(text);
    // SAFETY: both buffers are NUL-terminated and outlive the call.
    let answer = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND,
        )
    };
    answer == IDYES
}
