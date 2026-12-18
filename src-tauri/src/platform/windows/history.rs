//! Removes a secret from the Windows clipboard history (Win+V) with
//! `Clipboard.DeleteItemFromHistory`.

use std::thread;

use windows::ApplicationModel::DataTransfer::{
    Clipboard, ClipboardHistoryItemsResultStatus, StandardDataFormats,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use zeroize::Zeroizing;

/// Deletes every Win+V history item whose text equals `text`. Runs on its
/// own thread because the WinRT calls block. Best effort: failures are
/// logged without content.
pub fn remove_from_windows_history(text: Zeroizing<String>) {
    let _ = thread::Builder::new()
        .name("win-history-cleanup".into())
        .spawn(move || {
            // SAFETY: initialises WinRT for this new thread only.
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            match delete_matching(&text) {
                Ok(n) => eprintln!("removed {n} item(s) from Windows clipboard history"),
                Err(e) => eprintln!("Windows clipboard history cleanup failed: {e}"),
            }
        });
}

fn delete_matching(text: &str) -> windows::core::Result<usize> {
    if !Clipboard::IsHistoryEnabled()? {
        return Ok(0);
    }
    let result = Clipboard::GetHistoryItemsAsync()?.join()?;
    let status = result.Status()?;
    if status != ClipboardHistoryItemsResultStatus::Success {
        return Err(windows::core::Error::new(
            windows::core::HRESULT(0x8007_0005_u32 as i32),
            format!("history not accessible (status {})", status.0),
        ));
    }
    let text_format = StandardDataFormats::Text()?;
    let mut removed = 0;
    for item in result.Items()? {
        let content = item.Content()?;
        if !content.Contains(&text_format)? {
            continue;
        }
        let Ok(value) = content.GetTextAsync().and_then(|op| op.join()) else {
            continue;
        };
        let value = Zeroizing::new(value.to_string_lossy());
        if value.as_str() == text && Clipboard::DeleteItemFromHistory(&item)? {
            removed += 1;
        }
    }
    Ok(removed)
}
