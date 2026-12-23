//! rustmd.ini next to the exe: loading, typed settings, key map and write-back (design doc ch.7).

use rustmd_core::ini::IniFile;
use rustmd_core::keymap::KeyMap;
use rustmd_core::settings::{default_ini_text, load_settings, store_view_state_changes, Settings};

use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_CHAR};

use crate::file_io::{is_missing, read_text, write_file_atomic};
use crate::log;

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
    /// Win32 error of the last load() when the file is there but could not be read.
    pub read_error: Option<u32>,
    path: String,
    ini: IniFile,
    /// The settings as last read from or written to the file. What differs from them is written by save().
    saved: Settings,
    loaded: bool,
}

/// The file and whether some of its bytes were replaced when it was decoded.
fn read_ini(path: &str) -> Result<(IniFile, bool), u32> {
    read_text(path).map(|(text, format)| (IniFile::parse(&text), format.damaged))
}

impl AppConfig {
    /// Reads <exe dir>\rustmd.ini. A missing file yields the commented default template. When the file cannot be
    /// read, `read_error` is set and the current settings stay (the defaults at start-up).
    pub fn load(&mut self) {
        self.path = format!("{}\\rustmd.ini", exe_directory());
        self.read_error = None;
        let ini = match read_ini(&self.path) {
            Ok((ini, _)) => Some(ini),
            Err(error) if is_missing(error) => None,
            Err(error) => {
                self.read_error = Some(error);
                if self.loaded {
                    return;
                }
                None
            }
        };
        self.loaded = true;
        self.ini = ini.unwrap_or_else(|| IniFile::parse(default_ini_text()));
        self.warnings.clear();
        self.settings = load_settings(&self.ini, Some(&mut self.warnings));
        self.saved = self.settings.clone();
        self.keys = KeyMap::new();
        self.keys.set_key_label(key_label);
        self.keys
            .apply_overrides(&self.ini.entries("Keys"), Some(&mut self.warnings));
    }

    /// Writes the window / view state that changed since the file was read, and creates the file when there is
    /// none. Returns false when the file could not be read or written; it is left as it is then.
    pub fn save(&mut self) -> bool {
        let (before, now) = (self.saved.clone(), self.settings.clone());
        if !self.update_file(|ini| store_view_state_changes(ini, &before, &now)) {
            return false;
        }
        self.saved = now;
        true
    }

    /// Writes what a dialog changed in its copy of ini(), then loads the file again.
    pub fn replace(&mut self, edited: &IniFile) -> bool {
        let base = self.ini.clone();
        if !self.update_file(|ini| ini.apply_changes(&base, edited)) {
            return false;
        }
        self.load();
        true
    }

    /// Applies `change` to the file as it is now: another program (or a second rustmd) may have edited it since
    /// it was read (design doc 7.1). `change` returns whether it changed anything.
    fn update_file(&mut self, change: impl FnOnce(&mut IniFile) -> bool) -> bool {
        let (mut ini, exists, damaged) = match read_ini(&self.path) {
            Ok((ini, damaged)) => (ini, true, damaged),
            Err(error) if is_missing(error) => (self.ini.clone(), false, false),
            Err(error) => {
                log::write(&format!(
                    "rustmd.ini not written: reading it failed ({error})"
                ));
                return false;
            }
        };
        if change(&mut ini) || !exists {
            // Replaced bytes cannot be written back: keep the original as rustmd.ini.bak.
            if let Err(error) = write_file_atomic(&self.path, ini.serialize().as_bytes(), damaged) {
                log::write(&format!("rustmd.ini not written ({error})"));
                return false;
            }
        }
        self.ini = ini;
        true
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn ini(&self) -> &IniFile {
        &self.ini
    }
}
