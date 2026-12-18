//! Windows path helpers on UTF-8 strings (no OS calls), used for links inserted by drag & drop.

fn is_sep(c: u8) -> bool {
    c == b'\\' || c == b'/'
}

fn split(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|p| !p.is_empty()).collect()
}

fn equal_no_case(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Percent-encodes everything that could end a Markdown link target or is not URL-safe.
/// Non-ASCII bytes are kept (UTF-8 is fine in Markdown link targets and far more readable).
fn append_encoded(out: &mut String, segment: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for ch in segment.chars() {
        let safe = !ch.is_ascii() || ch.is_ascii_alphanumeric() || "-_.~!$&'+,;=@".contains(ch);
        if safe {
            out.push(ch);
        } else {
            let c = ch as u8;
            out.push('%');
            out.push(HEX[(c >> 4) as usize] as char);
            out.push(HEX[(c & 15) as usize] as char);
        }
    }
}

fn file_url(parts: &[&str], unc: bool) -> String {
    let mut out = String::from(if unc { "file://" } else { "file:///" });
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        if i == 0 && !unc && part.len() == 2 && part.as_bytes()[1] == b':' {
            out.push_str(part); // drive letter stays "C:"
        } else {
            append_encoded(&mut out, part);
        }
    }
    out
}

fn is_unc(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && is_sep(b[0]) && is_sep(b[1])
}

/// Directory part of an absolute Windows path ("C:\a\b.md" -> "C:\a"). Empty when there is none.
pub fn parent_directory(path: &str) -> &str {
    match path.rfind(['\\', '/']) {
        Some(slash) => &path[..slash],
        None => "",
    }
}

/// File name part ("C:\a\b.md" -> "b.md").
pub fn file_name(path: &str) -> &str {
    match path.rfind(['\\', '/']) {
        Some(slash) => &path[slash + 1..],
        None => path,
    }
}

/// Markdown link target for `target` as seen from a document in `base_dir`:
/// a percent-encoded relative path with '/' when both are on the same drive, otherwise (or when
/// `base_dir` is empty) a file:/// URL.
pub fn link_target(base_dir: &str, target: &str) -> String {
    let unc = is_unc(target);
    let to = split(target);
    let from = split(base_dir);
    // Relative links need a common root: the same drive, or the same \\server\share.
    let root_parts = if unc { 2 } else { 1 };
    let mut same_root = !from.is_empty()
        && from.len() >= root_parts
        && to.len() > root_parts
        && unc == is_unc(base_dir);
    let mut i = 0;
    while same_root && i < root_parts {
        same_root = equal_no_case(from[i], to[i]);
        i += 1;
    }
    if !same_root {
        return file_url(&to, unc);
    }

    let mut common = root_parts;
    while common < from.len() && common + 1 < to.len() && equal_no_case(from[common], to[common]) {
        common += 1;
    }
    let mut out = String::new();
    for _ in common..from.len() {
        out.push_str("../");
    }
    for (i, part) in to.iter().enumerate().skip(common) {
        if i > common {
            out.push('/');
        }
        append_encoded(&mut out, part);
    }
    out
}

/// Text inserted for a dropped file: "![](target)" for images, "[name](target)" otherwise.
pub fn markdown_link_for(base_dir: &str, target: &str, image: bool) -> String {
    let url = link_target(base_dir, target);
    if image {
        return format!("![]({url})");
    }
    let name = file_name(target).replace('[', "\\[").replace(']', "\\]");
    format!("[{name}]({url})")
}

/// Decodes %XX in a link target and drops "#fragment" / "?query"; `/` becomes `\`. Invalid UTF-8 after decoding
/// is replaced (U+FFFD).
pub fn decode_link_path(href: &str) -> String {
    let href = &href[..href.find(['#', '?']).unwrap_or(href.len())];
    let b = href.as_bytes();
    let hex_value = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        _ if (b'a'..=b'f').contains(&(c | 0x20)) => Some((c | 0x20) - b'a' + 10),
        _ => None,
    };
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_value(b[i + 1]), hex_value(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'/' { b'\\' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
