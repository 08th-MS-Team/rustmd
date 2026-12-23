//! Resource identifiers (port of `resource.h`, which the resource compiler reads).
//! A test keeps the two files equal.
#![allow(dead_code)] // the full set mirrors resource.h

#[allow(unused_imports)] // used by the Windows modules only
pub use rustmd_core::command_ids::*;

// Strings.
pub const IDS_APP_NAME: u32 = 1;
pub const IDS_UNTITLED: u32 = 2;
pub const IDS_CONFIRM_SAVE: u32 = 3;
pub const IDS_ERR_OPEN: u32 = 4;
pub const IDS_ERR_SAVE: u32 = 5;
pub const IDS_ERR_DECODE: u32 = 6;
pub const IDS_ERR_TOO_LARGE: u32 = 7;
pub const IDS_ERR_WEBVIEW_MISSING: u32 = 8;
pub const IDS_ERR_WEBVIEW_INIT: u32 = 9;
pub const IDS_WARN_LOSSY: u32 = 10;
pub const IDS_FILTER_MARKDOWN: u32 = 11;
pub const IDS_FILTER_TEXT: u32 = 12;
pub const IDS_FILTER_ALL: u32 = 13;
pub const IDS_ABOUT: u32 = 14;
pub const IDS_ERR_GET_TEXT: u32 = 15;
pub const IDS_STATUS_POSITION: u32 = 16;
pub const IDS_STATUS_SELECTION: u32 = 17;
pub const IDS_STATUS_CHARS: u32 = 18;
pub const IDS_STATUS_RENDER: u32 = 19;
pub const IDS_WARN_SETTINGS: u32 = 20;
pub const IDS_STATUS_SETTINGS_RELOADED: u32 = 21;
pub const IDS_ERR_SETTINGS_WRITE: u32 = 22;
pub const IDS_FILTER_HTML: u32 = 23;
pub const IDS_FILTER_PDF: u32 = 24;
pub const IDS_STATUS_EXPORTED: u32 = 25;
pub const IDS_STATUS_COPIED: u32 = 26;
pub const IDS_STATUS_EXPORTING: u32 = 27;
pub const IDS_ERR_EXPORT: u32 = 28;
pub const IDS_ERR_PRINT: u32 = 29;
pub const IDS_ERR_BUSY: u32 = 30;
pub const IDS_CONFIRM_RELOAD: u32 = 31;
pub const IDS_CONFIRM_RELOAD_DIRTY: u32 = 32;
pub const IDS_STATUS_RELOADED: u32 = 33;
pub const IDS_STATUS_FILE_MISSING: u32 = 34;
pub const IDS_ABOUT_TITLE: u32 = 35;
pub const IDS_ABOUT_NOTICES: u32 = 36;
pub const IDS_ERR_NOTICES_MISSING: u32 = 37;
pub const IDS_SETTINGS_INVALID: u32 = 38;
pub const IDS_OPT_UTF8_BOM: u32 = 39;
pub const IDS_OPT_PORTRAIT: u32 = 40;
pub const IDS_OPT_LANDSCAPE: u32 = 41;
pub const IDS_OPT_THEME_SYSTEM: u32 = 42;
pub const IDS_OPT_THEME_LIGHT: u32 = 43;
pub const IDS_OPT_THEME_DARK: u32 = 44;
pub const IDS_OPT_PRINT_LIGHT: u32 = 45;
pub const IDS_OPT_PRINT_CURRENT: u32 = 46;
pub const IDS_CONFIRM_RELOAD_COMMAND: u32 = 47;
pub const IDS_STATUS_RECOVERING: u32 = 48;
pub const IDS_STATUS_RECOVERED: u32 = 49;
pub const IDS_WARN_RECOVER_LOST: u32 = 50;
pub const IDS_ERR_WEBVIEW_CRASHED: u32 = 51;
pub const IDS_STATUS_AUTOSAVED: u32 = 52;
pub const IDS_STATUS_AUTOSAVE_FAILED: u32 = 53;
pub const IDS_ERR_RECENT_MISSING: u32 = 54;
pub const IDS_RECENT_EMPTY: u32 = 55;
pub const IDS_ASSOC_TYPE_NAME: u32 = 56;
pub const IDS_ASSOC_REGISTERED: u32 = 57;
pub const IDS_ASSOC_UNREGISTERED: u32 = 58;
pub const IDS_ERR_ASSOC: u32 = 59;
pub const IDS_OUTLINE_FILTER_CUE: u32 = 60;
pub const IDS_OUTLINE_LEVEL: u32 = 61;
pub const IDS_OUTLINE_LEVELS: u32 = 62;
pub const IDS_OUTLINE_EXPAND_ALL: u32 = 63;
pub const IDS_OUTLINE_COLLAPSE_ALL: u32 = 64;
pub const IDS_EXPORT_TITLE_HTML: u32 = 65;
pub const IDS_EXPORT_TITLE_PDF: u32 = 66;
pub const IDS_EXPORT_TITLE_PRINT: u32 = 67;
pub const IDS_STATUS_ZOOM: u32 = 68;
pub const IDS_PRINT_PREVIEW_TITLE: u32 = 69;
pub const IDS_OPT_LANG_JA: u32 = 70;
pub const IDS_OPT_LANG_EN: u32 = 71;
pub const IDS_STATUS_LANGUAGE_RESTART: u32 = 72;
pub const IDS_SHORTCUTS_COMMAND: u32 = 73;
pub const IDS_SHORTCUTS_KEYS: u32 = 74;
pub const IDS_SHORTCUTS_NAME: u32 = 75;
pub const IDS_STATUS_PASTE_UNTITLED: u32 = 76;
pub const IDS_STATUS_PASTE_FAILED: u32 = 77;
pub const IDS_STATUS_PASTED: u32 = 78;
pub const IDS_FILES_FILTER_CUE: u32 = 79;
pub const IDS_FILES_UNTITLED: u32 = 80;
pub const IDS_FILES_UNREADABLE: u32 = 81;
pub const IDS_FILES_MORE: u32 = 82;
pub const IDS_FILES_NO_MATCH: u32 = 83;
pub const IDS_FILES_PARTIAL: u32 = 84;
pub const IDS_SIDEBAR_SHOW_FILES: u32 = 85;
pub const IDS_SIDEBAR_SHOW_OUTLINE: u32 = 86;
pub const IDS_FILES_REFRESH: u32 = 87;
pub const IDS_WARN_RESCUED: u32 = 88;
pub const IDS_SHUTDOWN_UNSAVED: u32 = 89;
pub const IDS_ERR_OPEN_IN_OTHER_TAB: u32 = 90;
pub const IDS_STATUS_RELOAD_FAILED: u32 = 91;
pub const IDS_WARN_DAMAGED: u32 = 92;
pub const IDS_STATUS_DAMAGED: u32 = 93;
pub const IDS_STATUS_SETTINGS_UNREADABLE: u32 = 94;
pub const IDS_ASK_RECOVER: u32 = 95;
pub const IDS_WARN_RECOVER_CLOSED: u32 = 96;
pub const IDS_STATUS_SESSION_UNREADABLE: u32 = 97;

