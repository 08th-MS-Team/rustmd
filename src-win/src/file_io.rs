//! File reading / atomic writing and code page conversion (design doc 6.9).

use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;

use rustmd_core::file_change::FileStamp;
use rustmd_core::text_codec::{decode_text, Encoding, LegacyCodec, TextFormat};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, ERROR_FILE_NOT_FOUND, ERROR_FILE_TOO_LARGE, ERROR_LOCK_VIOLATION,
    ERROR_NO_UNICODE_TRANSLATION, ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, ERROR_WRITE_FAULT,
};
use windows::Win32::Globalization::{
    MultiByteToWideChar, WideCharToMultiByte, MB_ERR_INVALID_CHARS, MULTI_BYTE_TO_WIDE_CHAR_FLAGS,
};
use windows::Win32::Storage::FileSystem::{
    CopyFileW, DeleteFileW, GetFileAttributesExW, GetFileExInfoStandard, MoveFileExW, ReplaceFileW,
    FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_SEQUENTIAL_SCAN, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, REPLACEFILE_IGNORE_MERGE_ERRORS, WIN32_FILE_ATTRIBUTE_DATA,
};

use crate::strings::wide;

/// Files above this size are refused.
pub const MAX_FILE_SIZE: u64 = 256 * 1024 * 1024;

const CP932: u32 = 932;
const WC_NO_BEST_FIT_CHARS: u32 = 0x400;

fn os_error(e: &std::io::Error) -> u32 {
    e.raw_os_error().map_or(ERROR_WRITE_FAULT.0, |c| c as u32)
}

/// On failure returns a Win32 error code (ERROR_FILE_TOO_LARGE for oversized files).
pub fn read_file(path: &str) -> Result<Vec<u8>, u32> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN.0)
        .open(path)
        .map_err(|e| os_error(&e))?;
    let size = file.metadata().map_err(|e| os_error(&e))?.len();
    if size > MAX_FILE_SIZE {
        return Err(ERROR_FILE_TOO_LARGE.0);
    }
    let mut bytes = Vec::with_capacity(size as usize);
    // A file that shrinks while reading simply ends early.
    file.read_to_end(&mut bytes).map_err(|e| os_error(&e))?;
    Ok(bytes)
}

/// True when an error of read_file means that there is no such file, not that it cannot be read now.
pub fn is_missing(error: u32) -> bool {
    error == ERROR_FILE_NOT_FOUND.0 || error == ERROR_PATH_NOT_FOUND.0
}

/// Like read_file, but waits a moment (0.2 s in all) for another program to close the file.
pub fn read_file_patiently(path: &str) -> Result<Vec<u8>, u32> {
    for _ in 0..4 {
        match read_file(path) {
            Err(e) if e == ERROR_SHARING_VIOLATION.0 || e == ERROR_LOCK_VIOLATION.0 => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            result => return result,
        }
    }
    read_file(path)
}

/// Text of a settings, theme or CSS file in any encoding a document may have (design doc 6.9), LF line
/// endings. `damaged` in the format is set when some bytes were replaced.
pub fn read_text(path: &str) -> Result<(String, TextFormat), u32> {
    let bytes = read_file_patiently(path)?;
    decode_text(&bytes, Some(&Win32LegacyCodec), &TextFormat::default())
        .ok_or(ERROR_NO_UNICODE_TRANSLATION.0)
}

