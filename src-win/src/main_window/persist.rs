//! Saving (explicit, all, automatic), the session, exiting and the settings file (design doc 6.2, 6.9).

use super::*;

impl MainWindow {
    /// WM_ENDSESSION: the process ends right after this returns, without WM_CLOSE or WM_DESTROY. Nothing can be
    /// asked and the page cannot be waited for: unsaved edits go to files, untitled tabs to the session from
    /// their snapshots.
    pub(super) fn end_session(&mut self) {
        if self.exit_done {
            return;
        }
        self.exiting = true;
        self.exit_done = true;
        log::write("session ending (sign-out or shutdown)");
        self.rescue_unsaved();
        let written = self.write_session(None);
        self.finish_unsaved(written, false);
    }

    pub(super) fn start_save(
        &mut self,
        id: i32,
        save_as: bool,
        resume_close: bool,
        automatic: bool,
    ) -> bool {
        if !self.web_ready {
            return false;
        }
        let Some(doc) = self.find(id) else {
            return false;
        };
        let mut target = doc.path.clone();
        if save_as || target.is_empty() {
            let suggested = if target.is_empty() {
                format!("{}.md", self.title_of(doc))
            } else {
                target.clone()
            };
            reentrant(self);
            let Some(chosen) = show_file_dialog(self.hwnd, true, &suggested, FileKind::Markdown)
            else {
                return false;
            };
            target = chosen;
            // Two tabs on one file: the one saved last would silently win.
            if self
                .docs
                .iter()
                .any(|d| d.id != id && same_path(&d.path, &target))
            {
                self.show_error(&load_string(IDS_ERR_OPEN_IN_OTHER_TAB, &[&target]));
                return false;
            }
        }
        // The text lives in the editor; it is transferred only when saving (design doc 9.2).
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        self.pending_saves.insert(
            request_id,
            PendingSave {
                doc_id: id,
                path: target,
                resume_close,
                automatic,
            },
        );
        self.web.post_json(&make_bridge_request(
            request_id,
            "doc.getText",
            &json!({"tabId": id}),
        ));
        true
    }

    pub(super) fn save_all(&mut self) {
        let ids: Vec<i32> = self.docs.iter().filter(|d| d.dirty).map(|d| d.id).collect();
        for id in ids {
            let Some(doc) = self.find(id) else { continue };
            if doc.path.is_empty() {
                self.activate(id); // show which document the dialog is about
            }
            self.start_save(id, false, false, false);
        }
    }

