//! Hosts the single WebView2 instance: environment / controller creation, serving of embedded assets,
//! navigation control, message transport and accelerator forwarding (design doc 5.1 WebHost, ch.10).

use std::ffi::c_void;

use rustmd_core::asset_path::{
    asset_path_from_url, doc_file_from_url, is_external_web_url, mime_type_for_path, APP_ORIGIN,
};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, COLORREF, E_FAIL, HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::IStream;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{SHCreateMemStream, SHCreateStreamOnFileEx};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::assets::{find_asset, unpack_asset};
use crate::log;
use crate::strings::wide;
use crate::ui_colors::{b_value, g_value, r_value};

const START_URL: PCWSTR = w!("https://app.rustmd/index.html");
const ASSET_FILTER: PCWSTR = w!("https://app.rustmd/*");
const DOC_FILTER: PCWSTR = w!("https://doc.rustmd/*");
const STGM_READ: u32 = 0;
const STGM_SHARE_DENY_NONE: u32 = 0x40;

// The static WebView2 loader is linked in, as in the C++ build, so the exe needs no WebView2Loader.dll
// (design doc 3.3). webview2-com-sys declares the loader functions as imports from that DLL; they are
// declared here again against WebView2LoaderStatic.lib (its folder is added to the link search path by
// webview2-com-sys) and only these declarations are used.
#[link(name = "WebView2LoaderStatic", kind = "static")]
extern "system" {
    fn CreateCoreWebView2EnvironmentWithOptions(
        browser_executable_folder: PCWSTR,
        user_data_folder: PCWSTR,
        environment_options: *mut c_void,
        environment_created_handler: *mut c_void,
    ) -> HRESULT;
}
// The static loader is C++ and refers to the C++ standard library (std::nothrow, operator new). A C++
// build links it implicitly; rustc does not, so the static (libcpmt, with +crt-static as configured in
// .cargo/config.toml) or DLL (msvcprt) variant is named here. Only what is referenced is pulled in.
#[cfg_attr(target_feature = "crt-static", link(name = "libcpmt"))]
#[cfg_attr(not(target_feature = "crt-static"), link(name = "msvcprt"))]
extern "C" {}
// System libraries the static loader refers to (uuid.lib comes as its own /DEFAULTLIB).
#[link(name = "advapi32")]
#[link(name = "ole32")]
#[link(name = "oleaut32")]
#[link(name = "shell32")]
#[link(name = "shlwapi")]
#[link(name = "user32")]
#[link(name = "version")]
extern "system" {}

// Browser features rustmd does not use (it shows local documents only): background downloads and
// pings, component updates, translation, autofill and SmartScreen lookups, and the spare renderer
// kept for the next navigation. About 7 MB less memory together (design doc 6.4).
// --expose-gc gives the render worker `gc()`: it collects once idle after a heavy parse, which V8
// never does on its own (web/src/worker/idle-gc.ts).
const LIGHT_BROWSER_ARGUMENTS: &str =
    "--disable-background-networking --disable-component-update --no-pings \
--disable-features=msSmartScreenProtection,AutofillServerCommunication,Translate,msEdgeTranslate,\
SpareRendererForSitePerProcess --js-flags=--expose-gc";

fn is_app_url(url: &str) -> bool {
    asset_path_from_url(url, APP_ORIGIN).is_some()
}

