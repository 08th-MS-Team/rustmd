//! Top-level window: menu, toolbar, tab strip, the WebView2 host, status bar and the open documents.
//!
//! Port of src/win/main_window.cpp. The window object is boxed and its address is stored with the
//! window (GWLP_USERDATA), as in the C++ version. Calls that re-enter the window procedure (message
//! boxes, dialogs, menus, DestroyWindow) are marked with `reentrant(self)` and documents are looked up
//! again by id afterwards, as the C++ code did.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::OnceLock;

use rustmd_core::asset_path::{doc_base_url, is_external_web_url};
use rustmd_core::association::{association_cleanup, association_values};
use rustmd_core::bridge_message::{
    make_bridge_error, make_bridge_event, make_bridge_request, make_bridge_response,
    parse_bridge_message, BridgeMessage, MessageType,
};
use rustmd_core::clipboard_html::make_clipboard_html;
use rustmd_core::closed_tabs::ClosedTabs;
use rustmd_core::doc_files::{resolve_doc_path, sort_entries, DirEntryInfo, MAX_EXISTS_PATHS};
use rustmd_core::file_change::{classify_change, ExternalChange, FileStamp};
use rustmd_core::file_tree::folder_of;
use rustmd_core::ini::IniFile;
use rustmd_core::keymap::{
    all_commands, find_command, needs_visible_editor, CommandTarget, KeyChord,
};
use rustmd_core::menu::{menu_layout, Menu, MenuItem, Submenu};
use rustmd_core::outline::{parse_outline, OutlineItem};
use rustmd_core::palette::{is_palette_command, palette_entries};
use rustmd_core::paste_image::{
    decode_base64, image_extension, paste_image_directory, paste_image_file_name, Stamp,
    MAX_PASTE_IMAGE_BYTES,
};
use rustmd_core::path_util::{decode_link_path, file_name, markdown_link_for, parent_directory};
use rustmd_core::session::{parse_session, serialize_session, Session, SessionTab, MAX_MISSED};
use rustmd_core::settings::{
    add_recent_file, clamp_zoom, has_document_extension, has_image_extension, page_setup,
    remove_recent_file, view_mode_name, web_config, ViewMode, MAX_RECENT_FILES,
};
use rustmd_core::text_codec::{
    apply_eol, decode_text, decode_text_as, encode_text, encoding_name, eol_name, Encoding, Eol,
    TextFormat,
};
use rustmd_core::theme::{builtin_theme, resolve_theme, theme_json, theme_kind, ThemeKind};
use rustmd_core::unsaved::text_hash;
use serde_json::{json, Value};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::PrintToPdfCompletedHandler;
use windows::core::{w, Interface, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    GlobalFree, ERROR_FILE_NOT_FOUND, ERROR_FILE_TOO_LARGE, ERROR_SUCCESS, HINSTANCE, HWND, LPARAM,
    LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    FillRect, GetMonitorInfoW, GetStockObject, InvalidateRect, MonitorFromRect, MonitorFromWindow,
    PtInRect, RedrawWindow, ScreenToClient, SetBkMode, SetDCBrushColor, SetTextColor, UpdateWindow,
    DC_BRUSH, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME,
    RDW_INVALIDATE, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesW, GetFullPathNameW, FILE_ATTRIBUTE_DIRECTORY, INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    COPYDATASTRUCT,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW,
    RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_DWORD,
};
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, SetWindowTheme, TaskDialogIndirect, DRAWITEMSTRUCT, ICC_BAR_CLASSES,
    ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, NMHDR, NMTBCUSTOMDRAW, NMTTDISPINFOW, NM_CUSTOMDRAW,
    SBARS_SIZEGRIP, SBT_OWNERDRAW, SB_SETBKCOLOR, SB_SETPARTS, SB_SETTEXTW, STATUSCLASSNAMEW,
    TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TASKDIALOG_BUTTON, TDCBF_OK_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW, TTN_GETDISPINFOW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, SHChangeNotify, ShellExecuteW, HDROP,
    SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::app_config::{exe_directory, AppConfig};
use crate::assets::{find_resource_data, NOTICES_RESOURCE, WEBVIEW2_LICENSE_RESOURCE};
use crate::dark_menu::{handle_dark_menu_bar, set_dark_popup_menus};
use crate::dialogs::{show_file_dialog, FileKind};
use crate::export_dialog::{show_export_dialog, ExportKind};
use crate::file_io::{file_stamp, read_file, read_text, write_file_atomic, Win32LegacyCodec};
use crate::file_tree::read_folder;
use crate::log;
use crate::print_preview::PrintPreviewWindow;
use crate::print_view::PrintView;
use crate::resource::*;
use crate::settings_dialog::{show_settings_dialog, SettingsDialogResult};
use crate::shortcuts_dialog::show_shortcuts_dialog;
use crate::sidebar::{self, Sidebar};
use crate::strings::{error_message, hex, load_string, wide};
use crate::tab_bar::{self, x_lparam, y_lparam, TabBar};
use crate::toolbar::Toolbar;
use crate::ui_colors::UiColors;
use crate::unsaved::{find_orphans, Copies, Current, Found, Orphan};
use crate::util::{
    draw_text, equal_ignore_case, hiword, loword, makewparam, mul_div, reentrant, scale,
};
use crate::web_host::{Callbacks, WebHost};

mod win_fs;
pub(crate) use self::win_fs::data_directory;
use self::win_fs::*;
mod bridge_json;
use self::bridge_json::*;
mod shell;
use self::shell::*;
mod bridge;
mod chrome;
mod documents;
mod export;
mod persist;
mod recover;
use self::recover::write_recovered;

pub const WINDOW_CLASS: PCWSTR = w!("rustmd.MainWindow");
/// WM_COPYDATA dwData for "open these files" sent by a second instance (UTF-16 paths separated by '\n').
pub const COPY_DATA_OPEN_FILES: usize = 0x4D44_5631; // "MDV1"

const SPLITTER_WIDTH: i32 = 4; // px at 96 DPI
const MSG_BRIDGE: u32 = WM_APP + 1; // the inbox has messages
const MSG_WEBVIEW_FAILED: u32 = WM_APP + 2; // wParam = HRESULT
const MSG_CHECK_FILES: u32 = WM_APP + 3; // look for documents changed on disk
const MSG_RECOVER: u32 = WM_APP + 4; // the WebView2 browser / renderer process died
const MSG_FOCUS_DOCUMENT: u32 = WM_APP + 5; // give the keyboard to the page (after an outline click)
const MSG_OPEN_SIDEBAR_FILE: u32 = WM_APP + 6; // open `sidebar_open` (clicked in the file list)
const MSG_SHOW_ERRORS: u32 = WM_APP + 7; // show `deferred_errors` (raised inside a WebView2 event)
const MSG_OPEN_PENDING: u32 = WM_APP + 8; // open `pending_files` (handed over by another process)
const TIMER_FILE_CHECK: usize = 1;
const TIMER_EXIT: usize = 2; // the page did not answer session.get in time
const TIMER_SNAPSHOT: usize = 3;
const TIMER_AUTO_SAVE: usize = 4;
/// Closes the hidden print view once no PDF job has run for a while (design doc 6.8).
const TIMER_PRINT_VIEW: usize = 5;
const PRINT_VIEW_IDLE_MS: u32 = 30_000;
/// After a PDF is written: the view is closed from the message loop (not inside the WebView2 event).
const PRINT_VIEW_DONE_MS: u32 = 10;
const SNAPSHOT_MS: u32 = 5000;
const MAX_CRASHES_PER_MINUTE: usize = 3;

