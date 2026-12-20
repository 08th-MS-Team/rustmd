use rustmd_core::text_codec::*;

/// Stand-in for the Win32 code page conversion: knows exactly one CP932 string; anything else decodes like
/// MultiByteToWideChar without MB_ERR_INVALID_CHARS, every non-ASCII byte becoming U+30FB, and is damaged.
struct FakeLegacy;

impl LegacyCodec for FakeLegacy {
    fn decode(&self, _: Encoding, input: &[u8]) -> Option<(String, bool)> {
        if input == b"\x93\xFA\x96\x7B\r\n" {
            return Some(("日本\r\n".to_owned(), false));
        }
        let text = input
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { '\u{30FB}' })
            .collect();
        Some((text, input.iter().any(|&b| b >= 0x80)))
    }
    fn encode(&self, _: Encoding, input: &str) -> Option<(Vec<u8>, bool)> {
        let lossy = input.contains('\u{1F600}');
        let out = if input == "日本\r\n" {
            b"\x93\xFA\x96\x7B\r\n".to_vec()
        } else {
            b"?".to_vec()
        };
        Some((out, lossy))
    }
}

const DEFAULTS: TextFormat = TextFormat {
    encoding: Encoding::Utf8,
    bom: false,
    eol: Eol::CRLF,
    damaged: false,
};

fn tf(encoding: Encoding, bom: bool, eol: Eol) -> TextFormat {
    TextFormat {
        encoding,
        bom,
        eol,
        damaged: false,
    }
}

fn damaged(encoding: Encoding, bom: bool, eol: Eol) -> TextFormat {
    TextFormat {
        damaged: true,
        ..tf(encoding, bom, eol)
    }
}

#[test]
fn detect_encoding_cases() {
    assert_eq!(detect_encoding(b"plain"), (Encoding::Utf8, false, 0));
    assert_eq!(detect_encoding(b"\xEF\xBB\xBFx"), (Encoding::Utf8, true, 3));
    assert_eq!(
        detect_encoding(b"\xFF\xFEx\0"),
        (Encoding::Utf16LE, true, 2)
    );
    assert_eq!(
        detect_encoding(b"\xFE\xFF\0x"),
        (Encoding::Utf16BE, true, 2)
    );
    assert_eq!(
        detect_encoding(b"\x93\xFA\x96\x7B"),
        (Encoding::Cp932, false, 0)
    );
}

#[test]
fn eol_helpers() {
    assert_eq!(detect_eol("a\r\nb\r\nc\n", Eol::LF), Eol::CRLF);
    assert_eq!(detect_eol("a\nb\n", Eol::CRLF), Eol::LF);
    assert_eq!(detect_eol("a\rb", Eol::CRLF), Eol::CR);
    assert_eq!(detect_eol("no newline", Eol::LF), Eol::LF);
    assert_eq!(normalize_eol("a\r\nb\rc\nd\r"), "a\nb\nc\nd\n");
    assert_eq!(apply_eol("a\nb\n", Eol::CRLF), "a\r\nb\r\n");
    assert_eq!(apply_eol("a\nb", Eol::CR), "a\rb");
    assert_eq!(apply_eol("a\nb", Eol::LF), "a\nb");
}

fn round_trip(src: &[u8], text: &str, format: TextFormat) {
    let (t, f) = decode_text(src, None, &DEFAULTS).unwrap();
    assert_eq!(t, text);
    assert_eq!(f, format);
    let (bytes, _) = encode_text(&t, &f, None).unwrap();
    assert_eq!(bytes, src);
}

#[test]
fn utf8_with_bom_and_lf() {
    round_trip(
        "\u{FEFF}# 題\n本文\n".as_bytes(),
        "# 題\n本文\n",
        tf(Encoding::Utf8, true, Eol::LF),
    );
}

#[test]
fn utf8_without_bom_crlf() {
    round_trip(
        b"a\r\nb\r\n",
        "a\nb\n",
        tf(Encoding::Utf8, false, Eol::CRLF),
    );
}

#[test]
fn utf16_le() {
    // あ \n 😀
    round_trip(
        b"\xFF\xFE\x42\x30\x0A\x00\x3D\xD8\x00\xDE",
        "あ\n\u{1F600}",
        tf(Encoding::Utf16LE, true, Eol::LF),
    );
}

#[test]
fn utf16_be() {
    round_trip(
        b"\xFE\xFF\x30\x42\x00\x0D\x00\x0A",
        "あ\n",
        tf(Encoding::Utf16BE, true, Eol::CRLF),
    );
}