    pub(super) fn on_save_text(&mut self, save: &PendingSave, response: &BridgeMessage) {
        let failed = |this: &mut MainWindow, message: &str| {
            if save.automatic {
                this.set_status_message(&load_string(IDS_STATUS_AUTOSAVE_FAILED, &[&save.path]));
                log::write(&format!("auto save failed: {message}"));
            } else {
                this.show_error(message);
            }
            if save.resume_close {
                this.abort_close();
            }
        };
        let Some(format) = self.find(save.doc_id).map(|d| d.format) else {
            return;
        };
        let data = &response.data;
        let text = str_of(data, "text");
        // The page's revision of the text it sent; echoed in doc.saved so that typing done meanwhile stays unsaved.
        let rev = data.get("rev").and_then(int_of);
        if response.failed || text.is_none() || int_or(data, "tabId", 0) != save.doc_id {
            failed(self, &load_string(IDS_ERR_GET_TEXT, &[&response.error]));
            return;
        }
        let Some((bytes, lossy)) = encode_text(text.unwrap(), &format, Some(&self.legacy_codec))
        else {
            failed(self, &load_string(IDS_ERR_DECODE, &[&save.path]));
            return;
        };
        // The file may have changed since the auto save started.
        if save.automatic && self.find(save.doc_id).is_some_and(changed_on_disk) {
            log::write("auto save skipped: the file was changed by another program");
            return;
        }
        // The regular check asks about it too, but it may not have come round yet.
        let changed = self
            .find(save.doc_id)
            .is_some_and(|d| same_path(&d.path, &save.path) && changed_on_disk(d));
        if changed {
            reentrant(self);
            let text = load_string(IDS_CONFIRM_OVERWRITE, &[&save.path]);
            if message_box(self.hwnd, &text, MB_OKCANCEL | MB_ICONWARNING) != IDOK {
                if save.resume_close {
                    self.abort_close();
                }
                return;
            }
        }
        // Bytes replaced when the file was read (design doc 6.9) are lost by writing it: same rule as `lossy`.
        let damaged = format.damaged
            && !save.path.is_empty()
            && self
                .find(save.doc_id)
                .is_some_and(|d| same_path(&d.path, &save.path));
        if (lossy || damaged) && save.automatic {
            // Characters would be lost: only an explicit save may do that (after the question below).
            self.set_status_message(&load_string(IDS_STATUS_AUTOSAVE_FAILED, &[&save.path]));
            return;
        }
        if damaged {
            reentrant(self);
            let name = encoding_name(format.encoding, format.bom);
            let text = load_string(IDS_WARN_DAMAGED, &[name, &save.path]);
            if message_box(self.hwnd, &text, MB_OKCANCEL | MB_ICONWARNING) != IDOK {
                if save.resume_close {
                    self.abort_close();
                }
                return;
            }
        }
        if lossy {
            reentrant(self);
            if message_box(self.hwnd, &s(IDS_WARN_LOSSY), MB_OKCANCEL | MB_ICONWARNING) != IDOK {
                if save.resume_close {
                    self.abort_close();
                }
                return;
            }
        }
        if let Err(error) = write_file_atomic(&save.path, &bytes, self.config.settings.backup) {
            failed(
                self,
                &load_string(IDS_ERR_SAVE, &[&save.path, &error_message(error)]),
            );
            return;
        }
        // Dialogs above pump messages; the document may be gone.
        let Some(doc) = self.find_mut(save.doc_id) else {
            return;
        };
        let moved = !same_path(&folder_of(&doc.path), &folder_of(&save.path));
        doc.path = save.path.clone();
        // What is on disk now is exactly the editor's text.
        doc.format.damaged = false;
        doc.untitled_no = 0;
        doc.dirty = false;
        doc.stamp = file_stamp(&save.path);
        doc.snapshot.clear();
        doc.has_snapshot = false;
        doc.snapshot_rev = -1;
        if save.automatic {
            let title = self.title_of_id(save.doc_id);
            self.set_status_message(&load_string(IDS_STATUS_AUTOSAVED, &[&title]));
        } else {
            self.note_recent(&save.path);
        }
        let mut saved = json!({"tabId": save.doc_id});
        if let Some(rev) = rev {
            saved["rev"] = json!(rev);
        }
        self.send_event("doc.saved", &saved);
        // Relative images are looked up in the document's folder, which is another one now.
        if moved {
            self.send_event(
                "doc.baseUrl",
                &json!({"tabId": save.doc_id, "baseUrl": doc_base_url(save.doc_id)}),
            );
        }
        self.refresh_tabs();
        self.update_title();
        if same_path(&save.path, self.config.path()) {
            // The settings file was edited in a tab: apply it right away.
            self.config.load();
            self.apply_settings(true);
        }
        if save.resume_close {
            self.continue_close();
        }
    }

    pub(super) fn session_path(&self) -> String {
        format!("{}\\session.json", data_directory())
    }

    fn old_session_path(&self) -> String {
        format!("{}\\session.old.json", data_directory())
    }

    /// The last session, when it is to be restored. One that cannot be read is reported, and kept on exit.
    pub(super) fn read_session(&mut self) -> Option<Session> {
        let path = self.session_path();
        if !self.config.settings.restore_session || !file_stamp(&path).exists {
            return None;
        }
        let session = match read_file(&path) {
            Ok(bytes) => {
                let session = parse_session(&String::from_utf8_lossy(&bytes));
                if session.is_none() {
                    log::write("session.json is damaged");
                }
                session
            }
            Err(error) => {
                log::write(&format!("session.json not read: {}", error_message(error)));
                None
            }
        };
        self.session_unreadable = session.is_none();
        if self.session_unreadable && !self.status.is_invalid() {
            let text = load_string(IDS_STATUS_SESSION_UNREADABLE, &[&self.old_session_path()]);
            self.set_status_message(&text);
        }
        session
    }