/// Reads a string property through its `get_` method (CoTaskMem string).
fn get_string(f: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> Option<String> {
    let mut p = PWSTR::null();
    f(&mut p).ok()?;
    if p.is_null() {
        return None;
    }
    Some(take_pwstr(p))
}

pub fn color_of(c: COLORREF) -> COREWEBVIEW2_COLOR {
    COREWEBVIEW2_COLOR {
        A: 255,
        R: r_value(c),
        G: g_value(c),
        B: b_value(c),
    }
}

/// (tab id, relative path) -> absolute path.
pub type ResolveDocFile = Box<dyn Fn(i32, &str) -> Option<String>>;

pub struct Callbacks {
    /// JSON text (UTF-8) posted by the page. The second argument holds the paths of File objects attached
    /// to the message (dropped files), in order.
    pub on_message: Box<dyn Fn(String, Vec<String>)>,
    /// Key pressed while the WebView has focus. Return true to consume it.
    pub on_accelerator: Box<dyn Fn(u32, bool, bool, bool) -> bool>,
    /// The page tried to leave the app origin with an http(s) URL.
    pub on_external_link: Box<dyn Fn(&str)>,
    /// The browser or the page's renderer process died (or hangs). The host has to be created again.
    pub on_process_failed: Box<dyn Fn(COREWEBVIEW2_PROCESS_FAILED_KIND)>,
    /// Environment or controller creation failed.
    pub on_init_failed: Box<dyn Fn(HRESULT)>,
    /// Absolute path of a file inside the document folder of a tab (https://doc.rustmd/<tabId>/...),
    /// or None when the tab has no folder / the file does not exist.
    pub resolve_doc_file: ResolveDocFile,
}

#[derive(Default)]
pub struct WebHost {
    parent: HWND,
    background: COLORREF,
    bounds: RECT,
    has_bounds: bool,
    minimized: bool,
    callbacks: Option<Callbacks>,
    closed: bool,
    browser_process_id: u32,
    environment: Option<ICoreWebView2Environment>,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
}

impl WebHost {
    /// Starts asynchronous creation (also after close(), to recover from a crashed browser process).
    /// `background` is shown until the page has painted (no white flash).
    /// hardware_acceleration = false (the default) starts WebView2 with --disable-gpu: about a third less
    /// memory ([General] HardwareAcceleration, design doc 6.4), at the cost of GPU compositing.
    ///
    /// `self` must stay at the same address until close(): the WebView2 callbacks refer to it.
    pub fn create(
        &mut self,
        parent: HWND,
        user_data_dir: &str,
        background: COLORREF,
        hardware_acceleration: bool,
        callbacks: Callbacks,
    ) -> HRESULT {
        self.parent = parent;
        self.closed = false;
        self.background = background;
        self.callbacks = Some(callbacks);
        let options = CoreWebView2EnvironmentOptions::default();
        let mut arguments = LIGHT_BROWSER_ARGUMENTS.to_owned();
        if !hardware_acceleration {
            arguments.push_str(" --disable-gpu");
        }
        unsafe { options.set_additional_browser_arguments(arguments) };
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let this = self as *mut WebHost;
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |result, environment| {
                // SAFETY: the host lives as long as the main window, which outlives the environment.
                unsafe { (*this).on_environment_created(result, environment) };
                Ok(())
            },
        ));
        let folder = wide(user_data_dir);
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(folder.as_ptr()),
                options.as_raw(),
                handler.as_raw(),
            )
        }
    }

    fn fail(&self, hr: HRESULT) {
        if !self.closed {
            if let Some(cb) = &self.callbacks {
                (cb.on_init_failed)(hr);
            }
        }
    }

    unsafe fn on_environment_created(
        &mut self,
        result: windows::core::Result<()>,
        environment: Option<ICoreWebView2Environment>,
    ) {
        if self.closed {
            return;
        }
        let environment = match (result, environment) {
            (Ok(()), Some(e)) => e,
            (Err(e), _) => return self.fail(e.code()),
            (Ok(()), None) => return self.fail(E_FAIL),
        };
        self.environment = Some(environment.clone());
        log::write("startup: WebView2 environment created");
        let this = self as *mut WebHost;
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |result, controller| {
                (*this).on_controller_created(result, controller);
                Ok(())
            },
        ));
        if let Err(e) = environment.CreateCoreWebView2Controller(self.parent, &handler) {
            self.fail(e.code());
        }
    }

    unsafe fn on_controller_created(
        &mut self,
        result: windows::core::Result<()>,
        controller: Option<ICoreWebView2Controller>,
    ) {
        if self.closed {
            if let Some(c) = controller {
                let _ = c.Close();
            }
            return;
        }
        let controller = match (result, controller) {
            (Ok(()), Some(c)) => c,
            (Err(e), _) => return self.fail(e.code()),
            (Ok(()), None) => return self.fail(E_FAIL),
        };
        let webview = match controller.CoreWebView2() {
            Ok(w) => w,
            Err(e) => return self.fail(e.code()),
        };
        self.controller = Some(controller.clone());
        self.webview = Some(webview.clone());
        log::write("startup: WebView2 controller created");
        let mut pid = 0u32;
        if webview.BrowserProcessId(&mut pid).is_ok() {
            self.browser_process_id = pid;
        }

        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            let _ = controller2.SetDefaultBackgroundColor(color_of(self.background));
        }

        if let Ok(settings) = webview.Settings() {
            let _ = settings.SetIsStatusBarEnabled(false);
            let _ = settings.SetIsZoomControlEnabled(false);
            let _ = settings.SetAreHostObjectsAllowed(false);
            if !cfg!(debug_assertions) {
                let _ = settings.SetAreDevToolsEnabled(false);
                // Browser shortcuts (Ctrl+P, F5, Ctrl+F, ...) are replaced by app commands; editing keys keep working.
                if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                    let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(false);
                }
            }
        }

        let this = self as *mut WebHost;
        let mut token = 0i64;

        // Embedded assets: every request under https://app.rustmd/ is answered from RCDATA.
        let _ = webview
            .AddWebResourceRequestedFilter(ASSET_FILTER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let _ = webview
            .AddWebResourceRequestedFilter(DOC_FILTER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                (*this).on_resource_requested(&args);
            }
            Ok(())
        }));
        let _ = webview.add_WebResourceRequested(&handler, &mut token);

        // The top-level page never leaves the app origin; http(s) links go to the default browser.
        let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let uri = get_string(|p| args.Uri(p));
            if uri.as_deref().is_some_and(is_app_url) {
                return Ok(());
            }
            let _ = args.SetCancel(true);
            if let (Some(uri), Some(cb)) = (uri, &(*this).callbacks) {
                if is_external_web_url(&uri) {
                    (cb.on_external_link)(&uri);
                }
            }
            Ok(())
        }));
        let _ = webview.add_NavigationStarting(&handler, &mut token);
        let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let _ = args.SetHandled(true);
            if let (Some(uri), Some(cb)) = (get_string(|p| args.Uri(p)), &(*this).callbacks) {
                if is_external_web_url(&uri) {
                    (cb.on_external_link)(&uri);
                }
            }
            Ok(())
        }));
        let _ = webview.add_NewWindowRequested(&handler, &mut token);

        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            // Only the app page may talk to the host.
            if !get_string(|p| args.Source(p))
                .as_deref()
                .is_some_and(is_app_url)
            {
                return Ok(());
            }
            let Some(json) = get_string(|p| args.WebMessageAsJson(p)) else {
                return Ok(());
            };
            let Some(cb) = &(*this).callbacks else {
                return Ok(());
            };

            // Files dropped on the page arrive as additional objects (design doc 6.6).
            let mut files = Vec::new();
            if let Ok(objects) = args
                .cast::<ICoreWebView2WebMessageReceivedEventArgs2>()
                .and_then(|a| a.AdditionalObjects())
            {
                let mut count = 0u32;
                let _ = objects.Count(&mut count);
                for i in 0..count {
                    let Ok(object) = objects.GetValueAtIndex(i) else {
                        continue;
                    };
                    let Ok(file) = object.cast::<ICoreWebView2File>() else {
                        continue;
                    };
                    if let Some(path) = get_string(|p| file.Path(p)) {
                        files.push(path);
                    }
                }
            }
            (cb.on_message)(json, files);
            Ok(())
        }));
        let _ = webview.add_WebMessageReceived(&handler, &mut token);

        // Crashed or hung processes (design doc 11). Failures of helper processes (GPU, utilities) recover by themselves.
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if (*this).closed || args.ProcessFailedKind(&mut kind).is_err() {
                return Ok(());
            }
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
            {
                if let Some(cb) = &(*this).callbacks {
                    (cb.on_process_failed)(kind);
                }
            }
            Ok(())
        }));
        let _ = webview.add_ProcessFailed(&handler, &mut token);

        // Shortcuts are decided on the native side first (design doc 8.1).
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            let mut key = 0u32;
            if args.KeyEventKind(&mut kind).is_err() || args.VirtualKey(&mut key).is_err() {
                return Ok(());
            }
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            {
                return Ok(());
            }
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            if let Some(cb) = &(*this).callbacks {
                if (cb.on_accelerator)(key, ctrl, shift, alt) {
                    let _ = args.SetHandled(true);
                }
            }
            Ok(())
        }));
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);

        // The area set by the window layout so far (it may have run before the controller existed).
        let mut bounds = self.bounds;
        if !self.has_bounds {
            let _ = GetClientRect(self.parent, &mut bounds);
        }
        let _ = controller.SetBounds(bounds);
        let _ = controller.SetIsVisible(true);
        log::write("startup: navigating to the app page");
        if let Err(e) = webview.Navigate(START_URL) {
            self.fail(e.code());
        }
        if GetFocus() == self.parent {
            self.focus();
        }
    }

    unsafe fn on_resource_requested(&self, args: &ICoreWebView2WebResourceRequestedEventArgs) {
        let Some(environment) = &self.environment else {
            return;
        };
        let Ok(request) = args.Request() else { return };
        let Some(url) = get_string(|p| request.Uri(p)) else {
            return;
        };

        let not_found = || {
            environment.CreateWebResourceResponse(
                None::<&IStream>,
                404,
                w!("Not Found"),
                w!("Content-Type: text/plain"),
            )
        };
        let response = if let Some(doc) = doc_file_from_url(&url) {
            // Files of the document folder (images). Read straight from disk, never cached.
            let file = self
                .callbacks
                .as_ref()
                .and_then(|cb| (cb.resolve_doc_file)(doc.tab_id, &doc.relative_path));
            let stream = file.and_then(|f| {
                let w = wide(&f);
                SHCreateStreamOnFileEx(
                    PCWSTR(w.as_ptr()),
                    STGM_READ | STGM_SHARE_DENY_NONE,
                    FILE_ATTRIBUTE_NORMAL.0,
                    false,
                    None,
                )
                .ok()
            });
            match stream {
                Some(stream) => {
                    let headers = wide(&format!(
                        "Content-Type: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nAccess-Control-Allow-Origin: https://app.rustmd",
                        mime_type_for_path(&doc.relative_path)
                    ));
                    environment.CreateWebResourceResponse(
                        &stream,
                        200,
                        w!("OK"),
                        PCWSTR(headers.as_ptr()),
                    )
                }
                None => not_found(),
            }
        } else {
            let found = asset_path_from_url(&url, APP_ORIGIN).and_then(|path| {
                let asset = find_asset(&path)?;
                let data: std::borrow::Cow<[u8]> = if asset.packed != 0 {
                    unpack_asset(&asset)?.into()
                } else {
                    asset.data.into()
                };
                Some((path, data))
            });
            match found.and_then(|(path, data)| {
                SHCreateMemStream((!data.is_empty()).then_some(&data[..])).map(|s| (path, s))
            }) {
                Some((path, stream)) => {
                    let headers = wide(&format!(
                        "Content-Type: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff",
                        mime_type_for_path(&path)
                    ));
                    environment.CreateWebResourceResponse(
                        &stream,
                        200,
                        w!("OK"),
                        PCWSTR(headers.as_ptr()),
                    )
                }
                None => not_found(),
            }
        };
        if let Ok(response) = response {
            let _ = args.SetResponse(&response);
        }
    }

    pub fn resize(&mut self, bounds: RECT) {
        self.bounds = bounds;
        self.has_bounds = true;
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.SetBounds(bounds);
            }
        }
    }

    /// Color shown before the page paints (and behind it), to avoid white flashes in dark themes.
    pub fn set_background(&mut self, color: COLORREF) {
        self.background = color;
        if let Some(c) = self
            .controller
            .as_ref()
            .and_then(|c| c.cast::<ICoreWebView2Controller2>().ok())
        {
            unsafe {
                let _ = c.SetDefaultBackgroundColor(color_of(color));
            }
        }
    }

    pub fn notify_moved(&self) {
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.NotifyParentWindowPositionChanged();
            }
        }
    }

    /// While the window is minimized the page is hidden and WebView2 is asked to trim memory
    /// (MemoryUsageTargetLevel LOW); restoring brings both back.
    pub fn set_minimized(&mut self, minimized: bool) {
        let (Some(controller), Some(webview)) = (&self.controller, &self.webview) else {
            return;
        };
        if minimized == self.minimized {
            return;
        }
        self.minimized = minimized;
        unsafe {
            if let Ok(webview19) = webview.cast::<ICoreWebView2_19>() {
                let _ = webview19.SetMemoryUsageTargetLevel(if minimized {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                });
            }
            let _ = controller.SetIsVisible(!minimized);
        }
    }

    pub fn focus(&self) {
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    /// Sends a JSON message to the page (delivered as a parsed object).
    pub fn post_json(&self, utf8: &str) {
        if let Some(w) = &self.webview {
            let text = wide(utf8);
            unsafe {
                let _ = w.PostWebMessageAsJson(PCWSTR(text.as_ptr()));
            }
        }
    }

    pub fn close(&mut self) {
        self.closed = true;
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.Close();
            }
        }
        self.webview = None;
        self.controller = None;
        self.environment = None;
    }

    pub fn environment(&self) -> Option<&ICoreWebView2Environment> {
        self.environment.as_ref()
    }

    /// The WebView2 browser process of the latest environment (kept after close()); 0 before creation.
    pub fn browser_process_id(&self) -> u32 {
        self.browser_process_id
    }
}

