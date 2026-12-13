//! The sidebar's file list (design doc 6.5): which entries of the document's folder are shown, in which order,
//! and the search behind the filter box. Pure logic; the Windows side reads the folders and passes them in.

use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::doc_files::DirEntryInfo;

/// Most entries of one folder put in the tree; the rest are counted in a "N more" line.
pub const MAX_FOLDER_ENTRIES: usize = 1000;
/// Most entries read from one folder for the tree and the search. Only folders and documents are kept, so the
/// other files of a folder (pictures, data) no longer push documents out; this only stops a folder of a
/// hundred thousand files from being read whole.
pub const MAX_FOLDER_SCAN: usize = 100_000;
/// Limits of the filter box's search below the document's folder (a drive root or a source tree would
/// otherwise be read whole on the UI thread).
pub const SEARCH_MAX_DEPTH: usize = 8;
pub const SEARCH_MAX_FOLDERS: usize = 500;
pub const SEARCH_MAX_FILES: usize = 5000;
/// Most matches shown for one filter text.
pub const MAX_MATCHES: usize = 200;
/// Folders the search does not enter: they hold installed packages, not documents. The tree still shows them.
const SKIPPED_IN_SEARCH: &[&str] = &["node_modules"];

/// True when `name` ends with one of `extensions` (".md", lower case), ignoring case.
pub fn has_extension(name: &str, extensions: &[String]) -> bool {
    let lower = name.to_lowercase();
    extensions.iter().any(|ext| lower.ends_with(ext.as_str()))
}

/// Compares names the way Explorer lists them: ignoring case, and runs of digits by their value ("2" < "10").
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut m = String::new();
                while let Some(c) = x.next_if(char::is_ascii_digit) {
                    m.push(c);
                }
                let mut n = String::new();
                while let Some(d) = y.next_if(char::is_ascii_digit) {
                    n.push(d);
                }
                let (m, n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let order = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(c), Some(d)) => {
                let order = c.to_lowercase().cmp(d.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// What the tree shows of one folder: its folders and its documents (files with one of `extensions`),
/// folders first, each in natural order, at most `MAX_FOLDER_ENTRIES`. Also returns how many were left out
/// by that limit. `entries` are already without hidden files (`doc_files::is_listed_name`).
pub fn tree_entries(
    entries: Vec<DirEntryInfo>,
    extensions: &[String],
) -> (Vec<DirEntryInfo>, usize) {
    let mut shown: Vec<DirEntryInfo> = entries
        .into_iter()
        .filter(|e| e.dir || has_extension(&e.name, extensions))
        .collect();
    shown.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    let more = shown.len().saturating_sub(MAX_FOLDER_ENTRIES);
    shown.truncate(MAX_FOLDER_ENTRIES);
    (shown, more)
}

/// `dir` + "/" + `name` for '/'-separated paths relative to the document's folder ("" is the folder itself).
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// The documents below a folder, for the filter box.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileSearch {
    /// '/'-separated paths relative to the folder, in natural order.
    pub files: Vec<String>,
    /// A limit stopped the walk (depth, folders or files), or a folder could not be read.
    pub incomplete: bool,
}

/// Walks the folder breadth first with `list` (relative '/' path -> its entries, None when unreadable) and
/// collects the documents, within the `SEARCH_*` limits.
pub fn collect_files(
    mut list: impl FnMut(&str) -> Option<Vec<DirEntryInfo>>,
    extensions: &[String],
) -> FileSearch {
    let mut result = FileSearch::default();
    let mut queue = VecDeque::from([(String::new(), 0usize)]);
    let mut folders = 0;
    while let Some((dir, depth)) = queue.pop_front() {
        if folders >= SEARCH_MAX_FOLDERS || result.files.len() >= SEARCH_MAX_FILES {
            result.incomplete = true;
            break;
        }
        folders += 1;
        let Some(entries) = list(&dir) else {
            if !dir.is_empty() {
                result.incomplete = true;
            }
            continue;
        };
        for e in entries {
            let path = join(&dir, &e.name);
            if e.dir {
                if SKIPPED_IN_SEARCH
                    .iter()
                    .any(|s| e.name.eq_ignore_ascii_case(s))
                {
                    continue;
                }
                if depth + 1 > SEARCH_MAX_DEPTH {
                    result.incomplete = true;
                } else {
                    queue.push_back((path, depth + 1));
                }
            } else if has_extension(&e.name, extensions) {
                if result.files.len() >= SEARCH_MAX_FILES {
                    result.incomplete = true;
                    break;
                }
                result.files.push(path);
            }
        }
    }
    result.files.sort_by(|a, b| natural_cmp(a, b));
    result
}

/// Indexes of `files` matching `filter`: every word of it (split at white space) is in the path, ignoring case.
/// Files whose name holds the first word come first. At most `MAX_MATCHES`; an empty filter matches nothing.
pub fn filter_files(files: &[String], filter: &str) -> Vec<usize> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut by_name = Vec::new();
    let mut by_path = Vec::new();
    for (i, path) in files.iter().enumerate() {
        let lower = path.to_lowercase();
        if !words.iter().all(|w| lower.contains(w.as_str())) {
            continue;
        }
        let name = lower.rsplit('/').next().unwrap_or(&lower);
        if name.contains(words[0].as_str()) {
            by_name.push(i);
        } else {
            by_path.push(i);
        }
    }
    by_name.extend(by_path);
    by_name.truncate(MAX_MATCHES);
    by_name
}

