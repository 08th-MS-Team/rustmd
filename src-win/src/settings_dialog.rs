//! "Tools > Settings": edits the main values of mdview.ini (design doc 4.1, 7).

use mdview_core::ini::IniFile;
use mdview_core::settings::{format_number, load_settings, margins_text, store_settings, Settings};
use mdview_core::text_codec::{Encoding, Eol};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GetWindowLongPtrW, MessageBoxW, SendDlgItemMessageW,
    SetWindowLongPtrW, IDCANCEL, IDOK, MB_ICONWARNING, MB_OK, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::*;
use crate::resource::*;
use crate::strings::{load_string, wide};
use crate::util::loword;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsDialogResult {
    Cancel,
    Ok,
    OpenFile,
}

/// Text boxes whose content goes into the INI as typed and is validated by load_settings.
const RAW_FIELDS: [(u32, &str, &str); 7] = [
    (IDC_EDITOR_SIZE, "Editor", "FontSize"),
    (IDC_EDITOR_LINE_HEIGHT, "Editor", "LineHeight"),
    (IDC_TAB_SIZE, "Editor", "TabSize"),
    (IDC_PREVIEW_SIZE, "Preview", "FontSize"),
    (IDC_PREVIEW_MAX_WIDTH, "Preview", "MaxWidth"),
    (IDC_MARGIN, "Export", "Margin"),
    (IDC_AUTO_SAVE, "General", "AutoSave"),
];

/// (encoding, bom) of the "new documents" choices.
const ENCODINGS: [(Encoding, bool); 4] = [
    (Encoding::Utf8, false),
    (Encoding::Utf8, true),
    (Encoding::Utf16LE, true),
    (Encoding::Cp932, false),
];
pub const PAPERS: [&str; 7] = ["A3", "A4", "A5", "B4", "B5", "Letter", "Legal"];

struct State<'a> {
    ini: &'a mut IniFile,
    themes: &'a [String],
    settings: Settings,
}

fn s(id: u32) -> String {
    load_string(id, &[])
}

