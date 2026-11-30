use rustmd_core::association::*;

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn association_registry_values() {
    let v = association_values(
        "C:\\Tools\\rustmd\\rustmd.exe",
        &strings(&[".md", ".markdown", "bad"]),
        "Markdown",
    );
    let has = |key: &str, name: &str, data: &str| {
        v.iter()
            .any(|r| r.key == key && r.name == name && r.data == data)
    };
    assert!(has("rustmd.md", "", "Markdown"));
    assert!(has(
        "rustmd.md\\shell\\open\\command",
        "",
        "\"C:\\Tools\\rustmd\\rustmd.exe\" \"%1\""
    ));
    assert!(has(
        "rustmd.md\\DefaultIcon",
        "",
        "\"C:\\Tools\\rustmd\\rustmd.exe\",0"
    ));
    assert!(has(".md\\OpenWithProgids", "rustmd.md", ""));
    assert!(has(".markdown\\OpenWithProgids", "rustmd.md", ""));
    assert!(has("Applications\\rustmd.exe\\SupportedTypes", ".md", ""));
    assert!(v.iter().all(|r| !r.key.starts_with("bad"))); // malformed extension skipped

    let c = association_cleanup(&strings(&[".md", ".txt"]));
    assert_eq!(c.keys, strings(&["rustmd.md", "Applications\\rustmd.exe"]));
    assert_eq!(c.values.len(), 2);
    assert_eq!(c.values[1].key, ".txt\\OpenWithProgids");
    assert_eq!(c.values[1].name, "rustmd.md");
}
