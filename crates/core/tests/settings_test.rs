use rustmd_core::ini::IniFile;
use rustmd_core::settings::*;
use rustmd_core::text_codec::*;

fn tf(encoding: Encoding, bom: bool, eol: Eol) -> TextFormat {
    TextFormat {
        encoding,
        bom,
        eol,
        damaged: false,
    }
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-5
}

fn load(text: &str) -> Settings {
    load_settings(&IniFile::parse(text), None)
}

#[test]
fn defaults_when_the_file_is_empty() {
    let mut warnings = Vec::new();
    let s = load_settings(&IniFile::parse(""), Some(&mut warnings));
    assert!(warnings.is_empty());
    assert!(s.single_instance);
    assert_eq!(s.default_format, tf(Encoding::Utf8, false, Eol::CRLF));
    assert_eq!(s.view_mode, ViewMode::Split);
    assert_eq!(s.split_ratio, 0.5);
    assert_eq!(s.tab_size, 4);
    assert_eq!(s.window_width, 0);
}

#[test]
fn the_default_template_parses_without_warnings_and_matches_the_defaults() {
    let mut warnings = Vec::new();
    let s = load_settings(&IniFile::parse(default_ini_text()), Some(&mut warnings));
    assert!(warnings.is_empty(), "{warnings:?}");
    let d = Settings::default();
    assert_eq!(s.editor_font_family, d.editor_font_family);
    assert_eq!(s.preview_font_size, d.preview_font_size);
    assert_eq!(s.extensions, d.extensions);
    assert_eq!(s.preview_max_width, 900);
    assert_eq!(s.preview_max_chars, 2_000_000);
}

#[test]
fn values_are_read_and_invalid_ones_fall_back_with_a_warning() {
    let mut warnings = Vec::new();
    let s = load_settings(
        &IniFile::parse(
            "[General]\n\
             SingleInstance=0\n\
             DefaultEncoding=Shift_JIS\n\
             DefaultEol=lf\n\
             Extensions=md; *.TXT ;\n\
             [Window]\n\
             ViewMode=previewonly\n\
             SplitRatio=0.35\n\
             ShowToolbar=off\n\
             Width=1200\nHeight=800\nX=-8\nY=10\nMaximized=1\n\
             [Editor]\n\
             FontSize=abc\n\
             TabSize=99\n\
             LineHeight=1.25\n\
             WordWrap=maybe\n\
             [Preview]\n\
             MaxWidth=0\n\
             MaxChars=0\n\
             FontSize=18.5\n",
        ),
        Some(&mut warnings),
    );
    assert!(!s.single_instance);
    assert_eq!(s.default_format, tf(Encoding::Cp932, false, Eol::LF));
    assert_eq!(s.extensions, [".md", ".txt"]);
    assert_eq!(s.view_mode, ViewMode::PreviewOnly);
    assert!(approx(s.split_ratio, 0.35));
    assert!(!s.show_toolbar);
    assert_eq!(s.window_width, 1200);
    assert_eq!(s.window_x, -8);
    assert!(s.window_maximized);
    assert_eq!(s.editor_font_size, 14.0);
    assert_eq!(s.tab_size, 4);
    assert!(approx(s.editor_line_height, 1.25));
    assert!(s.word_wrap);
    assert_eq!(s.preview_max_width, 0);
    assert_eq!(s.preview_max_chars, 0);
    assert!(approx(s.preview_font_size, 18.5));
    assert_eq!(
        warnings,
        ["[Editor] FontSize", "[Editor] TabSize", "[Editor] WordWrap"]
    );
}