    /// Session (design doc 6.2): written when the app exits, read when the web UI is ready.
    /// Unsaved tabs recovered from a run that did not end normally take the place of the tabs they were.
    pub(super) fn restore_session(&mut self) {
        let mut recovered = std::mem::take(&mut self.recovered);
        let session = self.read_session().unwrap_or_default();
        let restore_untitled = self.config.settings.restore_untitled;
        let mut active_id = 0;
        let mut first_recovered = 0;
        // Drives and shares that are not there: asked once, because a share can take long to answer.
        let mut gone: Vec<String> = Vec::new();
        for (i, tab) in session.tabs.iter().enumerate() {
            let root = root_of(&tab.path);
            let mut options = OpenOptions {
                cursor: tab.cursor,
                scroll: tab.scroll,
                activate: false,
                quiet: true, // files deleted or moved since are skipped silently (see below)
                ..OpenOptions::default()
            };
            let mut id = 0;
            let origin = tab.text.as_deref().map(text_hash);
            let newer = recovered.iter().position(|f| {
                if tab.path.is_empty() {
                    f.tab.origin.is_some() && f.tab.origin == origin
                } else {
                    same_path(&f.tab.path, &tab.path)
                }
            });
            if newer.is_none() && gone.contains(&root) {
                self.miss_tab(i, tab);
                continue;
            }
            if let Some(newer) = newer {
                id = self.open_recovered(recovered.remove(newer), options);
                if first_recovered == 0 {
                    first_recovered = id;
                }
            } else if !tab.path.is_empty() {
                id = self.open_path(&tab.path, options);
                if id == 0 {
                    // Kept for the next start when the file may come back: it is there but cannot be read now,
                    // or its drive or share is not there.
                    let unreachable = !exists(&tab.path) && !exists(&root);
                    if unreachable {
                        gone.push(root);
                    }
                    if unreachable || exists(&tab.path) {
                        self.miss_tab(i, tab);
                    }
                }
            } else if let (Some(text), true) = (&tab.text, restore_untitled) {
                options.dirty = !text.is_empty();
                let format = self.config.settings.default_format;
                id = self.add_document(String::new(), text, format, options);
                self.keep_snapshot(id, text, origin);
            }
            if i as i32 == session.active {
                active_id = id;
            }
        }
        for found in recovered {
            let options = OpenOptions {
                activate: false,
                quiet: true,
                ..OpenOptions::default()
            };
            let id = self.open_recovered(found, options);
            if first_recovered == 0 {
                first_recovered = id;
            }
        }
        if first_recovered != 0 {
            active_id = first_recovered; // what the user was just asked about
        }
        if active_id == 0 {
            if let Some(first) = self.docs.first() {
                active_id = first.id;
            }
        }
        if active_id != 0 {
            self.activate(active_id);
        }
        if !self.missed_tabs.is_empty() {
            let names: Vec<&str> = self
                .missed_tabs
                .iter()
                .map(|(_, t)| file_name(&t.path))
                .collect();
            let text = load_string(IDS_STATUS_SESSION_MISSED, &[&names.join(", ")]);
            self.set_status_message(&text);
        }
    }

    /// Keeps a tab whose file could not be opened for the next start, but not for ever.
    fn miss_tab(&mut self, index: usize, tab: &SessionTab) {
        log::write(&format!("session: not opened: {}", tab.path));
        if tab.missed < MAX_MISSED {
            let mut tab = tab.clone();
            tab.missed += 1;
            self.missed_tabs.push((index, tab));
        }
    }

