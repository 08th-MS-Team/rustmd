//! Command identifiers (port of `command_ids.h`).
//! The same number is the WM_COMMAND id, the STRINGTABLE id of the command title and the toolbar button id.
//! `src-win/resources/command_ids.h` holds the same values for the resource compiler; a test keeps them equal.

pub const CMD_FILE_NEW: i32 = 40001;
pub const CMD_FILE_OPEN: i32 = 40002;
pub const CMD_FILE_SAVE: i32 = 40003;
pub const CMD_FILE_SAVE_AS: i32 = 40004;
pub const CMD_FILE_SAVE_ALL: i32 = 40005;
pub const CMD_TAB_CLOSE: i32 = 40006;
pub const CMD_FILE_EXIT: i32 = 40007;
pub const CMD_EXPORT_HTML: i32 = 40008;
pub const CMD_EXPORT_PDF: i32 = 40009;
pub const CMD_PRINT: i32 = 40010;
pub const CMD_FILE_RELOAD: i32 = 40011;
pub const CMD_REOPEN_UTF8: i32 = 40012;
pub const CMD_REOPEN_UTF16LE: i32 = 40013;
pub const CMD_REOPEN_UTF16BE: i32 = 40014;
pub const CMD_REOPEN_SJIS: i32 = 40015;
pub const CMD_PRINT_PREVIEW: i32 = 40016;

pub const CMD_TAB_NEXT: i32 = 40020;
pub const CMD_TAB_PREV: i32 = 40021;
/// ..CMD_TAB_9 = 40030
pub const CMD_TAB_1: i32 = 40022;
pub const CMD_TAB_9: i32 = 40030;
pub const CMD_TAB_REOPEN: i32 = 40031;

pub const CMD_EDIT_UNDO: i32 = 40040;
pub const CMD_EDIT_REDO: i32 = 40041;
pub const CMD_EDIT_FIND: i32 = 40042;
pub const CMD_EDIT_REPLACE: i32 = 40043;
pub const CMD_EDIT_SELECT_ALL: i32 = 40044;
pub const CMD_COPY_HTML: i32 = 40045;

pub const CMD_BOLD: i32 = 40060;
pub const CMD_ITALIC: i32 = 40061;
pub const CMD_STRIKETHROUGH: i32 = 40062;
pub const CMD_INLINE_CODE: i32 = 40063;
/// ..CMD_HEADING_6 = 40069
pub const CMD_HEADING_1: i32 = 40064;
pub const CMD_HEADING_6: i32 = 40069;
pub const CMD_LINK: i32 = 40070;
pub const CMD_IMAGE: i32 = 40071;
pub const CMD_BULLET_LIST: i32 = 40072;
pub const CMD_NUMBERED_LIST: i32 = 40073;
pub const CMD_TASK_LIST: i32 = 40074;
pub const CMD_QUOTE: i32 = 40075;
pub const CMD_CODE_BLOCK: i32 = 40076;
pub const CMD_HORIZONTAL_RULE: i32 = 40077;
pub const CMD_TABLE: i32 = 40078;
pub const CMD_MATH_BLOCK: i32 = 40079;
pub const CMD_MERMAID: i32 = 40080;
pub const CMD_INSERT_DATE: i32 = 40081;

pub const CMD_VIEW_SPLIT: i32 = 40100;
pub const CMD_VIEW_SPLIT_VERTICAL: i32 = 40101;
pub const CMD_VIEW_EDITOR_ONLY: i32 = 40102;
pub const CMD_VIEW_PREVIEW_ONLY: i32 = 40103;
pub const CMD_TOGGLE_TOOLBAR: i32 = 40104;
pub const CMD_TOGGLE_STATUSBAR: i32 = 40105;
pub const CMD_TOGGLE_SYNC_SCROLL: i32 = 40106;
pub const CMD_TOGGLE_SIDEBAR: i32 = 40107;
pub const CMD_THEME_LIGHT: i32 = 40108;
pub const CMD_THEME_DARK: i32 = 40109;
pub const CMD_THEME_SYSTEM: i32 = 40110;
pub const CMD_ZOOM_IN: i32 = 40111;
pub const CMD_ZOOM_OUT: i32 = 40112;
pub const CMD_ZOOM_RESET: i32 = 40113;
pub const CMD_TOGGLE_WORD_WRAP: i32 = 40114;
pub const CMD_TOGGLE_LINE_NUMBERS: i32 = 40115;
pub const CMD_TOGGLE_WHITESPACE: i32 = 40116;
pub const CMD_TOGGLE_FULL_SCREEN: i32 = 40117;
pub const CMD_TOGGLE_FOCUS_MODE: i32 = 40118;
pub const CMD_SIDEBAR_FILES: i32 = 40119;

pub const CMD_OPEN_SETTINGS_FILE: i32 = 40120;
pub const CMD_RELOAD_SETTINGS: i32 = 40121;
pub const CMD_SETTINGS: i32 = 40122;
pub const CMD_ASSOC_REGISTER: i32 = 40123;
pub const CMD_ASSOC_UNREGISTER: i32 = 40124;
pub const CMD_COMMAND_PALETTE: i32 = 40125;

pub const CMD_HELP_ABOUT: i32 = 40140;
pub const CMD_HELP_SHORTCUTS: i32 = 40141;

// Tab context menu only (no shortcut, not in the registry).
pub const CMD_TAB_CLOSE_OTHERS: i32 = 40160;
pub const CMD_TAB_CLOSE_RIGHT: i32 = 40161;
pub const CMD_TAB_COPY_PATH: i32 = 40162;
pub const CMD_TAB_SHOW_IN_EXPLORER: i32 = 40163;
pub const CMD_TOGGLE_VIM: i32 = 40164;

// "Recent files" submenu only (no shortcut, not in the registry).
/// ..CMD_RECENT_FIRST + 9
pub const CMD_RECENT_FIRST: i32 = 40200;
pub const CMD_RECENT_CLEAR: i32 = 40210;
