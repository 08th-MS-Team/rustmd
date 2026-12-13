//! Layout of the menu bar (design doc 4.3). The Windows side turns it into HMENUs; keeping it here lets
//! the tests check the titles in both resource files, such as that no two items of a menu share an
//! access key.

use crate::command_ids::*;

/// The menus of the menu bar, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
    Insert,
    Tools,
    Help,
}

/// Submenus inside a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submenu {
    /// Recent files; filled when it opens.
    Recent,
    /// Reload with an encoding.
    Reopen,
    /// File association.
    Association,
    /// Heading levels.
    Heading,
}

impl Submenu {
    /// Fixed commands of the submenu (none for `Recent`, which lists files).
    pub fn commands(self) -> Vec<i32> {
        match self {
            Submenu::Recent => Vec::new(),
            Submenu::Reopen => vec![
                CMD_REOPEN_UTF8,
                CMD_REOPEN_UTF16LE,
                CMD_REOPEN_UTF16BE,
                CMD_REOPEN_SJIS,
            ],
            Submenu::Association => vec![CMD_ASSOC_REGISTER, CMD_ASSOC_UNREGISTER],
            Submenu::Heading => (CMD_HEADING_1..=CMD_HEADING_6).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Command(i32),
    Submenu(Submenu),
    Separator,
}

/// The menu bar: each menu with its items.
pub fn menu_layout() -> Vec<(Menu, Vec<MenuItem>)> {
    use MenuItem::{Command as C, Separator as S, Submenu as Sub};
    vec![
        (
            Menu::File,
            vec![
                C(CMD_FILE_NEW),
                C(CMD_FILE_OPEN),
                Sub(Submenu::Recent),
                S,
                C(CMD_FILE_RELOAD),
                Sub(Submenu::Reopen),
                S,
                C(CMD_FILE_SAVE),
                C(CMD_FILE_SAVE_AS),
                C(CMD_FILE_SAVE_ALL),
                S,
                C(CMD_EXPORT_HTML),
                C(CMD_EXPORT_PDF),
                C(CMD_PRINT_PREVIEW),
                C(CMD_PRINT),
                S,
                C(CMD_TAB_CLOSE),
                C(CMD_TAB_REOPEN),
                S,
                C(CMD_FILE_EXIT),
            ],
        ),
        (
            Menu::Edit,
            vec![
                C(CMD_EDIT_UNDO),
                C(CMD_EDIT_REDO),
                S,
                C(CMD_COPY_HTML),
                S,
                C(CMD_EDIT_FIND),
                C(CMD_EDIT_REPLACE),
                S,
                C(CMD_EDIT_SELECT_ALL),
            ],
        ),
        (
            Menu::View,
            vec![
                C(CMD_VIEW_SPLIT),
                C(CMD_VIEW_SPLIT_VERTICAL),
                C(CMD_VIEW_EDITOR_ONLY),
                C(CMD_VIEW_PREVIEW_ONLY),
                S,
                C(CMD_TOGGLE_SIDEBAR),
                C(CMD_SIDEBAR_FILES),
                C(CMD_TOGGLE_TOOLBAR),
                C(CMD_TOGGLE_STATUSBAR),
                C(CMD_TOGGLE_SYNC_SCROLL),
                S,
                C(CMD_TOGGLE_LINE_NUMBERS),
                C(CMD_TOGGLE_WORD_WRAP),
                C(CMD_TOGGLE_WHITESPACE),
                C(CMD_TOGGLE_VIM),
                S,
                C(CMD_TOGGLE_FOCUS_MODE),
                C(CMD_TOGGLE_FULL_SCREEN),
                S,
                C(CMD_ZOOM_IN),
                C(CMD_ZOOM_OUT),
                C(CMD_ZOOM_RESET),
                S,
                C(CMD_THEME_SYSTEM),
                C(CMD_THEME_LIGHT),
                C(CMD_THEME_DARK),
                S,
                C(CMD_TAB_NEXT),
                C(CMD_TAB_PREV),
            ],
        ),
        (
            Menu::Insert,
            vec![
                Sub(Submenu::Heading),
                S,
                C(CMD_BOLD),
                C(CMD_ITALIC),
                C(CMD_STRIKETHROUGH),
                C(CMD_INLINE_CODE),
                S,
                C(CMD_LINK),
                C(CMD_IMAGE),
                S,
                C(CMD_BULLET_LIST),
                C(CMD_NUMBERED_LIST),
                C(CMD_TASK_LIST),
                C(CMD_QUOTE),
                S,
                C(CMD_CODE_BLOCK),
                C(CMD_TABLE),
                C(CMD_MATH_BLOCK),
                C(CMD_MERMAID),
                C(CMD_HORIZONTAL_RULE),
                S,
                C(CMD_INSERT_DATE),
            ],
        ),
        (
            Menu::Tools,
            vec![
                C(CMD_COMMAND_PALETTE),
                S,
                C(CMD_SETTINGS),
                S,
                C(CMD_OPEN_SETTINGS_FILE),
                C(CMD_RELOAD_SETTINGS),
                S,
                Sub(Submenu::Association),
            ],
        ),
        (
            Menu::Help,
            vec![C(CMD_HELP_SHORTCUTS), S, C(CMD_HELP_ABOUT)],
        ),
    ]
}

/// The access key of a menu title (the character after a single `&`), lower-cased.
pub fn access_key(title: &str) -> Option<char> {
    let mut chars = title.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => continue,
                Some(k) => return k.to_lowercase().next(),
                None => return None,
            }
        }
    }
    None
}
