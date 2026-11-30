use mdview_core::association::*;

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn association_registry_values() {
    let v = association_values(
        "C:\\Tools\\mdview\\mdview.exe",
        &strings(&[".md", ".markdown", "bad"]),
        "Markdown",
    );
    let has = |key: &str, name: &str, data: &str| {
        v.iter()
            .any(|r| r.key == key && r.name == name && r.data == data)
    };
    assert!(has("mdview.md", "", "Markdown"));
    assert!(has(
        "mdview.md\\shell\\open\\command",
        "",
        "\"C:\\Tools\\mdview\\mdview.exe\" \"%1\""
    ));
    assert!(has(
        "mdview.md\\DefaultIcon",
        "",
        "\"C:\\Tools\\mdview\\mdview.exe\",0"
    ));
    assert!(has(".md\\OpenWithProgids", "mdview.md", ""));
    assert!(has(".markdown\\OpenWithProgids", "mdview.md", ""));
    assert!(has("Applications\\mdview.exe\\SupportedTypes", ".md", ""));
    assert!(v.iter().all(|r| !r.key.starts_with("bad"))); // malformed extension skipped

    let c = association_cleanup(&strings(&[".md", ".txt"]));
    assert_eq!(c.keys, strings(&["mdview.md", "Applications\\mdview.exe"]));
    assert_eq!(c.values.len(), 2);
    assert_eq!(c.values[1].key, ".txt\\OpenWithProgids");
    assert_eq!(c.values[1].name, "mdview.md");
}
