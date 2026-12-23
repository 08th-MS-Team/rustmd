//! Export to HTML / PDF, printing and copy as HTML (design doc 6.8).

use super::*;

impl MainWindow {
    pub(super) fn export_path(&self, doc: &Document, extension: &str) -> String {
        let mut path = if doc.path.is_empty() {
            self.title_of(doc)
        } else {
            doc.path.clone()
        };
        let slash = path.rfind(['\\', '/']);
        if let Some(dot) = path.rfind('.') {
            if slash.is_none_or(|s| dot > s) {
                path.truncate(dot);
            }
        }
        path + extension
    }

    pub(super) fn report_export_error(&mut self, path: &str, reason: &str) {
        self.set_status_message("");
        self.show_error(&load_string(IDS_ERR_EXPORT, &[path, reason]));
    }

    /// `report_export_error` from inside a WebView2 event handler.
    pub(super) fn report_export_error_later(&mut self, path: &str, reason: &str) {
        self.set_status_message("");
        self.show_error_later(load_string(IDS_ERR_EXPORT, &[path, reason]));
    }

    /// Shows the export options when [Export] ShowDialog is on. False when cancelled.
    pub(super) fn ask_export_options(&mut self, kind: ExportKind) -> bool {
        if !self.config.settings.export_settings.show_dialog {
            return true;
        }
        self.save_config(); // the dialog edits the file, which then holds the current view state too
        let mut ini = self.config.ini().clone();
        reentrant(self);
        if !show_export_dialog(self.hwnd, self.instance, kind, &mut ini) {
            return false;
        }
        if !self.config.replace(&ini) {
            let text = load_string(IDS_ERR_SETTINGS_WRITE, &[self.config.path()]);
            self.show_error(&text);
        }
        true
    }

    pub(super) fn export_html(&mut self) {
        if self.active_document().is_none()
            || !self.web_ready
            || !self.ask_export_options(ExportKind::Html)
        {
            return;
        }
        // The dialog pumped messages.
        let Some(doc) = self.active_document() else {
            return;
        };
        if !self.web_ready {
            return;
        }
        let (id, suggested, stem) = (
            doc.id,
            self.export_path(doc, ".html"),
            self.export_path(doc, ""),
        );
        reentrant(self);
        let Some(target) = show_file_dialog(self.hwnd, true, &suggested, FileKind::Html) else {
            return;
        };
        let e = &self.config.settings.export_settings;
        let title = stem[stem.rfind(['\\', '/']).map_or(0, |i| i + 1)..].to_owned();
        let params = json!({
            "tabId": id,
            "title": title,
            "images": if e.embed_images { "embed" } else { "relative" },
            "fonts": if e.embed_fonts { "embed" } else { "cdn" },
        });
        self.set_status_message(&s(IDS_STATUS_EXPORTING));
        self.request(
            "export.getHtml",
            params,
            Box::new(move |this, response| {
                let Some(html) = str_of(&response.data, "html").filter(|_| !response.failed) else {
                    this.report_export_error(&target, &response.error);
                    return;
                };
                if let Err(error) = write_file_atomic(&target, html.as_bytes(), false) {
                    this.report_export_error(&target, &error_message(error));
                    return;
                }
                this.set_status_message(&load_string(IDS_STATUS_EXPORTED, &[&target]));
            }),
        );
    }

