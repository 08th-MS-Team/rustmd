//! Shortcut definitions: key text parsing ("Ctrl+Shift+S") and the command <-> key table (design doc ch.8).

use crate::command_ids::*;

/// A key with modifiers. `vk` is a Windows virtual-key code (the values are part of the keyboard ABI,
/// so they are spelled out here without the Windows headers).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct KeyChord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub vk: u32,
}

impl KeyChord {
    pub const fn new(ctrl: bool, shift: bool, alt: bool, vk: u32) -> KeyChord {
        KeyChord {
            ctrl,
            shift,
            alt,
            vk,
        }
    }
}

struct NamedKey {
    name: &'static str, // lower case
    vk: u32,
    display: &'static str,
}

const fn nk(name: &'static str, vk: u32, display: &'static str) -> NamedKey {
    NamedKey { name, vk, display }
}

const NAMED_KEYS: &[NamedKey] = &[
    nk("tab", 0x09, "Tab"),
    nk("enter", 0x0D, "Enter"),
    nk("esc", 0x1B, "Esc"),
    nk("escape", 0x1B, "Esc"),
    nk("space", 0x20, "Space"),
    nk("pageup", 0x21, "PageUp"),
    nk("pagedown", 0x22, "PageDown"),
    nk("end", 0x23, "End"),
    nk("home", 0x24, "Home"),
    nk("left", 0x25, "Left"),
    nk("up", 0x26, "Up"),
    nk("right", 0x27, "Right"),
    nk("down", 0x28, "Down"),
    nk("insert", 0x2D, "Insert"),
    nk("delete", 0x2E, "Delete"),
    nk("backspace", 0x08, "Backspace"),
    nk("plus", 0xBB, "+"),
    nk("+", 0xBB, "+"),
    nk("=", 0xBB, "+"),
    nk("minus", 0xBD, "-"),
    nk("-", 0xBD, "-"),
    nk(",", 0xBC, ","),
    nk(".", 0xBE, "."),
    nk("/", 0xBF, "/"),
    nk(";", 0xBA, ";"),
    nk("`", 0xC0, "`"),
    nk("[", 0xDB, "["),
    nk("\\", 0xDC, "\\"),
    nk("]", 0xDD, "]"),
    nk("'", 0xDE, "'"),
    // What a Japanese (JIS) keyboard has printed on three of the keys above.
    nk(":", 0xBA, ":"),
    nk("@", 0xC0, "@"),
    nk("^", 0xDE, "^"),
    nk("num0", 0x60, "Num0"),
    nk("num1", 0x61, "Num1"),
    nk("num2", 0x62, "Num2"),
    nk("num3", 0x63, "Num3"),
    nk("num4", 0x64, "Num4"),
    nk("num5", 0x65, "Num5"),
    nk("num6", 0x66, "Num6"),
    nk("num7", 0x67, "Num7"),
    nk("num8", 0x68, "Num8"),
    nk("num9", 0x69, "Num9"),
    nk("nummultiply", 0x6A, "NumMultiply"),
    nk("numplus", 0x6B, "NumPlus"),
    nk("numminus", 0x6D, "NumMinus"),
    nk("numdecimal", 0x6E, "NumDecimal"),
    nk("numdivide", 0x6F, "NumDivide"),
];

/// Character a symbol key types without Shift on the user's keyboard, or None when unknown.
pub type KeyLabel = fn(vk: u32) -> Option<char>;

