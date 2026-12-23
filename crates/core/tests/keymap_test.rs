use rustmd_core::command_ids::*;
use rustmd_core::keymap::*;

fn kc(ctrl: bool, shift: bool, alt: bool, vk: u32) -> KeyChord {
    KeyChord::new(ctrl, shift, alt, vk)
}

#[test]
fn parse_key_chord_cases() {
    assert_eq!(
        parse_key_chord("Ctrl+S"),
        Some(kc(true, false, false, 'S' as u32))
    );
    assert_eq!(
        parse_key_chord(" ctrl + shift + s "),
        Some(kc(true, true, false, 'S' as u32))
    );
    assert_eq!(
        parse_key_chord("Ctrl+Alt+1"),
        Some(kc(true, false, true, '1' as u32))
    );
    assert_eq!(parse_key_chord("F3"), Some(kc(false, false, false, 0x72)));
    assert_eq!(parse_key_chord("F11"), Some(kc(false, false, false, 0x7A)));
    assert_eq!(
        parse_key_chord("Ctrl+Tab"),
        Some(kc(true, false, false, 0x09))
    );
    assert_eq!(
        parse_key_chord("Ctrl++"),
        Some(kc(true, false, false, 0xBB))
    );
    assert_eq!(
        parse_key_chord("Ctrl+-"),
        Some(kc(true, false, false, 0xBD))
    );
    assert_eq!(
        parse_key_chord("Ctrl+`"),
        Some(kc(true, false, false, 0xC0))
    );
    assert_eq!(
        parse_key_chord("Ctrl+Plus"),
        Some(kc(true, false, false, 0xBB))
    );
    for bad in [
        "",
        "Ctrl+",
        "Ctrl",
        "Hyper+S",
        "Ctrl+SS",
        "F25",
        "F0",
        "Ctrl+Shift",
    ] {
        assert_eq!(parse_key_chord(bad), None, "{bad}");
    }
}

#[test]
fn format_key_chord_round_trips() {
    for text in [
        "Ctrl+S",
        "Ctrl+Alt+Shift+F5",
        "Alt+1",
        "Ctrl+Tab",
        "Ctrl++",
        "Ctrl+`",
        "F3",
    ] {
        let chord = parse_key_chord(text).expect(text);
        assert_eq!(format_key_chord(&chord), text);
    }
}

#[test]
fn command_registry() {
    assert!(find_command_by_name("filesave").is_some());
    assert_eq!(find_command_by_name("FileSave").unwrap().id, CMD_FILE_SAVE);
    assert_eq!(find_command(CMD_BOLD).unwrap().name, "Bold");
    assert_eq!(
        find_command(CMD_BOLD).unwrap().target,
        CommandTarget::Editor
    );
    assert_eq!(find_command(CMD_TAB_9).unwrap().name, "Tab9");
    assert_eq!(find_command(CMD_HEADING_6).unwrap().name, "Heading6");
    assert!(find_command_by_name("nope").is_none());
    // Every default key parses and no two commands share an id or a name.
    for a in all_commands() {
        assert!(std::ptr::eq(find_command(a.id).unwrap(), a), "{}", a.name);
        assert!(
            std::ptr::eq(find_command_by_name(a.name).unwrap(), a),
            "{}",
            a.name
        );
        for key in a.default_keys.split('|').filter(|k| !k.is_empty()) {
            assert!(parse_key_chord(key).is_some(), "{}: {key}", a.name);
        }
    }
}

