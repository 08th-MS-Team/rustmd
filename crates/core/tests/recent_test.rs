use mdview_core::ini::IniFile;
use mdview_core::settings::*;
use mdview_core::text_codec::*;

#[test]
fn recent_files_list() {
    let mut list = Vec::new();
    add_recent_file(&mut list, "C:\\a.md");
    add_recent_file(&mut list, "C:\\b.md");
    add_recent_file(&mut list, "c:\\A.MD"); // same file, different case: moves to the front
    assert_eq!(list, ["c:\\A.MD", "C:\\b.md"]);
    for i in 0..20 {
        add_recent_file(&mut list, &format!("C:\\f{i}.md"));
    }
    assert_eq!(list.len(), MAX_RECENT_FILES);
    assert_eq!(list[0], "C:\\f19.md");
    remove_recent_file(&mut list, "C:\\F19.md");
    assert_eq!(list[0], "C:\\f18.md");
}

#[test]
fn recent_files_are_stored_in_recent_and_stale_entries_removed() {
    let mut ini = IniFile::parse("[Recent]\nFile1=x.md\nFile2=y.md\nFile3=z.md\n");
    let mut s = load_settings(&ini, None);
    assert_eq!(s.recent_files, ["x.md", "y.md", "z.md"]);
    s.recent_files = vec!["new.md".into()];
    assert!(store_view_state(&mut ini, &s));
    let r = load_settings(&ini, None);
    assert_eq!(r.recent_files, ["new.md"]);
    assert!(!ini.serialize().contains("File2"));
}

#[test]
fn auto_save_setting() {
    let mut warnings = Vec::new();
    let s = load_settings(
        &IniFile::parse("[General]\nAutoSave=2\nBackup=1\n"),
        Some(&mut warnings),
    );
    assert_eq!(s.auto_save_seconds, 5);
    assert_eq!(
        load_settings(&IniFile::parse("[General]\nAutoSave=60\n"), None).auto_save_seconds,
        60
    );
    assert!(load_settings(&IniFile::parse("[General]\nBackup=1\n"), None).backup);
    assert!(warnings.is_empty());
    load_settings(
        &IniFile::parse("[General]\nAutoSave=-1\n"),
        Some(&mut warnings),
    );
    assert_eq!(warnings, ["[General] AutoSave"]);
}

#[test]
fn decode_with_a_chosen_encoding() {
    let d = TextFormat::default();
    // UTF-8 forced on bytes that are not valid UTF-8: replacement characters, no failure.
    let (text, f) = decode_text_as(b"a\xFFb\r\n", Encoding::Utf8, None, &d).unwrap();
    assert_eq!(text, "a\u{FFFD}b\n");
    assert_eq!(f.encoding, Encoding::Utf8);
    assert_eq!(f.eol, Eol::CRLF);
    let (text, f) = decode_text_as(b"\xEF\xBB\xBFx", Encoding::Utf8, None, &d).unwrap();
    assert_eq!(text, "x");
    assert!(f.bom);
    // UTF-16 LE without BOM.
    let (text, f) = decode_text_as(b"h\0i\0", Encoding::Utf16LE, None, &d).unwrap();
    assert_eq!(text, "hi");
    assert!(f.bom);
    // Shift_JIS needs the OS codec.
    assert!(decode_text_as(b"\x82\xA0", Encoding::Cp932, None, &d).is_none());
}