// Menu bar popups.
pub const IDS_MENU_FILE: u32 = 100;
pub const IDS_MENU_EDIT: u32 = 101;
pub const IDS_MENU_INSERT: u32 = 102;
pub const IDS_MENU_VIEW: u32 = 103;
pub const IDS_MENU_TOOLS: u32 = 104;
pub const IDS_MENU_HELP: u32 = 105;
pub const IDS_MENU_RECENT: u32 = 106;
pub const IDS_MENU_REOPEN: u32 = 107;
pub const IDS_MENU_ASSOC: u32 = 108;
pub const IDS_MENU_HEADING: u32 = 109;
pub const IDS_CONFIRM_OVERWRITE: u32 = 110;
pub const IDS_ERR_RECENT_UNREACHABLE: u32 = 111;
pub const IDS_STATUS_SESSION_MISSED: u32 = 112;
pub const IDS_STATUS_LINK_MISSING: u32 = 113;
pub const IDS_STATUS_LINK_UNSUPPORTED: u32 = 114;
pub const IDS_STATUS_LINK_UNTITLED: u32 = 115;
pub const IDS_STATUS_COPY_FAILED: u32 = 116;

// Settings dialog (design doc 4.1).
pub const IDD_SETTINGS: u32 = 200;
pub const IDC_SINGLE_INSTANCE: u32 = 1001;
pub const IDC_RESTORE_SESSION: u32 = 1002;
pub const IDC_RESTORE_UNTITLED: u32 = 1003;
pub const IDC_AUTO_RELOAD: u32 = 1004;
pub const IDC_ENCODING: u32 = 1005;
pub const IDC_EOL: u32 = 1006;
pub const IDC_AUTO_SAVE: u32 = 1007;
pub const IDC_BACKUP: u32 = 1008;
pub const IDC_EDITOR_FONT: u32 = 1010;
pub const IDC_EDITOR_SIZE: u32 = 1011;
pub const IDC_EDITOR_LINE_HEIGHT: u32 = 1012;
pub const IDC_TAB_SIZE: u32 = 1013;
pub const IDC_USE_SPACES: u32 = 1014;
pub const IDC_WORD_WRAP: u32 = 1015;
pub const IDC_LINE_NUMBERS: u32 = 1016;
pub const IDC_PREVIEW_FONT: u32 = 1020;
pub const IDC_PREVIEW_CODE_FONT: u32 = 1021;
pub const IDC_PREVIEW_SIZE: u32 = 1022;
pub const IDC_PREVIEW_MAX_WIDTH: u32 = 1023;
pub const IDC_SYNC_SCROLL: u32 = 1024;
pub const IDC_THEME: u32 = 1025;
pub const IDC_PAPER: u32 = 1030;
pub const IDC_ORIENTATION: u32 = 1031;
pub const IDC_MARGIN: u32 = 1032;
pub const IDC_HEADER_FOOTER: u32 = 1033;
pub const IDC_EMBED_IMAGES: u32 = 1034;
pub const IDC_EMBED_FONTS: u32 = 1035;
pub const IDC_PRINT_THEME: u32 = 1036;
pub const IDC_OPEN_SETTINGS_FILE: u32 = 1040;

