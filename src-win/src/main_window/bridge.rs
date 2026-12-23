//! Messages from and to the page (design doc 9): events, requests, dropped files, pasted images.

use super::*;

impl MainWindow {
    pub(super) fn drain_inbox(&mut self) {
        // A malformed message from the page must never take the app down: the handlers below never panic
        // on unexpected JSON (the C++ version caught the exceptions of nlohmann::json here).
        loop {
            let next = self.inbox.borrow_mut().pop_front();
            let Some((text, files)) = next else { break };
            self.on_bridge_message(&text, &files);
        }
    }

    pub(super) fn send_event(&self, method: &str, params: &Value) {
        if self.web_ready {
            self.web.post_json(&make_bridge_event(method, params));
        }
    }

    pub(super) fn on_bridge_message(&mut self, text: &str, files: &[String]) {
        let m = parse_bridge_message(text);
        if m.kind == MessageType::Response {
            if let Some(callback) = self.requests.remove(&m.id) {
                callback(self, &m);
                return;
            }
            let Some(save) = self.pending_saves.remove(&m.id) else {
                return;
            };
            self.on_save_text(&save, &m);
            return;
        }
        if m.kind == MessageType::Request {
            let reply = match self.on_bridge_request(&m.method, &m.data) {
                Some(result) => make_bridge_response(m.id, &result),
                None => make_bridge_error(m.id, "unknown method"),
            };
            self.web.post_json(&reply);
            return;
        }
        if m.kind != MessageType::Event {
            return;
        }
        let p = &m.data;
        let tab_id = int_or(p, "tabId", 0);

        match m.method.as_str() {
            "app.ready" => {
                log::mark("app.ready");
                self.web_ready = true;
                self.web
                    .post_json(&make_bridge_event("config.apply", &self.web_config()));
                if std::mem::replace(&mut self.recovering, false) {
                    self.recover_documents();
                } else {
                    self.restore_session();
                }
                self.session_loaded = true;
                self.sync_unsaved();
                for orphan in std::mem::take(&mut self.orphans) {
                    self.unsaved.take_over(orphan);
                }
                for path in std::mem::take(&mut self.pending_files) {
                    self.open_path(&path, OpenOptions::default());
                }
                if self.docs.is_empty() {
                    self.new_document();
                }
            }
            "doc.changed" => {
                if let (Some(doc), Some(dirty)) = (
                    self.find_mut(tab_id),
                    p.get("dirty").and_then(Value::as_bool),
                ) {
                    doc.dirty = dirty;
                    if !dirty {
                        // Back to the saved text (undo): an older snapshot must not reopen after a crash.
                        doc.snapshot.clear();
                        doc.has_snapshot = false;
                        doc.snapshot_rev = -1;
                    }
                    self.refresh_tabs();
                    self.update_title();
                }
            }
            "status.update" => {
                if let Some(doc) = self.find_mut(tab_id) {
                    doc.line = int_or(p, "line", 1);
                    doc.column = int_or(p, "column", 1);
                    doc.selected = int_or(p, "selected", 0);
                    doc.chars = int_or(p, "chars", 0);
                    let mut edited = false;
                    if let Some(rev) = p.get("rev").and_then(int_of) {
                        edited = doc.rev != rev as i32;
                        doc.rev = rev as i32;
                    }
                    if edited && tab_id == self.status_hint_tab {
                        self.clear_status_hint();
                    }
                    if tab_id == self.active_id {
                        self.update_status();
                    }
                }
            }
            "perf.load" => {
                // Measured by the page from doc.open (design doc 6.4); read back by tools/perf-probe.ps1.
                for key in ["editableMs", "previewMs", "maxStallMs"] {
                    if let Some(v) = p.get(key).and_then(Value::as_f64) {
                        log::write(&format!("perf: load.{key} {} ms", v as i64));
                    }
                }
            }
            "render.done" => {
                log::mark("first.render");
                // With several tabs restored, the first render may be a background tab's; this one is the tab
                // the user looks at (tools/perf-probe.ps1 -Tabs).
                if tab_id == self.active_id {
                    log::mark("active.render");
                }
                if let Some(doc) = self.find_mut(tab_id) {
                    doc.render_ms = f64_or(p, "renderMs", -1.0);
                    if tab_id == self.active_id {
                        self.update_status();
                    }
                }
            }
            "view.zoomChanged" => {
                if p.is_object() {
                    let st = &mut self.config.settings;
                    let percent = |key: &str, current: i32| {
                        p.get(key)
                            .and_then(int_of)
                            .map_or(current, |v| v.clamp(25, 500) as i32)
                    };
                    st.editor_zoom = percent("editor", st.editor_zoom);
                    st.preview_zoom = percent("preview", st.preview_zoom);
                    let text = load_string(
                        IDS_STATUS_ZOOM,
                        &[&st.editor_zoom.to_string(), &st.preview_zoom.to_string()],
                    );
                    self.set_status_message(&text);
                }
            }
            "view.splitChanged" => {
                let ratio = f64_or(p, "ratio", 0.0);
                if (0.1..=0.9).contains(&ratio) {
                    self.config.settings.split_ratio = ratio;
                }
            }
            "drop.files" => {
                if p.is_object() {
                    self.on_drop_files(p, files);
                }
            }
            "paste.image" => {
                if let Some(images) = p.get("images").and_then(Value::as_array) {
                    let images: Vec<&str> = images.iter().filter_map(Value::as_str).collect();
                    self.on_paste_images(tab_id, &images);
                }
            }
            "link.open" => {
                let Some(href) = str_of(p, "href") else {
                    return;
                };
                if is_external_web_url(href) {
                    shell_open(self.hwnd, href, None);
                } else if let Some(doc) = self.find(tab_id) {
                    if doc.path.is_empty() || href.contains(':') {
                        return;
                    }
                    // Relative link to another document: open it in a tab.
                    let target = decode_link_path(href);
                    if !target.is_empty() && has_document_extension(&self.config.settings, &target)
                    {
                        let dir =
                            &doc.path[..doc.path.rfind(['\\', '/']).unwrap_or(doc.path.len())];
                        let path = full_path(&format!("{dir}\\{target}"));
                        if exists(&path) {
                            self.open_path(&path, OpenOptions::default());
                        }
                    }
                }
            }
            "outline.changed" => {
                if let Some(items) = p.get("items") {
                    let outline = parse_outline(items);
                    if let Some(doc) = self.find_mut(tab_id) {
                        doc.outline = outline.clone();
                        if tab_id == self.active_id {
                            self.sidebar.set_items(outline);
                        }
                    }
                }
            }
            "palette.run" => {
                // Posted like a menu click, so the command runs from the message loop as it does from the menu.
                let id = int_or(p, "id", 0);
                if is_palette_command(id) && self.command_enabled(id) {
                    unsafe {
                        let _ = PostMessageW(
                            Some(self.hwnd),
                            WM_COMMAND,
                            makewparam(id as u32, 0),
                            LPARAM(0),
                        );
                    }
                }
            }
            "outline.current" => {
                let index = int_or(p, "index", -1);
                if let Some(doc) = self.find_mut(tab_id) {
                    doc.current_heading = index;
                    if tab_id == self.active_id {
                        self.sidebar.set_current(index);
                    }
                }
            }
            _ => {}
        }
    }

