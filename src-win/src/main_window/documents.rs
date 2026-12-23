//! Open documents: finding, opening, switching and closing tabs, reopening closed tabs, external changes
//! and reloading, recovery after a WebView2 crash and the snapshots it uses (design doc 6.9, 11).

use super::*;

impl MainWindow {
    pub(super) fn confirm_reload_command(&mut self) -> bool {
        let Some(doc) = self.active_document() else {
            return false;
        };
        if doc.path.is_empty() {
            return false;
        }
        if doc.dirty {
            let text = load_string(IDS_CONFIRM_RELOAD_COMMAND, &[&self.title_of(doc)]);
            reentrant(self);
            if message_box(self.hwnd, &text, MB_OKCANCEL | MB_ICONWARNING) != IDOK {
                return false;
            }
        }
        true
    }

    pub(super) fn find(&self, id: i32) -> Option<&Document> {
        self.docs.iter().find(|d| d.id == id)
    }

    pub(super) fn find_mut(&mut self, id: i32) -> Option<&mut Document> {
        self.docs.iter_mut().find(|d| d.id == id)
    }

    pub(super) fn active_document(&self) -> Option<&Document> {
        self.find(self.active_id)
    }

    pub(super) fn index_of(&self, id: i32) -> i32 {
        self.docs
            .iter()
            .position(|d| d.id == id)
            .map_or(-1, |i| i as i32)
    }

    pub(super) fn title_of(&self, doc: &Document) -> String {
        if doc.path.is_empty() {
            return format!("{} {}", s(IDS_UNTITLED), doc.untitled_no);
        }
        match doc.path.rfind(['\\', '/']) {
            Some(slash) => doc.path[slash + 1..].to_owned(),
            None => doc.path.clone(),
        }
    }

    pub(super) fn title_of_id(&self, id: i32) -> String {
        self.find(id).map(|d| self.title_of(d)).unwrap_or_default()
    }

    pub(super) fn new_document(&mut self) {
        if !self.web_ready {
            self.pending_new = true;
            return;
        }
        let format = self.config.settings.default_format;
        self.add_document(String::new(), "", format, OpenOptions::default());
    }

    pub(super) fn open_with_dialog(&mut self) {
        let current = self
            .active_document()
            .map(|d| d.path.clone())
            .unwrap_or_default();
        reentrant(self);
        if let Some(chosen) = show_file_dialog(self.hwnd, false, &current, FileKind::Markdown) {
            self.open_path(&chosen, OpenOptions::default());
        }
    }

    pub(super) fn open_pending_files(&mut self) {
        for path in std::mem::take(&mut self.pending_files) {
            self.open_path(&path, OpenOptions::default());
        }
    }

    /// Returns the tab id, or 0 when the file could not be opened (or is opened when the page is ready).
    /// A click on a link in the preview: a web page opens in the default browser, a document in a tab. Anything
    /// else (programs and other files among them) is not opened; the status bar says why.
    pub(super) fn open_link(&mut self, tab_id: i32, href: &str) {
        if is_external_web_url(href) {
            shell_open(self.hwnd, href, None);
            return;
        }
        let Some(doc) = self.find(tab_id) else {
            return;
        };
        let target = decode_link_path(href);
        if target.is_empty() || target.contains(':') {
            self.set_status_message(&load_string(IDS_STATUS_LINK_UNSUPPORTED, &[href]));
            return;
        }
        if doc.path.is_empty() {
            self.set_status_message(&load_string(IDS_STATUS_LINK_UNTITLED, &[&target]));
            return;
        }
        let path = full_path(&format!("{}\\{target}", folder_of(&doc.path)));
        if !exists(&path) {
            self.set_status_message(&load_string(IDS_STATUS_LINK_MISSING, &[&path]));
            return;
        }
        if !has_document_extension(&self.config.settings, &target) {
            self.set_status_message(&load_string(IDS_STATUS_LINK_UNSUPPORTED, &[&target]));
            return;
        }
        let id = self.open_path(&path, OpenOptions::default());
        let fragment = href.split_once('#').map_or("", |(_, f)| f);
        if id != 0 && !fragment.is_empty() {
            self.send_event("link.jump", &json!({"tabId": id, "fragment": fragment}));
        }
    }

