//! Options asked before an export or print (design doc 4.1 / 6.8). They are the [Export] settings and are
//! kept as the new defaults.

use mdview_core::ini::IniFile;
use mdview_core::settings::{
    load_settings, margins_text, parse_margins, store_settings, ExportSettings,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GetWindowLongPtrW, MessageBoxW, SendMessageW, SetWindowLongPtrW,
    SetWindowTextW, IDCANCEL, IDOK, MB_ICONWARNING, MB_OK, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::*;
use crate::resource::*;
use crate::settings_dialog::PAPERS;
use crate::strings::{load_string, wide};
use crate::util::loword;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Html,
    Pdf,
    Print,
}

struct State<'a> {
    kind: ExportKind,
    ini: &'a mut IniFile,
    settings: ExportSettings,
}

fn fill(dialog: HWND, state: &State) {
    let e = &state.settings;
    let c = |id: u32| id as i32;
    let title = match state.kind {
        ExportKind::Html => IDS_EXPORT_TITLE_HTML,
        ExportKind::Pdf => IDS_EXPORT_TITLE_PDF,
        ExportKind::Print => IDS_EXPORT_TITLE_PRINT,
    };
    let title = wide(&load_string(title, &[]));
    unsafe {
        let _ = SetWindowTextW(dialog, PCWSTR(title.as_ptr()));
    }
    let paper = item(dialog, c(IDC_PAPER));
    let mut paper_index = 1;
    for (i, p) in PAPERS.iter().enumerate() {
        combo_add(paper, p);
        if same_name(p, &e.paper_size) {
            paper_index = i as i32;
        }
    }
    combo_set(paper, paper_index);
    let orientation = item(dialog, c(IDC_ORIENTATION));
    combo_add(orientation, &load_string(IDS_OPT_PORTRAIT, &[]));
    combo_add(orientation, &load_string(IDS_OPT_LANDSCAPE, &[]));
    combo_set(orientation, e.landscape as i32);
    set_text(dialog, c(IDC_MARGIN), &margins_text(&e.margin_mm));
    let theme = item(dialog, c(IDC_PRINT_THEME));
    combo_add(theme, &load_string(IDS_OPT_PRINT_LIGHT, &[]));
    combo_add(theme, &load_string(IDS_OPT_PRINT_CURRENT, &[]));
    combo_set(theme, (e.print_theme == "Current") as i32);
    check(dialog, c(IDC_HEADER_FOOTER), e.header_footer);
    check(dialog, c(IDC_EMBED_IMAGES), e.embed_images);
    check(dialog, c(IDC_EMBED_FONTS), e.embed_fonts);
    check(dialog, c(IDC_EXPORT_SHOW_DIALOG), e.show_dialog);

    // Only what applies to this kind of output can be changed.
    let html = state.kind == ExportKind::Html;
    unsafe {
        for id in [IDC_PAPER, IDC_ORIENTATION, IDC_MARGIN, IDC_PRINT_THEME] {
            let _ = EnableWindow(item(dialog, c(id)), !html);
        }
        let _ = EnableWindow(
            item(dialog, c(IDC_HEADER_FOOTER)),
            state.kind == ExportKind::Pdf,
        );
        let _ = EnableWindow(item(dialog, c(IDC_EMBED_IMAGES)), html);
        let _ = EnableWindow(item(dialog, c(IDC_EMBED_FONTS)), html);
    }
}

fn collect(dialog: HWND, state: &mut State) -> bool {
    let c = |id: u32| id as i32;
    let mut e = state.settings.clone();
    e.paper_size = PAPERS
        [combo_get(item(dialog, c(IDC_PAPER))).clamp(0, PAPERS.len() as i32 - 1) as usize]
        .into();
    e.landscape = combo_get(item(dialog, c(IDC_ORIENTATION))) == 1;
    e.print_theme = if combo_get(item(dialog, c(IDC_PRINT_THEME))) == 1 {
        "Current"
    } else {
        "Light"
    }
    .into();
    e.header_footer = checked(dialog, c(IDC_HEADER_FOOTER));
    e.embed_images = checked(dialog, c(IDC_EMBED_IMAGES));
    e.embed_fonts = checked(dialog, c(IDC_EMBED_FONTS));
    e.show_dialog = checked(dialog, c(IDC_EXPORT_SHOW_DIALOG));

    let margin_box = item(dialog, c(IDC_MARGIN));
    let margin = window_text(margin_box);
    match parse_margins(&margin) {
        Some(m) => e.margin_mm = m,
        None => {
            let message = wide(&load_string(
                IDS_SETTINGS_INVALID,
                &[&format!("\n[Export] Margin = {margin}")],
            ));
            let title = wide(&load_string(IDS_APP_NAME, &[]));
            unsafe {
                MessageBoxW(
                    Some(dialog),
                    PCWSTR(message.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    MB_OK | MB_ICONWARNING,
                );
                let _ = SetFocus(Some(margin_box));
                SendMessageW(
                    margin_box,
                    0x00B1, /* EM_SETSEL */
                    Some(WPARAM(0)),
                    Some(LPARAM(-1)),
                );
            }
            return false;
        }
    }
    let mut settings = load_settings(state.ini, None);
    settings.export_settings = e;
    store_settings(state.ini, &settings);
    true
}

unsafe extern "system" fn dialog_proc(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match message {
        WM_INITDIALOG => {
            SetWindowLongPtrW(dialog, DWLP_USER, lparam.0);
            fill(dialog, &*(lparam.0 as *const State));
            1
        }
        WM_COMMAND => {
            let state = GetWindowLongPtrW(dialog, DWLP_USER) as *mut State;
            let id = loword(wparam.0) as i32;
            if id == IDOK.0 {
                if !state.is_null() && collect(dialog, &mut *state) {
                    let _ = EndDialog(dialog, IDOK.0 as isize);
                }
                return 1;
            }
            if id == IDCANCEL.0 {
                let _ = EndDialog(dialog, IDCANCEL.0 as isize);
                return 1;
            }
            0
        }
        _ => 0,
    }
}

/// Returns false when cancelled. On OK, `ini` holds the edited [Export] values.
pub fn show_export_dialog(
    owner: HWND,
    instance: HINSTANCE,
    kind: ExportKind,
    ini: &mut IniFile,
) -> bool {
    let settings = load_settings(ini, None).export_settings;
    let mut state = State {
        kind,
        ini,
        settings,
    };
    unsafe {
        DialogBoxParamW(
            Some(instance),
            PCWSTR(IDD_EXPORT as usize as *const u16),
            Some(owner),
            Some(dialog_proc),
            LPARAM(&mut state as *mut State as isize),
        ) == IDOK.0 as isize
    }
}