const FILE_CHECK_MS: u32 = 2000;
/// While the window is in the background the timer checks the files only this often (activation checks at once).
const BACKGROUND_FILE_CHECK_MS: u64 = 10_000;
/// A file whose check took this long is not checked again for SLOW_FILE_RETRY_MS (the check runs on the UI thread).
const SLOW_FILE_CHECK_MS: u64 = 500;
const SLOW_FILE_RETRY_MS: u64 = 60_000;
const EXIT_TIMEOUT_MS: u32 = 3000;

fn menu_title(menu: Menu) -> u32 {
    match menu {
        Menu::File => IDS_MENU_FILE,
        Menu::Edit => IDS_MENU_EDIT,
        Menu::View => IDS_MENU_VIEW,
        Menu::Insert => IDS_MENU_INSERT,
        Menu::Tools => IDS_MENU_TOOLS,
        Menu::Help => IDS_MENU_HELP,
    }
}

fn submenu_title(submenu: Submenu) -> u32 {
    match submenu {
        Submenu::Recent => IDS_MENU_RECENT,
        Submenu::Reopen => IDS_MENU_REOPEN,
        Submenu::Association => IDS_MENU_ASSOC,
        Submenu::Heading => IDS_MENU_HEADING,
    }
}

fn s(id: u32) -> String {
    load_string(id, &[])
}

/// The file exists and its time or size differs from what the document was read from or saved as.
fn changed_on_disk(doc: &Document) -> bool {
    let now = file_stamp(&doc.path);
    now.exists && now != doc.stamp
}

/// "保存(&S)..." -> "保存" for tooltips.
pub(crate) fn plain_title(mut title: String) -> String {
    if let Some(paren) = title.find("(&") {
        title.truncate(paren);
    }
    while title.ends_with('.') {
        title.pop();
    }
    title.replace('&', "")
}

/// Windows "app mode" (Settings > Personalization > Colors).
fn system_uses_dark_theme() -> bool {
    let mut value: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && value == 0
}

struct Document {
    id: i32,
    /// Empty = untitled.
    path: String,
    /// "無題 n"
    untitled_no: i32,
    format: TextFormat,
    dirty: bool,
    // Last status reported by the editor.
    line: i32,
    column: i32,
    selected: i32,
    chars: i32,
    render_ms: f64,
    outline: Vec<OutlineItem>,
    current_heading: i32,
    /// File on disk as last read / written (external change detection).
    stamp: FileStamp,
    /// Copy of the unsaved text, to reopen the tab if the WebView2 process dies (design doc 11).
    snapshot: String,
    has_snapshot: bool,
    /// Change counter reported by the editor.
    rev: i32,
    /// `rev` the snapshot was taken at.
    snapshot_rev: i32,
    snapshot_tick: u64,
    /// Changes with every new snapshot: what `unsaved` has written is compared by it.
    snapshot_serial: u64,
    /// Hash of the text an untitled tab had in session.json (`UnsavedTab::origin`).
    origin: Option<u64>,
    /// GetTickCount64 before which the external change check skips this file (its last check was slow).
    check_after: u64,
}