    /// Returns the tab id, or 0 when the file could not be opened.
    pub(super) fn open_path(&mut self, path: &str, options: OpenOptions) -> i32 {
        let full = full_path(path);
        if !self.web_ready {
            self.pending_files.push(full);
            return 0;
        }
        if let Some(doc) = self
            .docs
            .iter()
            .find(|d| !d.path.is_empty() && same_path(&d.path, &full))
        {
            let id = doc.id;
            if options.activate {
                self.activate(id);
            }
            return id;
        }
        // Taken before reading: a change made while reading is noticed by the next check.
        let stamp = file_stamp(&full);
        let bytes = match read_file(&full) {
            Ok(b) => b,
            Err(error) => {
                if !options.quiet {
                    self.show_error(&if error == ERROR_FILE_TOO_LARGE.0 {
                        load_string(IDS_ERR_TOO_LARGE, &[&full])
                    } else {
                        load_string(IDS_ERR_OPEN, &[&full, &error_message(error)])
                    });
                }
                return 0;
            }
        };
        let Some((text, format)) = decode_text(
            &bytes,
            Some(&self.legacy_codec),
            &self.config.settings.default_format,
        ) else {
            if !options.quiet {
                self.show_error(&load_string(IDS_ERR_DECODE, &[&full]));
            }
            return 0;
        };
        // An untouched "untitled" tab that is the only one is replaced rather than left behind.
        let mut replace = 0;
        if options.activate
            && self.docs.len() == 1
            && self.docs[0].path.is_empty()
            && !self.docs[0].dirty
            && self.docs[0].chars == 0
        {
            replace = self.docs[0].id;
        }
        let id = self.add_document(full.clone(), &text, format, options);
        if let Some(doc) = self.find_mut(id) {
            doc.stamp = stamp;
        }
        if format.damaged {
            self.note_damaged(&full, &format);
        }
        if !options.quiet {
            self.note_recent(&full);
        }
        if replace != 0 {
            self.remove_document(replace);
        }
        id
    }

    pub(super) fn add_document(
        &mut self,
        path: String,
        text: &str,
        format: TextFormat,
        options: OpenOptions,
    ) -> i32 {
        let mut doc = Document::new(self.next_doc_id);
        self.next_doc_id += 1;
        if path.is_empty() {
            doc.untitled_no = self.next_untitled;
            self.next_untitled += 1;
        }
        doc.path = path;
        doc.format = format;
        doc.dirty = options.dirty;
        let id = doc.id;
        let base_url = if doc.path.is_empty() {
            String::new()
        } else {
            doc_base_url(id)
        };
        self.docs.push(doc);
        self.send_event(
            "doc.open",
            &json!({
                "tabId": id,
                "text": text,
                "baseUrl": base_url,
                "cursor": options.cursor,
                "scroll": options.scroll,
                "dirty": options.dirty,
                "activate": options.activate,
            }),
        );
        if options.activate {
            self.active_id = id;
            self.sidebar.set_items(Vec::new());
        }
        self.refresh_tabs();
        self.update_title();
        self.update_status();
        id
    }

    pub(super) fn activate(&mut self, id: i32) {
        if self.find(id).is_none() {
            return;
        }
        if id != self.active_id {
            self.active_id = id;
            if self.status_hint_tab != 0 && self.status_hint_tab != id {
                self.clear_status_hint();
            }
            self.send_event("doc.activate", &json!({"tabId": id}));
            let (outline, current) = {
                let doc = self.find(id).unwrap();
                (doc.outline.clone(), doc.current_heading)
            };
            self.sidebar.set_items(outline);
            self.sidebar.set_current(current);
        }
        self.refresh_tabs();
        self.update_title();
        self.update_status();
        self.web.focus();
    }

    pub(super) fn activate_by_offset(&mut self, delta: i32) {
        let count = self.docs.len() as i32;
        let index = self.index_of(self.active_id);
        if count < 2 || index < 0 {
            return;
        }
        let id = self.docs[((index + delta + count) % count) as usize].id;
        self.activate(id);
    }

    pub(super) fn remove_document(&mut self, id: i32) {
        let index = self.index_of(id);
        if index < 0 {
            return;
        }
        self.docs.remove(index as usize);
        if id == self.status_hint_tab {
            self.clear_status_hint();
        }
        self.pending_saves.retain(|_, save| save.doc_id != id);
        self.send_event("doc.close", &json!({"tabId": id}));
        if self.active_id == id {
            self.active_id = 0;
            self.sidebar.set_items(Vec::new());
            if !self.docs.is_empty() {
                let next = self.docs[(index as usize).min(self.docs.len() - 1)].id;
                self.activate(next);
                return;
            }
        }
        self.refresh_tabs();
        self.update_title();
        self.update_status();
    }

