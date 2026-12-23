//! File system helpers of the main window: paths, attributes, folders, the data folder, pasted images.

use super::*;

/// <exe dir>\rustmd.data, or %LOCALAPPDATA%\rustmd when the exe folder is read-only (design doc 3.3).
/// Holds the WebView2 profile and session.json.
pub fn data_directory() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        let portable = format!("{}\\rustmd.data", exe_directory());
        let created =
            std::fs::create_dir(&portable).is_ok() || std::path::Path::new(&portable).is_dir();
        if created {
            let probe = format!("{portable}\\.write-test");
            if std::fs::write(&probe, b"").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return portable;
            }
        }
        match std::env::var("LOCALAPPDATA") {
            Ok(local) if !local.is_empty() => {
                let base = format!("{local}\\rustmd");
                let _ = std::fs::create_dir(&base);
                base
            }
            _ => portable,
        }
    })
}

pub(super) fn full_path(path: &str) -> String {
    let w = wide(path);
    let mut buffer = vec![0u16; 260 * 4];
    let n = unsafe { GetFullPathNameW(PCWSTR(w.as_ptr()), Some(&mut buffer), None) } as usize;
    if n > 0 && n < buffer.len() {
        String::from_utf16_lossy(&buffer[..n])
    } else {
        path.to_owned()
    }
}

pub(super) fn same_path(a: &str, b: &str) -> bool {
    equal_ignore_case(a, b)
}

pub(super) fn attributes(path: &str) -> u32 {
    let w = wide(path);
    unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
}

pub(super) fn exists(path: &str) -> bool {
    attributes(path) != INVALID_FILE_ATTRIBUTES
}

/// The drive or share a path is on ("C:\\", "\\\\server\\share\\").
pub(super) fn root_of(path: &str) -> String {
    let root = std::path::Path::new(path).ancestors().last();
    root.map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) fn is_directory(path: &str) -> bool {
    let a = attributes(path);
    a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_DIRECTORY.0 != 0
}

/// Entries of a folder for path completion (design doc 6.10): hidden and system files are left out.
/// None when the folder cannot be read.
pub(super) fn list_folder(path: &str) -> Option<Vec<DirEntryInfo>> {
    // Enough to fill the list after filtering; a folder with more is cut short rather than read whole.
    const SCAN_LIMIT: usize = 5000;
    let mut entries = read_folder(path, SCAN_LIMIT, |_, _| true)?;
    sort_entries(&mut entries);
    Some(entries)
}

/// UTF-8 text file, BOM dropped. Empty when missing.
pub(super) fn read_text_file(path: &str) -> String {
    match read_file(path) {
        Ok(bytes) => {
            let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            String::from_utf8_lossy(body).into_owned()
        }
        Err(_) => String::new(),
    }
}

pub(super) fn is_relative_path(path: &str) -> bool {
    let b = path.as_bytes();
    !(b.len() >= 2 && (b[1] == b':' || (b[0] == b'\\' && b[1] == b'\\')))
}

/// Writes one pasted image into `dir` (created if missing) under a new name and returns its path.
/// Existing files are never overwritten: a taken name moves on to "-2", "-3", ...
pub(super) fn save_pasted_image(dir: &str, data: &str, stamp: Stamp) -> Result<String, String> {
    let bytes = decode_base64(data).ok_or("not base64")?;
    if bytes.len() > MAX_PASTE_IMAGE_BYTES {
        return Err(format!("{} bytes is too large", bytes.len()));
    }
    let ext = image_extension(&bytes).ok_or("not a PNG / JPEG / GIF / WebP / BMP image")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
    for n in 1..10_000 {
        let path = format!("{dir}\\{}", paste_image_file_name(stamp, ext, n));
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match file {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(e) = file.write_all(&bytes) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("{path}: {e}"));
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{path}: {e}")),
        }
    }
    Err(format!("{dir}: no free file name"))
}