impl Document {
    fn new(id: i32) -> Document {
        Document {
            id,
            path: String::new(),
            untitled_no: 0,
            format: TextFormat::default(),
            dirty: false,
            line: 1,
            column: 1,
            selected: 0,
            chars: 0,
            render_ms: -1.0,
            outline: Vec::new(),
            current_heading: -1,
            stamp: FileStamp::default(),
            snapshot: String::new(),
            has_snapshot: false,
            rev: 0,
            snapshot_rev: -1,
            snapshot_tick: 0,
            snapshot_serial: 0,
            origin: None,
            check_after: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct OpenOptions {
    cursor: i32,
    /// 0-based top line.
    scroll: f64,
    /// Restored untitled text.
    dirty: bool,
    /// false: load in the background (session restore).
    activate: bool,
    /// No error dialog when the file cannot be read (session restore).
    quiet: bool,
}

impl Default for OpenOptions {
    fn default() -> Self {
        OpenOptions {
            cursor: 0,
            scroll: 0.0,
            dirty: false,
            activate: true,
            quiet: false,
        }
    }
}

#[derive(Clone)]
struct PendingSave {
    doc_id: i32,
    path: String,
    /// Continue the close queue afterwards.
    resume_close: bool,
    /// Auto save: problems go to the status bar, no dialogs.
    automatic: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrintOutput {
    Pdf,
    Print,
    Preview,
}

/// What full screen (F11) changed, put back when it ends (design doc 4.2).
struct FullScreen {
    style: i32,
    placement: WINDOWPLACEMENT,
}

type RequestCallback = Box<dyn FnOnce(&mut MainWindow, &BridgeMessage)>;
type Inbox = Rc<RefCell<VecDeque<(String, Vec<String>)>>>;

pub struct MainWindow {
    config: AppConfig,
    /// Language of the resources chosen at start-up (main.rs); the page uses the same one.
    ui_language: String,
    /// WebView2 is created once with this; a change applies after a restart.
    startup_hardware_acceleration: bool,
    hwnd: HWND,
    instance: HINSTANCE,
    accelerators: HACCEL,
    status: HWND,
    status_texts: [String; 7],
    /// The status message is a hint about this tab (0: none). It goes once another tab is shown or
    /// the tab is edited.
    status_hint_tab: i32,
    toolbar: Toolbar,
    sidebar: Sidebar,
    /// File chosen in the sidebar's file list, opened from MSG_OPEN_SIDEBAR_FILE.
    sidebar_open: Option<String>,
    colors: UiColors,
    theme_config: Value,
    dragging_splitter: bool,
    tabs: TabBar,
    web: WebHost,
    legacy_codec: Win32LegacyCodec,
    web_ready: bool,
    /// Files to open once the page is ready: a document added earlier would never get its text.
    pending_files: Vec<String>,
    /// "New" was chosen before the page was ready.
    pending_new: bool,
    /// Messages from the page, handled from the message loop rather than inside the WebView2 callback
    /// (handlers may show modal dialogs).
    inbox: Inbox,

    docs: Vec<Document>,
    active_id: i32,
    next_doc_id: i32,
    next_untitled: i32,

    close_queue: VecDeque<i32>,
    /// Files of closed tabs, for "Reopen closed tab".
    closed_tabs: ClosedTabs,
    exit_after_close: bool,
    /// Saving the session; the window goes away next.
    exiting: bool,
    exit_done: bool,
    checking_files: bool,
    /// The page is being recreated; reopen the documents when it is ready.
    recovering: bool,
    /// The page was ready at least once, so the documents of the last session have been opened again.
    /// Until then session.json is left alone: writing it would replace the last session with nothing.
    session_loaded: bool,
    /// session.json is there but could not be read: it is kept under another name instead of being replaced.
    session_unreadable: bool,
    /// Copies of the unsaved text on disk, in case this run does not end normally (design doc 11).
    unsaved: Copies,
    next_snapshot: u64,
    /// Unsaved tabs of a run that did not end normally, opened when the page is ready.
    recovered: Vec<Found>,
    /// Their files, removed once this run has its own copies.
    orphans: Vec<Orphan>,
    /// Tabs of the last session whose file could not be opened, with their place: written back to session.json.
    missed_tabs: Vec<(usize, SessionTab)>,
    /// Errors raised inside a WebView2 event handler, shown from the message loop (MSG_SHOW_ERRORS): a message box
    /// there would run a nested loop inside the event.
    deferred_errors: Vec<String>,
    crash_times: VecDeque<u64>,
    /// GetTickCount64 of the last external change check.
    last_file_check: u64,
    recent_menu: HMENU,
    next_request_id: i64,
    pending_saves: BTreeMap<i64, PendingSave>,
    requests: BTreeMap<i64, RequestCallback>,
    print_view: PrintView,
    print_preview: PrintPreviewWindow,
    /// Set while the window covers the whole monitor.
    full_screen: Option<FullScreen>,
}

impl MainWindow {
    /// Boxed: the window procedure, the child windows' timers and the WebView2 callbacks keep its address.
    pub fn new(config: AppConfig) -> Box<MainWindow> {
        Box::new(MainWindow {
            ui_language: config.settings.language.clone(),
            startup_hardware_acceleration: config.settings.hardware_acceleration,
            config,
            hwnd: HWND::default(),
            instance: HINSTANCE::default(),
            accelerators: HACCEL::default(),
            status: HWND::default(),
            status_texts: Default::default(),
            status_hint_tab: 0,
            toolbar: Toolbar::default(),
            sidebar: Sidebar::default(),
            sidebar_open: None,
            colors: UiColors::default(),
            theme_config: Value::Null,
            dragging_splitter: false,
            tabs: TabBar::default(),
            web: WebHost::default(),
            legacy_codec: Win32LegacyCodec,
            web_ready: false,
            pending_files: Vec::new(),
            pending_new: false,
            inbox: Rc::new(RefCell::new(VecDeque::new())),
            docs: Vec::new(),
            active_id: 0,
            next_doc_id: 1,
            next_untitled: 1,
            close_queue: VecDeque::new(),
            closed_tabs: ClosedTabs::new(),
            exit_after_close: false,
            exiting: false,
            exit_done: false,
            checking_files: false,
            recovering: false,
            session_loaded: false,
            session_unreadable: false,
            unsaved: Copies::new(unsaved_directory()),
            next_snapshot: 0,
            recovered: Vec::new(),
            orphans: Vec::new(),
            missed_tabs: Vec::new(),
            deferred_errors: Vec::new(),
            crash_times: VecDeque::new(),
            last_file_check: 0,
            recent_menu: HMENU::default(),
            next_request_id: 1,
            pending_saves: BTreeMap::new(),
            requests: BTreeMap::new(),
            print_view: PrintView::default(),
            print_preview: PrintPreviewWindow::default(),
            full_screen: None,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn accelerators(&self) -> HACCEL {
        self.accelerators
    }

    pub fn browser_process_id(&self) -> u32 {
        self.web.browser_process_id()
    }

    fn dpi(&self) -> u32 {
        unsafe { GetDpiForWindow(self.hwnd) }
    }

    /// Creates and shows the window. `files` are opened once the web UI is ready.
    pub fn create(
        &mut self,
        instance: HINSTANCE,
        show_command: SHOW_WINDOW_CMD,
        files: Vec<String>,
    ) -> bool {
        self.instance = instance;
        self.pending_files = files;
        unsafe {
            let controls = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES | ICC_WIN95_CLASSES,
            };
            let _ = InitCommonControlsEx(&controls);
            self.find_unsaved();

            let icon = PCWSTR(IDI_APP as usize as *const u16);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hIcon: LoadIconW(Some(instance), icon).unwrap_or_default(),
                hIconSm: HICON(
                    LoadImageW(
                        Some(instance),
                        icon,
                        IMAGE_ICON,
                        GetSystemMetrics(SM_CXSMICON),
                        GetSystemMetrics(SM_CYSMICON),
                        LR_DEFAULTCOLOR,
                    )
                    .map(|h| h.0)
                    .unwrap_or_default(),
                ),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                lpszClassName: WINDOW_CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                return false;
            }
            log::write("startup: window class registered");

            // Restore the saved placement when it is still on a connected monitor.
            let st = &self.config.settings;
            let (mut x, mut y, mut w, mut h) =
                (CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT);
            if st.window_width > 200 && st.window_height > 150 {
                let saved = RECT {
                    left: st.window_x,
                    top: st.window_y,
                    right: st.window_x + st.window_width,
                    bottom: st.window_y + st.window_height,
                };
                if !MonitorFromRect(&saved, MONITOR_DEFAULTTONULL).is_invalid() {
                    (x, y, w, h) = (st.window_x, st.window_y, st.window_width, st.window_height);
                }
            }
            let maximized = st.window_maximized;
            // The native frame is shown immediately; WebView2 is created asynchronously afterwards (design doc 6.1).
            let title = wide(&s(IDS_APP_NAME));
            let this = self as *mut MainWindow;
            if CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WINDOW_CLASS,
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(instance),
                Some(this as *const _),
            )
            .is_err()
            {
                return false;
            }

            let dpi = self.dpi();
            log::write("startup: main window created");
            // Started before the child windows and the first paint: creating the WebView2 controller takes most
            // of the startup time and needs only this window. A failure is reported once the window is shown.
            let web = self.begin_web_host();
            self.toolbar.create(self.hwnd, instance, dpi);
            self.tabs.create(self.hwnd, instance, dpi);
            self.sidebar.create(self.hwnd, instance);
            self.status = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                STATUSCLASSNAMEW,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WINDOW_STYLE(SBARS_SIZEGRIP),
                0,
                0,
                0,
                0,
                Some(self.hwnd),
                None,
                Some(instance),
                None,
            )
            .unwrap_or_default();
            DragAcceptFiles(self.hwnd, true);
            log::write("startup: child windows created");

            self.apply_settings(false);
            self.update_title();
            let command = if maximized
                && show_command != SW_SHOWMINIMIZED
                && show_command != SW_SHOWMINNOACTIVE
            {
                SW_SHOWMAXIMIZED
            } else {
                show_command
            };
            reentrant(self); // WM_SIZE -> layout()
            let _ = ShowWindow(self.hwnd, command);
            let _ = UpdateWindow(self.hwnd);
            log::write("startup: window shown");

            SetTimer(Some(self.hwnd), TIMER_FILE_CHECK, FILE_CHECK_MS, None);
            SetTimer(Some(self.hwnd), TIMER_SNAPSHOT, SNAPSHOT_MS, None);
            self.web_host_started(web)
        }
    }

    /// Starts the WebView2 host again (after a crashed browser process).
    fn start_web_host(&mut self) -> bool {
        let hr = self.begin_web_host();
        self.web_host_started(hr)
    }

    fn web_host_started(&mut self, hr: HRESULT) -> bool {
        if hr.is_err() {
            self.on_web_view_failed(hr);
            return false;
        }
        self.layout();
        true
    }

    /// Starts creating the WebView2 environment; its callbacks arrive through the message loop.
    fn begin_web_host(&mut self) -> HRESULT {
        let this = self as *mut MainWindow;
        let hwnd = self.hwnd;
        let inbox = self.inbox.clone();
        // The callbacks run inside WebView2 events on the UI thread. Most only post a message, so the work
        // (which may show dialogs) happens from the message loop; the two that read state do so through
        // the window's address, as the C++ lambdas captured `this`.
        let callbacks = Callbacks {
            on_message: Box::new(move |message, dropped| {
                inbox.borrow_mut().push_back((message, dropped));
                unsafe {
                    let _ = PostMessageW(Some(hwnd), MSG_BRIDGE, WPARAM(0), LPARAM(0));
                }
            }),
            on_accelerator: Box::new(move |vk, ctrl, shift, alt| {
                // SAFETY: read-only; the window outlives its WebView2 host.
                let command = unsafe {
                    (*this)
                        .config
                        .keys
                        .lookup(&KeyChord::new(ctrl, shift, alt, vk))
                };
                if command == 0 {
                    return false;
                }
                // Posted, not sent: commands may open modal dialogs, which must not run inside the WebView2 callback.
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_COMMAND,
                        makewparam(command as u32, 1),
                        LPARAM(0),
                    );
                }
                true
            }),
            on_external_link: Box::new(move |url| shell_open(hwnd, url, None)),
            on_init_failed: Box::new(move |hr| unsafe {
                let _ = PostMessageW(
                    Some(hwnd),
                    MSG_WEBVIEW_FAILED,
                    WPARAM(hr.0 as u32 as usize),
                    LPARAM(0),
                );
            }),
            on_process_failed: Box::new(move |_| unsafe {
                let _ = PostMessageW(Some(hwnd), MSG_RECOVER, WPARAM(0), LPARAM(0));
            }),
            resolve_doc_file: Box::new(move |tab_id, relative| {
                // Only files below the folder of a saved document (design doc 10).
                // SAFETY: read-only; the window outlives its WebView2 host.
                let doc = unsafe { (*this).find(tab_id) }?;
                if doc.path.is_empty() {
                    return None;
                }
                let folder = &doc.path[..doc.path.rfind(['\\', '/']).unwrap_or(doc.path.len())];
                let path = full_path(&format!("{folder}\\{relative}"));
                let (p, f): (Vec<u16>, Vec<u16>) = (
                    path.encode_utf16().collect(),
                    folder.encode_utf16().collect(),
                );
                if p.len() <= f.len() + 1
                    || !equal_ignore_case(&String::from_utf16_lossy(&p[..f.len()]), folder)
                    || p[f.len()] != b'\\' as u16
                {
                    return None;
                }
                (exists(&path) && !is_directory(&path)).then_some(path)
            }),
        };
        let user_data = format!("{}\\WebView2", data_directory());
        log::write("startup: creating the WebView2 environment");
        self.web.create(
            self.hwnd,
            &user_data,
            self.colors.content,
            self.config.settings.hardware_acceleration,
            callbacks,
        )
    }

    fn handle_message(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if let Some(result) = handle_dark_menu_bar(self.hwnd, message, wparam, lparam, &self.colors)
        {
            return result;
        }
        let zero = LRESULT(0);
        unsafe {
            match message {
                WM_SIZE => {
                    if wparam.0 as u32 == SIZE_MINIMIZED {
                        self.web.set_minimized(true);
                        return zero;
                    }
                    self.web.set_minimized(false);
                    self.layout();
                    return zero;
                }
                WM_MOVE | WM_MOVING => self.web.notify_moved(),
                WM_SETFOCUS => {
                    self.web.focus();
                    return zero;
                }
                WM_DPICHANGED => {
                    let dpi = hiword(wparam.0);
                    self.toolbar.set_dpi(dpi);
                    self.tabs.set_dpi(dpi);
                    self.sidebar.set_dpi(dpi);
                    if self.full_screen.is_some() {
                        // The suggested rectangle is for a framed window; keep covering the monitor.
                        self.fit_full_screen();
                        self.layout();
                        return zero;
                    }
                    let rc = *(lparam.0 as *const RECT);
                    reentrant(self);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    self.layout();
                    return zero;
                }
                WM_COMMAND => {
                    if lparam.0 != 0 && HWND(lparam.0 as *mut _) == self.sidebar.filter_hwnd() {
                        if hiword(wparam.0) == EN_CHANGE {
                            self.sidebar.on_filter_changed();
                        }
                        return zero;
                    }
                    if lparam.0 == 0 || hiword(wparam.0) == BN_CLICKED {
                        self.on_command(loword(wparam.0) as i32);
                    }
                    return zero;
                }
                WM_CTLCOLOREDIT => {
                    if HWND(lparam.0 as *mut _) == self.sidebar.filter_hwnd() {
                        return LRESULT(
                            self.sidebar.on_ctl_color(HDC(wparam.0 as *mut _)).0 as isize,
                        );
                    }
                }
                WM_NOTIFY => return self.on_notify(lparam.0 as *const NMHDR, lparam),
                WM_DRAWITEM => {
                    // Status bar parts are owner-drawn so they follow the theme colors.
                    let draw = lparam.0 as *const DRAWITEMSTRUCT;
                    if !draw.is_null() && (*draw).hwndItem == self.status {
                        let draw = &*draw;
                        SetDCBrushColor(draw.hDC, self.colors.background);
                        FillRect(draw.hDC, &draw.rcItem, HBRUSH(GetStockObject(DC_BRUSH).0));
                        let part = draw.itemID as usize;
                        if part < self.status_texts.len() {
                            let mut text = draw.rcItem;
                            text.left += scale(4, self.dpi());
                            SetBkMode(draw.hDC, TRANSPARENT);
                            SetTextColor(draw.hDC, self.colors.text);
                            draw_text(
                                draw.hDC,
                                &self.status_texts[part],
                                &mut text,
                                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                            );
                        }
                        return LRESULT(1);
                    }
                }
                WM_ERASEBKGND => {
                    // Only the sidebar splitter gap is visible; children cover the rest.
                    let mut rc = RECT::default();
                    let _ = GetClientRect(self.hwnd, &mut rc);
                    let dc = HDC(wparam.0 as *mut _);
                    SetDCBrushColor(dc, self.colors.border);
                    FillRect(dc, &rc, HBRUSH(GetStockObject(DC_BRUSH).0));
                    return LRESULT(1);
                }
                WM_SETCURSOR => {
                    if loword(lparam.0 as usize) == HTCLIENT
                        && HWND(wparam.0 as *mut _) == self.hwnd
                    {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = ScreenToClient(self.hwnd, &mut pt);
                        let splitter = self.splitter_rect();
                        if PtInRect(&splitter, pt).as_bool() {
                            SetCursor(LoadCursorW(None, IDC_SIZEWE).ok());
                            return LRESULT(1);
                        }
                    }
                }
                WM_LBUTTONDOWN => {
                    let pt = POINT {
                        x: x_lparam(lparam),
                        y: y_lparam(lparam),
                    };
                    let splitter = self.splitter_rect();
                    if PtInRect(&splitter, pt).as_bool() {
                        self.dragging_splitter = true;
                        SetCapture(self.hwnd);
                    }
                    return zero;
                }
                WM_MOUSEMOVE => {
                    if self.dragging_splitter {
                        let mut rc = RECT::default();
                        let _ = GetClientRect(self.hwnd, &mut rc);
                        let dpi = self.dpi() as i32;
                        let min = mul_div(80, dpi, 96);
                        let x = x_lparam(lparam).clamp(min, (rc.right / 2).max(min));
                        self.config.settings.sidebar_width = mul_div(x, 96, dpi);
                        self.layout();
                    }
                    return zero;
                }
                WM_LBUTTONUP | WM_CAPTURECHANGED => {
                    if self.dragging_splitter {
                        self.dragging_splitter = false;
                        if message == WM_LBUTTONUP {
                            let _ = ReleaseCapture();
                        }
                    }
                    return zero;
                }
                WM_SETTINGCHANGE => {
                    // Light / dark app mode switched in Windows settings.
                    if lparam.0 != 0
                        && crate::strings::from_pwstr(lparam.0 as *const u16) == "ImmersiveColorSet"
                        && theme_kind(&self.config.settings.theme_name) == ThemeKind::System
                    {
                        let mut warnings = Vec::new();
                        self.apply_theme(&mut warnings);
                        self.send_event("config.apply", &json!({"theme": self.theme_config}));
                    }
                }
                WM_DISPLAYCHANGE => {
                    if self.full_screen.is_some() {
                        self.fit_full_screen();
                    }
                }
                WM_INITMENUPOPUP => {
                    self.on_init_menu_popup(HMENU(wparam.0 as *mut _));
                    return zero;
                }
                WM_DROPFILES => {
                    let drop = HDROP(wparam.0 as *mut _);
                    let count = DragQueryFileW(drop, 0xFFFF_FFFF, None);
                    let mut paths = Vec::new();
                    for i in 0..count {
                        let n = DragQueryFileW(drop, i, None) as usize;
                        let mut buffer = vec![0u16; n + 1];
                        DragQueryFileW(drop, i, Some(&mut buffer));
                        paths.push(String::from_utf16_lossy(&buffer[..n]));
                    }
                    DragFinish(drop);
                    for path in paths {
                        if !is_directory(&path) {
                            self.open_path(&path, OpenOptions::default());
                        }
                    }
                    return zero;
                }
                WM_COPYDATA => {
                    let data = lparam.0 as *const COPYDATASTRUCT;
                    if data.is_null() || (*data).dwData != COPY_DATA_OPEN_FILES {
                        return zero;
                    }
                    if self.exiting {
                        return zero; // refused: the sender waits for the end and opens them itself
                    }
                    let data = &*data;
                    let all = if data.lpData.is_null() || data.cbData < 2 {
                        String::new()
                    } else {
                        String::from_utf16_lossy(std::slice::from_raw_parts(
                            data.lpData as *const u16,
                            data.cbData as usize / 2,
                        ))
                    };
                    self.pending_files
                        .extend(all.split('\n').filter(|p| !p.is_empty()).map(str::to_owned));
                    // Not opened here: the sender waits, and opening may load for long or show an error.
                    let _ = PostMessageW(Some(self.hwnd), MSG_OPEN_PENDING, WPARAM(0), LPARAM(0));
                    return LRESULT(1);
                }
                MSG_BRIDGE => {
                    self.drain_inbox();
                    return zero;
                }
                MSG_WEBVIEW_FAILED => {
                    self.on_web_view_failed(HRESULT(wparam.0 as u32 as i32));
                    return zero;
                }
                WM_ACTIVATEAPP => {
                    // Posted: a reload question must not be shown while activation is being processed.
                    if wparam.0 != 0 {
                        let _ =
                            PostMessageW(Some(self.hwnd), MSG_CHECK_FILES, WPARAM(0), LPARAM(0));
                    }
                }
                MSG_CHECK_FILES => {
                    self.check_external_changes();
                    self.sidebar.refresh_files();
                    return zero;
                }
                MSG_RECOVER => {
                    self.on_process_failed();
                    return zero;
                }
                MSG_SHOW_ERRORS => {
                    for text in std::mem::take(&mut self.deferred_errors) {
                        self.show_error(&text);
                    }
                    return zero;
                }
                MSG_OPEN_PENDING => {
                    if self.web_ready && !self.exiting {
                        self.open_pending_files();
                    }
                    return zero;
                }
                MSG_FOCUS_DOCUMENT => {
                    self.web.focus();
                    return zero;
                }
                MSG_OPEN_SIDEBAR_FILE => {
                    if let Some(path) = self.sidebar_open.take() {
                        if self.open_path(&path, OpenOptions::default()) != 0 {
                            self.web.focus();
                        } else {
                            self.sidebar.refresh_files(); // it may have been deleted
                        }
                    }
                    return zero;
                }
                WM_TIMER => {
                    match wparam.0 {
                        TIMER_FILE_CHECK => self.on_file_check_timer(),
                        TIMER_EXIT => self.complete_exit(None),
                        TIMER_SNAPSHOT => {
                            self.take_snapshots();
                            self.sync_unsaved();
                        }
                        TIMER_AUTO_SAVE => self.auto_save(),
                        TIMER_PRINT_VIEW => self.release_print_view(),
                        _ => {}
                    }
                    return zero;
                }
                tab_bar::WM_TAB_SELECT => {
                    self.activate(wparam.0 as i32);
                    return zero;
                }
                tab_bar::WM_TAB_CLOSE => {
                    self.request_close(vec![wparam.0 as i32], false);
                    return zero;
                }
                tab_bar::WM_TAB_CONTEXT_MENU => {
                    let screen = POINT {
                        x: x_lparam(lparam),
                        y: y_lparam(lparam),
                    };
                    self.show_tab_menu(wparam.0 as i32, screen);
                    return zero;
                }
                tab_bar::WM_TAB_MOVE => {
                    let (id, index) = (wparam.0 as i32, lparam.0 as i32);
                    let from = self.index_of(id);
                    if from >= 0
                        && index >= 0
                        && (index as usize) < self.docs.len()
                        && from != index
                    {
                        let moved = self.docs.remove(from as usize);
                        self.docs.insert(index as usize, moved);
                        self.refresh_tabs();
                    }
                    return zero;
                }
                tab_bar::WM_TAB_NEW => {
                    self.new_document();
                    return zero;
                }
                WM_CLOSE => {
                    if self.exiting {
                        return zero;
                    }
                    if !self.web_ready && self.session_loaded {
                        // The page is gone (stopped after repeated crashes, or being recreated): nothing can
                        // be saved through it, so the last snapshots are written to files instead of asking.
                        let rescued = self.rescue_unsaved();
                        if !rescued.is_empty() {
                            self.show_warning(&load_string(
                                IDS_WARN_RESCUED,
                                &[&rescued.join("\n")],
                            ));
                        }
                        self.finish_exit();
                        return zero;
                    }
                    let dirty = self.unsaved_to_ask();
                    self.request_close(dirty, true);
                    return zero;
                }
                WM_QUERYENDSESSION => {
                    // Sign-out or shutdown. Unsaved tabs that would be asked about hold it up: the reason shows in
                    // the system's list, and the usual questions come up. A critical shutdown is not held up.
                    let critical = (lparam.0 as u32) & ENDSESSION_CRITICAL != 0;
                    if !critical
                        && self.web_ready
                        && !self.exiting
                        && !self.unsaved_to_ask().is_empty()
                    {
                        let reason = wide(&s(IDS_SHUTDOWN_UNSAVED));
                        let _ = ShutdownBlockReasonCreate(self.hwnd, PCWSTR(reason.as_ptr()));
                        let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                        return zero;
                    }
                    return LRESULT(1);
                }
                WM_ENDSESSION => {
                    if wparam.0 == 0 {
                        // The sign-out or shutdown was cancelled.
                        let _ = ShutdownBlockReasonDestroy(self.hwnd);
                    } else {
                        self.end_session();
                    }
                    return zero;
                }
                WM_DESTROY => {
                    for timer in [
                        TIMER_FILE_CHECK,
                        TIMER_EXIT,
                        TIMER_SNAPSHOT,
                        TIMER_AUTO_SAVE,
                        TIMER_PRINT_VIEW,
                    ] {
                        let _ = KillTimer(Some(self.hwnd), timer);
                    }
                    self.save_config();
                    self.print_view.close();
                    self.print_preview.close();
                    self.web.close();
                    PostQuitMessage(0);
                    return zero;
                }
                _ => {}
            }
            DefWindowProcW(self.hwnd, message, wparam, lparam)
        }
    }

    fn on_sidebar_event(&mut self, event: Option<sidebar::Event>) {
        match event {
            Some(sidebar::Event::Jump { line, focus }) => {
                if self.active_id != 0 {
                    self.send_event(
                        "outline.jump",
                        &json!({"tabId": self.active_id, "line": line}),
                    );
                    // Posted: the tree view sets the focus to itself while it handles the click.
                    // The page puts it in the pane that shows the heading (outline.jump).
                    if focus {
                        let _ = unsafe {
                            PostMessageW(Some(self.hwnd), MSG_FOCUS_DOCUMENT, WPARAM(0), LPARAM(0))
                        };
                    }
                }
            }
            Some(sidebar::Event::LevelChanged(level)) => self.config.settings.outline_level = level,
            Some(sidebar::Event::Open(path)) => {
                // Posted: opening may show an error, and the tree view is still handling the click.
                self.sidebar_open = Some(path);
                let _ = unsafe {
                    PostMessageW(Some(self.hwnd), MSG_OPEN_SIDEBAR_FILE, WPARAM(0), LPARAM(0))
                };
            }
            Some(sidebar::Event::ModeChanged(files)) => {
                self.config.settings.sidebar_files = files;
            }
            None => {}
        }
    }

    /// A key pressed in the sidebar's filter box, before it is translated (Enter and Down move to the results,
    /// design doc 6.5). True when it was used.
    pub fn on_filter_key(&mut self, msg: &MSG) -> bool {
        if msg.message != WM_KEYDOWN || msg.hwnd != self.sidebar.filter_hwnd() {
            return false;
        }
        reentrant(self); // moving the focus notifies this window
        let Some(event) = self.sidebar.on_filter_key(msg.wParam.0 as u16) else {
            return false;
        };
        self.on_sidebar_event(event);
        true
    }

    unsafe fn on_notify(&mut self, header: *const NMHDR, lparam: LPARAM) -> LRESULT {
        if header.is_null() {
            return LRESULT(0);
        }
        let h = &*header;
        if self.sidebar.owns(h.hwndFrom) {
            let (result, event) = self.sidebar.on_notify(header);
            self.on_sidebar_event(event);
            return result;
        }
        if h.hwndFrom == self.toolbar.hwnd() && h.code == NM_CUSTOMDRAW {
            return self
                .toolbar
                .on_custom_draw(&*(lparam.0 as *const NMTBCUSTOMDRAW));
        }
        if h.code == TTN_GETDISPINFOW {
            // Toolbar tooltip: command title plus its shortcut. The text must outlive this call.
            thread_local! {
                static TOOLTIP: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
            }
            let info = &mut *(lparam.0 as *mut NMTTDISPINFOW);
            let command = h.idFrom as i32;
            let mut text = plain_title(s(command as u32));
            let keys = self.config.keys.shortcut_text(command);
            if !keys.is_empty() {
                text += &format!(" ({keys})");
            }
            TOOLTIP.with_borrow_mut(|t| {
                *t = wide(&text);
                info.lpszText = PWSTR(t.as_mut_ptr());
            });
            return LRESULT(0);
        }
        LRESULT(0)
    }

    fn on_command(&mut self, id: i32) {
        if let Some(info) = find_command(id) {
            if info.target == CommandTarget::Editor {
                if self.web_ready && self.active_id != 0 {
                    self.send_event("editor.command", &json!({"name": info.name}));
                }
                return;
            }
        }
        if (CMD_RECENT_FIRST..CMD_RECENT_FIRST + MAX_RECENT_FILES as i32).contains(&id) {
            self.open_recent((id - CMD_RECENT_FIRST) as usize);
            return;
        }
        if (CMD_TAB_1..=CMD_TAB_9).contains(&id) {
            let index = (id - CMD_TAB_1) as usize;
            if let Some(doc) = self.docs.get(index) {
                let id = doc.id;
                self.activate(id);
            }
            return;
        }
        match id {
            CMD_FILE_NEW => self.new_document(),
            CMD_FILE_OPEN => self.open_with_dialog(),
            CMD_FILE_SAVE => {
                self.start_save(self.active_id, false, false, false);
            }
            CMD_FILE_SAVE_AS => {
                self.start_save(self.active_id, true, false, false);
            }
            CMD_FILE_SAVE_ALL => self.save_all(),
            CMD_FILE_RELOAD => {
                if self.confirm_reload_command() {
                    self.reload_document(self.active_id, None);
                }
            }
            CMD_TAB_CLOSE => {
                if self.active_id != 0 {
                    self.request_close(vec![self.active_id], false);
                }
            }
            CMD_TAB_REOPEN => self.reopen_closed_tab(),
            CMD_FILE_EXIT => unsafe {
                reentrant(self);
                SendMessageW(self.hwnd, WM_CLOSE, None, None);
            },
            CMD_EXPORT_HTML => self.export_html(),
            CMD_EXPORT_PDF => self.export_printed(PrintOutput::Pdf),
            CMD_PRINT_PREVIEW => self.export_printed(PrintOutput::Preview),
            CMD_PRINT => self.export_printed(PrintOutput::Print),
            CMD_COPY_HTML => self.copy_as_html(),
            CMD_TAB_NEXT => self.activate_by_offset(1),
            CMD_TAB_PREV => self.activate_by_offset(-1),
            CMD_VIEW_SPLIT => self.set_view_mode(ViewMode::Split),
            CMD_VIEW_SPLIT_VERTICAL => self.set_view_mode(ViewMode::SplitVertical),
            CMD_VIEW_EDITOR_ONLY => self.set_view_mode(ViewMode::EditorOnly),
            CMD_VIEW_PREVIEW_ONLY => self.set_view_mode(ViewMode::PreviewOnly),
            CMD_TOGGLE_TOOLBAR => {
                self.config.settings.show_toolbar = !self.config.settings.show_toolbar;
                self.layout();
            }
            CMD_TOGGLE_STATUSBAR => {
                self.config.settings.show_statusbar = !self.config.settings.show_statusbar;
                self.layout();
            }
            CMD_TOGGLE_SIDEBAR => {
                self.config.settings.show_sidebar = !self.config.settings.show_sidebar;
                self.layout();
            }
            CMD_SIDEBAR_FILES => {
                // Shows the file list (and the sidebar if hidden), or goes back to the headings.
                let st = &mut self.config.settings;
                let files = !(st.show_sidebar && st.sidebar_files);
                st.sidebar_files = files;
                if files {
                    st.show_sidebar = true;
                }
                reentrant(self); // the filter box's EN_CHANGE comes back here
                self.sidebar.set_files_mode(files);
                self.layout();
                if files {
                    self.sidebar.focus_tree();
                }
            }
            CMD_THEME_LIGHT | CMD_THEME_DARK | CMD_THEME_SYSTEM => {
                self.config.settings.theme_name = match id {
                    CMD_THEME_LIGHT => "Light",
                    CMD_THEME_DARK => "Dark",
                    _ => "System",
                }
                .into();
                let mut warnings = Vec::new();
                self.apply_theme(&mut warnings);
                self.send_event("config.apply", &json!({"theme": self.theme_config}));
            }
            CMD_TOGGLE_WORD_WRAP
            | CMD_TOGGLE_LINE_NUMBERS
            | CMD_TOGGLE_WHITESPACE
            | CMD_TOGGLE_VIM
            | CMD_TOGGLE_FOCUS_MODE => {
                let st = &mut self.config.settings;
                let flag = match id {
                    CMD_TOGGLE_WORD_WRAP => &mut st.word_wrap,
                    CMD_TOGGLE_LINE_NUMBERS => &mut st.line_numbers,
                    CMD_TOGGLE_VIM => &mut st.vi_mode,
                    CMD_TOGGLE_FOCUS_MODE => &mut st.focus_mode,
                    _ => &mut st.show_whitespace,
                };
                *flag = !*flag;
                let editor = json!({
                    "wordWrap": st.word_wrap,
                    "lineNumbers": st.line_numbers,
                    "showWhitespace": st.show_whitespace,
                    "vim": st.vi_mode,
                    "focusMode": st.focus_mode,
                });
                self.send_event("config.apply", &json!({"editor": editor}));
            }
            CMD_TOGGLE_FULL_SCREEN => self.toggle_full_screen(),
            CMD_TOGGLE_SYNC_SCROLL => {
                let on = !self.config.settings.sync_scroll;
                self.config.settings.sync_scroll = on;
                self.toolbar.set_checked(CMD_TOGGLE_SYNC_SCROLL, on);
                self.send_event("config.apply", &json!({"preview": {"syncScroll": on}}));
            }
            CMD_OPEN_SETTINGS_FILE => {
                self.save_config(); // makes sure the file exists
                let path = self.config.path().to_owned();
                self.open_path(&path, OpenOptions::default());
            }
            CMD_RELOAD_SETTINGS => {
                self.config.load();
                self.apply_settings(true);
            }
            CMD_REOPEN_UTF8 | CMD_REOPEN_UTF16LE | CMD_REOPEN_UTF16BE | CMD_REOPEN_SJIS => {
                if self.confirm_reload_command() {
                    let encoding = match id {
                        CMD_REOPEN_UTF8 => Encoding::Utf8,
                        CMD_REOPEN_UTF16LE => Encoding::Utf16LE,
                        CMD_REOPEN_UTF16BE => Encoding::Utf16BE,
                        _ => Encoding::Cp932,
                    };
                    self.reload_document(self.active_id, Some(encoding));
                }
            }
            CMD_RECENT_CLEAR => self.config.settings.recent_files.clear(),
            CMD_ASSOC_REGISTER | CMD_ASSOC_UNREGISTER => {
                self.set_association(id == CMD_ASSOC_REGISTER)
            }
            CMD_SETTINGS => self.show_settings(),
            CMD_COMMAND_PALETTE => self.open_command_palette(),
            CMD_HELP_ABOUT => self.show_about(),
            CMD_HELP_SHORTCUTS => {
                reentrant(self);
                show_shortcuts_dialog(self.hwnd, self.instance, &self.config.keys);
            }
            _ => {}
        }
    }

    fn on_web_view_failed(&mut self, hr: HRESULT) {
        log::write(&format!("WebView2 initialization failed: 0x{}", hex(hr.0)));
        let text = if hr == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) {
            s(IDS_ERR_WEBVIEW_MISSING)
        } else {
            load_string(IDS_ERR_WEBVIEW_INIT, &[&hex(hr.0)])
        };
        if self.session_loaded && !self.exiting {
            // The page could not be recreated after a crash: keep what can be kept before the window goes.
            let rescued = self.rescue_unsaved();
            let text = if rescued.is_empty() {
                text
            } else {
                format!(
                    "{text}\n\n{}",
                    load_string(IDS_WARN_RESCUED, &[&rescued.join("\n")])
                )
            };
            self.show_error(&text);
            self.exiting = true;
            self.complete_exit(None);
            return;
        }
        self.show_error(&text);
        reentrant(self);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    // --- Documents ---------------------------------------------------------------------------------

    // --- Session ------------------------------------------------------------------------------------

    // --- External changes (design doc 6.9) ---------------------------------------------------------

    // --- Recovery after a WebView2 crash (design doc 11) -------------------------------------------

    // --- Auto save / recent files / association ------------------------------------------------------

    // --- Settings dialog / about -------------------------------------------------------------------

    // --- Export / print (design doc 6.8) -------------------------------------------------------------

    // --- UI state ----------------------------------------------------------------------------------

    fn sidebar_width_px(&self) -> i32 {
        scale(self.config.settings.sidebar_width, self.dpi())
    }

    fn splitter_rect(&self) -> RECT {
        if !self.config.settings.show_sidebar || self.sidebar.hwnd().is_invalid() {
            return RECT::default();
        }
        let sidebar = self.sidebar.bounds();
        let width = scale(SPLITTER_WIDTH, self.dpi());
        RECT {
            left: sidebar.right,
            top: sidebar.top,
            right: sidebar.right + width,
            bottom: sidebar.bottom,
        }
    }

    fn layout(&mut self) {
        if self.hwnd.is_invalid() {
            return;
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let (mut top, mut bottom) = (0, rc.bottom);
        let st = &self.config.settings;
        let (show_toolbar, show_statusbar, show_sidebar) =
            (st.show_toolbar, st.show_statusbar, st.show_sidebar);
        let dpi = self.dpi() as i32;
        unsafe {
            if !self.toolbar.hwnd().is_invalid() {
                let _ = ShowWindow(
                    self.toolbar.hwnd(),
                    if show_toolbar { SW_SHOWNA } else { SW_HIDE },
                );
                if show_toolbar {
                    let h = self.toolbar.height();
                    let _ = MoveWindow(self.toolbar.hwnd(), 0, top, rc.right, h, true);
                    top += h;
                }
            }
            if !self.tabs.hwnd().is_invalid() {
                let h = self.tabs.height();
                let _ = MoveWindow(self.tabs.hwnd(), 0, top, rc.right, h, true);
                top += h;
            }
            if !self.status.is_invalid() {
                let _ = ShowWindow(
                    self.status,
                    if show_statusbar { SW_SHOWNA } else { SW_HIDE },
                );
                if show_statusbar {
                    SendMessageW(self.status, WM_SIZE, None, None); // the status bar positions itself at the bottom
                    let mut sr = RECT::default();
                    let _ = GetWindowRect(self.status, &mut sr);
                    bottom -= sr.bottom - sr.top;
                    // Parts: message | position | selection | chars | encoding | eol | render time.
                    let widths = [110, 80, 100, 100, 50, 70];
                    let mut edges = [0i32; 7];
                    let mut right = rc.right - mul_div(18, dpi, 96);
                    for i in (0..6).rev() {
                        edges[i + 1] = right;
                        right -= mul_div(widths[i], dpi, 96);
                    }
                    edges[0] = right.max(0);
                    SendMessageW(
                        self.status,
                        SB_SETPARTS,
                        Some(WPARAM(7)),
                        Some(LPARAM(edges.as_ptr() as isize)),
                    );
                    self.update_status();
                }
            }
        }
        let mut left = 0;
        if !self.sidebar.hwnd().is_invalid() {
            self.sidebar.show(show_sidebar);
            if show_sidebar {
                let width = self.sidebar_width_px().min(rc.right / 2);
                self.sidebar.move_to(RECT {
                    left: 0,
                    top,
                    right: width,
                    bottom: bottom.max(top),
                });
                left = width + mul_div(SPLITTER_WIDTH, dpi, 96);
                // The gap between sidebar and WebView is the (main window's) splitter.
                let gap = RECT {
                    left: width,
                    top,
                    right: left,
                    bottom,
                };
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), Some(&gap), true);
                }
            }
        }
        self.web.resize(RECT {
            left,
            top,
            right: rc.right,
            bottom: bottom.max(top),
        });
    }

    fn show_error(&mut self, text: &str) {
        log::write(&format!("error: {text}"));
        reentrant(self);
        message_box(self.hwnd, text, MB_OK | MB_ICONERROR);
    }

    /// `show_error` for code running inside a WebView2 event handler (print view, PrintToPdf completion).
    fn show_error_later(&mut self, text: String) {
        log::write(&format!("error (deferred): {text}"));
        self.deferred_errors.push(text);
        if self.deferred_errors.len() == 1 {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), MSG_SHOW_ERRORS, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn show_warning(&mut self, text: &str) {
        log::write(&format!("warning: {text}"));
        reentrant(self);
        message_box(self.hwnd, text, MB_OK | MB_ICONWARNING);
    }

    /// F11: covers the monitor without the title bar and the frame, or puts the window back. The menu,
    /// toolbar, tabs, sidebar and status bar stay as they are. Not saved in the INI file.
    fn toggle_full_screen(&mut self) {
        unsafe {
            if let Some(saved) = self.full_screen.take() {
                reentrant(self);
                SetWindowLongW(self.hwnd, GWL_STYLE, saved.style);
                let _ = SetWindowPlacement(self.hwnd, &saved.placement);
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                );
                return;
            }
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(self.hwnd, &mut placement).is_err() {
                return;
            }
            let style = GetWindowLongW(self.hwnd, GWL_STYLE);
            self.full_screen = Some(FullScreen { style, placement });
            reentrant(self);
            SetWindowLongW(
                self.hwnd,
                GWL_STYLE,
                style & !(WS_OVERLAPPEDWINDOW.0 as i32),
            );
            self.fit_full_screen();
        }
    }

    /// Sizes the window to the whole monitor it is on (full screen).
    fn fit_full_screen(&mut self) {
        unsafe {
            let monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return;
            }
            let r = info.rcMonitor;
            reentrant(self);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let this: *mut MainWindow = if message == WM_NCCREATE {
        let create = &*(lparam.0 as *const CREATESTRUCTW);
        let this = create.lpCreateParams as *mut MainWindow;
        (*this).hwnd = hwnd;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, this as isize);
        this
    } else {
        GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MainWindow
    };
    if this.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    // Rust code here does not unwind across this boundary: the release build aborts on panic, and the
    // handlers avoid panicking on bad input (the C++ version caught exceptions here instead).
    (*this).handle_message(message, wparam, lparam)
}
