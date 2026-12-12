use rustmd_core::ini::IniFile;
use rustmd_core::paste_image::*;
use rustmd_core::path_util::markdown_link_for;
use rustmd_core::settings::load_settings;

#[test]
fn folder_setting_is_relative_to_the_document() {
    assert_eq!(normalize_paste_folder("images").as_deref(), Some("images"));
    assert_eq!(
        normalize_paste_folder("assets/img/").as_deref(),
        Some("assets\\img")
    );
    assert_eq!(normalize_paste_folder(".\\pics").as_deref(), Some("pics"));
    assert_eq!(normalize_paste_folder(".").as_deref(), Some(""));
    assert_eq!(normalize_paste_folder(" 画像 ").as_deref(), Some("画像"));
    for bad in [
        "..",
        "../images",
        "a\\..\\b",
        "C:\\images",
        "\\images",
        "/images",
        "img:x",
        "a?b",
        "img.",
    ] {
        assert_eq!(normalize_paste_folder(bad), None, "{bad}");
    }
}

#[test]
fn folder_setting_is_read_from_the_ini() {
    let mut warnings = Vec::new();
    let s = load_settings(
        &IniFile::parse("[Editor]\r\nPasteImageFolder=assets/png\r\n"),
        Some(&mut warnings),
    );
    assert_eq!(s.paste_image_folder, "assets\\png");
    assert!(warnings.is_empty());

    let s = load_settings(&IniFile::parse("[Editor]\r\nPasteImageFolder=.\r\n"), None);
    assert_eq!(s.paste_image_folder, "");

    let s = load_settings(
        &IniFile::parse("[Editor]\r\nPasteImageFolder=..\\x\r\n"),
        Some(&mut warnings),
    );
    assert_eq!(s.paste_image_folder, DEFAULT_PASTE_IMAGE_FOLDER);
    assert_eq!(warnings, ["[Editor] PasteImageFolder"]);

    let s = load_settings(&IniFile::parse(""), None);
    assert_eq!(s.paste_image_folder, "images");
}

#[test]
fn directory_and_link() {
    let dir = paste_image_directory("C:\\notes", "images");
    assert_eq!(dir, "C:\\notes\\images");
    assert_eq!(paste_image_directory("C:\\notes", ""), "C:\\notes");
    let name = paste_image_file_name(
        Stamp {
            year: 2026,
            month: 12,
            day: 3,
            hour: 9,
            minute: 5,
            second: 7,
        },
        "png",
        1,
    );
    assert_eq!(name, "image-20261203-090507.png");
    assert_eq!(
        markdown_link_for("C:\\notes", &format!("{dir}\\{name}"), true),
        "![](images/image-20261203-090507.png)"
    );
}

#[test]
fn extension_comes_from_the_bytes() {
    assert_eq!(image_extension(b"\x89PNG\r\n\x1a\n...."), Some("png"));
    assert_eq!(image_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
    assert_eq!(image_extension(b"GIF89a..."), Some("gif"));
    assert_eq!(image_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
    assert_eq!(
        image_extension(&[b"BM".as_slice(), &[0; 30]].concat()),
        Some("bmp")
    );
    assert_eq!(image_extension(b"<svg xmlns=..."), None);
    assert_eq!(image_extension(b""), None);
}

#[test]
fn base64_round_trips() {
    assert_eq!(decode_base64("").unwrap(), b"");
    assert_eq!(decode_base64("Zg==").unwrap(), b"f");
    assert_eq!(decode_base64("Zm8=").unwrap(), b"fo");
    assert_eq!(decode_base64("Zm9v").unwrap(), b"foo");
    assert_eq!(decode_base64("Zm9vYg").unwrap(), b"foob");
    assert_eq!(decode_base64("iVBORw0KGgo=").unwrap(), b"\x89PNG\r\n\x1a\n");
    assert_eq!(decode_base64("+/+/").unwrap(), [0xFB, 0xFF, 0xBF]);
    for bad in ["Z", "Zm9v!", "Zg===", "Zm 9v", "data:image/png;base64,AAAA"] {
        assert!(decode_base64(bad).is_none(), "{bad}");
    }
}
