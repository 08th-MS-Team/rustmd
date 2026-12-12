//! "Help > Keyboard shortcuts": the current key of every command (design doc 8.1), with the names used in
//! [Keys] so a key can be changed in rustmd.ini.

use rustmd_core::keymap::KeyMap;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{
    LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVITEMW, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMTEXTW, LVSCW_AUTOSIZE_USEHEADER,
    LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, SendMessageW, IDCANCEL, IDOK, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::item;
use crate::main_window::plain_title;
use crate::resource::*;
use crate::strings::{load_string, wide};
use crate::util::loword;

/// One line of the list: command title, keys, [Keys] name.
type Row = [String; 3];

fn rows(keys: &KeyMap) -> Vec<Row> {
    keys.shortcut_list()
        .into_iter()
        .map(|r| {
            let title = plain_title(load_string(r.command as u32, &[]));
            [
                if title.is_empty() {
                    r.name.to_owned()
                } else {
                    title
                },
                r.keys.join(" / "),
                r.name.to_owned(),
            ]
        })
        .collect()
}

unsafe fn fill(dialog: HWND, rows: &[Row]) {
    let list = item(dialog, IDC_SHORTCUT_LIST as i32);
    let style = (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize;
    SendMessageW(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        Some(WPARAM(style as usize)),
        Some(LPARAM(style)),
    );
    for (i, title) in [
        IDS_SHORTCUTS_COMMAND,
        IDS_SHORTCUTS_KEYS,
        IDS_SHORTCUTS_NAME,
    ]
    .into_iter()
    .enumerate()
    {
        let mut text = wide(&load_string(title, &[]));
        let column = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: 100,
            pszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            list,
            LVM_INSERTCOLUMNW,
            Some(WPARAM(i)),
            Some(LPARAM(&column as *const LVCOLUMNW as isize)),
        );
    }
    for (index, row) in rows.iter().enumerate() {
        for (sub, cell) in row.iter().enumerate() {
            let mut text = wide(cell);
            let entry = LVITEMW {
                mask: LVIF_TEXT,
                iItem: index as i32,
                iSubItem: sub as i32,
                pszText: PWSTR(text.as_mut_ptr()),
                ..Default::default()
            };
            let message = if sub == 0 {
                LVM_INSERTITEMW
            } else {
                LVM_SETITEMTEXTW
            };
            SendMessageW(
                list,
                message,
                Some(WPARAM(index)),
                Some(LPARAM(&entry as *const LVITEMW as isize)),
            );
        }
    }
    for i in 0..3usize {
        SendMessageW(
            list,
            LVM_SETCOLUMNWIDTH,
            Some(WPARAM(i)),
            Some(LPARAM(LVSCW_AUTOSIZE_USEHEADER as isize)),
        );
    }
}

unsafe extern "system" fn dialog_proc(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match message {
        WM_INITDIALOG => {
            fill(dialog, &*(lparam.0 as *const Vec<Row>));
            1
        }
        WM_COMMAND => match loword(wparam.0) as i32 {
            x if x == IDOK.0 || x == IDCANCEL.0 => {
                let _ = EndDialog(dialog, 0);
                1
            }
            _ => 0,
        },
        _ => 0,
    }
}

/// Shows the modal list of the current keys (after [Keys] overrides).
pub fn show_shortcuts_dialog(owner: HWND, instance: HINSTANCE, keys: &KeyMap) {
    let rows = rows(keys);
    unsafe {
        DialogBoxParamW(
            Some(instance),
            PCWSTR(IDD_SHORTCUTS as usize as *const u16),
            Some(owner),
            Some(dialog_proc),
            LPARAM(&rows as *const Vec<Row> as isize),
        );
    }
}
