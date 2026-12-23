//! Typed view of rustmd.ini (design doc ch.7). Invalid values fall back to defaults with a warning.

use serde_json::{json, Value};

use crate::ini::IniFile;
use crate::paste_image::{normalize_paste_folder, DEFAULT_PASTE_IMAGE_FOLDER};
use crate::text_codec::{Encoding, Eol, TextFormat};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ViewMode {
    #[default]
    Split,
    SplitVertical,
    EditorOnly,
    PreviewOnly,
}

/// [Export] (design doc 6.8).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportSettings {
    /// A3 / A4 / A5 / B4 / B5 (JIS) / Letter / Legal
    pub paper_size: String,
    pub landscape: bool,
    /// top, right, bottom, left
    pub margin_mm: [f64; 4],
    pub header_footer: bool,
    /// HTML export: images as data URLs.
    pub embed_images: bool,
    /// HTML export: KaTeX fonts as data URLs (else CDN).
    pub embed_fonts: bool,
    /// PDF / print colors: Light, or Current (the active theme).
    pub print_theme: String,
    /// Ask for these options on every export / print.
    pub show_dialog: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        ExportSettings {
            paper_size: "A4".into(),
            landscape: false,
            margin_mm: [15.0; 4],
            header_footer: true,
            embed_images: true,
            embed_fonts: true,
            print_theme: "Light".into(),
            show_dialog: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    // [General]
    pub single_instance: bool,
    /// true: WebView2 with GPU compositing (more memory); applied at the next start.
    pub hardware_acceleration: bool,
    /// UI language: "ja" (default) or "en"; applied at the next start.
    pub language: String,
    /// Reopen the tabs of the last session.
    pub restore_session: bool,
    /// Keep untitled tabs (and their text) in the session without asking.
    pub restore_untitled: bool,
    /// Reload unmodified documents changed on disk without asking.
    pub auto_reload: bool,
    /// Save modified documents that have a file every n seconds (0 = off).
    pub auto_save_seconds: i32,
    /// Keep the previous version as <name>.bak when saving.
    pub backup: bool,
    /// Write rustmd.log next to the session (design doc 11).
    pub log: bool,
    /// UTF-8 without BOM, CRLF.
    pub default_format: TextFormat,
    /// Lower case.
    pub extensions: Vec<String>,

    // [Window]
    pub view_mode: ViewMode,
    pub split_ratio: f64,
    pub show_toolbar: bool,
    pub show_statusbar: bool,
    pub show_sidebar: bool,
    /// px at 96 DPI.
    pub sidebar_width: i32,
    /// Saved placement; width <= 0 means "let the system decide".
    pub window_x: i32,
    pub window_y: i32,
    pub window_width: i32,
    pub window_height: i32,
    pub window_maximized: bool,
    /// Percent.
    pub editor_zoom: i32,
    /// Percent.
    pub preview_zoom: i32,
    /// Deepest heading level shown in the sidebar.
    pub outline_level: i32,
    /// The sidebar shows the files of the document's folder instead of the headings (`[Window] SidebarView`).
    pub sidebar_files: bool,

    // [Editor]
    pub editor_font_family: String,
    pub editor_font_size: f64,
    pub editor_line_height: f64,
    pub tab_size: i32,
    pub use_spaces: bool,
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub show_whitespace: bool,
    /// vi key bindings in the editor.
    pub vi_mode: bool,
    /// Focus mode: dims all but the block being edited and keeps the cursor line in the middle.
    pub focus_mode: bool,
    /// Folder for pasted images, relative to the document folder ('\\' separators, "" = the
    /// document folder itself). Validated by `normalize_paste_folder`.
    pub paste_image_folder: String,

    // [Preview]
    pub preview_font_family: String,
    pub preview_code_font_family: String,
    pub preview_font_size: f64,
    /// px, 0 = unlimited.
    pub preview_max_width: i32,
    pub sync_scroll: bool,
    /// Documents longer than this (UTF-16 code units) are not rendered in the preview; 0 = unlimited.
    pub preview_max_chars: i32,
    /// Path, relative to the exe folder allowed.
    pub custom_css: String,

    pub export_settings: ExportSettings,

    /// [Recent] File1..: most recent first (UTF-8 paths).
    pub recent_files: Vec<String>,

    // [Theme]
    /// Light / Dark / System / themes\<name>.ini
    pub theme_name: String,
    /// Color overrides in file order (validated when the theme is resolved).
    pub theme_overrides: Vec<(String, String)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            single_instance: true,
            hardware_acceleration: false,
            language: "ja".into(),
            restore_session: true,
            restore_untitled: true,
            auto_reload: true,
            auto_save_seconds: 0,
            backup: false,
            log: false,
            default_format: TextFormat::default(),
            extensions: [".md", ".markdown", ".mdown", ".mkd", ".txt"]
                .map(String::from)
                .to_vec(),
            view_mode: ViewMode::Split,
            split_ratio: 0.5,
            show_toolbar: true,
            show_statusbar: true,
            show_sidebar: true,
            sidebar_width: 220,
            window_x: 0,
            window_y: 0,
            window_width: 0,
            window_height: 0,
            window_maximized: false,
            editor_zoom: 100,
            preview_zoom: 100,
            outline_level: 6,
            sidebar_files: false,
            editor_font_family: "BIZ UDGothic, Consolas, monospace".into(),
            editor_font_size: 14.0,
            editor_line_height: 1.6,
            tab_size: 4,
            use_spaces: true,
            word_wrap: true,
            line_numbers: true,
            show_whitespace: false,
            vi_mode: false,
            focus_mode: false,
            paste_image_folder: DEFAULT_PASTE_IMAGE_FOLDER.into(),
            preview_font_family: "Yu Gothic UI, Segoe UI, sans-serif".into(),
            preview_code_font_family: "Consolas, monospace".into(),
            preview_font_size: 16.0,
            preview_max_width: 900,
            sync_scroll: true,
            preview_max_chars: 2_000_000,
            custom_css: String::new(),
            export_settings: ExportSettings::default(),
            recent_files: Vec::new(),
            theme_name: "System".into(),
            theme_overrides: Vec::new(),
        }
    }
}

