//! Menus, accelerators, the command palette, theme and settings, the tab menu, recent files, file
//! association, the about box, title and status bar.

use super::*;

impl MainWindow {
    pub(super) fn on_init_menu_popup(&mut self, menu: HMENU) {
        if menu == self.recent_menu {
            self.fill_recent_menu();
            return;
        }
        unsafe {
            let grayed = [
                CMD_FILE_RELOAD,
                CMD_REOPEN_UTF8,
                CMD_REOPEN_UTF16LE,
                CMD_REOPEN_UTF16BE,
                CMD_REOPEN_SJIS,
                CMD_TAB_REOPEN,
            ];
            let editing = all_commands().iter().map(|c| c.id);
            for id in grayed
                .into_iter()
                .chain(editing.filter(|&id| needs_visible_editor(id)))
            {
                let enabled = self.command_enabled(id);
                let _ = EnableMenuItem(
                    menu,
                    id as u32,
                    MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED },
                );
            }
            for (id, on) in self.command_checks() {
                CheckMenuItem(
                    menu,
                    id as u32,
                    (MF_BYCOMMAND | if on { MF_CHECKED } else { MF_UNCHECKED }).0,
                );
            }
        }
    }

    /// Commands that show a check mark in the menu (and in the command palette), with their state.
    pub(super) fn command_checks(&self) -> Vec<(i32, bool)> {
        let st = &self.config.settings;
        let active = self.active_document();
        let has_file = active.is_some_and(|d| !d.path.is_empty());
        let encoding = active.map_or(Encoding::Utf8, |d| d.format.encoding);
        let kind = theme_kind(&st.theme_name);
        vec![
            (CMD_VIEW_SPLIT, st.view_mode == ViewMode::Split),
            (
                CMD_VIEW_SPLIT_VERTICAL,
                st.view_mode == ViewMode::SplitVertical,
            ),
            (CMD_VIEW_EDITOR_ONLY, st.view_mode == ViewMode::EditorOnly),
            (CMD_VIEW_PREVIEW_ONLY, st.view_mode == ViewMode::PreviewOnly),
            (CMD_TOGGLE_TOOLBAR, st.show_toolbar),
            (CMD_TOGGLE_STATUSBAR, st.show_statusbar),
            (CMD_TOGGLE_SYNC_SCROLL, st.sync_scroll),
            (CMD_TOGGLE_SIDEBAR, st.show_sidebar),
            (CMD_SIDEBAR_FILES, st.show_sidebar && st.sidebar_files),
            (CMD_TOGGLE_WORD_WRAP, st.word_wrap),
            (CMD_TOGGLE_LINE_NUMBERS, st.line_numbers),
            (CMD_TOGGLE_WHITESPACE, st.show_whitespace),
            (CMD_TOGGLE_VIM, st.vi_mode),
            (CMD_TOGGLE_FOCUS_MODE, st.focus_mode),
            (CMD_TOGGLE_FULL_SCREEN, self.full_screen.is_some()),
            (CMD_THEME_LIGHT, kind == ThemeKind::Light),
            (CMD_THEME_DARK, kind == ThemeKind::Dark),
            (CMD_THEME_SYSTEM, kind == ThemeKind::System),
            (CMD_REOPEN_UTF8, has_file && encoding == Encoding::Utf8),
            (
                CMD_REOPEN_UTF16LE,
                has_file && encoding == Encoding::Utf16LE,
            ),
            (
                CMD_REOPEN_UTF16BE,
                has_file && encoding == Encoding::Utf16BE,
            ),
            (CMD_REOPEN_SJIS, has_file && encoding == Encoding::Cp932),
        ]
    }

    /// Whether a command can run now; the menu grays the reload items, "reopen closed tab" and the editing
    /// commands with it, and the command palette dims every command it refuses.
    pub(super) fn command_enabled(&self, id: i32) -> bool {
        let has_file = self.active_document().is_some_and(|d| !d.path.is_empty());
        match id {
            CMD_FILE_RELOAD | CMD_REOPEN_UTF8 | CMD_REOPEN_UTF16LE | CMD_REOPEN_UTF16BE
            | CMD_REOPEN_SJIS => has_file,
            CMD_TAB_REOPEN => !self.closed_tabs.is_empty(),
            _ if (CMD_TAB_1..=CMD_TAB_9).contains(&id) => {
                ((id - CMD_TAB_1) as usize) < self.docs.len()
            }
            _ if needs_visible_editor(id)
                && self.config.settings.view_mode == ViewMode::PreviewOnly =>
            {
                false
            }
            _ => {
                !find_command(id).is_some_and(|c| c.target == CommandTarget::Editor)
                    || (self.web_ready && self.active_id != 0)
            }
        }
    }

    /// Ctrl+Shift+P (design doc 6.11): the page shows the list and sends back `palette.run`.
    pub(super) fn open_command_palette(&mut self) {
        if !self.web_ready {
            return;
        }
        let checks = self.command_checks();
        let items: Vec<Value> = palette_entries(&self.config.keys)
            .into_iter()
            .map(|e| {
                let mut item = json!({
                    "id": e.command,
                    "name": e.name,
                    "title": plain_title(s(e.command as u32)),
                    "keys": e.keys,
                });
                if let Some(menu) = e.menu {
                    item["category"] = json!(plain_title(s(menu_title(menu))));
                }
                if !self.command_enabled(e.command) {
                    item["disabled"] = json!(true);
                }
                if let Some(&(_, on)) = checks.iter().find(|(id, _)| *id == e.command) {
                    item["checked"] = json!(on);
                }
                item
            })
            .collect();
        // From the menu the keyboard may be in the sidebar or the tab bar.
        self.web.focus();
        self.send_event("palette.open", &json!({ "items": items }));
    }

    pub(super) fn show_tab_menu(&mut self, id: i32, screen: POINT) {
        let Some(doc) = self.find(id) else { return };
        let has_path = !doc.path.is_empty();
        let index = self.index_of(id);
        let command = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let add = |command: i32, enabled: bool| {
                let text = wide(&s(command as u32));
                let flags = if enabled {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                };
                let _ = AppendMenuW(menu, flags, command as usize, PCWSTR(text.as_ptr()));
            };
            add(CMD_TAB_CLOSE, true);
            add(CMD_TAB_CLOSE_OTHERS, self.docs.len() > 1);
            add(CMD_TAB_CLOSE_RIGHT, index + 1 < self.docs.len() as i32);
            add(CMD_TAB_REOPEN, !self.closed_tabs.is_empty());
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add(CMD_TAB_COPY_PATH, has_path);
            add(CMD_TAB_SHOW_IN_EXPLORER, has_path);
            reentrant(self);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                screen.x,
                screen.y,
                None,
                self.hwnd,
                None,
            )
            .0;
            let _ = DestroyMenu(menu);
            command
        };

        let Some(path) = self.find(id).map(|d| d.path.clone()) else {
            return;
        };
        match command {
            CMD_TAB_CLOSE => self.request_close(vec![id], false),
            CMD_TAB_CLOSE_OTHERS => {
                let ids = self
                    .docs
                    .iter()
                    .filter(|d| d.id != id)
                    .map(|d| d.id)
                    .collect();
                self.request_close(ids, false);
            }
            CMD_TAB_CLOSE_RIGHT => {
                let from = (self.index_of(id) + 1) as usize;
                let ids = self.docs[from..].iter().map(|d| d.id).collect();
                self.request_close(ids, false);
            }
            CMD_TAB_REOPEN => self.reopen_closed_tab(),
            CMD_TAB_COPY_PATH => {
                self.copy(&[(CF_UNICODETEXT.0 as u32, utf16_bytes_with_nul(&path))]);
            }
            CMD_TAB_SHOW_IN_EXPLORER => shell_open(
                self.hwnd,
                "explorer.exe",
                Some(&format!("/select,\"{path}\"")),
            ),
            _ => {}
        }
    }

    pub(super) fn note_recent(&mut self, path: &str) {
        if same_path(path, self.config.path()) {
            return; // the settings file has its own menu item
        }
        add_recent_file(&mut self.config.settings.recent_files, path);
    }

    pub(super) fn fill_recent_menu(&mut self) {
        if self.recent_menu.is_invalid() {
            return;
        }
        unsafe {
            while GetMenuItemCount(Some(self.recent_menu)) > 0 {
                let _ = DeleteMenu(self.recent_menu, 0, MF_BYPOSITION);
            }
            let files = &self.config.settings.recent_files;
            if files.is_empty() {
                let text = wide(&s(IDS_RECENT_EMPTY));
                let _ = AppendMenuW(
                    self.recent_menu,
                    MF_STRING | MF_GRAYED,
                    0,
                    PCWSTR(text.as_ptr()),
                );
                return;
            }
            for (i, path) in files.iter().take(MAX_RECENT_FILES).enumerate() {
                // "&" would become an access key.
                let path = path.replace('&', "&&");
                let prefix = if i < 9 {
                    format!("&{}", i + 1)
                } else {
                    "1&0".to_owned()
                };
                let label = wide(&format!("{prefix}  {path}"));
                let _ = AppendMenuW(
                    self.recent_menu,
                    MF_STRING,
                    (CMD_RECENT_FIRST as usize) + i,
                    PCWSTR(label.as_ptr()),
                );
            }
            let _ = AppendMenuW(self.recent_menu, MF_SEPARATOR, 0, PCWSTR::null());
            let text = wide(&s(CMD_RECENT_CLEAR as u32));
            let _ = AppendMenuW(
                self.recent_menu,
                MF_STRING,
                CMD_RECENT_CLEAR as usize,
                PCWSTR(text.as_ptr()),
            );
        }
    }

    pub(super) fn open_recent(&mut self, index: usize) {
        let Some(path) = self.config.settings.recent_files.get(index).cloned() else {
            return;
        };
        if !exists(&path) {
            if !exists(&root_of(&path)) {
                // A drive that is not plugged in, a share that is not connected: the file may still be there.
                self.show_error(&load_string(IDS_ERR_RECENT_UNREACHABLE, &[&path]));
                return;
            }
            self.show_error(&load_string(IDS_ERR_RECENT_MISSING, &[&path]));
            remove_recent_file(&mut self.config.settings.recent_files, &path);
            return;
        }
        self.open_path(&path, OpenOptions::default());
    }

    pub(super) fn set_association(&mut self, on: bool) {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let classes = "Software\\Classes\\";
        let extensions = self.config.settings.extensions.clone();
        let mut status = ERROR_SUCCESS;
        unsafe {
            if on {
                for v in association_values(&exe, &extensions, &s(IDS_ASSOC_TYPE_NAME)) {
                    let mut key = HKEY::default();
                    let path = wide(&format!("{classes}{}", v.key));
                    status = RegCreateKeyExW(
                        HKEY_CURRENT_USER,
                        PCWSTR(path.as_ptr()),
                        None,
                        PCWSTR::null(),
                        REG_OPTION_NON_VOLATILE,
                        KEY_SET_VALUE,
                        None,
                        &mut key,
                        None,
                    );
                    if status != ERROR_SUCCESS {
                        break;
                    }
                    let name = wide(&v.name);
                    let data = utf16_bytes_with_nul(&v.data);
                    status = RegSetValueExW(
                        key,
                        if v.name.is_empty() {
                            PCWSTR::null()
                        } else {
                            PCWSTR(name.as_ptr())
                        },
                        None,
                        REG_SZ,
                        Some(&data),
                    );
                    let _ = RegCloseKey(key);
                    if status != ERROR_SUCCESS {
                        break;
                    }
                }
            } else {
                let cleanup = association_cleanup(&extensions);
                for key in &cleanup.keys {
                    let path = wide(&format!("{classes}{key}"));
                    let r = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()));
                    if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
                        status = r;
                    }
                    if r == ERROR_SUCCESS {
                        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()));
                    }
                }
                for v in &cleanup.values {
                    let path = wide(&format!("{classes}{}", v.key));
                    let mut key = HKEY::default();
                    if RegOpenKeyExW(
                        HKEY_CURRENT_USER,
                        PCWSTR(path.as_ptr()),
                        None,
                        KEY_SET_VALUE,
                        &mut key,
                    ) == ERROR_SUCCESS
                    {
                        let name = wide(&v.name);
                        let _ = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
                        let _ = RegCloseKey(key);
                    }
                }
            }
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        if status != ERROR_SUCCESS {
            self.show_error(&load_string(IDS_ERR_ASSOC, &[&error_message(status.0)]));
            return;
        }
        let text = if on {
            load_string(IDS_ASSOC_REGISTERED, &[&extensions.join(" ")])
        } else {
            s(IDS_ASSOC_UNREGISTERED)
        };
        reentrant(self);
        message_box(self.hwnd, &text, MB_OK | MB_ICONINFORMATION);
    }

    pub(super) fn show_settings(&mut self) {
        self.save_config(); // the dialog starts from the file, which then holds the current window / view state
        let mut ini: IniFile = self.config.ini().clone();
        let mut themes: Vec<String> = std::fs::read_dir(format!("{}\\themes", exe_directory()))
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        (name.len() > 4 && name.to_ascii_lowercase().ends_with(".ini"))
                            .then(|| name[..name.len() - 4].to_owned())
                    })
                    .collect()
            })
            .unwrap_or_default();
        themes.sort();
        reentrant(self);
        match show_settings_dialog(self.hwnd, self.instance, &mut ini, &themes) {
            SettingsDialogResult::Ok => {
                if !self.config.replace(&ini) {
                    let text = load_string(IDS_ERR_SETTINGS_WRITE, &[self.config.path()]);
                    self.show_error(&text);
                    return;
                }
                self.apply_settings(true);
                // Menus and dialogs were loaded in the start-up language, and WebView2 was created with the
                // start-up GPU setting; changes to either apply after a restart.
                if self.config.settings.language != self.ui_language
                    || self.config.settings.hardware_acceleration
                        != self.startup_hardware_acceleration
                {
                    self.set_status_message(&s(IDS_STATUS_LANGUAGE_RESTART));
                }
            }
            SettingsDialogResult::OpenFile => self.on_command(CMD_OPEN_SETTINGS_FILE),
            SettingsDialogResult::Cancel => {}
        }
    }

    pub(super) fn show_about(&mut self) {
        let app = wide(&s(IDS_APP_NAME));
        let title_text = load_string(IDS_ABOUT_TITLE, &[env!("CARGO_PKG_VERSION")]);
        let title = wide(&title_text);
        let content_text = s(IDS_ABOUT);
        let content = wide(&content_text);
        let notices_label = wide(&s(IDS_ABOUT_NOTICES));
        const NOTICES_BUTTON: i32 = 100;
        let buttons = [TASKDIALOG_BUTTON {
            nButtonID: NOTICES_BUTTON,
            pszButtonText: PCWSTR(notices_label.as_ptr()),
        }];
        let config = TASKDIALOGCONFIG {
            cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: self.hwnd,
            hInstance: self.instance,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
            dwCommonButtons: TDCBF_OK_BUTTON,
            pszWindowTitle: PCWSTR(app.as_ptr()),
            Anonymous1: TASKDIALOGCONFIG_0 {
                pszMainIcon: PCWSTR(IDI_APP as usize as *const u16),
            },
            pszMainInstruction: PCWSTR(title.as_ptr()),
            pszContent: PCWSTR(content.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            ..Default::default()
        };
        let mut pressed = 0i32;
        reentrant(self);
        if unsafe { TaskDialogIndirect(&config, Some(&mut pressed), None, None) }.is_err() {
            message_box(
                self.hwnd,
                &format!("{title_text}\n\n{content_text}"),
                MB_OK | MB_ICONINFORMATION,
            );
            return;
        }
        if pressed != NOTICES_BUTTON {
            return;
        }
        // The license texts of the bundled libraries (design doc 12.3) are embedded in the exe, because the
        // exe is distributed alone. They are written to the data folder and opened with the associated viewer.
        let (Some(notices), Some(webview2)) = (
            find_resource_data(NOTICES_RESOURCE),
            find_resource_data(WEBVIEW2_LICENSE_RESOURCE),
        ) else {
            self.show_error(&load_string(IDS_ERR_NOTICES_MISSING, &["(embedded)"]));
            return;
        };
        let mut text = notices.to_vec();
        text.extend_from_slice(
            b"\r\n----------------------------------------------------------------------\r\n\
Microsoft Edge WebView2 SDK - LICENSE.txt\r\n\r\n",
        );
        text.extend_from_slice(webview2);
        let path = format!("{}\\THIRD-PARTY-NOTICES.txt", data_directory());
        if write_file_atomic(&path, &text, false).is_err() {
            self.show_error(&load_string(IDS_ERR_NOTICES_MISSING, &[&path]));
            return;
        }
        shell_open(self.hwnd, &path, None);
    }

    pub(super) fn apply_settings(&mut self, reloaded: bool) {
        log::open(
            &format!("{}\\rustmd.log", data_directory()),
            self.config.settings.log,
        );
        self.sidebar
            .set_max_level(self.config.settings.outline_level);
        self.sidebar
            .set_extensions(&self.config.settings.extensions);
        let files = self.config.settings.sidebar_files;
        reentrant(self); // the filter box's EN_CHANGE comes back here
        self.sidebar.set_files_mode(files);
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_AUTO_SAVE);
            if self.config.settings.auto_save_seconds > 0 {
                SetTimer(
                    Some(self.hwnd),
                    TIMER_AUTO_SAVE,
                    self.config.settings.auto_save_seconds as u32 * 1000,
                    None,
                );
            }
        }
        self.rebuild_menu();
        self.rebuild_accelerators();
        let mut warnings = self.config.warnings.clone();
        self.apply_theme(&mut warnings);
        self.toolbar
            .set_checked(CMD_TOGGLE_SYNC_SCROLL, self.config.settings.sync_scroll);
        self.layout();
        self.send_event("config.apply", &self.web_config());
        if let Some(error) = self.config.read_error {
            log::write(&format!("rustmd.ini could not be read ({error})"));
            let detail = error_message(error);
            let text = load_string(IDS_STATUS_SETTINGS_UNREADABLE, &[&detail]);
            self.set_status_message(&text);
        } else if !warnings.is_empty() {
            self.set_status_message(&load_string(IDS_WARN_SETTINGS, &[&warnings.join(", ")]));
        } else {
            self.set_status_message(&if reloaded {
                s(IDS_STATUS_SETTINGS_RELOADED)
            } else {
                String::new()
            });
        }
    }

    pub(super) fn web_config(&self) -> Value {
        let mut config = web_config(&self.config.settings);
        config["theme"] = self.theme_config.clone();
        config["language"] = Value::String(self.ui_language.clone());
        config
    }

    /// Resolves the theme from the settings and applies it to the native UI. Problems go to `warnings`.
    pub(super) fn apply_theme(&mut self, warnings: &mut Vec<String>) {
        let st = &self.config.settings;
        let themes = format!("{}\\themes\\", exe_directory());
        let mut css = String::new();
        let mut file = None;
        if theme_kind(&st.theme_name) == ThemeKind::File {
            let base = format!("{themes}{}", st.theme_name);
            if let Ok((text, _)) = read_text(&format!("{base}.ini")) {
                file = Some(IniFile::parse(&text));
                css = read_text_file(&format!("{base}.css"));
            }
        }
        let theme = resolve_theme(
            &st.theme_name,
            system_uses_dark_theme(),
            file.as_ref(),
            &st.theme_overrides,
            Some(warnings),
        );
        if !st.custom_css.is_empty() {
            let path = if is_relative_path(&st.custom_css) {
                format!("{}\\{}", exe_directory(), st.custom_css)
            } else {
                st.custom_css.clone()
            };
            if !exists(&path) {
                warnings.push("[Preview] CustomCss".into());
            } else {
                css += "\n";
                css += &read_text_file(&path);
            }
        }
        self.theme_config = theme_json(&theme, &css);
        self.colors = UiColors::from_theme(&theme);

        // Native parts. The menu bar is painted by handle_dark_menu_bar() in dark themes.
        unsafe {
            let dark = windows::core::BOOL::from(self.colors.dark);
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const _,
                std::mem::size_of::<windows::core::BOOL>() as u32,
            );
            set_dark_popup_menus(self.colors.dark);
            let _ = DrawMenuBar(self.hwnd);
            self.toolbar.set_colors(&self.colors);
            self.tabs.set_colors(&self.colors);
            self.sidebar.set_colors(&self.colors);
            self.web.set_background(self.colors.content);
            if !self.status.is_invalid() {
                // Without visual styles the status bar accepts a background color; parts are owner-drawn.
                let none = if self.colors.dark {
                    w!("")
                } else {
                    PCWSTR::null()
                };
                let _ = SetWindowTheme(self.status, none, none);
                let color = if self.colors.dark {
                    self.colors.background.0 as isize
                } else {
                    0xFF00_0000 /* CLR_DEFAULT */
                };
                SendMessageW(self.status, SB_SETBKCOLOR, None, Some(LPARAM(color)));
            }
            let _ = RedrawWindow(
                Some(self.hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
            );
        }
    }

    pub(super) fn rebuild_menu(&mut self) {
        unsafe {
            let Ok(bar) = CreateMenu() else { return };
            for (menu, items) in menu_layout() {
                let Ok(popup) = CreatePopupMenu() else {
                    continue;
                };
                for item in items {
                    let command = match item {
                        MenuItem::Separator => {
                            let _ = AppendMenuW(popup, MF_SEPARATOR, 0, PCWSTR::null());
                            continue;
                        }
                        MenuItem::Submenu(submenu) => {
                            let Ok(sub) = CreatePopupMenu() else { continue };
                            if submenu == Submenu::Recent {
                                self.recent_menu = sub; // filled when it opens
                                self.fill_recent_menu();
                            }
                            for item in submenu.commands() {
                                let mut text = s(item as u32);
                                let keys = self.config.keys.shortcut_text(item);
                                if !keys.is_empty() {
                                    text += &format!("\t{keys}");
                                }
                                let text = wide(&text);
                                let _ = AppendMenuW(
                                    sub,
                                    MF_STRING,
                                    item as usize,
                                    PCWSTR(text.as_ptr()),
                                );
                            }
                            let text = wide(&s(submenu_title(submenu)));
                            let _ =
                                AppendMenuW(popup, MF_POPUP, sub.0 as usize, PCWSTR(text.as_ptr()));
                            continue;
                        }
                        MenuItem::Command(command) => command,
                    };
                    let mut text = s(command as u32);
                    let keys = self.config.keys.shortcut_text(command);
                    if !keys.is_empty() {
                        text += &format!("\t{keys}");
                    }
                    let text = wide(&text);
                    let _ = AppendMenuW(popup, MF_STRING, command as usize, PCWSTR(text.as_ptr()));
                }
                let text = wide(&s(menu_title(menu)));
                let _ = AppendMenuW(bar, MF_POPUP, popup.0 as usize, PCWSTR(text.as_ptr()));
            }
            let old = GetMenu(self.hwnd);
            reentrant(self); // WM_SIZE -> layout()
            let _ = SetMenu(self.hwnd, Some(bar));
            if !old.is_invalid() {
                let _ = DestroyMenu(old);
            }
        }
    }

    pub(super) fn rebuild_accelerators(&mut self) {
        let table: Vec<ACCEL> = self
            .config
            .keys
            .bindings()
            .iter()
            .map(|b| {
                let mut virt = FVIRTKEY;
                if b.chord.ctrl {
                    virt |= FCONTROL;
                }
                if b.chord.shift {
                    virt |= FSHIFT;
                }
                if b.chord.alt {
                    virt |= FALT;
                }
                ACCEL {
                    fVirt: virt,
                    key: b.chord.vk as u16,
                    cmd: b.command as u16,
                }
            })
            .collect();
        unsafe {
            if !self.accelerators.is_invalid() {
                let _ = DestroyAcceleratorTable(self.accelerators);
            }
            self.accelerators = if table.is_empty() {
                HACCEL::default()
            } else {
                CreateAcceleratorTableW(&table).unwrap_or_default()
            };
        }
    }

    pub(super) fn refresh_tabs(&mut self) {
        let items = self
            .docs
            .iter()
            .map(|d| tab_bar::Item {
                id: d.id,
                title: self.title_of(d),
                tip: if d.path.is_empty() {
                    self.title_of(d)
                } else {
                    d.path.clone()
                },
                dirty: d.dirty,
            })
            .collect();
        self.tabs.set_items(items, self.active_id);
        self.sync_unsaved();
        // The file list marks the open documents and follows the active one's folder.
        let open: Vec<String> = self.docs.iter().map(|d| d.path.clone()).collect();
        let active = self
            .active_document()
            .map(|d| d.path.clone())
            .unwrap_or_default();
        self.sidebar.set_documents(&active, &open);
    }

    pub(super) fn update_title(&mut self) {
        let mut title = s(IDS_APP_NAME);
        if let Some(doc) = self.active_document() {
            title = format!(
                "{}{} - {title}",
                if doc.dirty { "● " } else { "" },
                self.title_of(doc)
            );
        }
        let title = wide(&title);
        reentrant(self); // WM_SETTEXT
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(title.as_ptr()));
        }
    }

    pub(super) fn set_status_part(&mut self, part: usize, text: String) {
        self.status_texts[part] = text;
        unsafe {
            SendMessageW(
                self.status,
                SB_SETTEXTW,
                Some(WPARAM(part | SBT_OWNERDRAW as usize)),
                Some(LPARAM(part as isize)),
            );
        }
    }

    pub(super) fn update_status(&mut self) {
        if self.status.is_invalid() {
            return;
        }
        let Some(doc) = self.active_document() else {
            for part in 1..=6 {
                self.set_status_part(part, String::new());
            }
            return;
        };
        let texts = [
            load_string(
                IDS_STATUS_POSITION,
                &[&doc.line.to_string(), &doc.column.to_string()],
            ),
            if doc.selected > 0 {
                load_string(IDS_STATUS_SELECTION, &[&doc.selected.to_string()])
            } else {
                String::new()
            },
            load_string(IDS_STATUS_CHARS, &[&doc.chars.to_string()]),
            encoding_name(doc.format.encoding, doc.format.bom).to_owned(),
            eol_name(doc.format.eol).to_owned(),
            if doc.render_ms >= 0.0 {
                load_string(
                    IDS_STATUS_RENDER,
                    &[&((doc.render_ms + 0.5) as i32).to_string()],
                )
            } else {
                String::new()
            },
        ];
        for (i, text) in texts.into_iter().enumerate() {
            self.set_status_part(i + 1, text);
        }
    }

    pub(super) fn set_status_message(&mut self, text: &str) {
        self.status_hint_tab = 0;
        self.status_texts[0] = text.to_owned();
        if !self.status.is_invalid() {
            unsafe {
                SendMessageW(
                    self.status,
                    SB_SETTEXTW,
                    Some(WPARAM(SBT_OWNERDRAW as usize)),
                    Some(LPARAM(0)),
                );
            }
        }
    }

    /// Takes away a hint set for one tab (see `status_hint_tab`).
    pub(super) fn clear_status_hint(&mut self) {
        if self.status_hint_tab != 0 {
            self.set_status_message("");
        }
    }

    pub(super) fn set_view_mode(&mut self, mode: ViewMode) {
        self.config.settings.view_mode = mode;
        self.send_event("view.setMode", &json!({"mode": view_mode_name(mode)}));
    }
}