    pub(super) fn export_printed(&mut self, output: PrintOutput) {
        if self.active_document().is_none() || !self.web_ready || self.web.environment().is_none() {
            return;
        }
        let pdf = output == PrintOutput::Pdf;
        if if pdf {
            self.print_view.busy()
        } else {
            self.print_preview.busy()
        } {
            self.show_error(&s(IDS_ERR_BUSY));
            return;
        }
        if !self.ask_export_options(if pdf {
            ExportKind::Pdf
        } else {
            ExportKind::Print
        }) {
            return;
        }
        let Some(doc) = self.active_document() else {
            return;
        };
        if !self.web_ready || self.web.environment().is_none() {
            return;
        }
        let (id, suggested, title) = (doc.id, self.export_path(doc, ".pdf"), self.title_of(doc));
        let mut target = String::new();
        if pdf {
            reentrant(self);
            let Some(chosen) = show_file_dialog(self.hwnd, true, &suggested, FileKind::Pdf) else {
                return;
            };
            target = chosen;
        }
        let e = &self.config.settings.export_settings;
        let page = page_setup(e);
        // Everything is embedded: the print view loads this one document and nothing else.
        let mut params = json!({"tabId": id, "title": title, "images": "embed", "fonts": "embed"});
        if e.print_theme == "Light" {
            params["theme"] = theme_json(&builtin_theme(false), "");
        }
        // PDF page geometry comes from the print settings; for the print dialog it is suggested through @page.
        if pdf {
            // Not laid out for the hidden view's screen first (design doc 6.8): saves memory on large documents.
            params["printOnly"] = json!(true);
        } else {
            params["page"] = json!({"size": page.css_size, "margin": page.css_margin});
        }
        self.set_status_message(&s(IDS_STATUS_EXPORTING));
        self.request(
            "export.getHtml",
            params,
            Box::new(move |this, response| {
                let Some(html) = str_of(&response.data, "html").filter(|_| !response.failed) else {
                    let what = if target.is_empty() { &title } else { &target };
                    this.report_export_error(what, &response.error);
                    return;
                };
                let html = html.to_owned();
                let Some(environment) = this.web.environment().cloned() else {
                    return;
                };
                let ptr = this as *mut MainWindow;
                if output != PrintOutput::Pdf {
                    // The print dialogs need a visible WebView2 (ShowPrintUI on the hidden print view shows nothing).
                    this.set_status_message("");
                    let kind = if output == PrintOutput::Preview {
                        COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER
                    } else {
                        COREWEBVIEW2_PRINT_DIALOG_KIND_SYSTEM
                    };
                    let started = this.print_preview.show(
                        this.hwnd,
                        this.instance,
                        &environment,
                        html,
                        &load_string(IDS_PRINT_PREVIEW_TITLE, &[&title]),
                        this.colors.dark,
                        kind,
                        Box::new(move |hr| {
                            // SAFETY: the window outlives its print preview.
                            unsafe {
                                (*ptr).show_error_later(load_string(IDS_ERR_PRINT, &[&hex(hr.0)]))
                            };
                        }),
                    );
                    if !started {
                        this.show_error(&s(IDS_ERR_BUSY));
                    }
                    return;
                }
                let started = this.print_view.load(
                    this.hwnd,
                    &environment,
                    html,
                    Box::new(move |hr: HRESULT, webview: Option<ICoreWebView2>| {
                        // SAFETY: the window outlives its print view.
                        let this = unsafe { &mut *ptr };
                        match webview.filter(|_| hr.is_ok()) {
                            Some(webview) => this.print_to_pdf(&webview, &target, &title),
                            None => {
                                this.set_status_message("");
                                this.show_error_later(load_string(IDS_ERR_PRINT, &[&hex(hr.0)]));
                            }
                        }
                    }),
                );
                if started {
                    // Checked again every PRINT_VIEW_IDLE_MS; the view is closed once the job is over.
                    unsafe {
                        SetTimer(Some(this.hwnd), TIMER_PRINT_VIEW, PRINT_VIEW_IDLE_MS, None);
                    }
                } else {
                    this.show_error(&s(IDS_ERR_BUSY));
                }
            }),
        );
    }

