//! Pasting an image from the clipboard (design doc 6.6): where the file goes, what it is called,
//! and decoding the bytes the page sends. No OS calls; `src-win` writes the file.

/// Default for `[Editor] PasteImageFolder`: a folder next to the document.
pub const DEFAULT_PASTE_IMAGE_FOLDER: &str = "images";

/// Pasted images larger than this are not saved.
pub const MAX_PASTE_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Validates a `[Editor] PasteImageFolder` value and returns it with '\' separators.
/// "." (or ".\") means the document folder itself and becomes "". Absolute paths, drive letters,
/// "..", and characters Windows does not allow in names are rejected, because the preview only
/// shows images inside the document folder (design doc ch.10).
pub fn normalize_paste_folder(value: &str) -> Option<String> {
    let value = value.trim();
    if value.starts_with(['\\', '/']) {
        return None;
    }
    let mut parts = Vec::new();
    for part in value.split(['\\', '/']) {
        let part = part.trim();
        if part.is_empty() || part == "." {
            continue; // "a//b", "./a" and a trailing slash add nothing
        }
        // ".." would leave the document folder; Windows also drops trailing dots and spaces.
        let bad = part.ends_with('.')
            || part.contains(['<', '>', ':', '"', '|', '?', '*'])
            || part.chars().any(char::is_control);
        if bad {
            return None;
        }
        parts.push(part);
    }
    Some(parts.join("\\"))
}

/// Folder the pasted image is written to: `folder` (normalized) under the document's folder.
pub fn paste_image_directory(doc_dir: &str, folder: &str) -> String {
    if folder.is_empty() {
        doc_dir.to_owned()
    } else {
        format!("{doc_dir}\\{folder}")
    }
}

/// File extension for image bytes, from their signature (the clipboard's MIME type is not trusted).
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") && bytes.len() >= 26 {
        Some("bmp")
    } else {
        None
    }
}

/// Local time used in the file name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// "image-20261212-233455.png"; `n` > 1 adds "-n" for the n-th file with the same time.
pub fn paste_image_file_name(t: Stamp, ext: &str, n: u32) -> String {
    let base = format!(
        "image-{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    );
    if n > 1 {
        format!("{base}-{n}.{ext}")
    } else {
        format!("{base}.{ext}")
    }
}

/// Standard base64 (RFC 4648) without line breaks; '=' padding optional. None on bad input.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    let data = text.trim_end_matches('=').as_bytes();
    if data.len() % 4 == 1 || text.len() - data.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    for chunk in data.chunks(4) {
        let mut acc = 0u32;
        for &c in chunk {
            acc = (acc << 6) | value(c)?;
        }
        match chunk.len() {
            4 => out.extend_from_slice(&[(acc >> 16) as u8, (acc >> 8) as u8, acc as u8]),
            3 => out.extend_from_slice(&[(acc >> 10) as u8, (acc >> 2) as u8]),
            2 => out.push((acc >> 4) as u8),
            _ => return None,
        }
    }
    Some(out)
}