/// Text of a search match: the name, and the folder it is in when that is not the document's folder. Only the
/// last folder is named so that the name and its folder fit the sidebar ("docs/sub/a.md" -> "a.md — …\\sub");
/// [`match_tip`] gives the whole path.
pub fn match_label(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((dir, name)) => match dir.rsplit_once('/') {
            Some((_, last)) => format!("{name} — …\\{last}"),
            None => format!("{name} — {dir}"),
        },
        None => path.to_owned(),
    }
}

/// Tooltip of a search match: its path from the document's folder, with Windows separators.
pub fn match_tip(path: &str) -> String {
    path.replace('/', "\\")
}

/// Whether a folder entry belongs in the tree or the search: folders and documents.
pub fn is_tree_entry(name: &str, dir: bool, extensions: &[String]) -> bool {
    dir || has_extension(name, extensions)
}

/// The last part of a folder path ("C:\docs\notes" -> "notes"; a drive root keeps "C:").
pub fn folder_name(dir: &str) -> &str {
    let trimmed = dir.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(i) if i + 1 < trimmed.len() => &trimmed[i + 1..],
        _ if trimmed.is_empty() => dir,
        _ => trimmed,
    }
}

/// The folder of a file path ("C:\docs\a.md" -> "C:\docs", "C:\a.md" -> "C:\"). Empty for an empty path.
pub fn folder_of(path: &str) -> String {
    match path.rfind(['\\', '/']) {
        Some(i) => {
            let dir = &path[..i];
            if dir.ends_with(':') || dir.is_empty() {
                path[..=i].to_owned()
            } else {
                dir.to_owned()
            }
        }
        None => String::new(),
    }
}

/// `path` relative to the folder `root` ('/'-separated, "" for the folder itself), ignoring case; None when
/// it is not inside it.
pub fn relative_to(root: &str, path: &str) -> Option<String> {
    if root.is_empty() {
        return None;
    }
    let base = root.trim_end_matches(['\\', '/']);
    let head = path.get(..base.len())?;
    if head.to_lowercase() != base.to_lowercase() {
        return None;
    }
    let rest = &path[base.len()..];
    if !rest.is_empty() && !rest.starts_with(['\\', '/']) {
        return None; // "C:\docs2" is not inside "C:\docs"
    }
    Some(rest.trim_start_matches(['\\', '/']).replace('\\', "/"))
}
