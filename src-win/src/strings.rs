//! UTF-8 <-> UTF-16 conversion and string resources.

use windows::core::PWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Diagnostics::Debug::{
    FormatMessageW, FORMAT_MESSAGE_ALLOCATE_BUFFER, FORMAT_MESSAGE_FROM_SYSTEM,
    FORMAT_MESSAGE_IGNORE_INSERTS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::LoadStringW;

/// NUL-terminated UTF-16 for Win32 calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// UTF-16 to UTF-8; unpaired surrogates become U+FFFD (the C++ version used WideCharToMultiByte, which
/// does the same).
pub fn narrow(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

/// Reads a NUL-terminated UTF-16 string.
///
/// # Safety
/// `p` must be null or point to a NUL-terminated string.
pub unsafe fn from_pwstr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    narrow(std::slice::from_raw_parts(p, n))
}

/// Loads a STRINGTABLE entry and replaces %1, %2, ... with `args`.
pub fn load_string(id: u32, args: &[&str]) -> String {
    // With cchBufferMax == 0 LoadStringW returns a read-only pointer into the resource section.
    let text = unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        let mut p: *const u16 = std::ptr::null();
        let n = LoadStringW(
            Some(module.into()),
            id,
            PWSTR(&mut p as *mut *const u16 as *mut u16),
            0,
        );
        if n > 0 && !p.is_null() {
            narrow(std::slice::from_raw_parts(p, n as usize))
        } else {
            String::new()
        }
    };
    if args.is_empty() {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if let Some(&d @ '1'..='9') = chars.peek() {
                chars.next();
                if let Some(arg) = args.get((d as u8 - b'1') as usize) {
                    out.push_str(arg);
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// Text for a Win32 error code (without trailing line break).
pub fn error_message(code: u32) -> String {
    let mut text = unsafe {
        let mut buffer = PWSTR::null();
        let n = FormatMessageW(
            FORMAT_MESSAGE_ALLOCATE_BUFFER
                | FORMAT_MESSAGE_FROM_SYSTEM
                | FORMAT_MESSAGE_IGNORE_INSERTS,
            None,
            code,
            0,
            PWSTR(&mut buffer.0 as *mut *mut u16 as *mut u16),
            0,
            None,
        );
        let text = if n > 0 {
            narrow(std::slice::from_raw_parts(buffer.0, n as usize))
        } else {
            String::new()
        };
        if !buffer.is_null() {
            let _ = LocalFree(Some(HLOCAL(buffer.0.cast())));
        }
        text
    };
    while text.ends_with(['\r', '\n', ' ']) {
        text.pop();
    }
    if text.is_empty() {
        text = format!("error {code}");
    }
    text
}

/// "%08X" of an HRESULT.
pub fn hex(hr: i32) -> String {
    format!("{:08X}", hr as u32)
}
