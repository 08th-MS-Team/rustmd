//! Clipboard, ShellExecute and message boxes.

use super::*;

/// Puts a copy of `data` on the open clipboard. The memory is owned here until SetClipboardData
/// succeeds; after that the clipboard owns it and it must not be freed.
fn put_clipboard_data(format: u32, data: &[u8]) -> windows::core::Result<()> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let p = GlobalLock(memory);
        if p.is_null() {
            let error = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(memory));
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
        let _ = GlobalUnlock(memory);
        let handle = windows::Win32::Foundation::HANDLE(memory.0);
        if let Err(error) = SetClipboardData(format, Some(handle)) {
            let _ = GlobalFree(Some(memory));
            return Err(error);
        }
        Ok(())
    }
}

/// Replaces the content of the clipboard with these formats. Another program (a clipboard manager, a remote
/// desktop) may have it open for a moment: tried again for up to 0.2 seconds.
pub(super) fn set_clipboard(owner: HWND, formats: &[(u32, Vec<u8>)]) -> windows::core::Result<()> {
    const TRIES: u32 = 10;
    unsafe {
        let mut tries = 1;
        while let Err(error) = OpenClipboard(Some(owner)) {
            if tries == TRIES {
                return Err(error);
            }
            tries += 1;
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut result = EmptyClipboard();
        for (format, data) in formats {
            result = result.and_then(|()| put_clipboard_data(*format, data));
        }
        let _ = CloseClipboard();
        result
    }
}

pub(super) fn utf16_bytes_with_nul(text: &str) -> Vec<u8> {
    wide(text).iter().flat_map(|c| c.to_le_bytes()).collect()
}

pub(super) fn shell_open(owner: HWND, file: &str, args: Option<&str>) {
    let file = wide(file);
    let args = args.map(wide);
    unsafe {
        ShellExecuteW(
            Some(owner),
            w!("open"),
            PCWSTR(file.as_ptr()),
            args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub(super) fn message_box(owner: HWND, text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let text = wide(text);
    let title = wide(&s(IDS_APP_NAME));
    unsafe {
        MessageBoxW(
            Some(owner),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            flags,
        )
    }
}