#[test]
fn keymap_defaults_and_overrides() {
    let mut map = KeyMap::new();
    assert_eq!(
        map.lookup(&kc(true, false, false, 'S' as u32)),
        CMD_FILE_SAVE
    );
    assert_eq!(
        map.lookup(&kc(true, false, false, 'W' as u32)),
        CMD_TAB_CLOSE
    );
    assert_eq!(map.lookup(&kc(true, false, false, 0x73)), CMD_TAB_CLOSE); // Ctrl+F4
    assert_eq!(map.lookup(&kc(false, false, false, 'S' as u32)), 0);
    assert_eq!(map.shortcut_text(CMD_FILE_SAVE_AS), "Ctrl+Shift+S");
    assert!(map.shortcut_text(CMD_EDIT_UNDO).is_empty());

    let mut warnings = Vec::new();
    let entries: Vec<(String, String)> = [
        ("FileSave", "F2|Ctrl+B"),
        ("Italic", ""),
        ("Bogus", "Ctrl+1"),
        ("Link", "Ctrl+Nope"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    map.apply_overrides(&entries, Some(&mut warnings));
    assert_eq!(map.lookup(&kc(true, false, false, 'S' as u32)), 0);
    assert_eq!(map.lookup(&kc(false, false, false, 0x71)), CMD_FILE_SAVE);
    assert_eq!(
        map.lookup(&kc(true, false, false, 'B' as u32)),
        CMD_FILE_SAVE
    ); // taken over from Bold
    assert!(map.shortcut_text(CMD_BOLD).is_empty());
    assert_eq!(map.lookup(&kc(true, false, false, 'I' as u32)), 0);
    assert!(map.shortcut_text(CMD_LINK).is_empty());
    assert_eq!(warnings.len(), 2);
}

/// The resource compiler reads `src-win/resources/command_ids.h`; it must hold the same numbers.
#[test]
fn command_ids_header_matches() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-win/resources/command_ids.h"
    );
    let header = std::fs::read_to_string(path).expect("command_ids.h");
    let source = include_str!("../src/command_ids.rs");
    let mut count = 0;
    for line in source.lines() {
        let Some(rest) = line.strip_prefix("pub const ") else {
            continue;
        };
        let (name, rest) = rest.split_once(':').unwrap();
        let value = rest.split('=').nth(1).unwrap().trim().trim_end_matches(';');
        let define = format!("#define {name} {value}");
        assert!(
            header
                .lines()
                .any(|l| l == define || l.starts_with(&format!("{define} "))),
            "{define} missing in command_ids.h"
        );
        count += 1;
    }
    assert_eq!(
        header
            .lines()
            .filter(|l| l.starts_with("#define CMD_"))
            .count(),
        count
    );
}

#[test]
fn reopen_tab_and_shortcut_list() {
    let mut map = KeyMap::new();
    assert_eq!(
        map.lookup(&kc(true, true, false, 'T' as u32)),
        CMD_TAB_REOPEN
    );
    assert_eq!(
        find_command_by_name("TabReopen").unwrap().id,
        CMD_TAB_REOPEN
    );
    assert_eq!(
        find_command_by_name("HelpShortcuts").unwrap().id,
        CMD_HELP_SHORTCUTS
    );

    let rows = map.shortcut_list();
    assert_eq!(rows.len(), all_commands().len());
    let row = |id: i32| rows.iter().find(|r| r.command == id).unwrap().clone();
    assert_eq!(row(CMD_TAB_CLOSE).keys, ["Ctrl+W", "Ctrl+F4"]);
    assert_eq!(row(CMD_TAB_CLOSE).name, "TabClose");
    assert!(row(CMD_HELP_ABOUT).keys.is_empty());
    // Keys the editor handles itself are listed too.
    assert_eq!(row(CMD_EDIT_UNDO).keys, ["Ctrl+Z"]);
    assert_eq!(row(CMD_EDIT_REDO).keys, ["Ctrl+Y", "Ctrl+Shift+Z"]);

    // [Keys] changes are reflected; an editor key taken by another command is not listed for the editor.
    let entries: Vec<(String, String)> = [("TabReopen", "Ctrl+Alt+T"), ("FileSave", "Ctrl+Z")]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    map.apply_overrides(&entries, None);
    let rows = map.shortcut_list();
    let row = |id: i32| rows.iter().find(|r| r.command == id).unwrap().clone();
    assert_eq!(row(CMD_TAB_REOPEN).keys, ["Ctrl+Alt+T"]);
    assert_eq!(row(CMD_FILE_SAVE).keys, ["Ctrl+Z"]);
    assert!(row(CMD_EDIT_UNDO).keys.is_empty());
}