    /// Closes documents one by one, asking about unsaved changes. With `exit` the window closes afterwards.
    pub(super) fn request_close(&mut self, ids: Vec<i32>, exit: bool) {
        self.close_queue = ids.into();
        self.exit_after_close = exit;
        self.continue_close();
    }

    pub(super) fn abort_close(&mut self) {
        self.close_queue.clear();
        self.exit_after_close = false;
    }

    /// Unsaved tabs to ask about when the app exits. Untitled tabs go into the session instead (design doc 6.2).
    pub(super) fn unsaved_to_ask(&self) -> Vec<i32> {
        let st = &self.config.settings;
        let keep_untitled = st.restore_session && st.restore_untitled;
        self.docs
            .iter()
            .filter(|d| d.dirty && !(keep_untitled && d.path.is_empty()))
            .map(|d| d.id)
            .collect()
    }

    /// Writes the last snapshot of each unsaved tab that would otherwise be lost to
    /// `<data>\recovered\<date>-<time>-<n>-<name>` (UTF-8), for when the page cannot hand over the text.
    /// Untitled tabs that go into the session are left to it. The tabs written count as saved afterwards.
    /// Returns the paths written.
    pub(super) fn rescue_unsaved(&mut self) -> Vec<String> {
        let keep_untitled = self.keeps_untitled();
        let mut written = Vec::new();
        for (n, doc) in self.docs.iter_mut().enumerate() {
            if !doc.dirty || (keep_untitled && doc.path.is_empty()) {
                continue;
            }
            if !doc.has_snapshot {
                log::write("rescue: an unsaved tab has no snapshot; its edits are lost");
                continue;
            }
            if let Some(path) = write_recovered(n, &doc.path, &doc.snapshot) {
                doc.dirty = false;
                written.push(path);
            }
        }
        written
    }

    pub(super) fn continue_close(&mut self) {
        while let Some(&id) = self.close_queue.front() {
            if self.find(id).is_some_and(|d| d.dirty) {
                self.activate(id);
                let text = load_string(IDS_CONFIRM_SAVE, &[&self.title_of_id(id)]);
                reentrant(self);
                let answer = message_box(self.hwnd, &text, MB_YESNOCANCEL | MB_ICONWARNING);
                if answer == IDYES {
                    // Continues from on_save_text() once the file is written.
                    if !self.start_save(id, false, true, false) {
                        self.abort_close();
                    }
                    return;
                }
                if answer != IDNO {
                    self.abort_close();
                    return;
                }
                // "No" while exiting keeps the edits marked as unsaved: a later "Cancel" for another tab
                // leaves the app running, and the next exit must ask about this tab again.
                if !self.exit_after_close {
                    if let Some(doc) = self.find_mut(id) {
                        doc.dirty = false; // discarded
                    }
                }
            }
            self.close_queue.pop_front();
            // When exiting, tabs stay as they are; the window goes away as a whole.
            if !self.exit_after_close {
                self.remember_closed(id);
                self.remove_document(id);
            }
        }
        // Closing the last tab quits the app; the session is saved with no tabs (design doc 6.2).
        if self.exit_after_close || self.docs.is_empty() {
            self.finish_exit();
        }
    }

    /// Keeps a closing tab's file for "Reopen closed tab". Called before `doc.close` is sent: the page answers
    /// requests in order, so it still knows the tab's cursor and scroll position.
    pub(super) fn remember_closed(&mut self, id: i32) {
        let index = self.index_of(id);
        let Some(path) = self.find(id).map(|d| d.path.clone()) else {
            return;
        };
        if path.is_empty() || index < 0 {
            return;
        }
        let serial = self.closed_tabs.push(&path, index as usize, same_path);
        self.request(
            "session.get",
            json!({}),
            Box::new(move |this, response| {
                if response.failed {
                    return;
                }
                let Some(tab) = response
                    .data
                    .get("tabs")
                    .and_then(Value::as_array)
                    .and_then(|tabs| {
                        tabs.iter()
                            .find(|t| t.get("tabId").and_then(int_of) == Some(id as i64))
                    })
                else {
                    return;
                };
                let cursor = tab
                    .get("cursor")
                    .and_then(int_of)
                    .map_or(0, |c| c.clamp(0, i32::MAX as i64) as i32);
                let scroll = tab.get("scroll").and_then(Value::as_f64).unwrap_or(0.0);
                this.closed_tabs.set_position(serial, cursor, scroll);
            }),
        );
    }

