//! UTF-8 INI file that keeps comments, unknown keys and ordering when written back (design doc 7.1).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Kind {
    #[default]
    Other,
    Section,
    Entry,
}

#[derive(Clone, Debug, Default)]
struct Line {
    kind: Kind,
    raw: String,     // original text (Other / Section, and unmodified entries)
    section: String, // lower-case section this line belongs to (or introduces)
    key: String,     // Entry: original spelling
    value: String,   // Entry
    comment: String, // Entry: trailing comment including the whitespace before it
    modified: bool,
}

#[derive(Clone, Debug, Default)]
pub struct IniFile {
    lines: Vec<Line>,
}

fn is_space(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

fn trim(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

impl IniFile {
    /// Never fails: lines that are neither a section nor `key=value` are kept verbatim. A UTF-8 BOM is dropped.
    pub fn parse(text: &str) -> IniFile {
        let mut ini = IniFile::default();
        let mut text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let mut section = String::new();
        while !text.is_empty() {
            let (raw, rest) = match text.find('\n') {
                Some(nl) => (&text[..nl], &text[nl + 1..]),
                None => (text, ""),
            };
            text = rest;
            let raw = raw.strip_suffix('\r').unwrap_or(raw);

            let mut line = Line {
                raw: raw.to_owned(),
                ..Line::default()
            };
            let body = trim(raw);
            if body.len() >= 2 && body.starts_with('[') && body.contains(']') {
                let close = body.find(']').unwrap();
                section = lower(trim(&body[1..close]));
                line.kind = Kind::Section;
            } else if !body.is_empty()
                && !body.starts_with(';')
                && !body.starts_with('#')
                && body.contains('=')
                && !body.starts_with('=')
            {
                let eq = body.find('=').unwrap();
                let mut value = &body[eq + 1..];
                // A ';' preceded by whitespace starts a comment ("#RRGGBB" colors stay intact).
                let vb = value.as_bytes();
                let comment =
                    (0..vb.len()).find(|&i| vb[i] == b';' && (i == 0 || is_space(vb[i - 1])));
                if let Some(c) = comment {
                    let mut start = c;
                    while start > 0 && is_space(vb[start - 1]) {
                        start -= 1;
                    }
                    line.comment = value[start..].to_owned();
                    value = &value[..start];
                }
                line.kind = Kind::Entry;
                line.key = trim(&body[..eq]).to_owned();
                line.value = trim(value).to_owned();
            }
            line.section = section.clone();
            ini.lines.push(line);
        }
        ini
    }

    /// Section and key names are case-insensitive. Values are trimmed; a trailing ` ; comment` is not part of them.
    pub fn get(&self, section: &str, key: &str) -> Option<String> {
        let (s, k) = (lower(section), lower(key));
        self.lines
            .iter()
            .find(|l| l.kind == Kind::Entry && l.section == s && lower(&l.key) == k)
            .map(|l| l.value.clone())
    }

    /// All entries of a section in file order (original key spelling).
    pub fn entries(&self, section: &str) -> Vec<(String, String)> {
        let s = lower(section);
        self.lines
            .iter()
            .filter(|l| l.kind == Kind::Entry && l.section == s)
            .map(|l| (l.key.clone(), l.value.clone()))
            .collect()
    }

    /// Changes an existing entry in place (its trailing comment stays) or appends a new one, creating the
    /// section at the end of the file if needed. Returns true when the content changed.
    pub fn set(&mut self, section: &str, key: &str, value: &str) -> bool {
        let (s, k) = (lower(section), lower(key));
        let mut last_of_section = self.lines.len();
        let mut section_found = false;
        for i in 0..self.lines.len() {
            let line = &mut self.lines[i];
            if line.section != s {
                continue;
            }
            match line.kind {
                Kind::Section => {
                    section_found = true;
                    last_of_section = i;
                }
                Kind::Entry => {
                    if lower(&line.key) == k {
                        if line.value == value {
                            return false;
                        }
                        line.value = value.to_owned();
                        line.modified = true;
                        return true;
                    }
                    last_of_section = i;
                }
                Kind::Other => {}
            }
        }
        let entry = Line {
            kind: Kind::Entry,
            section: s.clone(),
            key: key.to_owned(),
            value: value.to_owned(),
            modified: true,
            ..Line::default()
        };
        if !section_found && !s.is_empty() {
            if let Some(last) = self.lines.last() {
                if !trim(&last.raw).is_empty() {
                    self.lines.push(Line::default());
                }
            }
            self.lines.push(Line {
                kind: Kind::Section,
                raw: format!("[{section}]"),
                section: s,
                ..Line::default()
            });
            self.lines.push(entry);
        } else if !section_found {
            self.lines.insert(0, entry); // keys before the first section
        } else {
            self.lines.insert(last_of_section + 1, entry);
        }
        true
    }

    /// Removes an entry (with its comment). Returns true when it existed.
    pub fn remove(&mut self, section: &str, key: &str) -> bool {
        let (s, k) = (lower(section), lower(key));
        if let Some(pos) = self
            .lines
            .iter()
            .position(|l| l.kind == Kind::Entry && l.section == s && lower(&l.key) == k)
        {
            self.lines.remove(pos);
            return true;
        }
        false
    }

    /// Repeats on this file what changed from `base` to `ours`: entries that differ or are new in `ours` are
    /// set, entries missing from `ours` are removed, everything else stays. Returns true when anything changed.
    pub fn apply_changes(&mut self, base: &IniFile, ours: &IniFile) -> bool {
        let mut changed = false;
        let mut section = String::new(); // as spelled in `ours`, for sections this file does not have
        for line in &ours.lines {
            match line.kind {
                Kind::Section => {
                    let body = trim(&line.raw);
                    section = trim(&body[1..body.find(']').unwrap_or(body.len())]).to_owned();
                }
                Kind::Entry => {
                    // Of a repeated key only the first one counts (see get).
                    let value = ours.get(&line.section, &line.key);
                    if value != base.get(&line.section, &line.key) {
                        changed |= self.set(&section, &line.key, &value.unwrap_or_default());
                    }
                }
                Kind::Other => {}
            }
        }
        for line in base.lines.iter().filter(|l| l.kind == Kind::Entry) {
            if ours.get(&line.section, &line.key).is_none() {
                changed |= self.remove(&line.section, &line.key);
            }
        }
        changed
    }

    /// CRLF line endings, no BOM.
    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            if line.kind == Kind::Entry && line.modified {
                out.push_str(&line.key);
                out.push('=');
                out.push_str(&line.value);
                out.push_str(&line.comment);
            } else {
                out.push_str(&line.raw);
            }
            out.push_str("\r\n");
        }
        out
    }
}