#[test]
fn cp932_goes_through_the_legacy_codec() {
    let legacy = FakeLegacy;
    let src: &[u8] = b"\x93\xFA\x96\x7B\r\n";
    assert!(decode_text(src, None, &DEFAULTS).is_none());
    let (text, f) = decode_text(src, Some(&legacy), &DEFAULTS).unwrap();
    assert_eq!(text, "日本\n");
    assert_eq!(f, tf(Encoding::Cp932, false, Eol::CRLF));
    let (bytes, lossy) = encode_text(&text, &f, Some(&legacy)).unwrap();
    assert_eq!(bytes, src);
    assert!(!lossy);
    let (_, lossy) = encode_text("\u{1F600}", &f, Some(&legacy)).unwrap();
    assert!(lossy);
    assert!(encode_text(&text, &f, None).is_none());
}

#[test]
fn utf8_with_a_broken_byte_stays_utf8_and_is_marked() {
    // Not valid UTF-8 nor valid CP932: read as UTF-8 (one replacement), not as CP932 (mojibake).
    let mut src = "# 見出し\r\n日本語の文章です。\r\n".as_bytes().to_vec();
    src.push(0xFF);
    let (text, f) = decode_text(&src, Some(&FakeLegacy), &DEFAULTS).unwrap();
    assert_eq!(text, "# 見出し\n日本語の文章です。\n\u{FFFD}");
    assert_eq!(f, damaged(Encoding::Utf8, false, Eol::CRLF));
}

#[test]
fn invalid_cp932_stays_cp932_and_is_marked() {
    // Shift_JIS lead bytes are UTF-8 continuation bytes: no UTF-8 sequence, so CP932 it is, marked damaged.
    let src: &[u8] = b"\x93\xFA\x96\x7B\xFF\r\n";
    let (_, f) = decode_text(src, Some(&FakeLegacy), &DEFAULTS).unwrap();
    assert_eq!(f, damaged(Encoding::Cp932, false, Eol::CRLF));
    // Latin-1 text too (no UTF-8 sequence either).
    let (_, f) = decode_text(b"caf\xE9\r\n", Some(&FakeLegacy), &DEFAULTS).unwrap();
    assert_eq!(f, damaged(Encoding::Cp932, false, Eol::CRLF));
}

#[test]
fn broken_utf8_and_utf16_after_a_bom_are_marked() {
    let (text, f) = decode_text(b"\xEF\xBB\xBFa\xFFb\n", None, &DEFAULTS).unwrap();
    assert_eq!(text, "a\u{FFFD}b\n");
    assert_eq!(f, damaged(Encoding::Utf8, true, Eol::LF));
    // Odd length, and an unpaired surrogate.
    let (_, f) = decode_text(b"\xFF\xFEa\0\n\0\x00", None, &DEFAULTS).unwrap();
    assert!(f.damaged);
    let (_, f) = decode_text(b"\xFF\xFE\x00\xD8a\0", None, &DEFAULTS).unwrap();
    assert!(f.damaged);
}

#[test]
fn chosen_encoding_marks_replaced_bytes_without_falling_back() {
    let src = "日本語\n".as_bytes();
    let (_, f) = decode_text_as(src, Encoding::Cp932, Some(&FakeLegacy), &DEFAULTS).unwrap();
    assert_eq!(f, damaged(Encoding::Cp932, false, Eol::LF));
    let (_, f) = decode_text_as(src, Encoding::Utf8, None, &DEFAULTS).unwrap();
    assert_eq!(f, tf(Encoding::Utf8, false, Eol::LF));
    let (_, f) = decode_text_as(b"\x93\xFA\n", Encoding::Utf8, None, &DEFAULTS).unwrap();
    assert!(f.damaged);
}

#[test]
fn empty_file_takes_the_defaults() {
    let defaults = tf(Encoding::Utf8, true, Eol::LF);
    let (text, f) = decode_text(b"", None, &defaults).unwrap();
    assert!(text.is_empty());
    assert_eq!(f, defaults);
}

#[test]
fn file_without_line_endings_uses_the_default_line_ending() {
    let (_, f) = decode_text(b"one line", None, &tf(Encoding::Utf8, false, Eol::LF)).unwrap();
    assert_eq!(f, tf(Encoding::Utf8, false, Eol::LF));
}

#[test]
fn names() {
    assert_eq!(encoding_name(Encoding::Utf8, true), "UTF-8 (BOM)");
    assert_eq!(encoding_name(Encoding::Cp932, false), "Shift_JIS");
    assert_eq!(eol_name(Eol::CRLF), "CRLF");
}
