//! Maps request URLs of the embedded web UI to asset names (design doc ch.10: no path may escape the asset set).

/// Origin the embedded UI is served from.
pub const APP_ORIGIN: &str = "https://app.rustmd";

/// Origin under which a tab's document folder is served: https://doc.rustmd/<tabId>/<relative path>.
pub const DOC_ORIGIN: &str = "https://doc.rustmd";

fn starts_with_no_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn strip_query(s: &str) -> &str {
    match s.find(['?', '#']) {
        Some(i) => &s[..i],
        None => s,
    }
}

/// Returns the asset path ("index.html", "main.js", "fonts/x.woff2") for a URL under `origin`,
/// or None when the URL is outside the origin or not a plain relative path.
pub fn asset_path_from_url(url: &str, origin: &str) -> Option<String> {
    if !starts_with_no_case(url, origin) {
        return None;
    }
    let rest = &url[origin.len()..];
    // Also rejects "https://app.rustmd.evil/".
    let rest = rest.strip_prefix('/')?;
    let rest = strip_query(rest);
    if rest.is_empty() {
        return Some("index.html".to_owned());
    }
    if rest
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    // Asset names are plain ASCII; anything that needs decoding or could be a path trick is refused.
    let plain = rest
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'/' || c == b'.' || c == b'-' || c == b'_');
    if !plain {
        return None;
    }
    Some(rest.to_owned())
}

/// Content-Type header value for an asset path.
pub fn mime_type_for_path(path: &str) -> &'static str {
    let ext = match path.rfind('.') {
        Some(dot) => path[dot + 1..].to_ascii_lowercase(),
        None => String::new(),
    };
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocFileRequest {
    pub tab_id: i32,
    /// UTF-8, '\\' separated, never empty, no "." / ".." segments.
    pub relative_path: String,
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        _ => {
            let c = c | 0x20;
            if (b'a'..=b'f').contains(&c) {
                Some(c - b'a' + 10)
            } else {
                None
            }
        }
    }
}

/// Parses and validates a document-folder URL (percent-decoded). Anything that could leave the folder
/// (.., drive letters, backslashes, colons, control characters) is rejected.
pub fn doc_file_from_url(url: &str) -> Option<DocFileRequest> {
    if !starts_with_no_case(url, DOC_ORIGIN) {
        return None;
    }
    let rest = url[DOC_ORIGIN.len()..].strip_prefix('/')?;
    let rest = strip_query(rest).as_bytes();

    let mut tab_id: i32 = 0;
    let mut i = 0;
    while i < rest.len() && rest[i].is_ascii_digit() {
        if i >= 9 {
            return None; // tab ids are small; also keeps the value within i32
        }
        tab_id = tab_id * 10 + (rest[i] - b'0') as i32;
        i += 1;
    }
    if i == 0 || i >= rest.len() || rest[i] != b'/' {
        return None;
    }
    let rest = &rest[i + 1..];

    let mut path: Vec<u8> = Vec::new();
    let mut segment: Vec<u8> = Vec::new();
    fn finish(path: &mut Vec<u8>, segment: &mut Vec<u8>) -> bool {
        if segment.is_empty() || segment == b"." || segment == b".." {
            return false;
        }
        if !path.is_empty() {
            path.push(b'\\');
        }
        path.append(segment);
        true
    }
    let mut k = 0;
    while k < rest.len() {
        let mut c = rest[k];
        if c == b'/' {
            if !finish(&mut path, &mut segment) {
                return None;
            }
            k += 1;
            continue;
        }
        if c == b'%' {
            if k + 2 >= rest.len() {
                return None;
            }
            let (h, l) = (hex(rest[k + 1])?, hex(rest[k + 2])?);
            c = h * 16 + l;
            k += 2;
            if c == b'/' {
                return None; // an encoded separator would hide a ".." segment
            }
        }
        if c < 0x20 || b"\\:*?\"<>|".contains(&c) {
            return None;
        }
        segment.push(c);
        k += 1;
    }
    if !finish(&mut path, &mut segment) {
        return None;
    }
    // Percent-decoded bytes must still form UTF-8 (the C++ version passed them on as they were).
    let relative_path = String::from_utf8(path).ok()?;
    Some(DocFileRequest {
        tab_id,
        relative_path,
    })
}

/// Base URL handed to the page for a tab ("https://doc.rustmd/3/").
pub fn doc_base_url(tab_id: i32) -> String {
    format!("{DOC_ORIGIN}/{tab_id}/")
}

/// True for http(s) URLs that may be handed to the default browser.
pub fn is_external_web_url(url: &str) -> bool {
    starts_with_no_case(url, "http://") || starts_with_no_case(url, "https://")
}