pub const MAX_RECENT_FILES: usize = 10;

/// Zoom steps in percent (like a browser); `zoom_step` moves to the next / previous one from any value.
pub const ZOOM_STEPS: [i32; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

fn parse_number(s: &str) -> Option<f64> {
    // Plain decimal only (no exponent, no "inf"); values here are short.
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 32 {
        return None;
    }
    let mut i = 0;
    let mut negative = false;
    if b[0] == b'-' || b[0] == b'+' {
        negative = b[0] == b'-';
        i += 1;
    }
    // Digits are collected as an integer and divided once, so "1.75" parses to the nearest double.
    let mut mantissa: u64 = 0;
    let mut fraction_digits = 0;
    let (mut digits, mut fraction) = (false, false);
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            digits = true;
            if mantissa > 100_000_000_000_000_000 {
                return None;
            }
            mantissa = mantissa * 10 + (c - b'0') as u64;
            if fraction {
                fraction_digits += 1;
            }
        } else if c == b'.' && !fraction {
            fraction = true;
        } else {
            return None;
        }
        i += 1;
    }
    let mut value = mantissa as f64;
    if fraction_digits > 0 {
        value /= 10f64.powi(fraction_digits);
    }
    if !digits {
        return None;
    }
    Some(if negative { -value } else { value })
}

struct Reader<'a> {
    ini: &'a IniFile,
    warnings: Option<&'a mut Vec<String>>,
}

impl Reader<'_> {
    fn boolean(&mut self, section: &str, key: &str, out: &mut bool) {
        let Some(v) = self.raw(section, key) else {
            return;
        };
        match lower(&v).as_str() {
            "1" | "true" | "yes" | "on" => *out = true,
            "0" | "false" | "no" | "off" => *out = false,
            _ => self.warn(section, key),
        }
    }

    fn number(&mut self, section: &str, key: &str, out: &mut f64, min: f64, max: f64) {
        let Some(v) = self.raw(section, key) else {
            return;
        };
        match parse_number(&v) {
            Some(n) if n >= min && n <= max => *out = n,
            _ => self.warn(section, key),
        }
    }

    fn integer(&mut self, section: &str, key: &str, out: &mut i32, min: i32, max: i32) {
        let Some(v) = self.raw(section, key) else {
            return;
        };
        match parse_number(&v) {
            Some(n) if n >= min as f64 && n <= max as f64 && n.floor() == n => *out = n as i32,
            _ => self.warn(section, key),
        }
    }

    fn text(&mut self, section: &str, key: &str, out: &mut String) {
        if let Some(v) = self.raw(section, key) {
            *out = v;
        }
    }

    fn raw(&self, section: &str, key: &str) -> Option<String> {
        self.ini.get(section, key).filter(|v| !v.is_empty())
    }

    fn warn(&mut self, section: &str, key: &str) {
        if let Some(w) = self.warnings.as_deref_mut() {
            w.push(format!("[{section}] {key}"));
        }
    }
}

