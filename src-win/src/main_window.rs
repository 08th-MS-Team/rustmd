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
use rustmd_core::ini::IniFile;
use rustmd_core::keymap::{find_command, CommandTarget, KeyChord};
use rustmd_core::menu::{menu_layout, Menu, MenuItem, Submenu};
use rustmd_core::outline::{parse_outline, OutlineItem};
use rustmd_core::palette::{is_palette_command, palette_entries};
use rustmd_core::paste_image::{
    decode_base64, image_extension, paste_image_directory, paste_image_file_name, Stamp,
    MAX_PASTE_IMAGE_BYTES,
};
use rustmd_core::path_util::{file_name, markdown_link_for, parent_directory};
use rustmd_core::session::{parse_session, serialize_session, Session, SessionTab};
use rustmd_core::settings::{
    add_recent_file, has_document_extension, has_image_extension, page_setup, remove_recent_file,
    view_mode_name, web_config, ViewMode, MAX_RECENT_FILES,
};
use rustmd_core::text_codec::{
    apply_eol, decode_text, decode_text_as, encode_text, encoding_name, eol_name, Encoding, Eol,
    TextFormat,
};
use rustmd_core::theme::{builtin_theme, resolve_theme, theme_json, theme_kind, ThemeKind};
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
use crate::file_io::{file_stamp, read_file, write_file_atomic, Win32LegacyCodec};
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
use crate::util::{
    draw_text, equal_ignore_case, hiword, loword, makewparam, mul_div, reentrant, scale,
};
use crate::web_host::{Callbacks, WebHost};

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
const TIMER_FILE_CHECK: usize = 1;
const TIMER_EXIT: usize = 2; // the page did not answer session.get in time
const TIMER_SNAPSHOT: usize = 3;
const TIMER_AUTO_SAVE: usize = 4;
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

/// <exe dir>\rustmd.data, or %LOCALAPPDATA%\rustmd when the exe folder is read-only (design doc 3.3).
/// Holds the WebView2 profile and session.json.
pub fn data_directory() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        let portable = format!("{}\\rustmd.data", exe_directory());
        let created =
            std::fs::create_dir(&portable).is_ok() || std::path::Path::new(&portable).is_dir();
        if created {
            let probe = format!("{portable}\\.write-test");
            if std::fs::write(&probe, b"").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return portable;
            }
        }
        match std::env::var("LOCALAPPDATA") {
            Ok(local) if !local.is_empty() => {
                let base = format!("{local}\\rustmd");
                let _ = std::fs::create_dir(&base);
                base
            }
            _ => portable,
        }
    })
}

fn full_path(path: &str) -> String {
    let w = wide(path);
    let mut buffer = vec![0u16; 260 * 4];
    let n = unsafe { GetFullPathNameW(PCWSTR(w.as_ptr()), Some(&mut buffer), None) } as usize;
    if n > 0 && n < buffer.len() {
        String::from_utf16_lossy(&buffer[..n])
    } else {
        path.to_owned()
    }
}

fn same_path(a: &str, b: &str) -> bool {
    equal_ignore_case(a, b)
}

fn attributes(path: &str) -> u32 {
    let w = wide(path);
    unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
}

fn exists(path: &str) -> bool {
    attributes(path) != INVALID_FILE_ATTRIBUTES
}

fn is_directory(path: &str) -> bool {
    let a = attributes(path);
    a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_DIRECTORY.0 != 0
}

