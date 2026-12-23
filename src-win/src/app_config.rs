//! rustmd.ini next to the exe: loading, typed settings, key map and write-back (design doc ch.7).

use rustmd_core::ini::IniFile;
use rustmd_core::keymap::KeyMap;
use rustmd_core::settings::{default_ini_text, load_settings, store_view_state, Settings};

use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_CHAR};

use crate::file_io::{read_file, write_file_atomic};

/// Folder that contains the exe (no trailing separator).
pub fn exe_directory() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    let exe = exe.to_string_lossy();
    match exe.rfind('\\') {
        Some(slash) => exe[..slash].to_owned(),
        None => String::new(),
    }
}

/// The character of a key on the current keyboard layout, without Shift.
fn key_label(vk: u32) -> Option<char> {
    let c = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) };
    // The top bit marks a dead key (an accent): the character is still what is printed on it.
    char::from_u32(c & 0x7FFF_FFFF).filter(|c| !c.is_control() && !c.is_whitespace())
}

#[derive(Default)]
pub struct AppConfig {
    pub settings: Settings,
    pub keys: KeyMap,
    /// "[Section] Key" of every value that was rejected by the last load().
    pub warnings: Vec<String>,
    path: String,
    ini: IniFile,
    loaded_text: String,
    exists: bool,
}

impl AppConfig {
    /// Reads <exe dir>\rustmd.ini. A missing file yields the commented default template.
    pub fn load(&mut self) {
        self.path = format!("{}\\rustmd.ini", exe_directory());
        let bytes = read_file(&self.path);
        self.exists = bytes.is_ok();
        let text = match bytes {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(_) => default_ini_text().to_owned(),
        };
        self.ini = IniFile::parse(&text);
        self.loaded_text = self.ini.serialize();
        self.warnings.clear();
        self.settings = load_settings(&self.ini, Some(&mut self.warnings));
        self.keys = KeyMap::new();
        self.keys.set_key_label(key_label);
        self.keys
            .apply_overrides(&self.ini.entries("Keys"), Some(&mut self.warnings));
    }

    /// Stores window / view state into the INI and writes the file when its text changed (or it did not
    /// exist yet). Returns false when writing failed.
    pub fn save(&mut self) -> bool {
        store_view_state(&mut self.ini, &self.settings);
        let text = self.ini.serialize();
        if self.exists && text == self.loaded_text {
            return true;
        }
        if write_file_atomic(&self.path, text.as_bytes(), false).is_err() {
            return false;
        }
        self.loaded_text = text;
        self.exists = true;
        true
    }

    /// Replaces the INI content (settings dialog), writes the file and loads it again.
    pub fn replace(&mut self, ini: &IniFile) -> bool {
        if write_file_atomic(&self.path, ini.serialize().as_bytes(), false).is_err() {
            return false;
        }
        self.load();
        true
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn ini(&self) -> &IniFile {
        &self.ini
    }
}