    /// Reopens the most recently closed tab at its place (design doc 8.2). A file that is open again is
    /// activated; files deleted since are skipped.
    pub(super) fn reopen_closed_tab(&mut self) {
        while let Some(tab) = self.closed_tabs.pop() {
            let open = self
                .docs
                .iter()
                .find(|d| !d.path.is_empty() && same_path(&d.path, &tab.path))
                .map(|d| d.id);
            if let Some(open) = open {
                self.activate(open);
                return;
            }
            if !exists(&tab.path) {
                continue;
            }
            let id = self.open_path(
                &tab.path,
                OpenOptions {
                    cursor: tab.cursor,
                    scroll: tab.scroll,
                    ..OpenOptions::default()
                },
            );
            let from = self.index_of(id);
            let to = (tab.index as i32).min(self.docs.len() as i32 - 1);
            if id != 0 && from >= 0 && to >= 0 && from != to {
                let moved = self.docs.remove(from as usize);
                self.docs.insert(to as usize, moved);
                self.refresh_tabs();
            }
            return;
        }
    }

    pub(super) fn on_file_check_timer(&mut self) {
        let now = unsafe { GetTickCount64() };
        let foreground = unsafe { GetForegroundWindow() } == self.hwnd;
        if !foreground && now.saturating_sub(self.last_file_check) < BACKGROUND_FILE_CHECK_MS {
            return;
        }
        self.check_external_changes();
    }

    pub(super) fn check_external_changes(&mut self) {
        // Not while something else is in progress: a close / save sequence or an earlier question.
        if !self.web_ready
            || self.checking_files
            || self.exiting
            || !self.close_queue.is_empty()
            || !self.pending_saves.is_empty()
        {
            return;
        }
        self.checking_files = true;
        self.last_file_check = unsafe { GetTickCount64() };
        let foreground = unsafe { GetForegroundWindow() } == self.hwnd;
        let tick = unsafe { GetTickCount64() };
        let ids: Vec<i32> = self
            .docs
            .iter()
            .filter(|d| !d.path.is_empty())
            .map(|d| d.id)
            .collect();
        let auto_reload = self.config.settings.auto_reload;
        for id in ids {
            let Some(doc) = self.find(id) else { continue };
            if tick < doc.check_after {
                continue; // its last check was slow (an unreachable network path, say)
            }
            let started = unsafe { GetTickCount64() };
            let now = file_stamp(&doc.path);
            let took = unsafe { GetTickCount64() } - started;
            if took >= SLOW_FILE_CHECK_MS {
                log::write(&format!(
                    "file check: {} took {took} ms; skipped for {} s",
                    doc.path,
                    SLOW_FILE_RETRY_MS / 1000
                ));
                if let Some(doc) = self.find_mut(id) {
                    doc.check_after = tick + SLOW_FILE_RETRY_MS;
                }
            }
            let Some(doc) = self.find(id) else { continue };
            let mut change = classify_change(&doc.stamp, &now, doc.dirty, auto_reload);
            if change == ExternalChange::Restored {
                change = if auto_reload && !doc.dirty {
                    ExternalChange::Reload
                } else {
                    ExternalChange::Ask
                };
            }
            match change {
                ExternalChange::None | ExternalChange::Restored => {}
                ExternalChange::Deleted => {
                    // The tab stays; saving writes the file again.
                    let path = doc.path.clone();
                    self.find_mut(id).unwrap().stamp = now;
                    self.set_status_message(&load_string(IDS_STATUS_FILE_MISSING, &[&path]));
                }
                ExternalChange::Reload => {
                    self.reload_document_quietly(id);
                }
                ExternalChange::Ask => {
                    if !foreground {
                        continue; // asked once the window is active again
                    }
                    let title = self.title_of(doc);
                    let dirty = doc.dirty;
                    self.activate(id);
                    let text = load_string(
                        if dirty {
                            IDS_CONFIRM_RELOAD_DIRTY
                        } else {
                            IDS_CONFIRM_RELOAD
                        },
                        &[&title],
                    );
                    reentrant(self);
                    let answer = message_box(self.hwnd, &text, MB_YESNO | MB_ICONQUESTION);
                    if self.find(id).is_none() {
                        continue;
                    }
                    if answer == IDYES {
                        self.reload_document(id, None);
                    } else if let Some(doc) = self.find_mut(id) {
                        doc.stamp = now; // keep the editor's version; ask again only after the next change
                    }
                }
            }
        }
        self.checking_files = false;
    }