/// Entries of a folder for path completion (design doc 6.10): hidden and system files are left out.
/// None when the folder cannot be read.
fn list_folder(path: &str) -> Option<Vec<DirEntryInfo>> {
    // Enough to fill the list after filtering; a folder with more is cut short rather than read whole.
    const SCAN_LIMIT: usize = 5000;
    let mut entries = read_folder(path, SCAN_LIMIT, |_, _| true)?;
    sort_entries(&mut entries);
    Some(entries)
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

/// Decodes %XX in a link target and drops "#fragment" / "?query".
fn decode_link_path(href: &str) -> String {
    let href = &href[..href.find(['#', '?']).unwrap_or(href.len())];
    let b = href.as_bytes();
    let hex_value = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        _ if (b'a'..=b'f').contains(&(c | 0x20)) => Some((c | 0x20) - b'a' + 10),
        _ => None,
    };
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_value(b[i + 1]), hex_value(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'/' { b'\\' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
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

/// UTF-8 text file, BOM dropped. Empty when missing.
fn read_text_file(path: &str) -> String {
    match read_file(path) {
        Ok(bytes) => {
            let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            String::from_utf8_lossy(body).into_owned()
        }
        Err(_) => String::new(),
    }
}

fn is_relative_path(path: &str) -> bool {
    let b = path.as_bytes();
    !(b.len() >= 2 && (b[1] == b':' || (b[0] == b'\\' && b[1] == b'\\')))
}

/// Puts a copy of `data` on the open clipboard. The memory is owned here until SetClipboardData
/// succeeds; after that the clipboard owns it and it must not be freed.
fn put_clipboard_data(format: u32, data: &[u8]) {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else {
            return;
        };
        let p = GlobalLock(memory);
        if p.is_null() {
            let _ = GlobalFree(Some(memory));
            return;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
        let _ = GlobalUnlock(memory);
        if SetClipboardData(format, Some(windows::Win32::Foundation::HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
        }
    }
}

fn utf16_bytes_with_nul(text: &str) -> Vec<u8> {
    wide(text).iter().flat_map(|c| c.to_le_bytes()).collect()
}

fn copy_to_clipboard(owner: HWND, text: &str) {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        put_clipboard_data(CF_UNICODETEXT.0 as u32, &utf16_bytes_with_nul(text));
        let _ = CloseClipboard();
    }
}

fn shell_open(owner: HWND, file: &str, args: Option<&str>) {
    let file = wide(file);
    let args = args.map(wide);
    unsafe {
        ShellExecuteW(
            Some(owner),
            w!("open"),
            PCWSTR(file.as_ptr()),
            args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn int_of(v: &Value) -> Option<i64> {
    if v.is_i64() || v.is_u64() {
        v.as_i64()
    } else {
        None
    }
}

/// Writes one pasted image into `dir` (created if missing) under a new name and returns its path.
/// Existing files are never overwritten: a taken name moves on to "-2", "-3", ...
fn save_pasted_image(dir: &str, data: &str, stamp: Stamp) -> Result<String, String> {
    let bytes = decode_base64(data).ok_or("not base64")?;
    if bytes.len() > MAX_PASTE_IMAGE_BYTES {
        return Err(format!("{} bytes is too large", bytes.len()));
    }
    let ext = image_extension(&bytes).ok_or("not a PNG / JPEG / GIF / WebP / BMP image")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
    for n in 1..10_000 {
        let path = format!("{dir}\\{}", paste_image_file_name(stamp, ext, n));
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match file {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(e) = file.write_all(&bytes) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("{path}: {e}"));
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{path}: {e}")),
        }
    }
    Err(format!("{dir}: no free file name"))
}

/// `params[key]` as an int when it is one (nlohmann's `value(key, default)` for ints).
fn int_or(p: &Value, key: &str, default: i32) -> i32 {
    p.get(key).and_then(int_of).map_or(default, |v| {
        v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
    })
}

fn f64_or(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn bool_or(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn str_of<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}

fn message_box(owner: HWND, text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let text = wide(text);
    let title = wide(&s(IDS_APP_NAME));
    unsafe {
        MessageBoxW(
            Some(owner),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            flags,
        )
    }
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
    pending_files: Vec<String>,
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
        }
        self.start_web_host()
    }

    fn start_web_host(&mut self) -> bool {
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
        let hr = self.web.create(
            self.hwnd,
            &user_data,
            self.colors.content,
            self.config.settings.hardware_acceleration,
            callbacks,
        );
        if hr.is_err() {
            self.on_web_view_failed(hr);
            return false;
        }
        self.layout();
        true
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
                    let data = &*data;
                    let all = if data.lpData.is_null() || data.cbData < 2 {
                        String::new()
                    } else {
                        String::from_utf16_lossy(std::slice::from_raw_parts(
                            data.lpData as *const u16,
                            data.cbData as usize / 2,
                        ))
                    };
                    for path in all.split('\n').filter(|p| !p.is_empty()) {
                        if self.web_ready {
                            self.open_path(path, OpenOptions::default());
                        } else {
                            self.pending_files.push(path.to_owned());
                        }
                    }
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
                        TIMER_SNAPSHOT => self.take_snapshots(),
                        TIMER_AUTO_SAVE => self.auto_save(),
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

    fn confirm_reload_command(&mut self) -> bool {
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

    fn on_init_menu_popup(&mut self, menu: HMENU) {
        if menu == self.recent_menu {
            self.fill_recent_menu();
            return;
        }
        unsafe {
            for id in [
                CMD_FILE_RELOAD,
                CMD_REOPEN_UTF8,
                CMD_REOPEN_UTF16LE,
                CMD_REOPEN_UTF16BE,
                CMD_REOPEN_SJIS,
                CMD_TAB_REOPEN,
            ] {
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
    fn command_checks(&self) -> Vec<(i32, bool)> {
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

    /// Whether a command can run now; the menu grays the reload items and "reopen closed tab" with it, and
    /// the command palette dims every command it refuses.
    fn command_enabled(&self, id: i32) -> bool {
        let has_file = self.active_document().is_some_and(|d| !d.path.is_empty());
        match id {
            CMD_FILE_RELOAD | CMD_REOPEN_UTF8 | CMD_REOPEN_UTF16LE | CMD_REOPEN_UTF16BE
            | CMD_REOPEN_SJIS => has_file,
            CMD_TAB_REOPEN => !self.closed_tabs.is_empty(),
            _ if (CMD_TAB_1..=CMD_TAB_9).contains(&id) => {
                ((id - CMD_TAB_1) as usize) < self.docs.len()
            }
            _ => {
                !find_command(id).is_some_and(|c| c.target == CommandTarget::Editor)
                    || (self.web_ready && self.active_id != 0)
            }
        }
    }

    /// Ctrl+Shift+P (design doc 6.11): the page shows the list and sends back `palette.run`.
    fn open_command_palette(&mut self) {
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

    fn drain_inbox(&mut self) {
        // A malformed message from the page must never take the app down: the handlers below never panic
        // on unexpected JSON (the C++ version caught the exceptions of nlohmann::json here).
        loop {
            let next = self.inbox.borrow_mut().pop_front();
            let Some((text, files)) = next else { break };
            self.on_bridge_message(&text, &files);
        }
    }

    fn send_event(&self, method: &str, params: &Value) {
        if self.web_ready {
            self.web.post_json(&make_bridge_event(method, params));
        }
    }

    fn on_bridge_message(&mut self, text: &str, files: &[String]) {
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
    fn on_bridge_request(&self, method: &str, p: &Value) -> Option<Value> {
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

    fn on_drop_files(&mut self, params: &Value, files: &[String]) {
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
    fn on_paste_images(&mut self, tab_id: i32, images: &[&str]) {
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

    // --- Documents ---------------------------------------------------------------------------------

    fn find(&self, id: i32) -> Option<&Document> {
        self.docs.iter().find(|d| d.id == id)
    }

    fn find_mut(&mut self, id: i32) -> Option<&mut Document> {
        self.docs.iter_mut().find(|d| d.id == id)
    }

    fn active_document(&self) -> Option<&Document> {
        self.find(self.active_id)
    }

    fn index_of(&self, id: i32) -> i32 {
        self.docs
            .iter()
            .position(|d| d.id == id)
            .map_or(-1, |i| i as i32)
    }

    fn title_of(&self, doc: &Document) -> String {
        if doc.path.is_empty() {
            return format!("{} {}", s(IDS_UNTITLED), doc.untitled_no);
        }
        match doc.path.rfind(['\\', '/']) {
            Some(slash) => doc.path[slash + 1..].to_owned(),
            None => doc.path.clone(),
        }
    }

    fn title_of_id(&self, id: i32) -> String {
        self.find(id).map(|d| self.title_of(d)).unwrap_or_default()
    }

    fn new_document(&mut self) {
        let format = self.config.settings.default_format;
        self.add_document(String::new(), "", format, OpenOptions::default());
    }

    fn open_with_dialog(&mut self) {
        let current = self
            .active_document()
            .map(|d| d.path.clone())
            .unwrap_or_default();
        reentrant(self);
        if let Some(chosen) = show_file_dialog(self.hwnd, false, &current, FileKind::Markdown) {
            self.open_path(&chosen, OpenOptions::default());
        }
    }

    /// Returns the tab id, or 0 when the file could not be opened.
    fn open_path(&mut self, path: &str, options: OpenOptions) -> i32 {
        let full = full_path(path);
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
        if !options.quiet {
            self.note_recent(&full);
        }
        if replace != 0 {
            self.remove_document(replace);
        }
        id
    }

    fn add_document(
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

    fn activate(&mut self, id: i32) {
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

    fn activate_by_offset(&mut self, delta: i32) {
        let count = self.docs.len() as i32;
        let index = self.index_of(self.active_id);
        if count < 2 || index < 0 {
            return;
        }
        let id = self.docs[((index + delta + count) % count) as usize].id;
        self.activate(id);
    }

    fn remove_document(&mut self, id: i32) {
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
    fn request_close(&mut self, ids: Vec<i32>, exit: bool) {
        self.close_queue = ids.into();
        self.exit_after_close = exit;
        self.continue_close();
    }

    fn abort_close(&mut self) {
        self.close_queue.clear();
        self.exit_after_close = false;
    }

    /// Unsaved tabs to ask about when the app exits. Untitled tabs go into the session instead (design doc 6.2).
    fn unsaved_to_ask(&self) -> Vec<i32> {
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
    fn rescue_unsaved(&mut self) -> Vec<String> {
        let st = &self.config.settings;
        let keep_untitled = st.restore_session && st.restore_untitled;
        let t = unsafe { GetLocalTime() };
        let stamp = format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
        let dir = format!("{}\\recovered", data_directory());
        let mut written = Vec::new();
        for (n, doc) in self.docs.iter_mut().enumerate() {
            if !doc.dirty || (keep_untitled && doc.path.is_empty()) {
                continue;
            }
            if !doc.has_snapshot {
                log::write("rescue: an unsaved tab has no snapshot; its edits are lost");
                continue;
            }
            let name = if doc.path.is_empty() {
                "untitled.md".to_owned()
            } else {
                file_name(&doc.path).to_owned()
            };
            let path = format!("{dir}\\{stamp}-{}-{name}", n + 1);
            let _ = std::fs::create_dir_all(&dir);
            match write_file_atomic(&path, doc.snapshot.as_bytes(), false) {
                Ok(()) => {
                    log::write(&format!("rescue: wrote {path}"));
                    doc.dirty = false;
                    written.push(path);
                }
                Err(error) => log::write(&format!(
                    "rescue: {path} not written: {}",
                    error_message(error)
                )),
            }
        }
        written
    }

    /// WM_ENDSESSION: the process ends right after this returns, without WM_CLOSE or WM_DESTROY. Nothing can be
    /// asked and the page cannot be waited for: unsaved edits go to files, untitled tabs to the session from
    /// their snapshots.
    fn end_session(&mut self) {
        if self.exit_done {
            return;
        }
        self.exiting = true;
        self.exit_done = true;
        log::write("session ending (sign-out or shutdown)");
        self.rescue_unsaved();
        self.write_session(None);
    }

    fn continue_close(&mut self) {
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
    fn remember_closed(&mut self, id: i32) {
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
    fn reopen_closed_tab(&mut self) {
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

    fn start_save(&mut self, id: i32, save_as: bool, resume_close: bool, automatic: bool) -> bool {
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

    fn save_all(&mut self) {
        let ids: Vec<i32> = self.docs.iter().filter(|d| d.dirty).map(|d| d.id).collect();
        for id in ids {
            let Some(doc) = self.find(id) else { continue };
            if doc.path.is_empty() {
                self.activate(id); // show which document the dialog is about
            }
            self.start_save(id, false, false, false);
        }
    }

    fn on_save_text(&mut self, save: &PendingSave, response: &BridgeMessage) {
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
        if lossy && save.automatic {
            // Characters would be lost: only an explicit save may do that (after the question below).
            self.set_status_message(&load_string(IDS_STATUS_AUTOSAVE_FAILED, &[&save.path]));
            return;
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
        let was_untitled = doc.path.is_empty();
        doc.path = save.path.clone();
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
        // Relative images can be resolved now that the document has a folder.
        if was_untitled {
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

    fn show_tab_menu(&mut self, id: i32, screen: POINT) {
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
            CMD_TAB_COPY_PATH => copy_to_clipboard(self.hwnd, &path),
            CMD_TAB_SHOW_IN_EXPLORER => shell_open(
                self.hwnd,
                "explorer.exe",
                Some(&format!("/select,\"{path}\"")),
            ),
            _ => {}
        }
    }

    // --- Session ------------------------------------------------------------------------------------

    fn session_path(&self) -> String {
        format!("{}\\session.json", data_directory())
    }

    /// Session (design doc 6.2): written when the app exits, read when the web UI is ready.
    fn restore_session(&mut self) {
        if !self.config.settings.restore_session {
            return;
        }
        let Ok(bytes) = read_file(&self.session_path()) else {
            return;
        };
        let Some(session) = parse_session(&String::from_utf8_lossy(&bytes)) else {
            return;
        };
        let restore_untitled = self.config.settings.restore_untitled;
        let mut active_id = 0;
        for (i, tab) in session.tabs.iter().enumerate() {
            let mut options = OpenOptions {
                cursor: tab.cursor,
                scroll: tab.scroll,
                activate: false,
                quiet: true, // files deleted or moved since are skipped silently
                ..OpenOptions::default()
            };
            let mut id = 0;
            if !tab.path.is_empty() {
                id = self.open_path(&tab.path, options);
            } else if let (Some(text), true) = (&tab.text, restore_untitled) {
                options.dirty = !text.is_empty();
                let format = self.config.settings.default_format;
                id = self.add_document(String::new(), text, format, options);
            }
            if i as i32 == session.active {
                active_id = id;
            }
        }
        if active_id == 0 {
            if let Some(first) = self.docs.first() {
                active_id = first.id;
            }
        }
        if active_id != 0 {
            self.activate(active_id);
        }
    }

    /// Collects positions (and untitled text) from the page, writes session.json and destroys the window.
    fn finish_exit(&mut self) {
        if self.exiting {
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

    fn complete_exit(&mut self, positions: Option<&Value>) {
        if self.exit_done {
            return;
        }
        self.exit_done = true;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_EXIT);
        }
        self.write_session(positions);
        reentrant(self);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    /// Writes session.json from the open tabs. `positions` is the page's answer to `session.get`; without it
    /// (no answer in time, or no page) tabs start at the top and untitled tabs use their last snapshot.
    fn write_session(&self, positions: Option<&Value>) {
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
            if let Err(error) = write_file_atomic(
                &self.session_path(),
                serialize_session(&session).as_bytes(),
                false,
            ) {
                log::write(&format!(
                    "session.json not written: {}",
                    error_message(error)
                ));
            }
        }
    }

    // --- External changes (design doc 6.9) ---------------------------------------------------------

    fn on_file_check_timer(&mut self) {
        let now = unsafe { GetTickCount64() };
        let foreground = unsafe { GetForegroundWindow() } == self.hwnd;
        if !foreground && now.saturating_sub(self.last_file_check) < BACKGROUND_FILE_CHECK_MS {
            return;
        }
        self.check_external_changes();
    }

    fn check_external_changes(&mut self) {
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

    /// Reads the file again; with `encoding`, decodes it that way instead of detecting the encoding.
    fn reload_document(&mut self, id: i32, encoding: Option<Encoding>) -> bool {
        self.reload_document_with(id, encoding, false)
    }

    /// Automatic reload (`[General] AutoReload`): a file that cannot be read now (another program is still
    /// writing it, say) is reported in the status bar, and its stamp is kept so the next check tries again.
    fn reload_document_quietly(&mut self, id: i32) -> bool {
        self.reload_document_with(id, None, true)
    }

    fn reload_document_with(&mut self, id: i32, encoding: Option<Encoding>, quiet: bool) -> bool {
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
        if same_path(&path, self.config.path()) {
            self.config.load();
            self.apply_settings(true);
        }
        true
    }

    // --- Recovery after a WebView2 crash (design doc 11) -------------------------------------------

    fn on_process_failed(&mut self) {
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

    fn recover_documents(&mut self) {
        // The new page knows nothing: every tab is opened again from the last snapshot of its unsaved text, or
        // from its file. Edits newer than the snapshot (at most a few seconds) are lost.
        let mut lost: Vec<String> = Vec::new();
        let defaults = self.config.settings.default_format;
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
        if self.active_id != 0 {
            self.send_event("doc.activate", &json!({"tabId": self.active_id}));
        }
        self.sidebar.set_items(Vec::new());
        self.refresh_tabs();
        self.update_title();
        self.update_status();
        let message = if lost.is_empty() {
            s(IDS_STATUS_RECOVERED)
        } else {
            load_string(IDS_WARN_RECOVER_LOST, &[&lost.join(", ")])
        };
        self.set_status_message(&message);
        self.web.focus();
    }

    fn take_snapshots(&mut self) {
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
                    let Some(d) = this.find_mut(id) else { return };
                    match str_of(&response.data, "text").filter(|_| !response.failed) {
                        // Saved or undone back to the saved text meanwhile: nothing to keep.
                        Some(_) if !d.dirty => d.snapshot_rev = -1,
                        Some(text) => {
                            d.snapshot = text.to_owned();
                            d.has_snapshot = true;
                            d.snapshot_rev = rev;
                        }
                        None => d.snapshot_rev = -1,
                    }
                }),
            );
        }
    }

    // --- Auto save / recent files / association ------------------------------------------------------

    fn auto_save(&mut self) {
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

    fn note_recent(&mut self, path: &str) {
        if same_path(path, self.config.path()) {
            return; // the settings file has its own menu item
        }
        add_recent_file(&mut self.config.settings.recent_files, path);
    }

    fn fill_recent_menu(&mut self) {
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

    fn open_recent(&mut self, index: usize) {
        let Some(path) = self.config.settings.recent_files.get(index).cloned() else {
            return;
        };
        if !exists(&path) {
            self.show_error(&load_string(IDS_ERR_RECENT_MISSING, &[&path]));
            remove_recent_file(&mut self.config.settings.recent_files, &path);
            return;
        }
        self.open_path(&path, OpenOptions::default());
    }

    fn set_association(&mut self, on: bool) {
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

    // --- Settings dialog / about -------------------------------------------------------------------

    fn show_settings(&mut self) {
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

    fn show_about(&mut self) {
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

    // --- Export / print (design doc 6.8) -------------------------------------------------------------

    fn request(&mut self, method: &str, params: Value, on_response: RequestCallback) {
        if !self.web_ready {
            return;
        }
        let id = self.next_request_id;
        self.next_request_id += 1;
        self.requests.insert(id, on_response);
        self.web
            .post_json(&make_bridge_request(id, method, &params));
    }

    fn export_path(&self, doc: &Document, extension: &str) -> String {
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

    fn report_export_error(&mut self, path: &str, reason: &str) {
        self.set_status_message("");
        self.show_error(&load_string(IDS_ERR_EXPORT, &[path, reason]));
    }

    /// `report_export_error` from inside a WebView2 event handler.
    fn report_export_error_later(&mut self, path: &str, reason: &str) {
        self.set_status_message("");
        self.show_error_later(load_string(IDS_ERR_EXPORT, &[path, reason]));
    }

    /// Shows the export options when [Export] ShowDialog is on. False when cancelled.
    fn ask_export_options(&mut self, kind: ExportKind) -> bool {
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

    fn export_html(&mut self) {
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

    fn export_printed(&mut self, output: PrintOutput) {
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
        if !pdf {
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
                if !started {
                    this.show_error(&s(IDS_ERR_BUSY));
                }
            }),
        );
    }

    /// Called from the print view's ready callback, inside a WebView2 event: errors are shown later.
    fn print_to_pdf(&mut self, webview: &ICoreWebView2, path: &str, title: &str) {
        let fail = |this: &mut MainWindow, hr: HRESULT| {
            this.print_view.finish();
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

    fn copy_as_html(&mut self) {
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
                    return;
                };
                unsafe {
                    if OpenClipboard(Some(this.hwnd)).is_err() {
                        return;
                    }
                    let _ = EmptyClipboard();
                    let mut cf_html = make_clipboard_html(html).into_bytes();
                    cf_html.push(0);
                    put_clipboard_data(RegisterClipboardFormatW(w!("HTML Format")), &cf_html);
                    let plain = apply_eol(str_of(&response.data, "text").unwrap_or(""), Eol::CRLF);
                    put_clipboard_data(CF_UNICODETEXT.0 as u32, &utf16_bytes_with_nul(&plain));
                    let _ = CloseClipboard();
                }
                this.set_status_message(&s(IDS_STATUS_COPIED));
            }),
        );
    }

    // --- UI state ----------------------------------------------------------------------------------

    fn apply_settings(&mut self, reloaded: bool) {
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
        if !warnings.is_empty() {
            self.set_status_message(&load_string(IDS_WARN_SETTINGS, &[&warnings.join(", ")]));
        } else {
            self.set_status_message(&if reloaded {
                s(IDS_STATUS_SETTINGS_RELOADED)
            } else {
                String::new()
            });
        }
    }

    fn web_config(&self) -> Value {
        let mut config = web_config(&self.config.settings);
        config["theme"] = self.theme_config.clone();
        config["language"] = Value::String(self.ui_language.clone());
        config
    }

    /// Resolves the theme from the settings and applies it to the native UI. Problems go to `warnings`.
    fn apply_theme(&mut self, warnings: &mut Vec<String>) {
        let st = &self.config.settings;
        let themes = format!("{}\\themes\\", exe_directory());
        let mut css = String::new();
        let mut file = None;
        if theme_kind(&st.theme_name) == ThemeKind::File {
            let base = format!("{themes}{}", st.theme_name);
            if let Ok(bytes) = read_file(&format!("{base}.ini")) {
                file = Some(IniFile::parse(&String::from_utf8_lossy(&bytes)));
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

    fn rebuild_menu(&mut self) {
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

    fn rebuild_accelerators(&mut self) {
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

    fn refresh_tabs(&mut self) {
        let items = self
            .docs
            .iter()
            .map(|d| tab_bar::Item {
                id: d.id,
                title: self.title_of(d),
                dirty: d.dirty,
            })
            .collect();
        self.tabs.set_items(items, self.active_id);
        // The file list marks the open documents and follows the active one's folder.
        let open: Vec<String> = self.docs.iter().map(|d| d.path.clone()).collect();
        let active = self
            .active_document()
            .map(|d| d.path.clone())
            .unwrap_or_default();
        self.sidebar.set_documents(&active, &open);
    }

    fn update_title(&mut self) {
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

    fn set_status_part(&mut self, part: usize, text: String) {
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

    fn update_status(&mut self) {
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

    fn set_status_message(&mut self, text: &str) {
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
    fn clear_status_hint(&mut self) {
        if self.status_hint_tab != 0 {
            self.set_status_message("");
        }
    }

    fn set_view_mode(&mut self, mode: ViewMode) {
        self.config.settings.view_mode = mode;
        self.send_event("view.setMode", &json!({"mode": view_mode_name(mode)}));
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

    fn save_config(&mut self) {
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