    /// The hidden print view keeps a renderer process with the last exported document (with its fonts and
    /// images embedded) after a PDF export; it is closed right after the PDF is written (close_print_view_soon),
    /// and otherwise when no job has run since the last check.
    pub(super) fn release_print_view(&mut self) {
        if self.print_view.busy() {
            // Back to the idle check (the timer may have been set short by close_print_view_soon).
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_PRINT_VIEW, PRINT_VIEW_IDLE_MS, None);
            }
            return;
        }
        self.print_view.release();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_PRINT_VIEW);
        }
    }

    /// Closes the print view as soon as the PDF is written: its renderer still holds the whole laid-out
    /// document (about 1.6 GB for a 1 MB document with formulas) until it is closed. Called inside a WebView2
    /// event, where it cannot be closed: the timer does it from the message loop.
    fn close_print_view_soon(&mut self) {
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_PRINT_VIEW, PRINT_VIEW_DONE_MS, None);
        }
    }

    /// Called from the print view's ready callback, inside a WebView2 event: errors are shown later.
    pub(super) fn print_to_pdf(&mut self, webview: &ICoreWebView2, path: &str, title: &str) {
        let fail = |this: &mut MainWindow, hr: HRESULT| {
            this.print_view.finish();
            this.close_print_view_soon();
            this.report_export_error_later(path, &error_message(hr.0 as u32));
        };
        let prepared = (|| unsafe {
            let webview7 = webview.cast::<ICoreWebView2_7>()?;
            let environment6 = self
                .web
                .environment()
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?
                .cast::<ICoreWebView2Environment6>()?;
            let settings = environment6.CreatePrintSettings()?;
            Ok::<_, windows::core::Error>((webview7, settings))
        })();
        let (webview7, settings) = match prepared {
            Ok(v) => v,
            Err(e) => return fail(self, e.code()),
        };
        let e = &self.config.settings.export_settings;
        let page = page_setup(e);
        let title_w = wide(title);
        unsafe {
            // Width and height already reflect the orientation.
            let _ = settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT);
            let _ = settings.SetPageWidth(page.width_inches);
            let _ = settings.SetPageHeight(page.height_inches);
            let _ = settings.SetMarginTop(page.margin_inches[0]);
            let _ = settings.SetMarginRight(page.margin_inches[1]);
            let _ = settings.SetMarginBottom(page.margin_inches[2]);
            let _ = settings.SetMarginLeft(page.margin_inches[3]);
            let _ = settings.SetShouldPrintBackgrounds(true);
            let _ = settings.SetShouldPrintHeaderAndFooter(e.header_footer);
            let _ = settings.SetHeaderTitle(PCWSTR(title_w.as_ptr()));
            let _ = settings.SetFooterUri(PCWSTR(title_w.as_ptr())); // instead of the internal https://print.rustmd/ address
        }
        let ptr = self as *mut MainWindow;
        let target = path.to_owned();
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
            // SAFETY: the window outlives its print view.
            let this = unsafe { &mut *ptr };
            this.print_view.finish();
            this.close_print_view_soon();
            match result {
                Err(e) => {
                    this.report_export_error_later(&target, &error_message(e.code().0 as u32))
                }
                Ok(()) if !ok => this.report_export_error_later(&target, ""),
                Ok(()) => this.set_status_message(&load_string(IDS_STATUS_EXPORTED, &[&target])),
            }
            Ok(())
        }));
        let path_w = wide(path);
        if let Err(e) = unsafe { webview7.PrintToPdf(PCWSTR(path_w.as_ptr()), &settings, &handler) }
        {
            fail(self, e.code());
        }
    }

    /// Puts data on the clipboard; a failure is said in the status bar.
    pub(super) fn copy(&mut self, formats: &[(u32, Vec<u8>)]) -> bool {
        let result = set_clipboard(self.hwnd, formats);
        if let Err(error) = &result {
            let reason = error_message(error.code().0 as u32);
            self.set_status_message(&load_string(IDS_STATUS_COPY_FAILED, &[&reason]));
        }
        result.is_ok()
    }

    pub(super) fn copy_as_html(&mut self) {
        let Some(doc) = self.active_document() else {
            return;
        };
        if !self.web_ready {
            return;
        }
        let id = doc.id;
        self.request(
            "export.getHtml",
            json!({"tabId": id, "fragment": true, "images": "embed"}),
            Box::new(|this, response| {
                let Some(html) = str_of(&response.data, "html").filter(|_| !response.failed) else {
                    let text = load_string(IDS_STATUS_COPY_FAILED, &[&response.error]);
                    this.set_status_message(&text);
                    return;
                };
                let mut cf_html = make_clipboard_html(html).into_bytes();
                cf_html.push(0);
                let html_format = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
                let plain = apply_eol(str_of(&response.data, "text").unwrap_or(""), Eol::CRLF);
                let formats = [
                    (html_format, cf_html),
                    (CF_UNICODETEXT.0 as u32, utf16_bytes_with_nul(&plain)),
                ];
                if this.copy(&formats) {
                    this.set_status_message(&s(IDS_STATUS_COPIED));
                }
            }),
        );
    }
}