    /// Some bytes were invalid in the encoding and were replaced (design doc 6.9): said in the status bar;
    /// saving asks first.
    fn note_damaged(&mut self, path: &str, format: &TextFormat) {
        log::write(&format!(
            "open: invalid bytes replaced ({:?}): {path}",
            format.encoding
        ));
        let name = encoding_name(format.encoding, format.bom);
        self.set_status_message(&load_string(IDS_STATUS_DAMAGED, &[name, path]));
    }

    pub(super) fn reload_document(&mut self, id: i32, encoding: Option<Encoding>) -> bool {
        self.reload_document_with(id, encoding, false)
    }

    /// Automatic reload (`[General] AutoReload`): a file that cannot be read now (another program is still
    /// writing it, say) is reported in the status bar, and its stamp is kept so the next check tries again.
    pub(super) fn reload_document_quietly(&mut self, id: i32) -> bool {
        self.reload_document_with(id, None, true)
    }

    pub(super) fn reload_document_with(
        &mut self,
        id: i32,
        encoding: Option<Encoding>,
        quiet: bool,
    ) -> bool {
        if !self.web_ready {
            return false;
        }
        let Some(doc) = self.find_mut(id) else {
            return false;
        };
        if doc.path.is_empty() {
            return false;
        }
        let path = doc.path.clone();
        let stamp = file_stamp(&path);
        if !quiet {
            doc.stamp = stamp; // a failure below is reported once, not on every check
        }
        let report = |this: &mut MainWindow, text: String| {
            if quiet {
                log::write(&format!("auto reload failed: {text}"));
                this.set_status_message(&load_string(IDS_STATUS_RELOAD_FAILED, &[&path]));
            } else {
                this.show_error(&text);
            }
        };
        let bytes = match read_file(&path) {
            Ok(b) => b,
            Err(error) => {
                report(
                    self,
                    if error == ERROR_FILE_TOO_LARGE.0 {
                        load_string(IDS_ERR_TOO_LARGE, &[&path])
                    } else {
                        load_string(IDS_ERR_OPEN, &[&path, &error_message(error)])
                    },
                );
                return false;
            }
        };
        let defaults = self.config.settings.default_format;
        let decoded = match encoding {
            Some(e) => decode_text_as(&bytes, e, Some(&self.legacy_codec), &defaults),
            None => decode_text(&bytes, Some(&self.legacy_codec), &defaults),
        };
        let Some((text, format)) = decoded else {
            report(self, load_string(IDS_ERR_DECODE, &[&path]));
            return false;
        };
        let Some(doc) = self.find_mut(id) else {
            return false;
        };
        doc.stamp = stamp;
        doc.format = format;
        doc.dirty = false;
        // The editor replaces only the changed part, so cursor and scroll position stay (and it can be undone).
        self.send_event("doc.reload", &json!({"tabId": id, "text": text}));
        self.refresh_tabs();
        self.update_title();
        self.update_status();
        let title = self.title_of_id(id);
        self.set_status_message(&load_string(IDS_STATUS_RELOADED, &[&title]));
        if format.damaged {
            self.note_damaged(&path, &format);
        }
        if same_path(&path, self.config.path()) {
            self.config.load();
            self.apply_settings(true);
        }
        true
    }

    pub(super) fn on_process_failed(&mut self) {
        log::write("WebView2 process failed; recreating the page");
        if self.exiting {
            self.complete_exit(None);
            return;
        }
        let now = unsafe { GetTickCount64() };
        self.crash_times.push_back(now);
        while self.crash_times.front().is_some_and(|&t| now - t > 60000) {
            self.crash_times.pop_front();
        }

        // Everything that was waiting for the old page is void.
        self.web_ready = false;
        self.requests.clear();
        self.pending_saves.clear();
        if !self.close_queue.is_empty() {
            self.abort_close();
        }
        // A PDF export that was running is gone with its view; the next one creates a new view.
        self.print_view.close();
        self.print_preview.close();
        self.web.close();
        if self.crash_times.len() > MAX_CRASHES_PER_MINUTE {
            // No page from here on: put the unsaved edits where the user can get them.
            let rescued = self.rescue_unsaved();
            let mut text = s(IDS_ERR_WEBVIEW_CRASHED);
            if !rescued.is_empty() {
                text = format!(
                    "{text}\n\n{}",
                    load_string(IDS_WARN_RESCUED, &[&rescued.join("\n")])
                );
            }
            self.refresh_tabs();
            self.show_error(&text);
            return;
        }
        self.recovering = true;
        self.set_status_message(&s(IDS_STATUS_RECOVERING));
        self.start_web_host();
    }

