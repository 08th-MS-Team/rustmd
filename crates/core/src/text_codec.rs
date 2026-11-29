//! Text file decoding / encoding: encoding detection, BOM and line-ending handling (design doc 6.9).
//! The editor always works on UTF-8 text with LF line endings; the original format is restored on save.

use crate::utf::{is_valid_utf8, utf16_to_utf8, utf8_lossy};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf16LE,
    Utf16BE,
    Cp932,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Eol {
    #[default]
    CRLF,
    LF,
    CR,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TextFormat {
    pub encoding: Encoding,
    pub bom: bool,
    pub eol: Eol,
}

/// Conversion for non-Unicode code pages. Implemented in the app with MultiByteToWideChar.
pub trait LegacyCodec {
    fn decode(&self, encoding: Encoding, input: &[u8]) -> Option<String>;
    /// Returns the bytes and `lossy`: set when some characters cannot be represented in `encoding`.
    fn encode(&self, encoding: Encoding, input: &str) -> Option<(Vec<u8>, bool)>;
}

fn bytes_to_utf16(bytes: &[u8], big_endian: bool) -> Vec<u16> {
    let mut out: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|p| {
            if big_endian {
                u16::from_be_bytes([p[0], p[1]])
            } else {
                u16::from_le_bytes([p[0], p[1]])
            }
        })
        .collect();
    if bytes.len() % 2 != 0 {
        out.push(0xFFFD);
    }
    out
}

fn append_utf16_bytes(out: &mut Vec<u8>, s: &str, big_endian: bool) {
    out.reserve(s.len() * 2);
    for c in s.encode_utf16() {
        let b = if big_endian {
            c.to_be_bytes()
        } else {
            c.to_le_bytes()
        };
        out.extend_from_slice(&b);
    }
}

/// Detection order: BOM -> valid UTF-8 -> CP932. Returns (encoding, bom, number of BOM bytes to skip).
pub fn detect_encoding(bytes: &[u8]) -> (Encoding, bool, usize) {
    if bytes.starts_with(b"\xEF\xBB\xBF") {
        return (Encoding::Utf8, true, 3);
    }
    if bytes.starts_with(b"\xFF\xFE") {
        return (Encoding::Utf16LE, true, 2);
    }
    if bytes.starts_with(b"\xFE\xFF") {
        return (Encoding::Utf16BE, true, 2);
    }
    let e = if is_valid_utf8(bytes) {
        Encoding::Utf8
    } else {
        Encoding::Cp932
    };
    (e, false, 0)
}

/// Most frequent line ending in `text`; `fallback` when there is none.
pub fn detect_eol(text: &str, fallback: Eol) -> Eol {
    let b = text.as_bytes();
    let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\r' {
            if i + 1 < b.len() && b[i + 1] == b'\n' {
                crlf += 1;
                i += 1;
            } else {
                cr += 1;
            }
        } else if b[i] == b'\n' {
            lf += 1;
        }
        i += 1;
    }
    if crlf == 0 && lf == 0 && cr == 0 {
        return fallback;
    }
    if crlf >= lf && crlf >= cr {
        return Eol::CRLF;
    }
    if lf >= cr {
        Eol::LF
    } else {
        Eol::CR
    }
}