    /// Requests from the page. None for an unknown method. Never panics on unexpected JSON.
    pub(super) fn on_bridge_request(&self, method: &str, p: &Value) -> Option<Value> {
        // Folder of the document of the tab; untitled documents have none.
        let doc_dir = self
            .find(int_or(p, "tabId", 0))
            .map(|d| parent_directory(&d.path).to_owned())
            .filter(|d| !d.is_empty());
        match method {
            // Path completion (design doc 6.10): a folder inside the document folder.
            "fs.list" => {
                let dir = str_of(p, "dir").unwrap_or("");
                let entries = doc_dir
                    .and_then(|d| resolve_doc_path(&d, dir, false))
                    .and_then(|path| list_folder(&path))
                    .map(|v| {
                        v.into_iter()
                            .map(|e| json!({"name": e.name, "dir": e.dir}))
                            .collect::<Vec<_>>()
                    });
                Some(json!({ "entries": entries }))
            }
            // Missing link targets (design doc 6.10): true / false per path, null when it cannot be told.
            "fs.exists" => {
                let paths = p.get("paths").and_then(Value::as_array);
                let exists: Vec<Value> = paths
                    .into_iter()
                    .flatten()
                    .take(MAX_EXISTS_PATHS)
                    .map(|v| {
                        let path = v
                            .as_str()
                            .and_then(|rel| resolve_doc_path(doc_dir.as_deref()?, rel, true));
                        path.map_or(Value::Null, |path| Value::Bool(exists(&path)))
                    })
                    .collect();
                Some(json!({ "exists": exists }))
            }
            _ => None,
        }
    }

