use rustmd_core::clipboard_html::make_clipboard_html;

fn field(s: &str, name: &str) -> usize {
    let at = s.find(&format!("{name}:")).expect(name);
    s[at + name.len() + 1..at + name.len() + 11]
        .parse()
        .unwrap()
}

#[test]
fn cf_html_offsets_point_at_the_document_and_the_fragment() {
    let fragment = "<p>日本語 <b>x</b></p>";
    let out = make_clipboard_html(fragment);
    assert!(out.starts_with("Version:0.9\r\n"));
    let (start_html, end_html) = (field(&out, "StartHTML"), field(&out, "EndHTML"));
    let (start_fragment, end_fragment) = (field(&out, "StartFragment"), field(&out, "EndFragment"));
    assert_eq!(&out[start_html..start_html + 6], "<html>");
    assert_eq!(end_html, out.len());
    assert_eq!(&out[start_fragment..end_fragment], fragment); // byte offsets of UTF-8
    assert_eq!(
        out.find("<!--StartFragment-->").unwrap() + 20,
        start_fragment
    );
    assert_eq!(out.find("<!--EndFragment-->").unwrap(), end_fragment);
}