fn fill(dialog: HWND, state: &State) {
    let s_ = &state.settings;
    let c = |id: u32| id as i32;
    check(dialog, c(IDC_SINGLE_INSTANCE), s_.single_instance);
    check(dialog, c(IDC_RESTORE_SESSION), s_.restore_session);
    check(dialog, c(IDC_RESTORE_UNTITLED), s_.restore_untitled);
    check(dialog, c(IDC_AUTO_RELOAD), s_.auto_reload);
    let encoding = ENCODINGS
        .iter()
        .rposition(|&(e, bom)| e == s_.default_format.encoding && bom == s_.default_format.bom)
        .unwrap_or(0) as i32;
    add_items(
        dialog,
        c(IDC_ENCODING),
        &[
            "UTF-8".into(),
            s(IDS_OPT_UTF8_BOM),
            "UTF-16LE".into(),
            "Shift_JIS".into(),
        ],
        encoding,
    );
    add_items(
        dialog,
        c(IDC_EOL),
        &["CRLF".into(), "LF".into()],
        (s_.default_format.eol == Eol::LF) as i32,
    );
    add_items(
        dialog,
        c(IDC_LANGUAGE),
        &[s(IDS_OPT_LANG_JA), s(IDS_OPT_LANG_EN)],
        (s_.language == "en") as i32,
    );

    set_text(dialog, c(IDC_EDITOR_FONT), &s_.editor_font_family);
    set_text(
        dialog,
        c(IDC_EDITOR_SIZE),
        &format_number(s_.editor_font_size),
    );
    set_text(
        dialog,
        c(IDC_EDITOR_LINE_HEIGHT),
        &format_number(s_.editor_line_height),
    );
    set_text(dialog, c(IDC_TAB_SIZE), &s_.tab_size.to_string());
    check(dialog, c(IDC_USE_SPACES), s_.use_spaces);
    check(dialog, c(IDC_WORD_WRAP), s_.word_wrap);
    check(dialog, c(IDC_LINE_NUMBERS), s_.line_numbers);
    set_text(dialog, c(IDC_AUTO_SAVE), &s_.auto_save_seconds.to_string());
    check(dialog, c(IDC_BACKUP), s_.backup);
    check(
        dialog,
        c(IDC_HARDWARE_ACCELERATION),
        s_.hardware_acceleration,
    );

    set_text(dialog, c(IDC_PREVIEW_FONT), &s_.preview_font_family);
    set_text(
        dialog,
        c(IDC_PREVIEW_CODE_FONT),
        &s_.preview_code_font_family,
    );
    set_text(
        dialog,
        c(IDC_PREVIEW_SIZE),
        &format_number(s_.preview_font_size),
    );
    set_text(
        dialog,
        c(IDC_PREVIEW_MAX_WIDTH),
        &s_.preview_max_width.to_string(),
    );
    check(dialog, c(IDC_SYNC_SCROLL), s_.sync_scroll);
    // Theme: the three built-in choices, then themes\*.ini. An unknown name is kept as an extra entry.
    let theme = item(dialog, c(IDC_THEME));
    combo_add(theme, &s(IDS_OPT_THEME_SYSTEM));
    combo_add(theme, &s(IDS_OPT_THEME_LIGHT));
    combo_add(theme, &s(IDS_OPT_THEME_DARK));
    let mut theme_index = if same_name(&s_.theme_name, "Light") {
        1
    } else if same_name(&s_.theme_name, "Dark") {
        2
    } else {
        0
    };
    let mut found = theme_index != 0 || same_name(&s_.theme_name, "System");
    for name in state.themes {
        let index = combo_add(theme, name);
        if !found && same_name(name, &s_.theme_name) {
            theme_index = index;
            found = true;
        }
    }
    if !found {
        theme_index = combo_add(theme, &s_.theme_name);
    }
    combo_set(theme, theme_index);

    let e = &s_.export_settings;
    let paper = item(dialog, c(IDC_PAPER));
    let mut paper_index = 1;
    for (i, p) in PAPERS.iter().enumerate() {
        combo_add(paper, p);
        if same_name(p, &e.paper_size) {
            paper_index = i as i32;
        }
    }
    combo_set(paper, paper_index);
    add_items(
        dialog,
        c(IDC_ORIENTATION),
        &[s(IDS_OPT_PORTRAIT), s(IDS_OPT_LANDSCAPE)],
        e.landscape as i32,
    );
    set_text(dialog, c(IDC_MARGIN), &margins_text(&e.margin_mm));
    add_items(
        dialog,
        c(IDC_PRINT_THEME),
        &[s(IDS_OPT_PRINT_LIGHT), s(IDS_OPT_PRINT_CURRENT)],
        (e.print_theme == "Current") as i32,
    );
    check(dialog, c(IDC_HEADER_FOOTER), e.header_footer);
    check(dialog, c(IDC_EMBED_IMAGES), e.embed_images);
    check(dialog, c(IDC_EMBED_FONTS), e.embed_fonts);
}

