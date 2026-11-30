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