fn file_name_of(path: &[u16]) -> &[u16] {
    match path
        .iter()
        .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)
    {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

fn eq_no_case(a: &[u16], b: &str) -> bool {
    String::from_utf16_lossy(a).to_lowercase() == b.to_lowercase()
}

fn other_rustmd_running() -> bool {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return true; // unknown: be safe
        };
        let exe = std::env::current_exe().unwrap_or_default();
        let self_name = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut ok = Process32FirstW(snapshot, &mut entry).is_ok();
        while ok {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if entry.th32ProcessID != GetCurrentProcessId()
                && eq_no_case(&entry.szExeFile[..len], &self_name)
            {
                found = true;
                break;
            }
            ok = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

/// Called after the main window is gone: waits briefly for the WebView2 browser process `pid` to exit and
/// ends it if it does not. A system print dialog (PrintDialog.exe) can keep it alive after the host exits,
/// and a later rustmd would then attach to that stuck process and show nothing. Does nothing while another
/// rustmd process (which shares the browser process) is running.
pub fn end_browser_process(pid: u32) {
    if pid == 0 {
        return;
    }
    unsafe {
        let Ok(process) = OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        ) else {
            return; // already gone
        };
        // Guard against a reused process id.
        let mut image = [0u16; 260];
        let mut size = image.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(image.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        if ok && eq_no_case(file_name_of(&image[..size as usize]), "msedgewebview2.exe") {
            let start = GetTickCount64();
            if WaitForSingleObject(process, 3000) == WAIT_OBJECT_0 {
                log::write(&format!(
                    "WebView2 browser process exited after {} ms",
                    GetTickCount64() - start
                ));
            } else if !other_rustmd_running() {
                log::write("WebView2 browser process still running at exit; terminating it");
                let _ = TerminateProcess(process, 0);
            }
        }
        let _ = CloseHandle(process);
    }
}