// Export options dialog (reuses IDC_PAPER .. IDC_PRINT_THEME).
pub const IDD_EXPORT: u32 = 201;
pub const IDC_EXPORT_SHOW_DIALOG: u32 = 1041;
pub const IDC_LANGUAGE: u32 = 1042;
pub const IDC_HARDWARE_ACCELERATION: u32 = 1043;

// Keyboard shortcuts dialog (design doc 8.1).
pub const IDD_SHORTCUTS: u32 = 202;
pub const IDC_SHORTCUT_LIST: u32 = 1050;

// Application icon.
pub const IDI_APP: u32 = 1;

#[cfg(test)]
mod tests {
    /// Every `#define` of resource.h has the same value here.
    #[test]
    fn resource_header_matches() {
        let header = include_str!("../resources/resource.h");
        let source = include_str!("resource.rs");
        let mut count = 0;
        for line in source.lines() {
            let Some(rest) = line.strip_prefix("pub const ") else {
                continue;
            };
            let (name, rest) = rest.split_once(':').unwrap();
            let value = rest.split('=').nth(1).unwrap().trim().trim_end_matches(';');
            let define = format!("#define {name} {value}");
            assert!(
                header.lines().any(|l| l.trim_end() == define),
                "{define} missing in resource.h"
            );
            count += 1;
        }
        assert_eq!(
            header.lines().filter(|l| l.starts_with("#define ")).count(),
            count
        );
    }
}
