//! Small Win32 helpers shared by the windows (macros of windowsx.h and friends).

use windows::Win32::Foundation::{LPARAM, WPARAM};

pub fn mul_div(value: i32, numerator: i32, denominator: i32) -> i32 {
    if denominator == 0 {
        return -1;
    }
    ((value as i64 * numerator as i64
        + (denominator as i64 / 2) * (value as i64 * numerator as i64).signum())
        / denominator as i64) as i32
}

/// Scales a length at 96 DPI to `dpi`.
pub fn scale(value: i32, dpi: u32) -> i32 {
    mul_div(value, dpi as i32, 96)
}

pub fn loword(v: usize) -> u32 {
    (v & 0xFFFF) as u32
}

pub fn hiword(v: usize) -> u32 {
    ((v >> 16) & 0xFFFF) as u32
}

pub fn makelparam(lo: i32, hi: i32) -> LPARAM {
    LPARAM(((lo as u32 & 0xFFFF) | ((hi as u32 & 0xFFFF) << 16)) as isize)
}

pub fn makewparam(lo: u32, hi: u32) -> WPARAM {
    WPARAM(((lo & 0xFFFF) | ((hi & 0xFFFF) << 16)) as usize)
}

/// Marks `value` as possibly changed by the call that follows.
///
/// Win32 re-enters a window from inside modal loops and some calls (MessageBox, dialogs, TrackPopupMenu,
/// DestroyWindow, SendMessage to itself): the window procedure then works on the same object through the
/// pointer stored with the window, while an outer method still holds `&mut self`. The C++ version simply
/// looked things up again after such calls. In Rust the compiler may assume that nothing else changes
/// `*self` while the outer `&mut self` is alive, so the pointer is made to escape before the call; the
/// callers also look their data up again afterwards, as the C++ code did.
#[inline(always)]
pub fn reentrant<T>(value: &mut T) {
    std::hint::black_box(value as *mut T);
}

/// A NUL-terminated UTF-16 copy of `text` and its length without the NUL.
///
/// Win32 functions that take a pointer and a length may read the pointer even when the length is 0. An
/// empty Rust slice points at a dangling, non-null address (0x2 for u16), so passing one crashed in
/// DrawTextW (the C++ std::wstring always has a real buffer with a NUL). Slices handed to Win32 are
/// therefore always taken from a buffer like this one, which exists even for an empty string.
pub fn utf16_buffer(text: &str) -> (Vec<u16>, usize) {
    let buffer: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let len = buffer.len() - 1;
    (buffer, len)
}

/// DrawTextW on a UTF-8 string; nothing is drawn for an empty one.
pub fn draw_text(
    dc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    rect: &mut windows::Win32::Foundation::RECT,
    format: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    if text.is_empty() {
        return;
    }
    let (mut buffer, len) = utf16_buffer(text);
    unsafe {
        windows::Win32::Graphics::Gdi::DrawTextW(dc, &mut buffer[..len], rect, format);
    }
}

/// Ordinal, case-insensitive comparison of two strings (CompareStringOrdinal), as Windows compares paths.
pub fn equal_ignore_case(a: &str, b: &str) -> bool {
    let ((wa, la), (wb, lb)) = (utf16_buffer(a), utf16_buffer(b));
    unsafe { windows::Win32::Globalization::CompareStringOrdinal(&wa[..la], &wb[..lb], true) }.0
        == 2 // CSTR_EQUAL
}
