//! Unsaved edits of a run that did not end normally (design doc 11): the copies kept while running, and what the
//! next start does with them.

use super::*;

fn recovered_directory() -> String {
    format!("{}\\recovered", data_directory())
}

/// Writes unsaved text to `<data>\recovered\<date>-<time>-<n>-<name>` (UTF-8). Returns the path.
pub(super) fn write_recovered(n: usize, path: &str, text: &str) -> Option<String> {
    let t = unsafe { GetLocalTime() };
    let name = if path.is_empty() {
        "untitled.md"
    } else {
        file_name(path)
    };
    let dir = recovered_directory();
    let file = format!(
        "{dir}\\{:04}{:02}{:02}-{:02}{:02}{:02}-{}-{name}",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        n + 1
    );
    let _ = std::fs::create_dir_all(&dir);
    match write_file_atomic(&file, text.as_bytes(), false) {
        Ok(()) => {
            log::write(&format!("rescue: wrote {file}"));
            Some(file)
        }
        Err(error) => {
            log::write(&format!(
                "rescue: {file} not written: {}",
                error_message(error)
            ));
            None
        }
    }
}

impl MainWindow {
    /// Untitled tabs go into the session.
    pub(super) fn keeps_untitled(&self) -> bool {
        let st = &self.config.settings;
        st.restore_session && st.restore_untitled
    }

    /// Before the window exists: looks for unsaved edits a run left behind and asks what to do with them. Asking
    /// also keeps a document that makes the app hang from being opened again by itself at every start.
    pub(super) fn find_unsaved(&mut self) {
        let mut orphans = find_orphans(&unsaved_directory());
        if orphans.is_empty() {
            return;
        }
        // Untitled tabs that did not change since the last normal exit come back with the session.
        let in_session: Vec<u64> = if self.keeps_untitled() {
            let session = self.read_session().unwrap_or_default();
            let untitled = session.tabs.iter().filter(|t| t.path.is_empty());
            untitled
                .filter_map(|t| t.text.as_deref().map(text_hash))
                .collect()
        } else {
            Vec::new()
        };
        let found: Vec<Found> = orphans
            .iter_mut()
            .flat_map(|o| std::mem::take(&mut o.tabs))
            .filter(|f| !(f.tab.path.is_empty() && in_session.contains(&text_hash(&f.text))))
            .collect();
        if !found.is_empty() {
            log::write(&format!("unsaved edits of an earlier run: {}", found.len()));
            let names: Vec<&str> = found
                .iter()
                .map(|f| {
                    if f.tab.path.is_empty() {
                        f.tab.title.as_str()
                    } else {
                        f.tab.path.as_str()
                    }
                })
                .collect();
            let text = load_string(
                IDS_ASK_RECOVER,
                &[&names.join("\n"), &recovered_directory()],
            );
            reentrant(self);
            if message_box(self.hwnd, &text, MB_YESNO | MB_ICONWARNING) == IDYES {
                self.recovered = found;
            } else {
                let mut all = true;
                for (n, f) in found.iter().enumerate() {
                    all &= write_recovered(n, &f.tab.path, &f.text).is_some();
                }
                if !all {
                    return; // asked again at the next start
                }
            }
        }
        self.orphans = orphans;
    }

    /// Opens a tab with recovered text, marked as unsaved. If the file was changed since the edits were made, the
    /// check for external changes asks about it, because the tab has the stamp from back then.
    pub(super) fn open_recovered(&mut self, found: Found, mut options: OpenOptions) -> i32 {
        options.dirty = true;
        let Found { tab, text } = found;
        let defaults = self.config.settings.default_format;
        let is_open = |d: &Document| !d.path.is_empty() && same_path(&d.path, &tab.path);
        let file = if tab.path.is_empty() || self.docs.iter().any(is_open) {
            None
        } else {
            read_file(&tab.path)
                .ok()
                .and_then(|bytes| decode_text(&bytes, Some(&self.legacy_codec), &defaults))
        };
        // Without its file the text goes into an untitled tab.
        let id = match file {
            Some((_, format)) => self.add_document(tab.path.clone(), &text, format, options),
            None => self.add_document(String::new(), &text, defaults, options),
        };
        self.keep_snapshot(id, &text, tab.origin);
        if let Some(doc) = self.find_mut(id) {
            if !doc.path.is_empty() {
                doc.stamp = if tab.stamp.exists {
                    tab.stamp
                } else {
                    file_stamp(&doc.path)
                };
            }
        }
        id
    }

    pub(super) fn new_snapshot_serial(&mut self) -> u64 {
        self.next_snapshot += 1;
        self.next_snapshot
    }

    /// The text a tab was just opened with is its first snapshot.
    pub(super) fn keep_snapshot(&mut self, id: i32, text: &str, origin: Option<u64>) {
        let serial = self.new_snapshot_serial();
        if let Some(doc) = self.find_mut(id).filter(|d| d.dirty) {
            doc.snapshot = text.to_owned();
            doc.has_snapshot = true;
            doc.snapshot_rev = 0;
            doc.snapshot_serial = serial;
            doc.origin = origin;
        }
    }

    /// The run ends: removes its copies, unless they are all there is of some edits. `asked`: the user was asked
    /// about every unsaved tab, so what is still marked as unsaved was given up. Otherwise it is what neither
    /// `rescue_unsaved` nor the session (`session_written`) could take.
    pub(super) fn finish_unsaved(&mut self, session_written: bool, asked: bool) {
        let in_session = self.keeps_untitled();
        let left = !asked
            && self
                .docs
                .iter()
                .any(|d| d.dirty && !(in_session && d.path.is_empty()));
        self.unsaved.finish(left || !session_written);
    }

    /// Brings the copies on disk in line with the unsaved tabs.
    pub(super) fn sync_unsaved(&mut self) {
        // Until the last session is open again, its tabs are not all here.
        if !self.session_loaded || self.exiting {
            return;
        }
        let tabs: Vec<Current> = self
            .docs
            .iter()
            .filter(|d| d.dirty && d.has_snapshot)
            .map(|d| Current {
                id: d.id,
                serial: d.snapshot_serial,
                text: &d.snapshot,
                path: &d.path,
                title: self.title_of(d),
                stamp: d.stamp,
                origin: d.origin,
            })
            .collect();
        self.unsaved.update(&tabs);
        if self.unsaved.take_failure() {
            log::write("a copy of unsaved text could not be written");
        }
    }
}
