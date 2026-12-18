//! Clipboard listener (`AddClipboardFormatListener` / `WM_CLIPBOARDUPDATE`,
//! no polling) and clipboard writes.

use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;

use clipwraith_core::HistoryConfig;
use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, RemoveClipboardFormatListener,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
};
use windows::core::{PCWSTR, PWSTR, w};

use super::wide;

type Callback = Box<dyn Fn(String, Option<String>)>;

thread_local! {
    /// Callback of the listener thread; only touched on that thread.
    static ON_TEXT: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

/// Message-only window of the listener thread, used as clipboard owner for
/// our own writes so the listener can recognise and skip them.
static LISTENER_HWND: AtomicIsize = AtomicIsize::new(0);

/// Retries for `OpenClipboard`, which fails while another app holds the
/// clipboard. Delays: 5, 10, 20, 40, 80, 100, 100, 100 ms (~450 ms total).
const OPEN_ATTEMPTS: u32 = 8;

/// Starts the listener on its own thread. `on_text` receives every copied
/// text together with the executable name of the source app.
pub fn start_clipboard_listener<F>(on_text: F) -> Result<(), String>
where
    F: Fn(String, Option<String>) + Send + 'static,
{
    thread::Builder::new()
        .name("clipboard-listener".into())
        .spawn(move || {
            ON_TEXT.with(|cb| *cb.borrow_mut() = Some(Box::new(on_text)));
            // SAFETY: plain Win32 window/message loop on this thread.
            if let Err(err) = unsafe { run_listener() } {
                eprintln!("clipboard listener stopped: {err}");
            }
        })
        .map(|_| ())
        .map_err(|e| format!("Listener-Thread konnte nicht starten: {e}"))
}

unsafe fn run_listener() -> windows::core::Result<()> {
    // SAFETY (whole function): standard Win32 calls with valid arguments.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("ClipwraithClipboardListener");
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class_name,
            w!("Clipwraith clipboard listener"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )?;
        LISTENER_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        AddClipboardFormatListener(hwnd)?;

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = RemoveClipboardFormatListener(hwnd);
        LISTENER_HWND.store(0, Ordering::SeqCst);
        Ok(())
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        // Never let a bug in clipboard handling take down the app.
        let _ = catch_unwind(AssertUnwindSafe(|| on_clipboard_update(hwnd)));
        return LRESULT(0);
    }
    // SAFETY: forwarding the unmodified message.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// RAII guard that closes the clipboard.
struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn open(owner: Option<HWND>) -> Option<Self> {
        let mut delay = Duration::from_millis(5);
        for _ in 0..OPEN_ATTEMPTS {
            // SAFETY: owner is our own window or None.
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Self);
            }
            thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_millis(100));
        }
        None
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: we opened the clipboard on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

fn listener_hwnd() -> Option<HWND> {
    match LISTENER_HWND.load(Ordering::SeqCst) {
        0 => None,
        raw => Some(HWND(raw as *mut c_void)),
    }
}

fn registered_format(name: PCWSTR) -> u32 {
    // SAFETY: name is a static, NUL-terminated string.
    unsafe { RegisterClipboardFormatW(name) }
}

fn on_clipboard_update(hwnd: HWND) {
    // SAFETY (whole function): Win32 calls on the listener thread; the
    // clipboard is open while its data handles are used.
    unsafe {
        let owner_pid = GetClipboardOwner().ok().and_then(window_pid);
        if owner_pid == Some(GetCurrentProcessId()) {
            return; // our own write (paste from history)
        }

        // Password managers mark content that clipboard tools must not keep.
        if IsClipboardFormatAvailable(registered_format(w!(
            "ExcludeClipboardContentFromMonitorProcessing"
        )))
        .is_ok()
        {
            return;
        }
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return; // Milestone 1 records text only
        }

        let source_pid = owner_pid.or_else(|| window_pid(GetForegroundWindow()));

        let Some(_guard) = OpenClipboardGuard::open(Some(hwnd)) else {
            eprintln!("clipboard busy, update skipped");
            return;
        };
        // Clipboard history opt-outs (e.g. from password managers). Until the
        // secret protection of Milestone 2 exists they are not recorded.
        if format_dword_is_zero(w!("CanIncludeInClipboardHistory"))
            || format_dword_is_zero(w!("CanUploadToCloudClipboard"))
        {
            return;
        }
        let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) else {
            return;
        };
        let hglobal = HGLOBAL(handle.0);
        let bytes = GlobalSize(hglobal);
        // UTF-16 needs at most 2x the UTF-8 size for BMP text: anything above
        // twice the limit cannot fit and is skipped without copying it.
        if bytes > HistoryConfig::default().max_entry_bytes.saturating_mul(2) + 2 {
            eprintln!("clipboard text too large ({bytes} bytes), not recorded");
            return;
        }
        let ptr = GlobalLock(hglobal) as *const u16;
        if ptr.is_null() {
            return;
        }
        let units = std::slice::from_raw_parts(ptr, bytes / 2);
        let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..len]);
        let _ = GlobalUnlock(hglobal);
        drop(_guard);

        let source_app = source_pid.and_then(process_name);
        ON_TEXT.with(|cb| {
            if let Some(cb) = cb.borrow().as_ref() {
                cb(text, source_app);
            }
        });
    }
}

/// Reads a DWORD clipboard format and returns true if it is present and 0.
/// The clipboard must be open.
unsafe fn format_dword_is_zero(name: PCWSTR) -> bool {
    // SAFETY: clipboard is open; the handle is only read while locked.
    unsafe {
        let format = registered_format(name);
        if IsClipboardFormatAvailable(format).is_err() {
            return false;
        }
        let Ok(handle) = GetClipboardData(format) else {
            return false;
        };
        let hglobal = HGLOBAL(handle.0);
        if GlobalSize(hglobal) < 4 {
            return false;
        }
        let ptr = GlobalLock(hglobal) as *const u32;
        if ptr.is_null() {
            return false;
        }
        let value = ptr.read_unaligned();
        let _ = GlobalUnlock(hglobal);
        value == 0
    }
}

fn window_pid(hwnd: HWND) -> Option<u32> {
    if hwnd.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: pid is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// Executable file name of a process, e.g. `Code.exe`.
pub(super) fn process_name(pid: u32) -> Option<String> {
    // SAFETY: handle is closed below; buffer outlives the call.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        result.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    }
}

/// Replaces the clipboard content with `text`.
pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    let data = wide(text);
    let byte_len = data.len() * std::mem::size_of::<u16>();
    let _guard = OpenClipboardGuard::open(listener_hwnd())
        .ok_or("Die Zwischenablage ist gerade von einer anderen App gesperrt.")?;
    // SAFETY: clipboard is open; the allocation is handed to the system on
    // success and freed by us on failure.
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len).map_err(|e| e.to_string())?;
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(Some(hmem));
            return Err("Speicher für die Zwischenablage nicht verfügbar".into());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
        let _ = GlobalUnlock(hmem);
        if let Err(e) = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hmem.0))) {
            let _ = GlobalFree(Some(hmem));
            return Err(e.to_string());
        }
    }
    Ok(())
}
