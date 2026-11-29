use mdview_core::command_ids::*;
use mdview_core::keymap::*;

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
