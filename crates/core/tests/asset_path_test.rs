use mdview_core::asset_path::*;

fn asset(url: &str) -> Option<String> {
    asset_path_from_url(url, APP_ORIGIN)
}

#[test]
fn asset_path_accepts_plain_paths_under_the_origin() {
    assert_eq!(asset("https://app.mdview/").as_deref(), Some("index.html"));
    assert_eq!(
        asset("https://app.mdview/index.html").as_deref(),
        Some("index.html")
    );
    assert_eq!(
        asset("https://app.mdview/main.js?v=1#x").as_deref(),
        Some("main.js")
    );
    assert_eq!(
        asset("HTTPS://APP.MDVIEW/fonts/KaTeX_Main-Regular.woff2").as_deref(),
        Some("fonts/KaTeX_Main-Regular.woff2")
    );
}

#[test]
fn asset_path_rejects_everything_else() {
    for url in [
        "https://app.mdview",
        "https://app.mdview.evil.example/main.js",
        "http://app.mdview/main.js",
        "https://example.com/main.js",
        "https://app.mdview/../secret",
        "https://app.mdview/a/../b",
        "https://app.mdview/a//b",
        "https://app.mdview/./a",
        "https://app.mdview/a%2e%2e/b",
        "https://app.mdview/a\\b",
        "https://app.mdview/c:/windows",
        "file:///c:/x",
    ] {
        assert_eq!(asset(url), None, "{url}");
    }
}

#[test]
fn mime_types() {
    assert_eq!(mime_type_for_path("index.html"), "text/html; charset=utf-8");
    assert_eq!(
        mime_type_for_path("render.worker.JS"),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(mime_type_for_path("main.css"), "text/css; charset=utf-8");
    assert_eq!(mime_type_for_path("fonts/a.woff2"), "font/woff2");
    assert_eq!(mime_type_for_path("noext"), "application/octet-stream");
}

#[test]
fn external_web_urls() {
    assert!(is_external_web_url("https://example.com/"));
    assert!(is_external_web_url("HTTP://example.com"));
    assert!(!is_external_web_url("file:///c:/x"));
    assert!(!is_external_web_url("javascript:alert(1)"));
    assert!(!is_external_web_url("readme.md"));
}

#[test]
fn doc_file_accepts_paths_inside_the_document_folder() {
    let r = doc_file_from_url("https://doc.mdview/3/img/a%20b.png?x#y").unwrap();
    assert_eq!(r.tab_id, 3);
    assert_eq!(r.relative_path, "img\\a b.png");
    let r = doc_file_from_url("https://doc.mdview/12/%E5%9B%B3.png").unwrap();
    assert_eq!(r.relative_path, "図.png");
    assert_eq!(doc_base_url(7), "https://doc.mdview/7/");
}

#[test]
fn doc_file_rejects_anything_that_could_leave_the_folder() {
    for url in [
        "https://doc.mdview/3/",
        "https://doc.mdview/3",
        "https://doc.mdview/x/a.png",
        "https://doc.mdview/3/../a.png",
        "https://doc.mdview/3/a/%2e%2e/b.png",
        "https://doc.mdview/3/a%2Fb.png",
        "https://doc.mdview/3/a%5Cb.png",
        "https://doc.mdview/3/c:/x.png",
        "https://doc.mdview/3/a//b.png",
        "https://doc.mdview/3/a%00.png",
        "https://doc.mdview/3/a%zz.png",
        "https://doc.mdview/3/a%2",
        "https://app.mdview/3/a.png",
        "https://doc.mdview.evil/3/a.png",
        "https://doc.mdview/3/./a.png",
        "https://doc.mdview/99999999999/a.png",
        // Not in the C++ tests: decoded bytes that are not UTF-8 cannot name a file.
        "https://doc.mdview/3/%FF.png",
    ] {
        assert_eq!(doc_file_from_url(url), None, "{url}");
    }
}
