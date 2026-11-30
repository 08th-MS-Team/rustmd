use mdview_core::ini::IniFile;
use mdview_core::theme::*;

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn parse_and_format_color() {
    assert_eq!(parse_color("#1E1e1E"), Some(0x1E1E1E));
    assert_eq!(parse_color("#000000"), Some(0));
    for bad in [
        "", "1E1E1E", "#1E1E1", "#1E1E1EE", "#GGGGGG", "red", "#+1E1E1",
    ] {
        assert_eq!(parse_color(bad), None, "{bad}");
    }
    assert_eq!(format_color(0x0078D4), "#0078d4");
}

#[test]
fn builtin_themes_define_every_key() {
    for dark in [false, true] {
        let t = builtin_theme(dark);
        assert_eq!(t.dark, dark);
        for key in THEME_COLOR_KEYS {
            assert!(t.colors.contains_key(key), "{key}");
        }
    }
}

#[test]
fn theme_kinds() {
    assert_eq!(theme_kind("light"), ThemeKind::Light);
    assert_eq!(theme_kind("DARK"), ThemeKind::Dark);
    assert_eq!(theme_kind(""), ThemeKind::System);
    assert_eq!(theme_kind("System"), ThemeKind::System);
    assert_eq!(theme_kind("Sepia"), ThemeKind::File);
}

#[test]
fn resolve_theme_layers_base_theme_file_and_overrides() {
    let mut warnings = Vec::new();
    assert!(resolve_theme("System", true, None, &[], None).dark);
    assert!(!resolve_theme("System", false, None, &[], None).dark);
    assert!(!resolve_theme("Light", true, None, &[], None).dark);

    let file =
        IniFile::parse("[Theme]\nBase=Dark\nAccent=#ff0000\nBogus=#000000\nUiBackground=blue\n");
    let t = resolve_theme(
        "Mine",
        false,
        Some(&file),
        &pairs(&[
            ("Name", "Mine"),
            ("accent", "#00ff00"),
            ("EditorCursor", "x"),
        ]),
        Some(&mut warnings),
    );
    assert!(t.dark);
    assert_eq!(t.color("Accent"), 0x00FF00);
    assert_eq!(
        t.color("UiBackground"),
        builtin_theme(true).color("UiBackground")
    );
    assert_eq!(
        warnings,
        [
            "themes\\Mine.ini Bogus",
            "themes\\Mine.ini UiBackground",
            "[Theme] EditorCursor"
        ]
    );

    warnings.clear();
    assert!(!resolve_theme("Missing", false, None, &[], Some(&mut warnings)).dark);
    assert_eq!(warnings, ["[Theme] Name"]);
}

#[test]
fn theme_json_shape() {
    let j = theme_json(&builtin_theme(true), "p{}");
    assert_eq!(j["dark"], true);
    assert_eq!(j["colors"]["EditorBackground"], "#1e1e1e");
    assert_eq!(j["css"], "p{}");
}

#[test]
fn bundled_theme_files_are_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../themes/Sepia.ini");
    let content = std::fs::read_to_string(path).expect("themes/Sepia.ini");
    let ini = IniFile::parse(&content);
    let mut warnings = Vec::new();
    let t = resolve_theme("Sepia", true, Some(&ini), &[], Some(&mut warnings));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!t.dark);
    assert_eq!(t.color("PreviewBackground"), 0xFBF6EA);
}