#[test]
fn store_view_state_writes_only_what_changed() {
    let mut ini = IniFile::parse(default_ini_text());
    let mut s = load_settings(&ini, None);
    s.window_width = 0;
    assert!(store_view_state(&mut ini, &s)); // adds Maximized
    assert!(!store_view_state(&mut ini, &s));
    s.view_mode = ViewMode::EditorOnly;
    s.split_ratio = 0.3333;
    (s.window_x, s.window_y, s.window_width, s.window_height) = (10, 20, 900, 700);
    s.sync_scroll = false;
    assert!(store_view_state(&mut ini, &s));
    let back = load(&ini.serialize());
    assert_eq!(back.view_mode, ViewMode::EditorOnly);
    assert!(approx(back.split_ratio, 0.333));
    assert_eq!(back.window_width, 900);
    assert!(!back.sync_scroll);
    // Comments of the template survive.
    assert!(ini
        .serialize()
        .contains("ViewMode=EditorOnly          ; Split / SplitVertical"));
}

#[test]
fn web_config_and_extension_helpers() {
    let s = Settings::default();
    let j = web_config(&s);
    assert_eq!(j["editor"]["tabSize"], 4);
    assert_eq!(j["preview"]["syncScroll"], true);
    assert_eq!(j["preview"]["maxChars"], 2_000_000);
    assert_eq!(j["view"]["mode"], "Split");
    assert!(has_document_extension(&s, "C:\\docs\\README.MD"));
    assert!(!has_document_extension(&s, "C:\\docs\\a.png"));
    assert!(has_image_extension("x.PNG"));
    assert!(!has_image_extension("x.md"));
}

#[test]
fn rustmd_ini_sample_in_the_repository_is_the_default_template() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rustmd.ini.sample");
    let content = std::fs::read_to_string(path).expect("rustmd.ini.sample");
    // Compared through the parser so line-ending conversion by git does not matter.
    assert_eq!(
        IniFile::parse(&content).serialize(),
        IniFile::parse(default_ini_text()).serialize()
    );
}

#[test]
fn export_settings() {
    assert_eq!(parse_margins("10"), Some([10.0; 4]));
    assert_eq!(parse_margins("10, 20"), Some([10.0, 20.0, 10.0, 20.0]));
    assert_eq!(parse_margins("1,2,3"), Some([1.0, 2.0, 3.0, 2.0]));
    assert_eq!(parse_margins("1,2,3,4.5").unwrap()[3], 4.5);
    for bad in ["", "a", "1,2,3,4,5", "-1", "101", "1,,2"] {
        assert_eq!(parse_margins(bad), None, "{bad}");
    }
    assert_eq!(paper_size_mm("a4"), Some((210.0, 297.0)));
    assert_eq!(paper_size_mm("A6"), None);

    let mut warnings = Vec::new();
    let s = load_settings(
        &IniFile::parse(
            "[Export]\nPaperSize=B5\nOrientation=Landscape\nMargin=12.5,10\n\
             HeaderFooter=0\nPrintTheme=current\nEmbedFonts=nope\n",
        ),
        Some(&mut warnings),
    );
    assert_eq!(warnings, ["[Export] EmbedFonts"]);
    let p = page_setup(&s.export_settings);
    assert_eq!(p.css_size, "257mm 182mm");
    assert_eq!(p.css_margin, "12.5mm 10mm 12.5mm 10mm");
    assert!(approx(p.width_inches, 257.0 / 25.4));
    assert!(approx(p.margin_inches[1], 10.0 / 25.4));
    assert!(!s.export_settings.header_footer);
    assert_eq!(s.export_settings.print_theme, "Current");
    assert!(s.export_settings.embed_fonts);
}

#[test]
fn number_formatting_for_the_ini() {
    assert_eq!(format_number(14.0), "14");
    assert_eq!(format_number(1.6), "1.6");
    assert_eq!(format_number(0.125), "0.125");
    assert_eq!(format_number(2.0004), "2");
    assert_eq!(format_number(-1.5), "-1.5");
    assert_eq!(margins_text(&[15.0, 12.5, 0.0, 100.0]), "15,12.5,0,100");
    assert_eq!(
        encoding_setting_name(&tf(Encoding::Utf8, true, Eol::LF)),
        "UTF-8-BOM"
    );
    assert_eq!(
        encoding_setting_name(&tf(Encoding::Cp932, false, Eol::LF)),
        "Shift_JIS"
    );
}

