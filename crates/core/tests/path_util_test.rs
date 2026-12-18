use rustmd_core::path_util::*;

#[test]
fn parent_directory_and_file_name() {
    assert_eq!(parent_directory("C:\\a\\b.md"), "C:\\a");
    assert_eq!(file_name("C:\\a\\b.md"), "b.md");
    assert_eq!(file_name("b.md"), "b.md");
    assert!(parent_directory("b.md").is_empty());
}

#[test]
fn link_targets() {
    assert_eq!(link_target("C:\\docs", "C:\\docs\\img\\a.png"), "img/a.png");
    assert_eq!(
        link_target("C:\\docs\\sub", "C:\\docs\\img\\a.png"),
        "../img/a.png"
    );
    assert_eq!(
        link_target("c:\\DOCS", "C:\\docs\\a b(1).png"),
        "a%20b%281%29.png"
    );
    assert_eq!(
        link_target("C:\\docs", "C:\\画像\\図.png"),
        "../画像/図.png"
    );
    assert_eq!(
        link_target("C:\\docs", "D:\\pics\\a b.png"),
        "file:///D:/pics/a%20b.png"
    );
    assert_eq!(link_target("", "C:\\pics\\a.png"), "file:///C:/pics/a.png");
    assert_eq!(
        link_target("\\\\srv\\share\\docs", "\\\\srv\\share\\img\\a.png"),
        "../img/a.png"
    );
    assert_eq!(
        link_target("C:\\docs", "\\\\srv\\share\\a.png"),
        "file://srv/share/a.png"
    );
    assert_eq!(link_target("C:\\docs", "C:\\docs\\a.png"), "a.png");
}

#[test]
fn markdown_links() {
    assert_eq!(
        markdown_link_for("C:\\d", "C:\\d\\a.png", true),
        "![](a.png)"
    );
    assert_eq!(
        markdown_link_for("C:\\d", "C:\\d\\x\\spec [v2].pdf", false),
        "[spec \\[v2\\].pdf](x/spec%20%5Bv2%5D.pdf)"
    );
}

#[test]
fn decode_link_path_decodes_percent_escapes_and_drops_fragment_and_query() {
    assert_eq!(decode_link_path("docs/a%20b.md#top"), "docs\\a b.md");
    assert_eq!(decode_link_path("x.md?v=1"), "x.md");
    assert_eq!(decode_link_path("%E6%97%A5%E6%9C%AC.md"), "日本.md");
    assert_eq!(decode_link_path("%2"), "%2");
    assert_eq!(decode_link_path("100%zz"), "100%zz");
    assert_eq!(decode_link_path("%ff.md"), "\u{fffd}.md");
}
