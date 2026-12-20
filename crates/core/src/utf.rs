//! UTF-8 / UTF-16 helpers that do not depend on the OS.
//!
//! Rust strings are always valid UTF-8, so these helpers work on raw bytes where the
//! input may be malformed. Each invalid byte becomes one U+FFFD (the C++ version did
//! the same; `String::from_utf8_lossy` would merge some sequences).

const REPLACEMENT: u32 = 0xFFFD;

/// Decodes one code point starting at `s[i]`. Returns its length in bytes, or 0 when the sequence is invalid.
fn decode_utf8(s: &[u8], i: usize, cp: &mut u32) -> usize {
    let b0 = s[i];
    if b0 < 0x80 {
        *cp = b0 as u32;
        return 1;
    }
    let (len, min, init) = if b0 & 0xE0 == 0xC0 {
        (2, 0x80, (b0 & 0x1F) as u32)
    } else if b0 & 0xF0 == 0xE0 {
        (3, 0x800, (b0 & 0x0F) as u32)
    } else if b0 & 0xF8 == 0xF0 {
        (4, 0x10000, (b0 & 0x07) as u32)
    } else {
        return 0;
    };
    if i + len > s.len() {
        return 0;
    }
    let mut c = init;
    for k in 1..len {
        let b = s[i + k];
        if b & 0xC0 != 0x80 {
            return 0;
        }
        c = (c << 6) | (b & 0x3F) as u32;
    }
    if c < min || c > 0x10FFFF || (0xD800..=0xDFFF).contains(&c) {
        return 0;
    }
    *cp = c;
    len
}

/// True when `s` is well-formed UTF-8 (no overlong forms, surrogates or code points above U+10FFFF).
pub fn is_valid_utf8(s: &[u8]) -> bool {
    std::str::from_utf8(s).is_ok()
}

/// Number of well-formed multi-byte sequences and of invalid bytes in possibly malformed UTF-8.
pub fn utf8_counts(s: &[u8]) -> (usize, usize) {
    let (mut multibyte, mut invalid) = (0, 0);
    let mut i = 0;
    while i < s.len() {
        let mut cp = 0;
        match decode_utf8(s, i, &mut cp) {
            0 => {
                invalid += 1;
                i += 1;
            }
            n => {
                if n > 1 {
                    multibyte += 1;
                }
                i += n;
            }
        }
    }
    (multibyte, invalid)
}

/// Decodes possibly malformed UTF-8; each invalid byte becomes U+FFFD.
pub fn utf8_lossy(s: &[u8]) -> String {
    if let Ok(v) = std::str::from_utf8(s) {
        return v.to_owned();
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut i = 0;
    while i < s.len() {
        let mut cp = 0;
        let mut n = decode_utf8(s, i, &mut cp);
        if n == 0 {
            cp = REPLACEMENT;
            n = 1;
        }
        out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
        i += n;
    }
    out
}

/// Invalid input sequences are replaced with U+FFFD.
pub fn utf8_to_utf16(s: &[u8]) -> Vec<u16> {
    utf8_lossy(s).encode_utf16().collect()
}

/// Unpaired surrogates are replaced with U+FFFD.
pub fn utf16_to_utf8(s: &[u16]) -> String {
    char::decode_utf16(s.iter().copied())
        .map(|r| r.unwrap_or('\u{FFFD}'))
        .collect()
}
