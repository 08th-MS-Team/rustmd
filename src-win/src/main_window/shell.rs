//! Clipboard, ShellExecute and message boxes.

use super::*;

/// Puts a copy of `data` on the open clipboard. The memory is owned here until SetClipboardData
/// succeeds; after that the clipboard owns it and it must not be freed.
pub(super) fn put_clipboard_data(format: u32, data: &[u8]) {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else {
            return;
        };
        let p = GlobalLock(memory);
        if p.is_null() {
            let _ = GlobalFree(Some(memory));
            return;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
        let _ = GlobalUnlock(memory);
        if SetClipboardData(format, Some(windows::Win32::Foundation::HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
        }
    }
}

pub(super) fn utf16_bytes_with_nul(text: &str) -> Vec<u8> {
    wide(text).iter().flat_map(|c| c.to_le_bytes()).collect()
}

pub(super) fn copy_to_clipboard(owner: HWND, text: &str) {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        put_clipboard_data(CF_UNICODETEXT.0 as u32, &utf16_bytes_with_nul(text));
        let _ = CloseClipboard();
    }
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