#[test]
fn store_settings_round_trip_keeps_comments() {
    let mut ini = IniFile::parse(default_ini_text());
    let mut s = load_settings(&ini, None);
    assert!(!store_settings(&mut ini, &s)); // the template already holds the defaults
    s.restore_session = false;
    s.auto_reload = false;
    s.default_format = tf(Encoding::Utf16LE, true, Eol::LF);
    s.editor_font_size = 15.5;
    s.editor_line_height = 1.75;
    s.word_wrap = false;
    s.preview_font_family = "Meiryo".into();
    s.preview_max_width = 0;
    s.export_settings.paper_size = "Letter".into();
    s.export_settings.landscape = true;
    s.export_settings.margin_mm[1] = 20.0;
    s.export_settings.print_theme = "Current".into();
    s.theme_name = "Sepia".into();
    assert!(store_settings(&mut ini, &s));
    let mut warnings = Vec::new();
    let r = load_settings(&ini, Some(&mut warnings));
    assert!(warnings.is_empty());
    assert!(!r.restore_session);
    assert!(!r.auto_reload);
    assert_eq!(r.default_format, s.default_format);
    assert_eq!(r.editor_font_size, 15.5);
    assert_eq!(r.editor_line_height, 1.75);
    assert!(!r.word_wrap);
    assert_eq!(r.preview_font_family, "Meiryo");
    assert_eq!(r.preview_max_width, 0);
    assert_eq!(r.export_settings.paper_size, "Letter");
    assert!(r.export_settings.landscape);
    assert_eq!(r.export_settings.margin_mm[1], 20.0);
    assert_eq!(r.export_settings.print_theme, "Current");
    assert_eq!(r.theme_name, "Sepia");
    assert!(ini.serialize().contains("AutoReload=0            ; 1:")); // comment kept
}

#[test]
fn zoom_steps() {
    assert_eq!(zoom_step(100, 1), 110);
    assert_eq!(zoom_step(100, -1), 90);
    assert_eq!(zoom_step(105, 1), 110);
    assert_eq!(zoom_step(105, -1), 100);
    assert_eq!(zoom_step(300, 1), 300);
    assert_eq!(zoom_step(50, -1), 50);
}

#[test]
fn view_state_includes_zoom_outline_level_and_editor_toggles() {
    let mut ini = IniFile::parse(default_ini_text());
    let mut s = load_settings(&ini, None);
    store_view_state(&mut ini, &s);
    assert!(!store_view_state(&mut ini, &s)); // nothing changes the second time
    s.editor_zoom = 125;
    s.preview_zoom = 90;
    s.outline_level = 3;
    s.show_whitespace = true;
    s.word_wrap = false;
    assert!(store_view_state(&mut ini, &s));
    let mut warnings = Vec::new();
    let r = load_settings(&ini, Some(&mut warnings));
    assert!(warnings.is_empty());
    assert_eq!(r.editor_zoom, 125);
    assert_eq!(r.preview_zoom, 90);
    assert_eq!(r.outline_level, 3);
    assert!(r.show_whitespace);
    assert!(!r.word_wrap);
    let config = web_config(&r);
    assert_eq!(config["view"]["zoom"]["editor"], 125);
    assert_eq!(config["editor"]["showWhitespace"], true);
}

/// 表示言語が en のとき英語にし、無効な値のときは警告して日本語のままにする
#[test]
fn language_setting() {
    assert_eq!(load("[General]\nLanguage=EN\n").language, "en");
    assert_eq!(load("").language, "ja");
    let mut warnings = Vec::new();
    let s = load_settings(
        &IniFile::parse("[General]\nLanguage=fr\n"),
        Some(&mut warnings),
    );
    assert_eq!(s.language, "ja");
    assert_eq!(warnings, ["[General] Language"]);
}