/// Converts CRLF / CR to LF.
pub fn normalize_eol(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Converts LF to `eol`. `text` must already be normalized.
pub fn apply_eol(text: &str, eol: Eol) -> String {
    match eol {
        Eol::LF => text.to_owned(),
        Eol::CRLF => text.replace('\n', "\r\n"),
        Eol::CR => text.replace('\n', "\r"),
    }
}

/// Decodes file content into UTF-8 / LF text. `defaults` supplies the line ending for files without one.
/// Returns None when a legacy code page is needed but `legacy` is None or fails.
pub fn decode_text(
    bytes: &[u8],
    legacy: Option<&dyn LegacyCodec>,
    defaults: &TextFormat,
) -> Option<(String, TextFormat)> {
    let (encoding, bom, bom_length) = detect_encoding(bytes);
    let mut format = TextFormat {
        encoding,
        bom,
        eol: Eol::CRLF,
    };
    let body = &bytes[bom_length..];
    let utf8 = match encoding {
        Encoding::Utf8 => utf8_lossy(body),
        Encoding::Utf16LE | Encoding::Utf16BE => {
            utf16_to_utf8(&bytes_to_utf16(body, encoding == Encoding::Utf16BE))
        }
        Encoding::Cp932 => legacy?.decode(encoding, body)?,
    };
    if bytes.is_empty() {
        // A new / empty file takes the configured defaults.
        format = *defaults;
    }
    format.eol = detect_eol(&utf8, defaults.eol);
    Some((normalize_eol(&utf8), format))
}

/// Like decode_text, but with the encoding chosen by the user ("reload with encoding"). A matching BOM is
/// skipped; invalid UTF-8 / UTF-16 input is replaced with U+FFFD.
pub fn decode_text_as(
    bytes: &[u8],
    encoding: Encoding,
    legacy: Option<&dyn LegacyCodec>,
    defaults: &TextFormat,
) -> Option<(String, TextFormat)> {
    let mut format = TextFormat {
        encoding,
        bom: false,
        eol: Eol::CRLF,
    };
    let mut body = bytes;
    let utf8 = match encoding {
        Encoding::Utf8 => {
            if let Some(rest) = body.strip_prefix(b"\xEF\xBB\xBF") {
                body = rest;
                format.bom = true;
            }
            utf8_lossy(body)
        }
        Encoding::Utf16LE | Encoding::Utf16BE => {
            let be = encoding == Encoding::Utf16BE;
            let bom: &[u8] = if be { b"\xFE\xFF" } else { b"\xFF\xFE" };
            if let Some(rest) = body.strip_prefix(bom) {
                body = rest;
            }
            format.bom = true; // always written with a BOM
            utf16_to_utf8(&bytes_to_utf16(body, be))
        }
        Encoding::Cp932 => legacy?.decode(encoding, body)?,
    };
    format.eol = detect_eol(&utf8, defaults.eol);
    Some((normalize_eol(&utf8), format))
}

/// Encodes UTF-8 / LF text for saving. The second value reports characters lost in a legacy code page.
pub fn encode_text(
    text: &str,
    format: &TextFormat,
    legacy: Option<&dyn LegacyCodec>,
) -> Option<(Vec<u8>, bool)> {
    let body = apply_eol(text, format.eol);
    match format.encoding {
        Encoding::Utf8 => {
            let mut bytes = Vec::with_capacity(body.len() + 3);
            if format.bom {
                bytes.extend_from_slice(b"\xEF\xBB\xBF");
            }
            bytes.extend_from_slice(body.as_bytes());
            Some((bytes, false))
        }
        Encoding::Utf16LE | Encoding::Utf16BE => {
            let be = format.encoding == Encoding::Utf16BE;
            // UTF-16 files are always written with a BOM; without one they cannot be detected again.
            let mut bytes = Vec::new();
            append_utf16_bytes(&mut bytes, "\u{FEFF}", be);
            append_utf16_bytes(&mut bytes, &body, be);
            Some((bytes, false))
        }
        Encoding::Cp932 => legacy?.encode(format.encoding, &body),
    }
}

/// Display names for the status bar.
pub fn encoding_name(encoding: Encoding, bom: bool) -> &'static str {
    match encoding {
        Encoding::Utf8 => {
            if bom {
                "UTF-8 (BOM)"
            } else {
                "UTF-8"
            }
        }
        Encoding::Utf16LE => "UTF-16 LE",
        Encoding::Utf16BE => "UTF-16 BE",
        Encoding::Cp932 => "Shift_JIS",
    }
}

pub fn eol_name(eol: Eol) -> &'static str {
    match eol {
        Eol::CRLF => "CRLF",
        Eol::LF => "LF",
        Eol::CR => "CR",
    }
}
