use rustmd_core::command_ids::*;
use rustmd_core::keymap::{all_commands, KeyMap};
use rustmd_core::menu::Menu;
use rustmd_core::palette::{is_palette_command, menu_of, palette_entries};

#[test]
fn palette_lists_every_command_but_itself_in_registry_order() {
    let entries = palette_entries(&KeyMap::new());
    let expected: Vec<i32> = all_commands()
        .iter()
        .map(|c| c.id)
        .filter(|&id| id != CMD_COMMAND_PALETTE)
        .collect();
    let got: Vec<i32> = entries.iter().map(|e| e.command).collect();
    assert_eq!(got, expected);
}

#[test]
fn palette_has_its_default_key_and_menu() {
    let keys = KeyMap::new();
    assert_eq!(keys.shortcut_text(CMD_COMMAND_PALETTE), "Ctrl+Shift+P");
    assert_eq!(menu_of(CMD_COMMAND_PALETTE), Some(Menu::Tools));
}

#[test]
fn entries_carry_the_menu_including_submenus() {
    let entries = palette_entries(&KeyMap::new());
    let menu = |id: i32| entries.iter().find(|e| e.command == id).unwrap().menu;
    assert_eq!(menu(CMD_FILE_SAVE), Some(Menu::File));
    assert_eq!(menu(CMD_REOPEN_SJIS), Some(Menu::File));
    assert_eq!(menu(CMD_HEADING_1 + 2), Some(Menu::Insert));
    assert_eq!(menu(CMD_ASSOC_REGISTER), Some(Menu::Tools));
    assert_eq!(menu(CMD_TOGGLE_FULL_SCREEN), Some(Menu::View));
    // Tab1..Tab9 are keys only.
    assert_eq!(menu(CMD_TAB_1), None);
}

#[test]
fn entries_show_the_current_keys() {
    let mut keys = KeyMap::new();
    keys.apply_overrides(
        &[
            ("FileSave".to_owned(), "F2|Ctrl+S".to_owned()),
            ("Bold".to_owned(), String::new()),
        ],
        None,
    );
    let entries = palette_entries(&keys);
    let find = |id: i32| entries.iter().find(|e| e.command == id).unwrap();
    assert_eq!(find(CMD_FILE_SAVE).keys, vec!["F2", "Ctrl+S"]);
    assert!(find(CMD_BOLD).keys.is_empty());
    assert_eq!(find(CMD_FILE_SAVE).name, "FileSave");
    // Keys the editor handles itself are shown too.
    assert_eq!(find(CMD_EDIT_UNDO).keys, vec!["Ctrl+Z"]);
}

#[test]
fn only_listed_commands_can_be_run_from_the_page() {
    assert!(is_palette_command(CMD_FILE_SAVE));
    assert!(is_palette_command(CMD_BOLD));
    assert!(!is_palette_command(CMD_COMMAND_PALETTE));
    assert!(!is_palette_command(CMD_TAB_CLOSE_OTHERS));
    assert!(!is_palette_command(CMD_RECENT_FIRST));
    assert!(!is_palette_command(0));
}