/// Keys whose character depends on the keyboard layout (VK_OEM_1 .. VK_OEM_102).
fn is_symbol_key(vk: u32) -> bool {
    matches!(vk, 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

fn trim(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

fn parse_key_name(raw: &str) -> Option<u32> {
    let key = raw.to_ascii_lowercase();
    let b = key.as_bytes();
    if b.len() == 1 {
        let c = b[0];
        if c.is_ascii_lowercase() {
            return Some((c - b'a' + b'A') as u32);
        }
        if c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if (2..=3).contains(&b.len()) && b[0] == b'f' && b[1..].iter().all(u8::is_ascii_digit) {
        let n: u32 = key[1..].parse().ok()?;
        return if (1..=24).contains(&n) {
            Some(0x70 + n - 1)
        } else {
            None
        };
    }
    NAMED_KEYS.iter().find(|k| k.name == key).map(|k| k.vk)
}

fn key_display(vk: u32) -> String {
    if (b'A' as u32..=b'Z' as u32).contains(&vk) || (b'0' as u32..=b'9' as u32).contains(&vk) {
        return char::from_u32(vk).unwrap().to_string();
    }
    if (0x70..=0x87).contains(&vk) {
        return format!("F{}", vk - 0x70 + 1);
    }
    NAMED_KEYS
        .iter()
        .find(|k| k.vk == vk)
        .map(|k| k.display.to_owned())
        .unwrap_or_else(|| "?".to_owned())
}

/// Parses one key such as "Ctrl+Shift+S", "F3", "Ctrl+`", "Ctrl++", "Alt+1", "Ctrl+Tab". Case-insensitive.
pub fn parse_key_chord(text: &str) -> Option<KeyChord> {
    let mut text = trim(text);
    if text.is_empty() {
        return None;
    }
    let mut chord = KeyChord::default();
    // The key itself may be "+", so modifiers are consumed from the front while a '+' follows them.
    while let Some(plus) = text.find('+') {
        if plus == 0 || plus + 1 >= text.len() {
            break;
        }
        match trim(&text[..plus]).to_ascii_lowercase().as_str() {
            "ctrl" | "control" => chord.ctrl = true,
            "shift" => chord.shift = true,
            "alt" => chord.alt = true,
            _ => return None,
        }
        text = trim(&text[plus + 1..]);
    }
    chord.vk = parse_key_name(text)?;
    Some(chord)
}

/// Canonical text ("Ctrl+Shift+S"), as `[Keys]` takes it.
pub fn format_key_chord(chord: &KeyChord) -> String {
    modifiers_text(chord) + &key_display(chord.vk)
}

fn modifiers_text(chord: &KeyChord) -> String {
    let mut out = String::new();
    if chord.ctrl {
        out.push_str("Ctrl+");
    }
    if chord.alt {
        out.push_str("Alt+");
    }
    if chord.shift {
        out.push_str("Shift+");
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommandTarget {
    /// Handled by the Rust side.
    Native,
    /// Forwarded to the web side as `editor.command`.
    Editor,
}

#[derive(Debug)]
pub struct CommandInfo {
    pub id: i32,
    /// Name used in [Keys] and in `editor.command`.
    pub name: &'static str,
    /// '|' separated, may be empty.
    pub default_keys: &'static str,
    pub target: CommandTarget,
}

const fn ci(
    id: i32,
    name: &'static str,
    default_keys: &'static str,
    target: CommandTarget,
) -> CommandInfo {
    CommandInfo {
        id,
        name,
        default_keys,
        target,
    }
}

use CommandTarget as T;
#[allow(clippy::identity_op)]
static COMMANDS: &[CommandInfo] = &[
    ci(CMD_FILE_NEW, "FileNew", "Ctrl+N", T::Native),
    ci(CMD_FILE_OPEN, "FileOpen", "Ctrl+O", T::Native),
    ci(CMD_FILE_SAVE, "FileSave", "Ctrl+S", T::Native),
    ci(CMD_FILE_SAVE_AS, "FileSaveAs", "Ctrl+Shift+S", T::Native),
    ci(CMD_FILE_SAVE_ALL, "FileSaveAll", "Ctrl+Alt+S", T::Native),
    ci(CMD_TAB_CLOSE, "TabClose", "Ctrl+W|Ctrl+F4", T::Native),
    ci(CMD_TAB_REOPEN, "TabReopen", "Ctrl+Shift+T", T::Native),
    ci(CMD_FILE_RELOAD, "FileReload", "", T::Native),
    ci(CMD_REOPEN_UTF8, "ReopenUtf8", "", T::Native),
    ci(CMD_REOPEN_UTF16LE, "ReopenUtf16LE", "", T::Native),
    ci(CMD_REOPEN_UTF16BE, "ReopenUtf16BE", "", T::Native),
    ci(CMD_REOPEN_SJIS, "ReopenShiftJis", "", T::Native),
    ci(CMD_FILE_EXIT, "FileExit", "", T::Native),
    ci(CMD_EXPORT_HTML, "ExportHtml", "", T::Native),
    ci(CMD_EXPORT_PDF, "ExportPdf", "Ctrl+Shift+E", T::Native),
    ci(CMD_PRINT_PREVIEW, "PrintPreview", "", T::Native),
    ci(CMD_PRINT, "Print", "Ctrl+P", T::Native),
    ci(CMD_TAB_NEXT, "TabNext", "Ctrl+Tab", T::Native),
    ci(CMD_TAB_PREV, "TabPrev", "Ctrl+Shift+Tab", T::Native),
    ci(CMD_TAB_1 + 0, "Tab1", "Alt+1", T::Native),
    ci(CMD_TAB_1 + 1, "Tab2", "Alt+2", T::Native),
    ci(CMD_TAB_1 + 2, "Tab3", "Alt+3", T::Native),
    ci(CMD_TAB_1 + 3, "Tab4", "Alt+4", T::Native),
    ci(CMD_TAB_1 + 4, "Tab5", "Alt+5", T::Native),
    ci(CMD_TAB_1 + 5, "Tab6", "Alt+6", T::Native),
    ci(CMD_TAB_1 + 6, "Tab7", "Alt+7", T::Native),
    ci(CMD_TAB_1 + 7, "Tab8", "Alt+8", T::Native),
    ci(CMD_TAB_1 + 8, "Tab9", "Alt+9", T::Native),
    // Undo / redo / find / select-all keys are handled by the editor itself; no native accelerator by default.
    ci(CMD_EDIT_UNDO, "Undo", "", T::Editor),
    ci(CMD_EDIT_REDO, "Redo", "", T::Editor),
    ci(CMD_EDIT_FIND, "Find", "", T::Editor),
    ci(CMD_EDIT_REPLACE, "Replace", "Ctrl+H", T::Editor),
    ci(CMD_EDIT_SELECT_ALL, "SelectAll", "", T::Editor),
    ci(CMD_COPY_HTML, "CopyAsHtml", "", T::Native),
    ci(CMD_BOLD, "Bold", "Ctrl+B", T::Editor),
    ci(CMD_ITALIC, "Italic", "Ctrl+I", T::Editor),
    ci(
        CMD_STRIKETHROUGH,
        "Strikethrough",
        "Ctrl+Shift+X",
        T::Editor,
    ),
    // On a JIS keyboard ` is Shift+@ (the same key), so what is typed as Ctrl+` has Shift.
    ci(
        CMD_INLINE_CODE,
        "InlineCode",
        "Ctrl+`|Ctrl+Shift+`",
        T::Editor,
    ),
    ci(CMD_HEADING_1 + 0, "Heading1", "Ctrl+Alt+1", T::Editor),
    ci(CMD_HEADING_1 + 1, "Heading2", "Ctrl+Alt+2", T::Editor),
    ci(CMD_HEADING_1 + 2, "Heading3", "Ctrl+Alt+3", T::Editor),
    ci(CMD_HEADING_1 + 3, "Heading4", "Ctrl+Alt+4", T::Editor),
    ci(CMD_HEADING_1 + 4, "Heading5", "Ctrl+Alt+5", T::Editor),
    ci(CMD_HEADING_1 + 5, "Heading6", "Ctrl+Alt+6", T::Editor),
    ci(CMD_LINK, "Link", "Ctrl+K", T::Editor),
    ci(CMD_IMAGE, "Image", "Ctrl+Shift+I", T::Editor),
    ci(CMD_BULLET_LIST, "BulletList", "", T::Editor),
    ci(CMD_NUMBERED_LIST, "NumberedList", "", T::Editor),
    ci(CMD_TASK_LIST, "TaskList", "", T::Editor),
    ci(CMD_QUOTE, "Quote", "", T::Editor),
    ci(CMD_CODE_BLOCK, "CodeBlock", "", T::Editor),
    ci(CMD_HORIZONTAL_RULE, "HorizontalRule", "", T::Editor),
    ci(CMD_TABLE, "Table", "", T::Editor),
    ci(CMD_MATH_BLOCK, "MathBlock", "", T::Editor),
    ci(CMD_MERMAID, "Mermaid", "", T::Editor),
    ci(CMD_INSERT_DATE, "InsertDate", "", T::Editor),
    ci(CMD_VIEW_SPLIT, "ViewSplit", "Ctrl+1", T::Native),
    ci(
        CMD_VIEW_SPLIT_VERTICAL,
        "ViewSplitVertical",
        "Ctrl+2",
        T::Native,
    ),
    ci(CMD_VIEW_EDITOR_ONLY, "ViewEditorOnly", "Ctrl+3", T::Native),
    ci(
        CMD_VIEW_PREVIEW_ONLY,
        "ViewPreviewOnly",
        "Ctrl+4",
        T::Native,
    ),
    ci(CMD_TOGGLE_TOOLBAR, "ToggleToolbar", "", T::Native),
    ci(CMD_TOGGLE_STATUSBAR, "ToggleStatusbar", "", T::Native),
    ci(
        CMD_TOGGLE_SYNC_SCROLL,
        "ToggleSyncScroll",
        "Ctrl+Shift+Y",
        T::Native,
    ),
    ci(
        CMD_TOGGLE_SIDEBAR,
        "ToggleSidebar",
        "Ctrl+Shift+B",
        T::Native,
    ),
    ci(CMD_SIDEBAR_FILES, "SidebarFiles", "Ctrl+Shift+F", T::Native),
    ci(CMD_THEME_LIGHT, "ThemeLight", "", T::Native),
    ci(CMD_THEME_DARK, "ThemeDark", "", T::Native),
    ci(CMD_THEME_SYSTEM, "ThemeSystem", "", T::Native),
    // Zoom acts on the editor or the preview, whichever was used last (decided by the page).
    // `+` itself needs Shift on most keyboards.
    ci(
        CMD_ZOOM_IN,
        "ZoomIn",
        "Ctrl+Plus|Ctrl+Shift+Plus|Ctrl+NumPlus",
        T::Editor,
    ),
    ci(CMD_ZOOM_OUT, "ZoomOut", "Ctrl+-|Ctrl+NumMinus", T::Editor),
    ci(CMD_ZOOM_RESET, "ZoomReset", "Ctrl+0|Ctrl+Num0", T::Editor),
    ci(CMD_TOGGLE_WORD_WRAP, "ToggleWordWrap", "Alt+Z", T::Native),
    ci(CMD_TOGGLE_LINE_NUMBERS, "ToggleLineNumbers", "", T::Native),
    ci(CMD_TOGGLE_WHITESPACE, "ToggleWhitespace", "", T::Native),
    ci(CMD_TOGGLE_VIM, "ToggleViMode", "", T::Native),
    ci(CMD_TOGGLE_FULL_SCREEN, "ToggleFullScreen", "F11", T::Native),
    ci(CMD_TOGGLE_FOCUS_MODE, "ToggleFocusMode", "F8", T::Native),
    ci(CMD_OPEN_SETTINGS_FILE, "OpenSettingsFile", "", T::Native),
    ci(CMD_RELOAD_SETTINGS, "ReloadSettings", "", T::Native),
    ci(CMD_SETTINGS, "Settings", "Ctrl+,", T::Native),
    ci(
        CMD_COMMAND_PALETTE,
        "CommandPalette",
        "Ctrl+Shift+P",
        T::Native,
    ),
    ci(CMD_ASSOC_REGISTER, "AssociationRegister", "", T::Native),
    ci(CMD_ASSOC_UNREGISTER, "AssociationUnregister", "", T::Native),
    ci(CMD_HELP_SHORTCUTS, "HelpShortcuts", "", T::Native),
    ci(CMD_HELP_ABOUT, "HelpAbout", "", T::Native),
];

/// Commands that change the text at the editor's cursor (or search and replace there). They do nothing while the
/// view shows only the preview (design doc 6.10); the page has the same rule (`runsIn` in view-mode.ts).
pub fn needs_visible_editor(id: i32) -> bool {
    find_command(id).is_some_and(|c| c.target == CommandTarget::Editor)
        && !matches!(
            id,
            CMD_EDIT_UNDO
                | CMD_EDIT_REDO
                | CMD_EDIT_FIND
                | CMD_EDIT_SELECT_ALL
                | CMD_ZOOM_IN
                | CMD_ZOOM_OUT
                | CMD_ZOOM_RESET
        )
}

/// Keys the editor (CodeMirror) handles by itself for a command that has no native key by default
/// ('|' separated, display only). They keep working when `[Keys]` adds a native key.
pub fn editor_builtin_keys(id: i32) -> &'static str {
    match id {
        CMD_EDIT_UNDO => "Ctrl+Z",
        CMD_EDIT_REDO => "Ctrl+Y|Ctrl+Shift+Z",
        CMD_EDIT_FIND => "Ctrl+F",
        CMD_EDIT_SELECT_ALL => "Ctrl+A",
        _ => "",
    }
}

pub fn all_commands() -> &'static [CommandInfo] {
    COMMANDS
}

pub fn find_command(id: i32) -> Option<&'static CommandInfo> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// Case-insensitive.
pub fn find_command_by_name(name: &str) -> Option<&'static CommandInfo> {
    COMMANDS.iter().find(|c| c.name.eq_ignore_ascii_case(name))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Binding {
    pub chord: KeyChord,
    pub command: i32,
}

#[derive(Clone, Debug)]
pub struct KeyMap {
    bindings: Vec<Binding>,
    label: KeyLabel,
}

impl Default for KeyMap {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyMap {
    /// Starts with the default bindings.
    pub fn new() -> KeyMap {
        let mut map = KeyMap {
            bindings: Vec::new(),
            label: |_| None,
        };
        for c in COMMANDS {
            map.bind(c.id, c.default_keys, None, c.name);
        }
        map
    }

    fn bind(
        &mut self,
        command: i32,
        keys: &str,
        mut warnings: Option<&mut Vec<String>>,
        name: &str,
    ) {
        for one in keys.split('|').map(trim) {
            if one.is_empty() {
                continue;
            }
            let Some(chord) = parse_key_chord(one) else {
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!("[Keys] {name}: {one}"));
                }
                continue;
            };
            self.bindings.retain(|b| b.chord != chord);
            self.bindings.push(Binding { chord, command });
        }
    }

    /// Applies `[Keys]` entries (name, keys). An entry replaces all keys of that command; an empty value
    /// removes them. A key bound twice goes to the later entry. Problems are appended to `warnings`.
    pub fn apply_overrides(
        &mut self,
        entries: &[(String, String)],
        mut warnings: Option<&mut Vec<String>>,
    ) {
        for (name, keys) in entries {
            let Some(info) = find_command_by_name(name) else {
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!("[Keys] {name}"));
                }
                continue;
            };
            self.bindings.retain(|b| b.command != info.id);
            self.bind(info.id, keys, warnings.as_deref_mut(), info.name);
        }
    }

    /// Shows symbol keys as they are on the user's keyboard; without it, as on a US keyboard.
    pub fn set_key_label(&mut self, label: KeyLabel) {
        self.label = label;
    }

    /// Text of a key for menus and lists.
    fn display(&self, chord: &KeyChord) -> String {
        match (self.label)(chord.vk).filter(|_| is_symbol_key(chord.vk)) {
            // "Ctrl++" rather than "Ctrl+=": the key is known by its other character.
            Some(c) if c != '=' => format!("{}{c}", modifiers_text(chord)),
            _ => format_key_chord(chord),
        }
    }

    /// Command id for a key, or 0.
    pub fn lookup(&self, chord: &KeyChord) -> i32 {
        self.bindings
            .iter()
            .find(|b| b.chord == *chord)
            .map_or(0, |b| b.command)
    }

    /// First key of a command for display, or "".
    pub fn shortcut_text(&self, command: i32) -> String {
        self.bindings
            .iter()
            .find(|b| b.command == command)
            .map(|b| self.display(&b.chord))
            .unwrap_or_default()
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    /// Every key of a command for display, in the order they were bound.
    pub fn shortcut_texts(&self, command: i32) -> Vec<String> {
        self.bindings
            .iter()
            .filter(|b| b.command == command)
            .map(|b| self.display(&b.chord))
            .collect()
    }

    /// Rows of "Help > Keyboard shortcuts" (design doc 8.1): every command in registry order with its current
    /// keys, followed by the keys the editor handles itself that no native key replaces.
    pub fn shortcut_list(&self) -> Vec<ShortcutRow> {
        COMMANDS
            .iter()
            .map(|c| {
                let mut keys = self.shortcut_texts(c.id);
                for builtin in editor_builtin_keys(c.id)
                    .split('|')
                    .filter(|k| !k.is_empty())
                {
                    let taken =
                        parse_key_chord(builtin).is_some_and(|chord| self.lookup(&chord) != 0);
                    if !taken && !keys.iter().any(|k| k == builtin) {
                        keys.push(builtin.to_owned());
                    }
                }
                ShortcutRow {
                    command: c.id,
                    name: c.name,
                    keys,
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutRow {
    pub command: i32,
    /// Name used in [Keys].
    pub name: &'static str,
    /// Empty when the command has no key.
    pub keys: Vec<String>,
}