/// Writes to a temporary file in the same folder, then replaces the target, so a failed save never
/// leaves a truncated file behind. With `backup`, the previous content is kept as <path>.bak.
pub fn write_file_atomic(path: &str, bytes: &[u8], backup: bool) -> Result<(), u32> {
    let temp = format!("{path}.~rustmd-{}.tmp", std::process::id());
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    let (wpath, wtemp) = (wide(path), wide(&temp));
    if let Err(e) = written {
        unsafe {
            let _ = DeleteFileW(PCWSTR(wtemp.as_ptr()));
        }
        return Err(os_error(&e));
    }
    // ReplaceFileW keeps attributes / ACLs of the existing file. It fails when the target does not exist
    // yet (and on some network shares), in which case a plain rename is used.
    let backup_path = wide(&format!("{path}.bak"));
    unsafe {
        let backup_arg = if backup {
            PCWSTR(backup_path.as_ptr())
        } else {
            PCWSTR::null()
        };
        if ReplaceFileW(
            PCWSTR(wpath.as_ptr()),
            PCWSTR(wtemp.as_ptr()),
            backup_arg,
            REPLACEFILE_IGNORE_MERGE_ERRORS,
            None,
            None,
        )
        .is_ok()
        {
            return Ok(());
        }
        if backup {
            // Fails harmlessly for a new file.
            let _ = CopyFileW(PCWSTR(wpath.as_ptr()), PCWSTR(backup_path.as_ptr()), false);
        }
        if MoveFileExW(
            PCWSTR(wtemp.as_ptr()),
            PCWSTR(wpath.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .is_ok()
        {
            return Ok(());
        }
        let error = GetLastError().0;
        let _ = DeleteFileW(PCWSTR(wtemp.as_ptr()));
        Err(error)
    }
}

/// Last write time and size, for detecting changes made by other programs. exists == false when missing.
pub fn file_stamp(path: &str) -> FileStamp {
    let w = wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe {
        if GetFileAttributesExW(
            PCWSTR(w.as_ptr()),
            GetFileExInfoStandard,
            &mut data as *mut _ as *mut _,
        )
        .is_err()
            || data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0
        {
            return FileStamp::default();
        }
    }
    FileStamp {
        exists: true,
        write_time: ((data.ftLastWriteTime.dwHighDateTime as u64) << 32)
            | data.ftLastWriteTime.dwLowDateTime as u64,
        size: ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64,
    }
}

/// CP932 conversion through the OS.
pub struct Win32LegacyCodec;

impl LegacyCodec for Win32LegacyCodec {
    fn decode(&self, encoding: Encoding, input: &[u8]) -> Option<(String, bool)> {
        if encoding != Encoding::Cp932 {
            return None;
        }
        if input.is_empty() {
            return Some((String::new(), false));
        }
        // Strict first: without MB_ERR_INVALID_CHARS invalid bytes silently become U+30FB, which saves back
        // as a valid character (design doc 6.9).
        if let Some(text) = cp932_to_string(input, MB_ERR_INVALID_CHARS) {
            return Some((text, false));
        }
        cp932_to_string(input, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0)).map(|text| (text, true))
    }

    fn encode(&self, encoding: Encoding, input: &str) -> Option<(Vec<u8>, bool)> {
        if encoding != Encoding::Cp932 {
            return None;
        }
        if input.is_empty() {
            return Some((Vec::new(), false));
        }
        let w: Vec<u16> = input.encode_utf16().collect();
        unsafe {
            let mut used_default = windows::core::BOOL(0);
            let n = WideCharToMultiByte(
                CP932,
                WC_NO_BEST_FIT_CHARS,
                &w,
                None,
                PCSTR_NULL,
                Some(&mut used_default),
            );
            if n <= 0 {
                return None;
            }
            let mut out = vec![0u8; n as usize];
            if WideCharToMultiByte(
                CP932,
                WC_NO_BEST_FIT_CHARS,
                &w,
                Some(&mut out),
                PCSTR_NULL,
                Some(&mut used_default),
            ) <= 0
            {
                return None;
            }
            Some((out, used_default.as_bool()))
        }
    }
}

const PCSTR_NULL: windows::core::PCSTR = windows::core::PCSTR::null();

/// None when the conversion fails (with MB_ERR_INVALID_CHARS: when `input` has an invalid byte sequence).
fn cp932_to_string(input: &[u8], flags: MULTI_BYTE_TO_WIDE_CHAR_FLAGS) -> Option<String> {
    unsafe {
        let n = MultiByteToWideChar(CP932, flags, input, None);
        if n <= 0 {
            return None;
        }
        let mut out = vec![0u16; n as usize];
        if MultiByteToWideChar(CP932, flags, input, Some(&mut out)) <= 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Not there" and "cannot be read now" are different answers (design doc 7.1).
    #[test]
    fn missing_and_locked_files() {
        let path = std::env::temp_dir().join(format!("rustmd-test-{}.ini", std::process::id()));
        let name = path.to_str().unwrap();
        assert!(is_missing(read_text(name).unwrap_err()));
        std::fs::write(&path, b"Name=\x93\xFA\x96\x7B\r\n").unwrap();
        let (text, format) = read_text(name).unwrap();
        assert_eq!((text.as_str(), format.damaged), ("Name=日本\n", false));
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(!is_missing(read_text(name).unwrap_err()));
        drop(lock);
        assert!(read_text(name).is_ok());
        std::fs::remove_file(&path).unwrap();
    }

    /// Valid CP932 decodes cleanly; invalid bytes are replaced and reported (design doc 6.9).
    #[test]
    fn cp932_reports_replaced_bytes() {
        let codec = Win32LegacyCodec;
        assert_eq!(
            codec.decode(Encoding::Cp932, b"\x93\xFA\x96\x7B\r\n"),
            Some(("日本\r\n".to_owned(), false))
        );
        // 0xFF is never valid in CP932; a lead byte with a bad trail byte neither.
        for bad in [&b"caf\xFF"[..], &b"A\x81\x7FB"[..]] {
            let (text, damaged) = codec.decode(Encoding::Cp932, bad).unwrap();
            assert!(damaged, "{bad:?} -> {text:?}");
        }
        assert_eq!(
            codec.decode(Encoding::Cp932, b""),
            Some((String::new(), false))
        );
    }
}
