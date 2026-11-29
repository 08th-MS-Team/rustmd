//! The Windows "HTML Format" clipboard payload (CF_HTML) for "copy as HTML" (design doc 6.8).

/// Offsets in the CF_HTML header are written with 10 digits, so its length does not depend on them.
fn header(
    start_html: usize,
    end_html: usize,
    start_fragment: usize,
    end_fragment: usize,
) -> String {
    format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    )
}

/// Wraps a UTF-8 HTML fragment with the header that carries byte offsets of the document and fragment.
pub fn make_clipboard_html(fragment: &str) -> String {
    const PREFIX: &str =
        "<html><head><meta charset=\"utf-8\"></head><body>\r\n<!--StartFragment-->";
    const SUFFIX: &str = "<!--EndFragment-->\r\n</body></html>";
    let start_html = header(0, 0, 0, 0).len();
    let start_fragment = start_html + PREFIX.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + SUFFIX.len();
    let mut out = header(start_html, end_html, start_fragment, end_fragment);
    out.reserve(end_html);
    out.push_str(PREFIX);
    out.push_str(fragment);
    out.push_str(SUFFIX);
    out
}
