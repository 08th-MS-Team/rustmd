//! Copies of unsaved text kept on disk while the app runs, for a run that does not end normally (power loss, a
//! crash, a killed process; design doc 11). One folder holds the copies of all running processes:
//!
//! - `<run>.json`: the index, which lists the unsaved tabs of one run
//! - `<run>-<tab id>.txt`: the text of one tab (UTF-8, readable by hand)
//!
//! `<run>` is `<process id>-<start tick>`.

use serde_json::{json, Value};

use crate::file_change::FileStamp;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnsavedTab {
    /// Name of the text file, without the folder.
    pub file: String,
    /// Empty = untitled.
    pub path: String,
    /// Shown when asking about the tab.
    pub title: String,
    /// The document's file as the edits were based on it.
    pub stamp: FileStamp,
    /// An untitled tab restored from session.json: hash of the text it had there, to tell it from a new one.
    pub origin: Option<u64>,
}

/// FNV-1a. Only compares texts with each other; the same in every version of the app.
pub fn text_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn index_name(run: &str) -> String {
    format!("{run}.json")
}

pub fn text_name(run: &str, tab_id: i32) -> String {
    format!("{run}-{tab_id}.txt")
}

/// The run a file in the folder belongs to (temporary files of an interrupted write included).
pub fn run_of(file_name: &str) -> Option<&str> {
    let stem = file_name.split('.').next()?;
    let mut ends = stem.match_indices('-').map(|(i, _)| i);
    ends.next()?;
    let run = &stem[..ends.next().unwrap_or(stem.len())];
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    run.split('-').all(number).then_some(run)
}

pub fn serialize_unsaved(tabs: &[UnsavedTab]) -> String {
    let tabs: Vec<Value> = tabs
        .iter()
        .map(|t| {
            let mut v = json!({"file": t.file, "path": t.path, "title": t.title});
            if t.stamp.exists {
                v["time"] = json!(t.stamp.write_time);
                v["size"] = json!(t.stamp.size);
            }
            if let Some(origin) = t.origin {
                v["origin"] = json!(origin);
            }
            v
        })
        .collect();
    serde_json::to_string_pretty(&json!({"version": 1, "tabs": tabs}))
        .expect("serializing a Value cannot fail")
}

/// Malformed entries are skipped. A file name that leads out of the folder is not accepted.
pub fn parse_unsaved(text: &str) -> Vec<UnsavedTab> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_u64);
    root.get("tabs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let file = string(v, "file").filter(|f| run_of(f).is_some())?;
            if file.contains(['\\', '/', ':']) {
                return None;
            }
            let stamp = match (number(v, "time"), number(v, "size")) {
                (Some(write_time), Some(size)) => FileStamp {
                    exists: true,
                    write_time,
                    size,
                },
                _ => FileStamp::default(),
            };
            Some(UnsavedTab {
                file,
                path: string(v, "path").unwrap_or_default(),
                title: string(v, "title").unwrap_or_default(),
                stamp,
                origin: number(v, "origin"),
            })
        })
        .collect()
}