/// Reads the controls into a copy of the INI. Returns false (after telling the user) when a value is invalid.
fn collect(dialog: HWND, state: &mut State) -> bool {
    let c = |id: u32| id as i32;
    let mut st = state.settings.clone();
    st.single_instance = checked(dialog, c(IDC_SINGLE_INSTANCE));
    st.restore_session = checked(dialog, c(IDC_RESTORE_SESSION));
    st.restore_untitled = checked(dialog, c(IDC_RESTORE_UNTITLED));
    st.auto_reload = checked(dialog, c(IDC_AUTO_RELOAD));
    let encoding = selection(dialog, c(IDC_ENCODING)).clamp(0, ENCODINGS.len() as i32 - 1) as usize;
    st.default_format.encoding = ENCODINGS[encoding].0;
    st.default_format.bom = ENCODINGS[encoding].1;
    st.default_format.eol = if selection(dialog, c(IDC_EOL)) == 1 {
        Eol::LF
    } else {
        Eol::CRLF
    };
    st.language = if selection(dialog, c(IDC_LANGUAGE)) == 1 {
        "en"
    } else {
        "ja"
    }
    .into();

    // Empty font names fall back to the defaults.
    let defaults = Settings::default();
    let font = |control: u32, fallback: &str| {
        let value = text(dialog, control as i32);
        if value.is_empty() {
            fallback.to_owned()
        } else {
            value
        }
    };
    st.editor_font_family = font(IDC_EDITOR_FONT, &defaults.editor_font_family);
    st.use_spaces = checked(dialog, c(IDC_USE_SPACES));
    st.word_wrap = checked(dialog, c(IDC_WORD_WRAP));
    st.line_numbers = checked(dialog, c(IDC_LINE_NUMBERS));
    st.backup = checked(dialog, c(IDC_BACKUP));
    st.hardware_acceleration = checked(dialog, c(IDC_HARDWARE_ACCELERATION));
    st.preview_font_family = font(IDC_PREVIEW_FONT, &defaults.preview_font_family);
    st.preview_code_font_family = font(IDC_PREVIEW_CODE_FONT, &defaults.preview_code_font_family);
    st.sync_scroll = checked(dialog, c(IDC_SYNC_SCROLL));
    match selection(dialog, c(IDC_THEME)) {
        0 => st.theme_name = "System".into(),
        1 => st.theme_name = "Light".into(),
        2 => st.theme_name = "Dark".into(),
        n if n > 2 => st.theme_name = combo_text(item(dialog, c(IDC_THEME)), n),
        _ => {}
    }
    let e = &mut st.export_settings;
    e.paper_size =
        PAPERS[selection(dialog, c(IDC_PAPER)).clamp(0, PAPERS.len() as i32 - 1) as usize].into();
    e.landscape = selection(dialog, c(IDC_ORIENTATION)) == 1;
    e.print_theme = if selection(dialog, c(IDC_PRINT_THEME)) == 1 {
        "Current"
    } else {
        "Light"
    }
    .into();
    e.header_footer = checked(dialog, c(IDC_HEADER_FOOTER));
    e.embed_images = checked(dialog, c(IDC_EMBED_IMAGES));
    e.embed_fonts = checked(dialog, c(IDC_EMBED_FONTS));

    let mut ini = state.ini.clone();
    store_settings(&mut ini, &st);
    for (control, section, key) in RAW_FIELDS {
        ini.set(section, key, &text(dialog, control as i32));
    }

    // Same validation as when the file is loaded; only the values edited here count.
    let mut warnings = Vec::new();
    load_settings(&ini, Some(&mut warnings));
    let mut invalid = String::new();
    let mut focus = 0;
    for (control, section, key) in RAW_FIELDS {
        let name = format!("[{section}] {key}");
        if !warnings.contains(&name) {
            continue;
        }
        // The label text of the field would be nicer, but the INI name is unambiguous and documented.
        invalid += &format!("\n{name} = {}", text(dialog, control as i32));
        if focus == 0 {
            focus = control;
        }
    }
    if focus != 0 {
        let message = wide(&load_string(IDS_SETTINGS_INVALID, &[&invalid]));
        let title = wide(&s(IDS_APP_NAME));
        unsafe {
            MessageBoxW(
                Some(dialog),
                PCWSTR(message.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
            let _ = SetFocus(Some(item(dialog, focus as i32)));
            SendDlgItemMessageW(
                dialog,
                focus as i32,
                0x00B1, /* EM_SETSEL */
                WPARAM(0),
                LPARAM(-1),
            );
        }
        return false;
    }
    *state.ini = ini;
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
            match loword(wparam.0) as i32 {
                x if x == IDOK.0 => {
                    if !state.is_null() && collect(dialog, &mut *state) {
                        let _ = EndDialog(dialog, SettingsDialogResult::Ok as isize);
                    }
                    1
                }
                x if x == IDCANCEL.0 => {
                    let _ = EndDialog(dialog, SettingsDialogResult::Cancel as isize);
                    1
                }
                x if x == IDC_OPEN_SETTINGS_FILE as i32 => {
                    let _ = EndDialog(dialog, SettingsDialogResult::OpenFile as isize);
                    1
                }
                _ => 0,
            }
        }
        _ => 0,
    }
}

/// Shows the modal dialog for the settings in `ini`. On Ok, `ini` holds the edited values (comments and other
/// keys are kept). `themes` are the names of themes\*.ini. OpenFile: the user asked for the INI file instead.
pub fn show_settings_dialog(
    owner: HWND,
    instance: HINSTANCE,
    ini: &mut IniFile,
    themes: &[String],
) -> SettingsDialogResult {
    let settings = load_settings(ini, None);
    let mut state = State {
        ini,
        themes,
        settings,
    };
    let result = unsafe {
        DialogBoxParamW(
            Some(instance),
            PCWSTR(IDD_SETTINGS as usize as *const u16),
            Some(owner),
            Some(dialog_proc),
            LPARAM(&mut state as *mut State as isize),
        )
    };
    match result {
        x if x == SettingsDialogResult::Ok as isize => SettingsDialogResult::Ok,
        x if x == SettingsDialogResult::OpenFile as isize => SettingsDialogResult::OpenFile,
        _ => SettingsDialogResult::Cancel,
    }
}