    pub(super) fn on_drop_files(&mut self, params: &Value, files: &[String]) {
        let shift = bool_or(params, "shift", false);
        let on_editor = bool_or(params, "onEditor", false);
        let target = self.active_document();
        let has_target = target.is_some();
        let base_dir = target
            .map(|d| parent_directory(&d.path).to_owned())
            .unwrap_or_default();
        let mut insert = String::new();
        let mut to_open = Vec::new();
        for path in files {
            if path.is_empty() || is_directory(path) {
                continue;
            }
            // Documents open in a tab; anything else dropped on the editor becomes a link (design doc 6.6).
            if shift
                || !on_editor
                || !has_target
                || has_document_extension(&self.config.settings, path)
            {
                to_open.push(path.clone());
            } else {
                if !insert.is_empty() {
                    insert.push('\n');
                }
                insert += &markdown_link_for(&base_dir, path, has_image_extension(path));
            }
        }
        if !insert.is_empty() {
            self.send_event(
                "editor.insert",
                &json!({"tabId": self.active_id, "text": insert}),
            );
        }
        for path in to_open {
            self.open_path(&path, OpenOptions::default());
        }
    }

    /// Images pasted into the editor (base64 from the page): saved next to the document and linked
    /// at the cursor (design doc 6.6). Untitled documents have no folder, so nothing is saved.
    pub(super) fn on_paste_images(&mut self, tab_id: i32, images: &[&str]) {
        let Some(doc) = self.find(tab_id) else {
            return;
        };
        if doc.path.is_empty() {
            self.set_status_message(&s(IDS_STATUS_PASTE_UNTITLED));
            self.status_hint_tab = tab_id;
            return;
        }
        let base_dir = parent_directory(&doc.path).to_owned();
        let dir = paste_image_directory(&base_dir, &self.config.settings.paste_image_folder);
        let t = unsafe { GetLocalTime() };
        let stamp = Stamp {
            year: t.wYear,
            month: t.wMonth,
            day: t.wDay,
            hour: t.wHour,
            minute: t.wMinute,
            second: t.wSecond,
        };
        let mut links = String::new();
        let mut saved = String::new();
        let mut failed = None;
        for data in images {
            match save_pasted_image(&dir, data, stamp) {
                Ok(path) => {
                    if !links.is_empty() {
                        links.push('\n');
                    }
                    links += &markdown_link_for(&base_dir, &path, true);
                    saved = path;
                }
                Err(message) => {
                    log::write(&format!("paste.image: {message}"));
                    failed = Some(dir.clone());
                }
            }
        }
        if !links.is_empty() {
            self.send_event("editor.insert", &json!({"tabId": tab_id, "text": links}));
        }
        if let Some(dir) = failed {
            self.set_status_message(&load_string(IDS_STATUS_PASTE_FAILED, &[&dir]));
        } else if !saved.is_empty() {
            let folder = &self.config.settings.paste_image_folder;
            let shown = if folder.is_empty() {
                file_name(&saved).to_owned()
            } else {
                format!("{folder}\\{}", file_name(&saved))
            };
            self.set_status_message(&load_string(IDS_STATUS_PASTED, &[&shown]));
        }
    }

    pub(super) fn request(&mut self, method: &str, params: Value, on_response: RequestCallback) {
        if !self.web_ready {
            return;
        }
        let id = self.next_request_id;
        self.next_request_id += 1;
        self.requests.insert(id, on_response);
        self.web
            .post_json(&make_bridge_request(id, method, &params));
    }
}