/// ViMode=1 のとき、ページに vim を有効にする設定を送る
#[test]
fn vi_mode_setting() {
    let s = load("[Editor]\nViMode=1\n");
    assert!(s.vi_mode);
    assert_eq!(web_config(&s)["editor"]["vim"], true);
    assert!(!load("").vi_mode);
}

/// FocusMode=1 のとき、ページに集中モードを有効にする設定を送り、書き戻しでも保つ
#[test]
fn focus_mode_setting() {
    let s = load("[Editor]\nFocusMode=1\n");
    assert!(s.focus_mode);
    assert_eq!(web_config(&s)["editor"]["focusMode"], true);
    let s = load("");
    assert!(!s.focus_mode);
    assert_eq!(web_config(&s)["editor"]["focusMode"], false);
}

/// HardwareAcceleration=0 のとき、GPU を使わない設定として読み込む
#[test]
fn hardware_acceleration_setting() {
    assert!(load("[General]\nHardwareAcceleration=1\n").hardware_acceleration);
    assert!(!load("[General]\nHardwareAcceleration=0\n").hardware_acceleration);
    assert!(!load("").hardware_acceleration);
}

#[test]
fn sidebar_view_round_trips_and_rejects_unknown_values() {
    let mut ini = IniFile::parse(default_ini_text());
    let mut s = load_settings(&ini, None);
    assert!(!s.sidebar_files);
    s.sidebar_files = true;
    assert!(store_view_state(&mut ini, &s));
    assert_eq!(ini.get("Window", "SidebarView").as_deref(), Some("Files"));
    assert!(load_settings(&ini, None).sidebar_files);

    let ini = IniFile::parse("[Window]\nSidebarView=files\n");
    assert!(load_settings(&ini, None).sidebar_files);
    let ini = IniFile::parse("[Window]\nSidebarView=Tree\n");
    let mut warnings = Vec::new();
    assert!(!load_settings(&ini, Some(&mut warnings)).sidebar_files);
    assert_eq!(warnings, vec!["[Window] SidebarView".to_owned()]);
}

/// 終了時の書き戻しは、起動中に外部で直した値を残す
#[test]
fn view_state_changes_leave_values_edited_in_the_file() {
    let before = load("[Editor]\nFontSize=14\nWordWrap=1\n[Recent]\nFile1=C:\\a.md\n");
    let mut now = before.clone();
    let edited = "[Editor]\nFontSize=22\nWordWrap=0 ; off\n[Recent]\nFile1=C:\\a.md\n";
    let mut disk = IniFile::parse(edited);
    // Nothing toggled in the app: WordWrap=0 is not turned back on, and no key is added.
    assert!(!store_view_state_changes(&mut disk, &before, &now));
    assert_eq!(disk.serialize(), edited.replace('\n', "\r\n"));

    now.line_numbers = !now.line_numbers;
    add_recent_file(&mut now.recent_files, "C:\\b.md");
    assert!(store_view_state_changes(&mut disk, &before, &now));
    let back = load(&disk.serialize());
    assert!(!back.word_wrap);
    assert_eq!(back.line_numbers, now.line_numbers);
    assert_eq!(back.recent_files, ["C:\\b.md", "C:\\a.md"]);
}

/// 最近使ったファイルは、別のウィンドウが書いた一覧と混ぜずに置き換える
#[test]
fn view_state_changes_replace_the_recent_list_as_a_whole() {
    let before = load("[Recent]\nFile1=a\nFile2=b\nFile3=c\n");
    let mut now = before.clone();
    add_recent_file(&mut now.recent_files, "b"); // b, a, c
    let mut disk = IniFile::parse("[Recent]\nFile1=d\nFile2=a\nFile3=b\nFile4=c\n");
    assert!(store_view_state_changes(&mut disk, &before, &now));
    assert_eq!(load(&disk.serialize()).recent_files, ["b", "a", "c"]);
}

#[test]
fn zoom_is_kept_within_the_levels() {
    assert_eq!(
        [0, 50, 110, 300, i64::MAX].map(clamp_zoom),
        [50, 50, 110, 300, 300]
    );
}