    /// Collects positions (and untitled text) from the page, writes session.json and destroys the window.
    pub(super) fn finish_exit(&mut self) {
        if self.exiting {
            return;
        }
        if self.web_ready && !self.pending_files.is_empty() {
            // Another process has just handed over files and relies on this window to open them.
            self.abort_close();
            self.open_pending_files();
            return;
        }
        self.exiting = true;
        let st = &self.config.settings;
        if !st.restore_session || !self.web_ready {
            self.complete_exit(None);
            return;
        }
        let with_text: Vec<i32> = if st.restore_untitled {
            self.docs
                .iter()
                .filter(|d| d.path.is_empty())
                .map(|d| d.id)
                .collect()
        } else {
            Vec::new()
        };
        // A page that does not answer must not keep the app from closing.
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_EXIT, EXIT_TIMEOUT_MS, None);
        }
        self.request(
            "session.get",
            json!({"withText": with_text}),
            Box::new(|this, response| {
                let positions =
                    (!response.failed && response.data.is_object()).then_some(&response.data);
                this.complete_exit(positions);
            }),
        );
    }

    pub(super) fn complete_exit(&mut self, positions: Option<&Value>) {
        if self.exit_done {
            return;
        }
        self.exit_done = true;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_EXIT);
        }
        let written = self.write_session(positions);
        self.finish_unsaved(written, self.web_ready);
        reentrant(self);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    /// Writes session.json from the open tabs. `positions` is the page's answer to `session.get`; without it
    /// (no answer in time, or no page) tabs start at the top and untitled tabs use their last snapshot.
    /// False when it could not be written.
    pub(super) fn write_session(&self, positions: Option<&Value>) -> bool {
        let st = &self.config.settings;
        // Before the page was ready the last session has not been opened yet: keep it as it is.
        if st.restore_session && self.session_loaded {
            let mut by_tab: BTreeMap<i32, &Value> = BTreeMap::new();
            if let Some(tabs) = positions
                .and_then(|p| p.get("tabs"))
                .and_then(Value::as_array)
            {
                for t in tabs {
                    if let Some(id) = t.get("tabId").and_then(int_of) {
                        by_tab.insert(id as i32, t);
                    }
                }
            }
            let mut session = Session::default();
            for doc in &self.docs {
                let mut tab = SessionTab::default();
                let t = by_tab.get(&doc.id).copied();
                if let Some(t) = t {
                    if let Some(c) = t.get("cursor").and_then(int_of) {
                        tab.cursor = (c.clamp(i32::MIN as i64, i32::MAX as i64) as i32).max(0);
                    }
                    if let Some(s) = t.get("scroll").and_then(Value::as_f64) {
                        tab.scroll = s.max(0.0);
                    }
                }
                if doc.path.is_empty() {
                    if !st.restore_untitled {
                        continue;
                    }
                    let from_page = t.and_then(|t| str_of(t, "text"));
                    // The snapshot is at most a few seconds old; better than losing the whole tab.
                    let from_snapshot =
                        (doc.dirty && doc.has_snapshot).then_some(doc.snapshot.as_str());
                    let Some(text) = from_page.or(from_snapshot) else {
                        if doc.dirty {
                            log::write("session: an untitled tab was dropped (no text from the page, no snapshot)");
                        }
                        continue;
                    };
                    if from_page.is_none() {
                        log::write("session: untitled tab saved from its last snapshot");
                    }
                    if text.is_empty() {
                        continue; // empty untitled tabs are not worth restoring
                    }
                    tab.text = Some(text.to_owned());
                } else {
                    tab.path = doc.path.clone();
                }
                if doc.id == self.active_id {
                    session.active = session.tabs.len() as i32;
                }
                session.tabs.push(tab);
            }
            let path = self.session_path();
            if self.session_unreadable && file_stamp(&path).exists {
                // It may hold the only copy of untitled tabs.
                if let Err(error) = std::fs::rename(&path, self.old_session_path()) {
                    log::write(&format!("session.json not replaced: {error}"));
                    return false;
                }
            }
            let missed: Vec<(usize, SessionTab)> = self
                .missed_tabs
                .iter()
                .filter(|(_, t)| !self.docs.iter().any(|d| same_path(&d.path, &t.path)))
                .cloned()
                .collect();
            session.put_back(&missed);
            if let Err(error) =
                write_file_atomic(&path, serialize_session(&session).as_bytes(), false)
            {
                log::write(&format!(
                    "session.json not written: {}",
                    error_message(error)
                ));
                return false;
            }
        }
        true
    }

    pub(super) fn auto_save(&mut self) {
        if !self.web_ready || self.exiting || !self.close_queue.is_empty() {
            return;
        }
        let ids: Vec<i32> = self
            .docs
            .iter()
            // Untitled documents need a name first.
            .filter(|d| d.dirty && !d.path.is_empty())
            // Never over a change made by another program: the question about it comes first.
            .filter(|d| !changed_on_disk(d))
            .filter(|d| !self.pending_saves.values().any(|s| s.doc_id == d.id))
            .map(|d| d.id)
            .collect();
        for id in ids {
            self.start_save(id, false, false, true);
        }
    }

    pub(super) fn save_config(&mut self) {
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // In full screen, the window is saved where it was before.
        let placed = if let Some(saved) = &self.full_screen {
            placement = saved.placement;
            true
        } else {
            !self.hwnd.is_invalid()
                && unsafe { GetWindowPlacement(self.hwnd, &mut placement) }.is_ok()
        };
        if placed {
            let st = &mut self.config.settings;
            let r = placement.rcNormalPosition;
            (st.window_x, st.window_y, st.window_width, st.window_height) =
                (r.left, r.top, r.right - r.left, r.bottom - r.top);
            st.window_maximized = placement.showCmd == SW_SHOWMAXIMIZED.0 as u32;
        }
        if !self.config.save() {
            let text = load_string(IDS_ERR_SETTINGS_WRITE, &[self.config.path()]);
            self.set_status_message(&text);
        }
    }
}
