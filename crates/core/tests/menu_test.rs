use std::collections::{BTreeMap, HashMap};

use rustmd_core::menu::{access_key, menu_layout, Menu, MenuItem, Submenu};

fn read(name: &str) -> String {
    let path = format!(
        "{}/../../src-win/resources/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path}"))
}

/// `#define NAME value` of the headers the resource files include.
fn defines() -> HashMap<String, u32> {
    let mut map = HashMap::new();
    for header in ["command_ids.h", "resource.h"] {
        for line in read(header).lines() {
            let mut words = line.split_whitespace();
            if words.next() != Some("#define") {
                continue;
            }
            if let (Some(name), Some(value)) = (words.next(), words.next()) {
                if let Ok(value) = value.parse() {
                    map.insert(name.to_owned(), value);
                }
            }
        }
    }
    map
}

/// The STRINGTABLE entries of one resource file, by id.
fn strings(file: &str) -> BTreeMap<u32, String> {
    let defines = defines();
    let mut map = BTreeMap::new();
    let mut in_table = false;
    let mut in_block = false;
    for line in read(file).lines() {
        let line = line.trim();
        if line == "STRINGTABLE" {
            in_table = true;
            continue;
        }
        if in_table && line == "BEGIN" {
            in_block = true;
            continue;
        }
        if line == "END" {
            in_table = false;
            in_block = false;
            continue;
        }
        if !in_block {
            continue;
        }
        let Some((key, rest)) = line.split_once(' ') else {
            continue;
        };
        let Some(text) = rest
            .trim()
            .strip_prefix('"')
            .and_then(|t| t.strip_suffix('"'))
        else {
            continue;
        };
        let id = key
            .parse()
            .ok()
            .or_else(|| defines.get(key).copied())
            .unwrap_or_else(|| panic!("{file}: unknown id {key}"));
        map.insert(id, text.replace("\"\"", "\""));
    }
    map
}

fn resource_id(name: &str) -> u32 {
    defines()[name]
}

fn menu_title(menu: Menu) -> u32 {
    resource_id(match menu {
        Menu::File => "IDS_MENU_FILE",
        Menu::Edit => "IDS_MENU_EDIT",
        Menu::View => "IDS_MENU_VIEW",
        Menu::Insert => "IDS_MENU_INSERT",
        Menu::Tools => "IDS_MENU_TOOLS",
        Menu::Help => "IDS_MENU_HELP",
    })
}

fn submenu_title(sub: Submenu) -> u32 {
    resource_id(match sub {
        Submenu::Recent => "IDS_MENU_RECENT",
        Submenu::Reopen => "IDS_MENU_REOPEN",
        Submenu::Association => "IDS_MENU_ASSOC",
        Submenu::Heading => "IDS_MENU_HEADING",
    })
}

/// Fails with every menu (in either language) where two items have the same access key or an item has
/// none: pressing the key would then only move between them instead of choosing one.
fn assert_access_keys(file: &str) {
    let strings = strings(file);
    let mut problems = Vec::new();
    let mut check = |menu: &str, ids: &[u32]| {
        let mut seen: HashMap<char, &str> = HashMap::new();
        for id in ids {
            let title = strings
                .get(id)
                .unwrap_or_else(|| panic!("{file}: no string {id}"));
            match access_key(title) {
                None => problems.push(format!("{menu}: {title} has no access key")),
                Some(key) => {
                    if let Some(other) = seen.insert(key, title) {
                        problems.push(format!("{menu}: {other} / {title} share &{key}"));
                    }
                }
            }
        }
    };
    let layout = menu_layout();
    let bar: Vec<u32> = layout.iter().map(|(menu, _)| menu_title(*menu)).collect();
    check("menu bar", &bar);
    for (menu, items) in &layout {
        let mut ids = Vec::new();
        for item in items {
            match item {
                MenuItem::Command(c) => ids.push(*c as u32),
                MenuItem::Submenu(sub) => {
                    ids.push(submenu_title(*sub));
                    let commands: Vec<u32> = sub.commands().iter().map(|&c| c as u32).collect();
                    if !commands.is_empty() {
                        check(&format!("{menu:?} > {sub:?}"), &commands);
                    }
                }
                MenuItem::Separator => {}
            }
        }
        check(&format!("{menu:?}"), &ids);
    }
    assert!(problems.is_empty(), "{file}:\n{}", problems.join("\n"));
}

#[test]
fn access_key_reads_the_character_after_a_single_ampersand() {
    assert_eq!(access_key("拡大(&Z)"), Some('z'));
    assert_eq!(access_key("v&i Mode"), Some('i'));
    assert_eq!(access_key("&Register in \"Open with\""), Some('r'));
    assert_eq!(access_key("A && B"), None);
    assert_eq!(access_key("A && &B"), Some('b'));
    assert_eq!(access_key("1 番目のタブ"), None);
}

#[test]
fn japanese_menus_have_distinct_access_keys() {
    assert_access_keys("rustmd.rc");
}

#[test]
fn english_menus_have_distinct_access_keys() {
    assert_access_keys("rustmd_en.rc");
}
