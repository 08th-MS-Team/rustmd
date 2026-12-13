use rustmd_core::doc_files::*;

#[test]
fn resolves_inside_the_folder() {
    let r = |rel| resolve_doc_path("C:\\docs", rel, false);
    assert_eq!(r("img/a b.png").as_deref(), Some("C:\\docs\\img\\a b.png"));
    assert_eq!(r("./img//a.png").as_deref(), Some("C:\\docs\\img\\a.png"));
    assert_eq!(r("").as_deref(), Some("C:\\docs"));
    assert_eq!(r("画像/図.png").as_deref(), Some("C:\\docs\\画像\\図.png"));
}

#[test]
fn parent_segments_only_when_allowed() {
    assert_eq!(resolve_doc_path("C:\\docs\\sub", "../a.md", false), None);
    assert_eq!(
        resolve_doc_path("C:\\docs\\sub", "../a.md", true).as_deref(),
        Some("C:\\docs\\a.md")
    );
    assert_eq!(
        resolve_doc_path("C:\\docs\\sub", "x/../../b/c.md", true).as_deref(),
        Some("C:\\docs\\b\\c.md")
    );
    // Never past the drive or the share.
    assert_eq!(resolve_doc_path("C:\\docs", "../../a.md", true), None);
    assert_eq!(
        resolve_doc_path("\\\\srv\\share\\d", "../a.md", true).as_deref(),
        Some("\\\\srv\\share\\a.md")
    );
    assert_eq!(resolve_doc_path("\\\\srv\\share", "../a.md", true), None);
}

#[test]
fn refuses_what_is_not_a_plain_relative_path() {
    for rel in [
        "C:/x.md",
        "a\\..\\..\\x",
        "a?.png",
        "a*.png",
        "a|b",
        "x\u{1}y",
        "<a>",
    ] {
        assert_eq!(resolve_doc_path("C:\\docs", rel, true), None, "{rel}");
    }
    assert_eq!(resolve_doc_path("", "a.md", true), None);
}

#[test]
fn listing_order_and_filter() {
    let e = |name: &str, dir| DirEntryInfo {
        name: name.to_owned(),
        dir,
    };
    let mut v = vec![
        e("b.png", false),
        e("Images", true),
        e("A.md", false),
        e("assets", true),
    ];
    sort_entries(&mut v);
    let names: Vec<&str> = v.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["assets", "Images", "A.md", "b.png"]);

    let mut many: Vec<_> = (0..MAX_LIST_ENTRIES + 10)
        .map(|i| e(&format!("f{i:04}"), false))
        .collect();
    sort_entries(&mut many);
    assert_eq!(many.len(), MAX_LIST_ENTRIES);

    assert!(is_listed_name("a.png"));
    for name in [".git", ".hidden", "desktop.ini", "Thumbs.db"] {
        assert!(!is_listed_name(name), "{name}");
    }
}