fn ends_with_no_case(path: &str, ext: &str) -> bool {
    path.len() >= ext.len()
        && path.as_bytes()[path.len() - ext.len()..].eq_ignore_ascii_case(ext.as_bytes())
}

fn format_ratio(v: f64) -> String {
    let milli = (v * 1000.0).round() as i64;
    let frac = milli % 1000;
    let mut s = format!(
        "{}.{}{}{}",
        milli / 1000,
        frac / 100,
        frac / 10 % 10,
        frac % 10
    );
    while s.ends_with('0') && s.as_bytes()[s.len() - 2] != b'.' {
        s.pop();
    }
    s
}

fn format_mm(v: f64) -> String {
    // One decimal at most, no trailing zeros ("15", "12.5").
    let tenths = (v * 10.0).round() as i64;
    let mut s = (tenths / 10).to_string();
    if tenths % 10 != 0 {
        s += &format!(".{}", (tenths % 10).abs());
    }
    s
}

/// Page width / height in millimetres for a paper name (case-insensitive), portrait.
pub fn paper_size_mm(name: &str) -> Option<(f64, f64)> {
    match lower(name).as_str() {
        "a3" => Some((297.0, 420.0)),
        "a4" => Some((210.0, 297.0)),
        "a5" => Some((148.0, 210.0)),
        "b4" => Some((257.0, 364.0)), // JIS
        "b5" => Some((182.0, 257.0)), // JIS
        "letter" => Some((215.9, 279.4)),
        "legal" => Some((215.9, 355.6)),
        _ => None,
    }
}

/// "15", "10,20", "10,20,30", "10,20,30,40" (mm, CSS order). None when malformed or out of 0..100.
pub fn parse_margins(text: &str) -> Option<[f64; 4]> {
    let mut values = Vec::new();
    for part in text.split(',') {
        let v = parse_number(part.trim_matches(|c| c == ' ' || c == '\t'))?;
        if !(0.0..=100.0).contains(&v) {
            return None;
        }
        values.push(v);
    }
    if values.len() > 4 {
        return None;
    }
    // CSS shorthand: 1 = all, 2 = vertical / horizontal, 3 = top / horizontal / bottom.
    let top = values[0];
    let right = values.get(1).copied().unwrap_or(top);
    let bottom = values.get(2).copied().unwrap_or(top);
    let left = values.get(3).copied().unwrap_or(right);
    Some([top, right, bottom, left])
}

/// "Split", "SplitVertical", "EditorOnly", "PreviewOnly"
pub fn view_mode_name(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Split => "Split",
        ViewMode::SplitVertical => "SplitVertical",
        ViewMode::EditorOnly => "EditorOnly",
        ViewMode::PreviewOnly => "PreviewOnly",
    }
}