#[test]
fn insert_and_full_screen_commands() {
    let map = KeyMap::new();
    assert_eq!(
        map.lookup(&kc(false, false, false, 0x7A)),
        CMD_TOGGLE_FULL_SCREEN
    ); // F11
    assert_eq!(map.shortcut_text(CMD_TOGGLE_FULL_SCREEN), "F11");
    let full_screen = find_command_by_name("ToggleFullScreen").unwrap();
    assert_eq!(full_screen.target, CommandTarget::Native);
    assert_eq!(
        map.lookup(&kc(false, false, false, 0x77)),
        CMD_TOGGLE_FOCUS_MODE
    ); // F8
    let focus = find_command_by_name("ToggleFocusMode").unwrap();
    assert_eq!(focus.id, CMD_TOGGLE_FOCUS_MODE);
    assert_eq!(focus.target, CommandTarget::Native);
    for (id, name) in [
        (CMD_TABLE, "Table"),
        (CMD_MATH_BLOCK, "MathBlock"),
        (CMD_MERMAID, "Mermaid"),
        (CMD_INSERT_DATE, "InsertDate"),
    ] {
        let info = find_command(id).unwrap();
        assert_eq!(info.name, name);
        assert_eq!(info.target, CommandTarget::Editor);
        assert!(map.shortcut_text(id).is_empty());
    }
}

/// プレビューのみの表示では、見えないカーソルの位置を書き換えるコマンドを使えなくする
#[test]
fn commands_that_need_the_editor() {
    for id in [CMD_BOLD, CMD_TABLE, CMD_HEADING_1, CMD_EDIT_REPLACE] {
        assert!(needs_visible_editor(id), "{id}");
    }
    for id in [CMD_EDIT_UNDO, CMD_EDIT_FIND, CMD_ZOOM_IN, CMD_FILE_SAVE, 0] {
        assert!(!needs_visible_editor(id), "{id}");
    }
}

/// 刻印どおりに Ctrl と + を押したとき（Shift 付き）と、テンキーでもズームできる
#[test]
fn zoom_keys() {
    let map = KeyMap::new();
    for key in ["Ctrl+Plus", "Ctrl+Shift+Plus", "Ctrl+NumPlus"] {
        assert_eq!(map.lookup(&parse_key_chord(key).unwrap()), CMD_ZOOM_IN);
    }
    let minus = parse_key_chord("Ctrl+NumMinus").unwrap();
    assert_eq!(minus.vk, 0x6D);
    assert_eq!(map.lookup(&minus), CMD_ZOOM_OUT);
    assert_eq!(map.lookup(&kc(true, false, false, 0x60)), CMD_ZOOM_RESET);
    assert_eq!(format_key_chord(&minus), "Ctrl+NumMinus");
}

/// JIS 配列では記号のキーを刻印の文字で表示する。[Keys] の名前は変わらない
#[test]
fn symbol_keys_are_shown_as_on_the_keyboard() {
    let mut map = KeyMap::new();
    assert_eq!(map.shortcut_text(CMD_INLINE_CODE), "Ctrl+`");
    map.set_key_label(|vk| match vk {
        0xBA => Some(':'),
        0xBB => Some(';'),
        0xC0 => Some('@'),
        0xDE => Some('^'),
        0x53 => Some('?'), // not a symbol key: ignored
        _ => None,
    });
    assert_eq!(
        map.shortcut_texts(CMD_INLINE_CODE),
        ["Ctrl+@", "Ctrl+Shift+@"]
    );
    assert_eq!(map.shortcut_text(CMD_ZOOM_IN), "Ctrl+;");
    assert_eq!(map.shortcut_text(CMD_FILE_SAVE), "Ctrl+S");
    for (jis, us) in [
        ("Ctrl+@", "Ctrl+`"),
        ("Ctrl+:", "Ctrl+;"),
        ("Ctrl+^", "Ctrl+'"),
    ] {
        assert_eq!(parse_key_chord(jis), parse_key_chord(us));
        assert_eq!(format_key_chord(&parse_key_chord(jis).unwrap()), us);
    }
    // On a US keyboard the zoom key stays "+", not "=".
    map.set_key_label(|vk| (vk == 0xBB).then_some('='));
    assert_eq!(map.shortcut_text(CMD_ZOOM_IN), "Ctrl++");
}
