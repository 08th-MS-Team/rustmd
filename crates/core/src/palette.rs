//! Entries of the command palette (design doc 6.11): every registered command except the palette itself, in
//! registry order, with the menu it lives in and its current keys. The Windows side adds the titles and the
//! enabled / checked state and sends the list to the page, which does the searching.

use crate::command_ids::CMD_COMMAND_PALETTE;
use crate::keymap::KeyMap;
use crate::menu::{menu_layout, Menu, MenuItem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteEntry {
    pub command: i32,
    /// Name used in [Keys]; the palette also matches it, so English words find commands in Japanese.
    pub name: &'static str,
    /// The menu bar menu that holds the command (also through a submenu), shown as its category.
    pub menu: Option<Menu>,
    /// Current keys, as in "Help > Keyboard shortcuts".
    pub keys: Vec<String>,
}

/// The menu holding `command`, searching submenus too.
pub fn menu_of(command: i32) -> Option<Menu> {
    menu_layout().into_iter().find_map(|(menu, items)| {
        items
            .iter()
            .any(|item| match item {
                MenuItem::Command(id) => *id == command,
                MenuItem::Submenu(sub) => sub.commands().contains(&command),
                MenuItem::Separator => false,
            })
            .then_some(menu)
    })
}

pub fn palette_entries(keys: &KeyMap) -> Vec<PaletteEntry> {
    keys.shortcut_list()
        .into_iter()
        .filter(|row| row.command != CMD_COMMAND_PALETTE)
        .map(|row| PaletteEntry {
            command: row.command,
            name: row.name,
            menu: menu_of(row.command),
            keys: row.keys,
        })
        .collect()
}

/// Whether the page may ask to run `command`: only commands the palette lists.
pub fn is_palette_command(command: i32) -> bool {
    command != CMD_COMMAND_PALETTE && crate::keymap::find_command(command).is_some()
}