    pub(super) fn recover_documents(&mut self) {
        // The new page knows nothing: every tab is opened again from the last snapshot of its unsaved text, or
        // from its file. Edits newer than the snapshot (at most a few seconds) are lost.
        let mut lost: Vec<String> = Vec::new();
        let defaults = self.config.settings.default_format;
        let mut unreadable: Vec<i32> = Vec::new();
        for i in 0..self.docs.len() {
            let mut text = String::new();
            let mut dirty = self.docs[i].dirty;
            let title = self.title_of(&self.docs[i]);
            let doc = &mut self.docs[i];
            if dirty && doc.has_snapshot {
                text = doc.snapshot.clone();
            } else if !doc.path.is_empty() {
                if let Some((t, format)) = read_file(&doc.path)
                    .ok()
                    .and_then(|bytes| decode_text(&bytes, Some(&self.legacy_codec), &defaults))
                {
                    text = t;
                    doc.format = format;
                    doc.stamp = file_stamp(&doc.path);
                } else {
                    // Never an empty tab for a file that has contents: saving it would replace them.
                    unreadable.push(doc.id);
                    continue;
                }
                if dirty {
                    lost.push(title);
                }
                dirty = false;
            } else if doc.has_snapshot {
                text = doc.snapshot.clone();
            } else if dirty {
                lost.push(title);
                dirty = false;
            }
            doc.dirty = dirty;
            doc.rev = 0;
            doc.snapshot_rev = if doc.has_snapshot && dirty { 0 } else { -1 };
            doc.outline.clear();
            doc.current_heading = -1;
            let id = doc.id;
            let base_url = if doc.path.is_empty() {
                String::new()
            } else {
                doc_base_url(id)
            };
            self.send_event(
                "doc.open",
                &json!({"tabId": id, "text": text, "baseUrl": base_url, "dirty": dirty, "activate": false}),
            );
        }
        let mut closed: Vec<String> = Vec::new();
        for id in unreadable {
            let index = self.index_of(id) as usize;
            let doc = self.docs.remove(index);
            log::write(&format!("recovery: could not read {}", doc.path));
            self.closed_tabs.push(&doc.path, index, same_path);
            closed.push(file_name(&doc.path).to_owned());
        }
        if self.find(self.active_id).is_none() {
            self.active_id = self.docs.first().map_or(0, |d| d.id);
        }
        if self.active_id != 0 {
            self.send_event("doc.activate", &json!({"tabId": self.active_id}));
        }
        self.sidebar.set_items(Vec::new());
        self.refresh_tabs();
        self.update_title();
        self.update_status();
        let message = if !closed.is_empty() {
            load_string(IDS_WARN_RECOVER_CLOSED, &[&closed.join(", ")])
        } else if lost.is_empty() {
            s(IDS_STATUS_RECOVERED)
        } else {
            load_string(IDS_WARN_RECOVER_LOST, &[&lost.join(", ")])
        };
        self.set_status_message(&message);
        self.web.focus();
    }

    pub(super) fn take_snapshots(&mut self) {
        if !self.web_ready || self.exiting {
            return;
        }
        let now = unsafe { GetTickCount64() };
        let mut wanted = Vec::new();
        for doc in &mut self.docs {
            if !doc.dirty || doc.rev == doc.snapshot_rev {
                continue;
            }
            // Large documents are copied less often; the transfer is proportional to their size.
            if doc.chars > 1_000_000 && now.saturating_sub(doc.snapshot_tick) < 30000 {
                continue;
            }
            doc.snapshot_tick = now;
            doc.snapshot_rev = doc.rev; // no second request for the same state while this one is in flight
            wanted.push((doc.id, doc.rev));
        }
        for (id, rev) in wanted {
            self.request(
                "doc.getText",
                json!({"tabId": id}),
                Box::new(move |this, response| {
                    let serial = this.new_snapshot_serial();
                    let Some(d) = this.find_mut(id) else { return };
                    match str_of(&response.data, "text").filter(|_| !response.failed) {
                        // Saved or undone back to the saved text meanwhile: nothing to keep.
                        Some(_) if !d.dirty => d.snapshot_rev = -1,
                        Some(text) => {
                            d.snapshot = text.to_owned();
                            d.has_snapshot = true;
                            d.snapshot_rev = rev;
                            d.snapshot_serial = serial;
                        }
                        None => d.snapshot_rev = -1,
                    }
                    this.sync_unsaved();
                }),
            );
        }
    }
}