/// Reads the known keys. Each rejected value adds "[Section] Key" to `warnings`.
pub fn load_settings(ini: &IniFile, warnings: Option<&mut Vec<String>>) -> Settings {
    let mut s = Settings::default();
    let mut r = Reader { ini, warnings };

    r.boolean("General", "SingleInstance", &mut s.single_instance);
    r.boolean(
        "General",
        "HardwareAcceleration",
        &mut s.hardware_acceleration,
    );
    if let Some(v) = r.raw("General", "Language") {
        let l = lower(&v);
        if l == "ja" || l == "en" {
            s.language = l;
        } else {
            r.warn("General", "Language");
        }
    }
    r.boolean("General", "RestoreSession", &mut s.restore_session);
    r.boolean("General", "RestoreUntitled", &mut s.restore_untitled);
    r.boolean("General", "AutoReload", &mut s.auto_reload);
    r.integer("General", "AutoSave", &mut s.auto_save_seconds, 0, 86400);
    if s.auto_save_seconds > 0 && s.auto_save_seconds < 5 {
        s.auto_save_seconds = 5;
    }
    r.boolean("General", "Backup", &mut s.backup);
    r.boolean("General", "Log", &mut s.log);
    if let Some(v) = r.raw("General", "DefaultEncoding") {
        let f = &mut s.default_format;
        match lower(&v).as_str() {
            "utf-8" | "utf8" => (f.encoding, f.bom) = (Encoding::Utf8, false),
            "utf-8-bom" | "utf8-bom" => (f.encoding, f.bom) = (Encoding::Utf8, true),
            "utf-16le" | "utf-16" => (f.encoding, f.bom) = (Encoding::Utf16LE, true),
            "shift_jis" | "shift-jis" | "sjis" | "cp932" => {
                (f.encoding, f.bom) = (Encoding::Cp932, false)
            }
            _ => r.warn("General", "DefaultEncoding"),
        }
    }
    if let Some(v) = r.raw("General", "DefaultEol") {
        match lower(&v).as_str() {
            "crlf" => s.default_format.eol = Eol::CRLF,
            "lf" => s.default_format.eol = Eol::LF,
            _ => r.warn("General", "DefaultEol"),
        }
    }
    if let Some(v) = r.raw("General", "Extensions") {
        let list: Vec<String> = v
            .split(';')
            .map(|e| lower(e).replace([' ', '*'], ""))
            .filter(|e| !e.is_empty())
            .map(|e| {
                if e.starts_with('.') {
                    e
                } else {
                    format!(".{e}")
                }
            })
            .collect();
        if list.is_empty() {
            r.warn("General", "Extensions");
        } else {
            s.extensions = list;
        }
    }

    if let Some(v) = r.raw("Window", "ViewMode") {
        match lower(&v).as_str() {
            "split" => s.view_mode = ViewMode::Split,
            "splitvertical" => s.view_mode = ViewMode::SplitVertical,
            "editoronly" => s.view_mode = ViewMode::EditorOnly,
            "previewonly" => s.view_mode = ViewMode::PreviewOnly,
            _ => r.warn("Window", "ViewMode"),
        }
    }
    r.number("Window", "SplitRatio", &mut s.split_ratio, 0.1, 0.9);
    r.boolean("Window", "ShowToolbar", &mut s.show_toolbar);
    r.boolean("Window", "ShowStatusbar", &mut s.show_statusbar);
    r.boolean("Window", "ShowSidebar", &mut s.show_sidebar);
    r.integer("Window", "SidebarWidth", &mut s.sidebar_width, 80, 2000);
    r.integer("Window", "X", &mut s.window_x, -100000, 100000);
    r.integer("Window", "Y", &mut s.window_y, -100000, 100000);
    r.integer("Window", "Width", &mut s.window_width, 0, 100000);
    r.integer("Window", "Height", &mut s.window_height, 0, 100000);
    r.boolean("Window", "Maximized", &mut s.window_maximized);
    let (zmin, zmax) = (ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
    r.integer("Window", "EditorZoom", &mut s.editor_zoom, zmin, zmax);
    r.integer("Window", "PreviewZoom", &mut s.preview_zoom, zmin, zmax);
    r.integer("Window", "OutlineLevel", &mut s.outline_level, 1, 6);
    if let Some(v) = r.raw("Window", "SidebarView") {
        match lower(&v).as_str() {
            "outline" => s.sidebar_files = false,
            "files" => s.sidebar_files = true,
            _ => r.warn("Window", "SidebarView"),
        }
    }

    r.text("Editor", "FontFamily", &mut s.editor_font_family);
    r.number("Editor", "FontSize", &mut s.editor_font_size, 6.0, 72.0);
    r.number("Editor", "LineHeight", &mut s.editor_line_height, 1.0, 3.0);
    r.integer("Editor", "TabSize", &mut s.tab_size, 1, 16);
    r.boolean("Editor", "UseSpaces", &mut s.use_spaces);
    r.boolean("Editor", "WordWrap", &mut s.word_wrap);
    r.boolean("Editor", "LineNumbers", &mut s.line_numbers);
    r.boolean("Editor", "ShowWhitespace", &mut s.show_whitespace);
    r.boolean("Editor", "ViMode", &mut s.vi_mode);
    r.boolean("Editor", "FocusMode", &mut s.focus_mode);
    if let Some(v) = r.raw("Editor", "PasteImageFolder") {
        match normalize_paste_folder(&v) {
            Some(folder) => s.paste_image_folder = folder,
            None => r.warn("Editor", "PasteImageFolder"),
        }
    }

    r.text("Preview", "FontFamily", &mut s.preview_font_family);
    r.text("Preview", "CodeFontFamily", &mut s.preview_code_font_family);
    r.number("Preview", "FontSize", &mut s.preview_font_size, 6.0, 72.0);
    r.integer("Preview", "MaxWidth", &mut s.preview_max_width, 0, 10000);
    r.boolean("Preview", "SyncScroll", &mut s.sync_scroll);
    r.integer(
        "Preview",
        "MaxChars",
        &mut s.preview_max_chars,
        0,
        2_000_000_000,
    );
    r.text("Preview", "CustomCss", &mut s.custom_css);

    let e = &mut s.export_settings;
    if let Some(v) = r.raw("Export", "PaperSize") {
        if paper_size_mm(&v).is_some() {
            e.paper_size = v;
        } else {
            r.warn("Export", "PaperSize");
        }
    }
    if let Some(v) = r.raw("Export", "Orientation") {
        let o = lower(&v);
        if o == "portrait" || o == "landscape" {
            e.landscape = o == "landscape";
        } else {
            r.warn("Export", "Orientation");
        }
    }
    if let Some(v) = r.raw("Export", "Margin") {
        match parse_margins(&v) {
            Some(m) => e.margin_mm = m,
            None => r.warn("Export", "Margin"),
        }
    }
    r.boolean("Export", "HeaderFooter", &mut e.header_footer);
    r.boolean("Export", "EmbedImages", &mut e.embed_images);
    r.boolean("Export", "EmbedFonts", &mut e.embed_fonts);
    r.boolean("Export", "ShowDialog", &mut e.show_dialog);
    if let Some(v) = r.raw("Export", "PrintTheme") {
        match lower(&v).as_str() {
            "light" => e.print_theme = "Light".into(),
            "current" => e.print_theme = "Current".into(),
            _ => r.warn("Export", "PrintTheme"),
        }
    }

    for i in 1..=MAX_RECENT_FILES {
        if let Some(v) = r.raw("Recent", &format!("File{i}")) {
            if s.recent_files.len() < MAX_RECENT_FILES {
                s.recent_files.push(v);
            }
        }
    }

    r.text("Theme", "Name", &mut s.theme_name);
    s.theme_overrides = ini
        .entries("Theme")
        .into_iter()
        .filter(|(k, _)| lower(k) != "name")
        .collect();
    s
}

fn flag(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

/// Stores the values the app changes itself (window placement, view state, recent files) into `ini`.
/// Returns true when anything changed.
pub fn store_view_state(ini: &mut IniFile, s: &Settings) -> bool {
    let mut changed = false;
    let mut put =
        |ini: &mut IniFile, key: &str, value: &str| changed |= ini.set("Window", key, value);
    put(ini, "ViewMode", view_mode_name(s.view_mode));
    put(ini, "SplitRatio", &format_ratio(s.split_ratio));
    put(ini, "ShowToolbar", flag(s.show_toolbar));
    put(ini, "ShowStatusbar", flag(s.show_statusbar));
    put(ini, "ShowSidebar", flag(s.show_sidebar));
    put(ini, "SidebarWidth", &s.sidebar_width.to_string());
    if s.window_width > 0 && s.window_height > 0 {
        put(ini, "X", &s.window_x.to_string());
        put(ini, "Y", &s.window_y.to_string());
        put(ini, "Width", &s.window_width.to_string());
        put(ini, "Height", &s.window_height.to_string());
    }
    put(ini, "Maximized", flag(s.window_maximized));
    put(ini, "EditorZoom", &s.editor_zoom.to_string());
    put(ini, "PreviewZoom", &s.preview_zoom.to_string());
    put(ini, "OutlineLevel", &s.outline_level.to_string());
    put(
        ini,
        "SidebarView",
        if s.sidebar_files { "Files" } else { "Outline" },
    );
    // Toggled from the View menu.
    changed |= ini.set("Editor", "WordWrap", flag(s.word_wrap));
    changed |= ini.set("Editor", "LineNumbers", flag(s.line_numbers));
    changed |= ini.set("Editor", "ShowWhitespace", flag(s.show_whitespace));
    changed |= ini.set("Editor", "ViMode", flag(s.vi_mode));
    changed |= ini.set("Editor", "FocusMode", flag(s.focus_mode));
    changed |= ini.set("Preview", "SyncScroll", flag(s.sync_scroll));
    changed |= ini.set("Theme", "Name", &s.theme_name);
    store_recent_files(ini, &s.recent_files) || changed
}

fn store_recent_files(ini: &mut IniFile, files: &[String]) -> bool {
    let mut changed = false;
    for i in 0..MAX_RECENT_FILES {
        let key = format!("File{}", i + 1);
        changed |= match files.get(i) {
            Some(path) => ini.set("Recent", &key, path),
            None => ini.remove("Recent", &key),
        };
    }
    changed
}

/// Like store_view_state, but only for what the app changed since the settings were `before`, so that values
/// edited in the file meanwhile stay (design doc 7.1). Returns true when anything changed.
pub fn store_view_state_changes(ini: &mut IniFile, before: &Settings, now: &Settings) -> bool {
    let (mut base, mut ours) = (IniFile::default(), IniFile::default());
    store_view_state(&mut base, before);
    store_view_state(&mut ours, now);
    let changed = ini.apply_changes(&base, &ours);
    // The list is one value: entries of two lists must not be mixed.
    let recent =
        before.recent_files != now.recent_files && store_recent_files(ini, &now.recent_files);
    changed || recent
}

/// A zoom percentage within the range of the zoom levels.
pub fn clamp_zoom(percent: i64) -> i32 {
    let (min, max) = (ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
    percent.clamp(min.into(), max.into()) as i32
}

pub fn zoom_step(percent: i32, direction: i32) -> i32 {
    if direction > 0 {
        return ZOOM_STEPS
            .iter()
            .copied()
            .find(|&z| z > percent)
            .unwrap_or(ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
    }
    ZOOM_STEPS
        .iter()
        .copied()
        .rfind(|&z| z < percent)
        .unwrap_or(ZOOM_STEPS[0])
}

/// Moves `path` to the front of the list (case-insensitive match), keeping at most MAX_RECENT_FILES entries.
pub fn add_recent_file(list: &mut Vec<String>, path: &str) {
    if path.is_empty() {
        return;
    }
    remove_recent_file(list, path);
    list.insert(0, path.to_owned());
    list.truncate(MAX_RECENT_FILES);
}

pub fn remove_recent_file(list: &mut Vec<String>, path: &str) {
    list.retain(|p| !p.eq_ignore_ascii_case(path));
}

/// Up to 3 decimals, no trailing zeros.
pub fn format_number(v: f64) -> String {
    let milli = (v * 1000.0).round() as i64;
    let mut s = format!("{}{}", if milli < 0 { "-" } else { "" }, milli.abs() / 1000);
    let frac = milli.abs() % 1000;
    if frac != 0 {
        let digits = format!("{frac:03}");
        s.push('.');
        s.push_str(digits.trim_end_matches('0'));
    }
    s
}

/// UTF-8 / UTF-8-BOM / UTF-16LE / Shift_JIS
pub fn encoding_setting_name(f: &TextFormat) -> &'static str {
    match f.encoding {
        Encoding::Utf8 => {
            if f.bom {
                "UTF-8-BOM"
            } else {
                "UTF-8"
            }
        }
        Encoding::Utf16LE => "UTF-16LE",
        Encoding::Cp932 => "Shift_JIS",
        Encoding::Utf16BE => "UTF-8",
    }
}

/// "15,15,15,15"
pub fn margins_text(m: &[f64; 4]) -> String {
    m.iter()
        .map(|&v| format_mm(v))
        .collect::<Vec<_>>()
        .join(",")
}

/// Writes every value the settings dialog edits ([General], [Editor], [Preview], [Export], [Theme] Name).
/// Existing entries keep their comments. Returns true when anything changed.
pub fn store_settings(ini: &mut IniFile, s: &Settings) -> bool {
    let mut changed = false;
    let mut put = |section: &str, key: &str, value: &str| changed |= ini.set(section, key, value);
    put("General", "SingleInstance", flag(s.single_instance));
    put(
        "General",
        "HardwareAcceleration",
        flag(s.hardware_acceleration),
    );
    put("General", "Language", &s.language);
    put("General", "RestoreSession", flag(s.restore_session));
    put("General", "RestoreUntitled", flag(s.restore_untitled));
    put("General", "AutoReload", flag(s.auto_reload));
    put("General", "AutoSave", &s.auto_save_seconds.to_string());
    put("General", "Backup", flag(s.backup));
    put("General", "Log", flag(s.log));
    put(
        "General",
        "DefaultEncoding",
        encoding_setting_name(&s.default_format),
    );
    put(
        "General",
        "DefaultEol",
        if s.default_format.eol == Eol::LF {
            "LF"
        } else {
            "CRLF"
        },
    );

    put("Editor", "FontFamily", &s.editor_font_family);
    put("Editor", "FontSize", &format_number(s.editor_font_size));
    put("Editor", "LineHeight", &format_number(s.editor_line_height));
    put("Editor", "TabSize", &s.tab_size.to_string());
    put("Editor", "UseSpaces", flag(s.use_spaces));
    put("Editor", "WordWrap", flag(s.word_wrap));
    put("Editor", "LineNumbers", flag(s.line_numbers));
    put("Editor", "ShowWhitespace", flag(s.show_whitespace));
    put("Editor", "ViMode", flag(s.vi_mode));
    put("Editor", "FocusMode", flag(s.focus_mode));

    put("Preview", "FontFamily", &s.preview_font_family);
    put("Preview", "CodeFontFamily", &s.preview_code_font_family);
    put("Preview", "FontSize", &format_number(s.preview_font_size));
    put("Preview", "MaxWidth", &s.preview_max_width.to_string());
    put("Preview", "SyncScroll", flag(s.sync_scroll));
    put("Preview", "MaxChars", &s.preview_max_chars.to_string());

    let e = &s.export_settings;
    put("Export", "PaperSize", &e.paper_size);
    put(
        "Export",
        "Orientation",
        if e.landscape { "Landscape" } else { "Portrait" },
    );
    put("Export", "Margin", &margins_text(&e.margin_mm));
    put("Export", "HeaderFooter", flag(e.header_footer));
    put("Export", "EmbedImages", flag(e.embed_images));
    put("Export", "EmbedFonts", flag(e.embed_fonts));
    put("Export", "PrintTheme", &e.print_theme);
    put("Export", "ShowDialog", flag(e.show_dialog));

    put("Theme", "Name", &s.theme_name);
    changed
}

/// Page geometry for printing / PDF: CSS values for @page and the same in inches for WebView2.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageSetup {
    /// "210mm 297mm"
    pub css_size: String,
    /// "15mm 15mm 15mm 15mm"
    pub css_margin: String,
    pub width_inches: f64,
    pub height_inches: f64,
    /// top, right, bottom, left
    pub margin_inches: [f64; 4],
}

pub fn page_setup(e: &ExportSettings) -> PageSetup {
    let (mut w, mut h) = paper_size_mm(&e.paper_size).unwrap_or((210.0, 297.0));
    if e.landscape {
        std::mem::swap(&mut w, &mut h);
    }
    let m = &e.margin_mm;
    PageSetup {
        css_size: format!("{}mm {}mm", format_mm(w), format_mm(h)),
        css_margin: format!(
            "{}mm {}mm {}mm {}mm",
            format_mm(m[0]),
            format_mm(m[1]),
            format_mm(m[2]),
            format_mm(m[3])
        ),
        width_inches: w / 25.4,
        height_inches: h / 25.4,
        margin_inches: m.map(|v| v / 25.4),
    }
}

/// Payload of the `config.apply` bridge message.
pub fn web_config(s: &Settings) -> Value {
    json!({
        "editor": {
            "fontFamily": s.editor_font_family,
            "fontSize": s.editor_font_size,
            "lineHeight": s.editor_line_height,
            "tabSize": s.tab_size,
            "useSpaces": s.use_spaces,
            "wordWrap": s.word_wrap,
            "lineNumbers": s.line_numbers,
            "showWhitespace": s.show_whitespace,
            "vim": s.vi_mode,
            "focusMode": s.focus_mode,
        },
        "preview": {
            "fontFamily": s.preview_font_family,
            "codeFontFamily": s.preview_code_font_family,
            "fontSize": s.preview_font_size,
            "maxWidth": s.preview_max_width,
            "syncScroll": s.sync_scroll,
            "maxChars": s.preview_max_chars,
        },
        "view": {
            "mode": view_mode_name(s.view_mode),
            "splitRatio": s.split_ratio,
            "zoom": {"editor": s.editor_zoom, "preview": s.preview_zoom},
        },
    })
}

/// True when `path` ends with one of the document extensions (case-insensitive).
pub fn has_document_extension(settings: &Settings, path: &str) -> bool {
    settings
        .extensions
        .iter()
        .any(|ext| ends_with_no_case(path, ext))
}

/// True when `path` ends with a common image extension (case-insensitive).
pub fn has_image_extension(path: &str) -> bool {
    [
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp", ".ico", ".avif",
    ]
    .iter()
    .any(|ext| ends_with_no_case(path, ext))
}

/// Commented template written when rustmd.ini does not exist yet.
pub fn default_ini_text() -> &'static str {
    concat!(
        "; rustmd 設定ファイル (UTF-8)\r\n",
        "; 値を変更したら「ツール > 設定の再読込」で反映できます。主な項目は「ツール > 設定」でも変更できます。\r\n",
        "\r\n",
        "[General]\r\n",
        "Language=ja             ; 表示言語 ja / en（次回の起動から反映）\r\n",
        "SingleInstance=1        ; 1: 起動済みのウィンドウのタブで開く\r\n",
        "HardwareAcceleration=0  ; 1: GPU を使う（メモリが約 5 割増える。次回の起動から反映）\r\n",
        "RestoreSession=1        ; 1: 前回開いていたタブを復元する\r\n",
        "RestoreUntitled=1       ; 1: 無題のタブも内容ごと復元する（終了時に保存を確認しない）\r\n",
        "AutoReload=1            ; 1: 外部で変更されたファイルを、未編集なら確認せずに再読込する\r\n",
        "AutoSave=0              ; 秒。保存済みのファイルの変更を自動で保存する（0 で無効、最短 5）\r\n",
        "Backup=0                ; 1: 保存のたびに直前の内容を <ファイル名>.bak に残す\r\n",
        "Log=0                   ; 1: エラーなどを rustmd.data\\rustmd.log に記録する\r\n",
        "DefaultEncoding=UTF-8   ; 新規文書: UTF-8 / UTF-8-BOM / UTF-16LE / Shift_JIS\r\n",
        "DefaultEol=CRLF         ; 新規文書: CRLF / LF\r\n",
        "Extensions=.md;.markdown;.mdown;.mkd;.txt\r\n",
        "\r\n",
        "[Window]\r\n",
        "ViewMode=Split          ; Split / SplitVertical / EditorOnly / PreviewOnly\r\n",
        "SplitRatio=0.5\r\n",
        "ShowToolbar=1\r\n",
        "ShowStatusbar=1\r\n",
        "ShowSidebar=1\r\n",
        "SidebarWidth=220\r\n",
        "OutlineLevel=6          ; サイドバーに表示する見出しの深さ（1〜6）\r\n",
        "SidebarView=Outline     ; サイドバーの内容: Outline（見出し）/ Files（文書のフォルダのファイル）\r\n",
        "EditorZoom=100          ; %。表示 > ズーム（Ctrl+Plus / Ctrl+- / Ctrl+0）で変わる\r\n",
        "PreviewZoom=100\r\n",
        "\r\n",
        "[Editor]\r\n",
        "FontFamily=BIZ UDGothic, Consolas, monospace\r\n",
        "FontSize=14\r\n",
        "LineHeight=1.6\r\n",
        "TabSize=4\r\n",
        "UseSpaces=1\r\n",
        "WordWrap=1\r\n",
        "LineNumbers=1\r\n",
        "ShowWhitespace=0        ; 1: 空白とタブを表示する\r\n",
        "ViMode=0                ; 1: vi のキー操作（表示 > vi モード）\r\n",
        "FocusMode=0             ; 1: 集中モード（表示 > 集中モード、F8）\r\n",
        "PasteImageFolder=images ; 貼り付けた画像の保存先。文書のフォルダからの相対パス（. で文書と同じフォルダ）\r\n",
        "\r\n",
        "[Preview]\r\n",
        "FontFamily=Yu Gothic UI, Segoe UI, sans-serif\r\n",
        "CodeFontFamily=Consolas, monospace\r\n",
        "FontSize=16\r\n",
        "MaxWidth=900            ; px。0 で無制限\r\n",
        "SyncScroll=1\r\n",
        "MaxChars=2000000        ; これより長い文書はプレビューしない（文字数）。0 で無制限\r\n",
        "CustomCss=              ; 追加の CSS ファイル（exe からの相対パス可）\r\n",
        "\r\n",
        "[Export]\r\n",
        "PaperSize=A4            ; PDF / 印刷: A3 / A4 / A5 / B4 / B5 / Letter / Legal\r\n",
        "Orientation=Portrait    ; Portrait / Landscape\r\n",
        "Margin=15,15,15,15      ; mm 上,右,下,左\r\n",
        "HeaderFooter=1          ; PDF のヘッダ（文書名）とフッタ（ページ番号）\r\n",
        "EmbedImages=1           ; HTML 書き出し: 画像を埋め込む（0 で相対パスのまま）\r\n",
        "EmbedFonts=1            ; HTML 書き出し: 数式フォントを埋め込む（0 で CDN 参照）\r\n",
        "PrintTheme=Light        ; PDF / 印刷の配色: Light / Current（表示中のテーマ）\r\n",
        "ShowDialog=1            ; 1: 書き出し・印刷のたびに上の項目を確認する画面を出す\r\n",
        "\r\n",
        "[Theme]\r\n",
        "Name=System             ; Light / Dark / System / themes フォルダの *.ini のファイル名\r\n",
        "; 色の個別指定（#RRGGBB）。例:\r\n",
        "; EditorBackground=#1E1E1E\r\n",
        "; Accent=#0078D4\r\n",
        "\r\n",
        "[Keys]\r\n",
        "; コマンド名=キー（複数は | 区切り、空で無効化）。例:\r\n",
        "; FileSave=Ctrl+S\r\n",
        "; Bold=Ctrl+B\r\n",
        "; 記号のキーは US 配列での名前（Plus - , . / ; ` [ \\ ] '）。JIS 配列では @ : ^ とも書ける（` ; ' と同じキー）。\r\n",
        "; JIS 配列の ; のキーは Plus。テンキーは Num0〜Num9 NumPlus NumMinus NumMultiply NumDivide NumDecimal。\r\n",
    )
}
