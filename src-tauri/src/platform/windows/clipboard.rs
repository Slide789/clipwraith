//! Clipboard listener (`AddClipboardFormatListener` / `WM_CLIPBOARDUPDATE`,
//! no polling) and clipboard writes.

use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, RemoveClipboardFormatListener,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
};
use windows::core::{PCWSTR, PWSTR, w};

use zeroize::Zeroizing;

use super::wide;

/// What was copied.
pub enum ClipContent {
    Text(String),
    /// Packed DIB (`CF_DIBV5` or `CF_DIB`).
    Image(Vec<u8>),
    Files(Vec<String>),
}

/// Callback: content, source app, and whether the source marked it sensitive.
type Callback = Box<dyn Fn(ClipContent, Option<String>, bool)>;

/// DIBs larger than this are not even copied out of the clipboard.
const MAX_DIB_BYTES: usize = 256 * 1024 * 1024;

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
/// text together with the executable name of the source app and whether the
/// source asked to keep it out of clipboard history (password managers).
pub fn start_clipboard_listener<F>(on_text: F) -> Result<(), String>
where
    F: Fn(ClipContent, Option<String>, bool) + Send + 'static,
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
        let has_files = IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok();
        let has_text = IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok();
        let has_image = IsClipboardFormatAvailable(CF_DIBV5.0 as u32).is_ok()
            || IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok();
        if !(has_files || has_text || has_image) {
            return;
        }

        let source_pid = owner_pid.or_else(|| window_pid(GetForegroundWindow()));

        let Some(_guard) = OpenClipboardGuard::open(Some(hwnd)) else {
            eprintln!("clipboard busy, update skipped");
            return;
        };
        // Clipboard history opt-outs (e.g. from password managers): the
        // content is treated as a secret.
        let marked_sensitive = format_dword_is_zero(w!("CanIncludeInClipboardHistory"))
            || format_dword_is_zero(w!("CanUploadToCloudClipboard"));
        let content = if has_files {
            read_files()
        } else if has_text {
            read_text()
        } else {
            read_dib()
        };
        drop(_guard);
        let Some(content) = content else { return };

        let source_app = source_pid.and_then(process_name);
        ON_TEXT.with(|cb| {
            if let Some(cb) = cb.borrow().as_ref() {
                cb(content, source_app, marked_sensitive);
            }
        });
    }
}

/// Reads `CF_UNICODETEXT`. The clipboard must be open.
unsafe fn read_text() -> Option<ClipContent> {
    // SAFETY: clipboard is open; the handle is only read while locked.
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let hglobal = HGLOBAL(handle.0);
        let bytes = GlobalSize(hglobal);
        // UTF-16 needs at most 2x the UTF-8 size for BMP text: anything far
        // above the largest allowed limit is skipped without copying it.
        if bytes > 64 * 1024 * 1024 * 2 + 2 {
            eprintln!("clipboard text too large ({bytes} bytes), not recorded");
            return None;
        }
        let ptr = GlobalLock(hglobal) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(ptr, bytes / 2);
        let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..len]);
        let _ = GlobalUnlock(hglobal);
        Some(ClipContent::Text(text))
    }
}

