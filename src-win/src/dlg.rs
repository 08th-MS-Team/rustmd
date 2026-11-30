//! Helpers for dialog-box controls (the windowsx.h macros the C++ dialogs used).

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{CheckDlgButton, IsDlgButtonChecked};
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows::Win32::UI::WindowsAndMessaging::{
    GetDlgItem, GetWindowTextLengthW, GetWindowTextW, SendMessageW, SetDlgItemTextW, CB_ADDSTRING,
    CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, CB_SETCURSEL,
};

use crate::strings::{narrow, wide};

pub fn item(dialog: HWND, control: i32) -> HWND {
    unsafe { GetDlgItem(Some(dialog), control).unwrap_or_default() }
}

pub fn window_text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(hwnd, &mut buffer);
        narrow(&buffer[..got.max(0) as usize])
    }
}

/// Text of a control, trimmed of spaces and tabs.
pub fn text(dialog: HWND, control: i32) -> String {
    window_text(item(dialog, control))
        .trim_matches([' ', '\t'])
        .to_owned()
}

pub fn set_text(dialog: HWND, control: i32, text: &str) {
    let w = wide(text);
    unsafe {
        let _ = SetDlgItemTextW(dialog, control, PCWSTR(w.as_ptr()));
    }
}

pub fn check(dialog: HWND, control: i32, on: bool) {
    unsafe {
        let _ = CheckDlgButton(
            dialog,
            control,
            if on { BST_CHECKED } else { BST_UNCHECKED },
        );
    }
}

pub fn checked(dialog: HWND, control: i32) -> bool {
    unsafe { IsDlgButtonChecked(dialog, control) == BST_CHECKED.0 }
}

pub fn combo_add(combo: HWND, text: &str) -> i32 {
    let w = wide(text);
    unsafe { SendMessageW(combo, CB_ADDSTRING, None, Some(LPARAM(w.as_ptr() as isize))).0 as i32 }
}

pub fn combo_set(combo: HWND, index: i32) {
    unsafe {
        SendMessageW(combo, CB_SETCURSEL, Some(WPARAM(index as usize)), None);
    }
}

pub fn combo_get(combo: HWND) -> i32 {
    unsafe { SendMessageW(combo, CB_GETCURSEL, None, None).0 as i32 }
}

pub fn combo_text(combo: HWND, index: i32) -> String {
    unsafe {
        let n = SendMessageW(combo, CB_GETLBTEXTLEN, Some(WPARAM(index as usize)), None).0;
        if n < 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; n as usize + 1];
        SendMessageW(
            combo,
            CB_GETLBTEXT,
            Some(WPARAM(index as usize)),
            Some(LPARAM(buffer.as_mut_ptr() as isize)),
        );
        narrow(&buffer[..n as usize])
    }
}

/// Adds `items` to a combo box and selects `selected`.
pub fn add_items(dialog: HWND, control: i32, items: &[String], selected: i32) {
    let combo = item(dialog, control);
    for i in items {
        combo_add(combo, i);
    }
    combo_set(combo, selected);
}

pub fn selection(dialog: HWND, control: i32) -> i32 {
    combo_get(item(dialog, control))
}

/// ASCII case-insensitive comparison of names.
pub fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// DWLP_USER: after the message result and the dialog procedure (pointer-sized each).
pub const DWLP_USER: windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX =
    windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX(
        (2 * std::mem::size_of::<usize>()) as i32,
    );
