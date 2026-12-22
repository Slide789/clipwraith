//! Looks at the registry entry behind "Mit Windows starten".

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{PCWSTR, w};

use super::wide;

/// True only if the Run entry `name` does not exist. An entry the user turned
/// off in the Task Manager still exists.
pub fn autostart_entry_missing(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: both strings are NUL-terminated and outlive the call; no output
    // buffers are passed, so only the existence is checked.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    };
    result == ERROR_FILE_NOT_FOUND
}
