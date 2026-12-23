use rustmd_core::ini::IniFile;

const SAMPLE: &str = "\u{FEFF}; header comment\r\n\
root=1\r\n\
\r\n\
[General]\r\n\
SingleInstance=1        ; comment stays\r\n\
Extensions=.md;.txt\r\n\
garbage line\r\n\
[Theme]\r\n\
  EditorBackground = #1E1E1E  \r\n\
Unknown=keep me\r\n\
Empty=\r\n";

fn s(v: &str) -> Option<String> {
    Some(v.to_owned())
}

#[test]
fn parse_reads_values_comments_and_odd_lines() {
    let ini = IniFile::parse(SAMPLE);
    assert_eq!(ini.get("general", "singleinstance"), s("1"));
    assert_eq!(ini.get("General", "Extensions"), s(".md;.txt")); // ';' without leading space is data
    assert_eq!(ini.get("Theme", "EditorBackground"), s("#1E1E1E"));
    assert_eq!(ini.get("Theme", "Empty"), s(""));
    assert_eq!(ini.get("", "root"), s("1"));
    assert_eq!(ini.get("General", "Missing"), None);
    assert_eq!(ini.get("Nope", "SingleInstance"), None);
    assert_eq!(ini.entries("Theme").len(), 3);
    assert_eq!(ini.entries("Theme")[1].0, "Unknown");
}

#[test]
fn serialize_round_trips_untouched_content_minus_the_bom() {
    let ini = IniFile::parse(SAMPLE);
    assert_eq!(ini.serialize(), &SAMPLE[3..]);
    assert_eq!(IniFile::parse("a=1\nb=2").serialize(), "a=1\r\nb=2\r\n");
    assert!(IniFile::parse("").serialize().is_empty());
}

#[test]
fn set_updates_in_place_and_keeps_comments() {
    let mut ini = IniFile::parse(SAMPLE);
    assert!(ini.set("General", "SingleInstance", "0"));
    assert!(!ini.set("General", "SingleInstance", "0"));
    assert!(ini.set("general", "NewKey", "v"));
    assert!(ini.set("Window", "Width", "800"));
    let out = ini.serialize();
    assert!(out.contains("SingleInstance=0        ; comment stays\r\n"));
    // A new key goes right after the last entry of its section.
    assert!(out.contains("Extensions=.md;.txt\r\nNewKey=v\r\ngarbage line\r\n[Theme]"));
    assert!(out.contains("Unknown=keep me\r\n"));
    assert_eq!(
        out.rfind("\r\n[Window]\r\nWidth=800\r\n"),
        Some(out.len() - 23)
    );
    assert_eq!(IniFile::parse(&out).get("Window", "Width"), s("800"));
}

#[test]
fn set_on_an_empty_file() {
    let mut ini = IniFile::parse("");
    ini.set("A", "k", "v");
    ini.set("A", "k2", "v2");
    assert_eq!(ini.serialize(), "[A]\r\nk=v\r\nk2=v2\r\n");
}

#[test]
fn remove_entries() {
    let mut ini = IniFile::parse("[A]\nx=1 ; c\ny=2\n");
    assert!(ini.remove("a", "X"));
    assert!(!ini.remove("a", "x"));
    assert_eq!(ini.serialize(), "[A]\r\ny=2\r\n");
}

/// 起動中に別のプログラムが編集したファイルへ、こちらが変えた値だけを重ねる
#[test]
fn apply_changes_keeps_what_the_other_side_edited() {
    let base = IniFile::parse("[A]\nx=1 ; c\ny=2\nz=3\n");
    let mut ours = base.clone();
    ours.set("A", "y", "20");
    ours.remove("A", "z");
    ours.set("New Part", "k", "v");
    // Edited meanwhile: x changed, w added, a comment on top.
    let mut disk = IniFile::parse("; note\n[a]\nx=9 ; c\ny=2 ; mine\nz=3\nw=4\n");
    assert!(disk.apply_changes(&base, &ours));
    assert_eq!(
        disk.serialize(),
        "; note\r\n[a]\r\nx=9 ; c\r\ny=20 ; mine\r\nw=4\r\n\r\n[New Part]\r\nk=v\r\n"
    );
    assert!(!disk.apply_changes(&base, &ours));
    // Nothing changed on our side: the file stays as it is.
    assert!(!disk.apply_changes(&base, &base));
}

#[test]
fn apply_changes_uses_the_first_of_repeated_keys() {
    let ini = IniFile::parse("[A]\nx=1\nx=2\n");
    let mut disk = ini.clone();
    assert!(!disk.apply_changes(&ini, &ini));
    assert_eq!(disk.serialize(), "[A]\r\nx=1\r\nx=2\r\n");
}