/// Reads `CF_HDROP` (copied files). The clipboard must be open.
unsafe fn read_files() -> Option<ClipContent> {
    // SAFETY: clipboard is open; DragQueryFileW only reads the handle.
    unsafe {
        let handle = GetClipboardData(CF_HDROP.0 as u32).ok()?;
        let hdrop = HDROP(handle.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut paths = Vec::new();
        for i in 0..count.min(10_000) {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            let got = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
            paths.push(String::from_utf16_lossy(&buf[..got]));
        }
        (!paths.is_empty()).then_some(ClipContent::Files(paths))
    }
}

/// Reads `CF_DIBV5` or `CF_DIB`. The clipboard must be open.
unsafe fn read_dib() -> Option<ClipContent> {
    // SAFETY: clipboard is open; the handle is only read while locked.
    unsafe {
        let handle = GetClipboardData(CF_DIBV5.0 as u32)
            .or_else(|_| GetClipboardData(CF_DIB.0 as u32))
            .ok()?;
        let hglobal = HGLOBAL(handle.0);
        let bytes = GlobalSize(hglobal);
        if bytes > MAX_DIB_BYTES {
            eprintln!("clipboard image too large ({bytes} bytes), not recorded");
            return None;
        }
        let ptr = GlobalLock(hglobal) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(ptr, bytes).to_vec();
        let _ = GlobalUnlock(hglobal);
        Some(ClipContent::Image(data))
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

/// Replaces the clipboard content with `text`. With `sensitive` the content
/// is marked so that Windows clipboard history (Win+V), cloud clipboard and
/// other clipboard tools leave it alone.
pub fn write_clipboard_text(text: &str, sensitive: bool) -> Result<(), String> {
    let data = Zeroizing::new(wide(text));
    let _guard = OpenClipboardGuard::open(listener_hwnd())
        .ok_or("Die Zwischenablage ist gerade von einer anderen App gesperrt.")?;
    // SAFETY: clipboard is open; allocations are handed to the system on
    // success and freed by us on failure.
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        set_clipboard_bytes(CF_UNICODETEXT.0 as u32, as_bytes(&data))?;
        if sensitive {
            let zero = 0u32.to_ne_bytes();
            let _ = set_clipboard_bytes(registered_format(w!("CanIncludeInClipboardHistory")), &zero);
            let _ = set_clipboard_bytes(registered_format(w!("CanUploadToCloudClipboard")), &zero);
            let _ = set_clipboard_bytes(
                registered_format(w!("ExcludeClipboardContentFromMonitorProcessing")),
                &zero,
            );
        }
    }
    Ok(())
}

/// Puts an image on the clipboard as `CF_DIB` (all apps) and `PNG` (keeps
/// transparency in apps that support it).
pub fn write_clipboard_image(dib: &[u8], png: &[u8]) -> Result<(), String> {
    let _guard = OpenClipboardGuard::open(listener_hwnd())
        .ok_or("Die Zwischenablage ist gerade von einer anderen App gesperrt.")?;
    // SAFETY: clipboard is open.
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        set_clipboard_bytes(CF_DIB.0 as u32, dib)?;
        let _ = set_clipboard_bytes(registered_format(w!("PNG")), png);
    }
    Ok(())
}

/// Puts files on the clipboard (`CF_HDROP`, as "copy").
pub fn write_clipboard_files(dropfiles: &[u8]) -> Result<(), String> {
    let _guard = OpenClipboardGuard::open(listener_hwnd())
        .ok_or("Die Zwischenablage ist gerade von einer anderen App gesperrt.")?;
    // SAFETY: clipboard is open.
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        set_clipboard_bytes(CF_HDROP.0 as u32, dropfiles)?;
        let copy = 1u32.to_ne_bytes(); // DROPEFFECT_COPY
        let _ = set_clipboard_bytes(registered_format(w!("Preferred DropEffect")), &copy);
    }
    Ok(())
}

fn as_bytes(data: &[u16]) -> &[u8] {
    // SAFETY: u16 has no padding; the byte view covers the same memory.
    unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), std::mem::size_of_val(data)) }
}

/// Copies `bytes` into a movable global block and puts it on the (open)
/// clipboard.
unsafe fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> Result<(), String> {
    // SAFETY: the clipboard is open (caller); the block is ours until
    // SetClipboardData succeeds.
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(|e| e.to_string())?;
        let dst = GlobalLock(hmem) as *mut u8;
        if dst.is_null() {
            let _ = GlobalFree(Some(hmem));
            return Err("Speicher für die Zwischenablage nicht verfügbar".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        let _ = GlobalUnlock(hmem);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(hmem.0))) {
            let _ = GlobalFree(Some(hmem));
            return Err(e.to_string());
        }
    }
    Ok(())
}

/// Empties the clipboard, but only if it still holds exactly `text`.
/// Returns true if it was cleared.
pub fn clear_clipboard_if(text: &str) -> bool {
    let Some(_guard) = OpenClipboardGuard::open(listener_hwnd()) else {
        eprintln!("clipboard busy, secret not cleared yet");
        return false;
    };
    // SAFETY: clipboard is open; the data handle is only read while locked.
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return false;
        }
        let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) else {
            return false;
        };
        let hglobal = HGLOBAL(handle.0);
        let bytes = GlobalSize(hglobal);
        let ptr = GlobalLock(hglobal) as *const u16;
        if ptr.is_null() {
            return false;
        }
        let units = std::slice::from_raw_parts(ptr, bytes / 2);
        let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let same = units[..len].iter().copied().eq(text.encode_utf16());
        let _ = GlobalUnlock(hglobal);
        if same {
            return EmptyClipboard().is_ok();
        }
        false
    }
}
