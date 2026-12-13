//! Files next to a document, as the page sees them: listing a folder for path completion and telling whether
//! linked files exist (design doc 6.10). Pure string work; the OS calls are in `src-win`.

/// Most entries of one folder handed to the page (a folder with thousands of files is not worth listing).
pub const MAX_LIST_ENTRIES: usize = 500;
/// Most paths checked by one `fs.exists` request (the page asks for the links on screen).
pub const MAX_EXISTS_PATHS: usize = 200;

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && !segment
            .chars()
            .any(|c| (c as u32) < 0x20 || "\\:*?\"<>|".contains(c))
}

/// Number of leading parts of `dir` that `..` never removes: the drive ("C:") or the share ("\\server\share").
fn root_parts(dir: &str) -> usize {
    let b = dir.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'\\' | b'/') && matches!(b[1], b'\\' | b'/') {
        2
    } else {
        1
    }
}

/// Absolute path of `relative` ('/'-separated, already percent-decoded) as seen from the folder `doc_dir`.
/// With `allow_parent`, leading or inner `..` go up from `doc_dir` (never past the drive or the share);
/// without it any `..` is refused, so the result stays inside the folder. Empty segments and `.` are skipped.
/// Anything that is not a plain relative path (drive letters, backslashes, wildcards, control characters) is
/// refused. An empty `relative` gives `doc_dir` itself.
pub fn resolve_doc_path(doc_dir: &str, relative: &str, allow_parent: bool) -> Option<String> {
    if doc_dir.is_empty() {
        return None;
    }
    let unc = root_parts(doc_dir) == 2;
    let mut parts: Vec<&str> = doc_dir
        .split(['\\', '/'])
        .filter(|p| !p.is_empty())
        .collect();
    let keep = root_parts(doc_dir);
    if parts.len() < keep {
        return None;
    }
    for segment in relative.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            if !allow_parent || parts.len() <= keep {
                return None;
            }
            parts.pop();
            continue;
        }
        if !valid_segment(segment) {
            return None;
        }
        parts.push(segment);
    }
    let mut out = String::new();
    if unc {
        out.push_str("\\\\");
    } else if doc_dir.starts_with(['\\', '/']) {
        out.push('\\');
    }
    out.push_str(&parts.join("\\"));
    Some(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub name: String,
    pub dir: bool,
}

/// Names left out of a listing: dot files ("." / ".git") and the files Windows puts in folders by itself.
pub fn is_listed_name(name: &str) -> bool {
    !name.starts_with('.')
        && !name.eq_ignore_ascii_case("desktop.ini")
        && !name.eq_ignore_ascii_case("thumbs.db")
}

/// Folders first, then by name ignoring case; at most `MAX_LIST_ENTRIES`.
pub fn sort_entries(entries: &mut Vec<DirEntryInfo>) {
    entries.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    entries.truncate(MAX_LIST_ENTRIES);
}
