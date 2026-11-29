//! Color themes (design doc 7.3 [Theme]): built-in Light / Dark palettes, theme files and INI overrides.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::ini::IniFile;

/// Keys accepted in [Theme] (mdview.ini and themes\*.ini), in display order.
pub const THEME_COLOR_KEYS: [&str; 14] = [
    "EditorBackground",
    "EditorForeground",
    "EditorSelection",
    "EditorCursor",
    "SyntaxHeading",
    "SyntaxEmphasis",
    "SyntaxCode",
    "SyntaxLink",
    "PreviewBackground",
    "PreviewForeground",
    "PreviewLink",
    "UiBackground",
    "UiForeground",
    "Accent",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// key -> 0xRRGGBB
    pub colors: BTreeMap<String, u32>,
}

impl Theme {
    /// 0 when missing.
    pub fn color(&self, key: &str) -> u32 {
        self.colors.get(key).copied().unwrap_or(0)
    }
}

/// "#RRGGBB" (case-insensitive).
pub fn parse_color(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

pub fn format_color(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0xFF_FFFF)
}

pub fn builtin_theme(dark: bool) -> Theme {
    let pairs: [(&str, u32); 14] = if dark {
        [
            ("EditorBackground", 0x1E1E1E),
            ("EditorForeground", 0xD4D4D4),
            ("EditorSelection", 0x264F78),
            ("EditorCursor", 0xAEAFAD),
            ("SyntaxHeading", 0x569CD6),
            ("SyntaxEmphasis", 0xCE9178),
            ("SyntaxCode", 0xD7BA7D),
            ("SyntaxLink", 0x4EC9B0),
            ("PreviewBackground", 0x1E1E1E),
            ("PreviewForeground", 0xE0E0E0),
            ("PreviewLink", 0x3794FF),
            ("UiBackground", 0x252526),
            ("UiForeground", 0xCCCCCC),
            ("Accent", 0x0078D4),
        ]
    } else {
        [
            ("EditorBackground", 0xFFFFFF),
            ("EditorForeground", 0x1F2328),
            ("EditorSelection", 0xB6D6FD),
            ("EditorCursor", 0x1F2328),
            ("SyntaxHeading", 0x0550AE),
            ("SyntaxEmphasis", 0x953800),
            ("SyntaxCode", 0x6639BA),
            ("SyntaxLink", 0x0969DA),
            ("PreviewBackground", 0xFFFFFF),
            ("PreviewForeground", 0x1F2328),
            ("PreviewLink", 0x0969DA),
            ("UiBackground", 0xF3F3F3),
            ("UiForeground", 0x1F2328),
            ("Accent", 0x0078D4),
        ]
    };
    Theme {
        dark,
        colors: pairs.iter().map(|&(k, v)| (k.to_owned(), v)).collect(),
    }
}

/// Theme name kinds: built-in names are case-insensitive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Light,
    Dark,
    System,
    File,
}

pub fn theme_kind(name: &str) -> ThemeKind {
    match name.to_ascii_lowercase().as_str() {
        "" | "system" => ThemeKind::System,
        "light" => ThemeKind::Light,
        "dark" => ThemeKind::Dark,
        _ => ThemeKind::File,
    }
}

/// Case-insensitive lookup of the canonical key spelling.
fn canonical_key(key: &str) -> Option<&'static str> {
    THEME_COLOR_KEYS
        .iter()
        .copied()
        .find(|c| c.eq_ignore_ascii_case(key))
}

fn apply_entries(
    theme: &mut Theme,
    entries: &[(String, String)],
    origin: &str,
    mut warnings: Option<&mut Vec<String>>,
) {
    for (key, value) in entries {
        let k = key.to_ascii_lowercase();
        if k == "name" || k == "base" {
            continue;
        }
        match (canonical_key(key), parse_color(value)) {
            (Some(c), Some(color)) => {
                theme.colors.insert(c.to_owned(), color);
            }
            _ => {
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!("{origin} {key}"));
                }
            }
        }
    }
}

/// Builds the effective theme.
///  - `name`: Light / Dark / System / the base name of a theme file.
///  - `theme_file`: parsed themes\<name>.ini when `name` refers to a file that exists, else None.
///    Its [Theme] section may set Base=Light|Dark and any color key.
///  - `overrides`: the [Theme] entries of mdview.ini (Name is ignored).
///
/// Unknown keys and invalid colors are reported in `warnings` and skipped.
pub fn resolve_theme(
    name: &str,
    system_dark: bool,
    theme_file: Option<&IniFile>,
    overrides: &[(String, String)],
    mut warnings: Option<&mut Vec<String>>,
) -> Theme {
    let mut theme = match theme_kind(name) {
        ThemeKind::Light => builtin_theme(false),
        ThemeKind::Dark => builtin_theme(true),
        ThemeKind::System => builtin_theme(system_dark),
        ThemeKind::File => match theme_file {
            None => {
                if let Some(w) = warnings.as_deref_mut() {
                    w.push("[Theme] Name".to_owned());
                }
                builtin_theme(system_dark)
            }
            Some(file) => {
                let base = file.get("Theme", "Base");
                let mut t = builtin_theme(base.is_some_and(|b| b.eq_ignore_ascii_case("dark")));
                apply_entries(
                    &mut t,
                    &file.entries("Theme"),
                    &format!("themes\\{name}.ini"),
                    warnings.as_deref_mut(),
                );
                t
            }
        },
    };
    apply_entries(&mut theme, overrides, "[Theme]", warnings);
    theme
}

/// `theme` part of the config.apply message.
pub fn theme_json(theme: &Theme, css: &str) -> Value {
    let colors: Map<String, Value> = theme
        .colors
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(format_color(*v))))
        .collect();
    json!({"dark": theme.dark, "colors": colors, "css": css})
}
