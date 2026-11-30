use rustmd_core::utf::*;

#[test]
fn valid_utf8() {
    assert!(is_valid_utf8(b""));
    assert!(is_valid_utf8(b"ascii"));
    assert!(is_valid_utf8("日本語 \u{1F600}".as_bytes()));
    assert!(!is_valid_utf8(b"\x93\xFA\x96\x7B")); // "日本" in CP932
    assert!(!is_valid_utf8(b"\xC0\xAF")); // overlong
    assert!(!is_valid_utf8(b"\xED\xA0\x80")); // surrogate
    assert!(!is_valid_utf8(b"\xF4\x90\x80\x80")); // > U+10FFFF
    assert!(!is_valid_utf8(b"\xE3\x81")); // truncated
    assert!(!is_valid_utf8(b"\x80")); // lone continuation
}

#[test]
fn utf8_utf16_round_trip() {
    let s = "aé日\u{1F600}z";
    let w = utf8_to_utf16(s.as_bytes());
    assert_eq!(w, "aé日\u{1F600}z".encode_utf16().collect::<Vec<_>>());
    assert_eq!(utf16_to_utf8(&w), s);
}

#[test]
fn invalid_sequences_become_replacement_characters() {
    assert_eq!(
        utf8_to_utf16(b"a\xFFz"),
        "a\u{FFFD}z".encode_utf16().collect::<Vec<_>>()
    );
    assert_eq!(
        utf16_to_utf8(&[b'a' as u16, 0xD800, b'z' as u16]),
        "a\u{FFFD}z"
    );
    assert_eq!(utf16_to_utf8(&[0xDC00]), "\u{FFFD}");
    // One U+FFFD per invalid byte, as in the C++ version.
    assert_eq!(utf8_lossy(b"\xE3\x81"), "\u{FFFD}\u{FFFD}");
}
