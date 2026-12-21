//! WebView2 memory hints.

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    ICoreWebView2_19,
};
use windows::core::Interface;

/// Asks WebView2 to keep as little memory as possible while the window is
/// hidden (`low`), or to work normally again. WebView2 then trims the
/// renderer's working set and drops caches. Needs WebView2 runtime 1.0.2210
/// or newer; older runtimes ignore it.
pub fn set_webview_low_memory(win: &WebviewWindow, low: bool) {
    let _ = win.with_webview(move |webview| {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // SAFETY: COM calls on the webview's own thread (with_webview runs
        // the closure on the main thread).
        unsafe {
            let Ok(core) = webview.controller().CoreWebView2() else {
                return;
            };
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let _ = core19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}
