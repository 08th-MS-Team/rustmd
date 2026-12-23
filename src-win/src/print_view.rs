//! WebView2 that loads one exported HTML document from memory and nothing else (design doc 6.8).
//! Hidden for PDF output; visible inside the print preview window for the print dialogs. Created on first
//! use in the same environment as the main view.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, ProcessFailedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{w, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, HWND, RECT, S_OK};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::SHCreateMemStream;

const DOCUMENT_URL: &str = "https://print.rustmd/document.html";
const FILTER: PCWSTR = w!("https://print.rustmd/*");

/// Called with S_OK once the HTML is laid out, or with the error that prevented it.
pub type Ready = Box<dyn FnMut(HRESULT, Option<ICoreWebView2>)>;

pub struct PrintView {
    environment: Option<ICoreWebView2Environment>,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    html: Vec<u8>,
    ready: Option<Ready>,
    on_after_print: Option<Box<dyn Fn()>>,
    on_escape: Option<Box<dyn Fn()>>,
    bounds: RECT,
    visible: bool,
    creating: bool,
    /// A job runs from load() to finish(); `ready` is called once in between.
    job: bool,
    /// The renderer is gone; the next load() starts with a new view.
    dead: bool,
    /// Goes up with close(): a controller that was asked for before is closed when it arrives.
    run: u32,
}

impl Default for PrintView {
    fn default() -> Self {
        PrintView {
            environment: None,
            controller: None,
            webview: None,
            html: Vec::new(),
            ready: None,
            on_after_print: None,
            on_escape: None,
            bounds: RECT {
                left: 0,
                top: 0,
                right: 800,
                bottom: 600,
            },
            visible: false,
            creating: false,
            job: false,
            dead: false,
            run: 0,
        }
    }
}

impl PrintView {
    /// Visible mode (print preview window): the view fills `bounds` of its parent. Set before the first load().
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// Called when the page's print dialog closed (`afterprint`) and when Esc is pressed in the view.
    pub fn set_on_after_print(&mut self, callback: Box<dyn Fn()>) {
        self.on_after_print = Some(callback);
    }

    pub fn set_on_escape(&mut self, callback: Box<dyn Fn()>) {
        self.on_escape = Some(callback);
    }

    pub fn busy(&self) -> bool {
        self.job
    }

    /// Loads `html` (UTF-8). Only one job at a time; returns false while one is running.
    /// `self` must stay at the same address until close(): the WebView2 callbacks refer to it.
    pub fn load(
        &mut self,
        parent: HWND,
        environment: &ICoreWebView2Environment,
        html: String,
        ready: Ready,
    ) -> bool {
        if self.busy() {
            return false;
        }
        if self.dead {
            self.release();
        }
        self.job = true;
        self.html = html.into_bytes();
        self.ready = Some(ready);
        if self.webview.is_some() {
            self.navigate();
            return true;
        }
        if self.creating {
            return true;
        }
        self.creating = true;
        self.environment = Some(environment.clone());
        let (this, run) = (self as *mut PrintView, self.run);
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |result, controller| {
                // SAFETY: the view outlives its controller (close() runs before it is dropped).
                unsafe { (*this).on_controller_created(run, result, controller) };
                Ok(())
            },
        ));
        if let Err(e) = unsafe { environment.CreateCoreWebView2Controller(parent, &handler) } {
            self.creating = false;
            self.complete(e.code());
        }
        true
    }

    unsafe fn on_controller_created(
        &mut self,
        run: u32,
        result: windows::core::Result<()>,
        controller: Option<ICoreWebView2Controller>,
    ) {
        if run != self.run {
            if let Some(c) = controller {
                let _ = c.Close();
            }
            return;
        }
        self.creating = false;
        let controller = match (result, controller) {
            (Ok(()), Some(c)) => c,
            (Err(e), _) => return self.complete(e.code()),
            (Ok(()), None) => return self.complete(E_FAIL),
        };
        self.controller = Some(controller.clone());
        let _ = controller.SetIsVisible(self.visible);
        let _ = controller.SetBounds(self.bounds);
        let this = self as *mut PrintView;
        let mut token = 0i64;
        if self.visible {
            let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                let mut key = 0u32;
                let _ = args.KeyEventKind(&mut kind);
                let _ = args.VirtualKey(&mut key);
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && key == VK_ESCAPE.0 as u32 {
                    if let Some(on_escape) = &(*this).on_escape {
                        let _ = args.SetHandled(true);
                        on_escape();
                    }
                }
                Ok(())
            }));
            let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
        }
        let Ok(webview) = controller.CoreWebView2() else {
            return self.complete(E_FAIL);
        };
        self.webview = Some(webview.clone());

        if let Ok(settings) = webview.Settings() {
            // The exported document carries no script of its own (the preview is sanitized). Script stays enabled
            // only for the host's "fonts are ready" probe below.
            let _ = settings.SetAreDefaultScriptDialogsEnabled(false);
            let _ = settings.SetAreDevToolsEnabled(false);
            let _ = settings.SetAreHostObjectsAllowed(false);
        }

        // Tells the host when the print dialog started from ShowPrintUI() is closed (printed or cancelled).
        let _ = webview.AddScriptToExecuteOnDocumentCreated(
            w!("addEventListener('afterprint', () => chrome.webview.postMessage('rustmd:afterprint'))"),
            None,
        );
        let _ =
            webview.AddWebResourceRequestedFilter(FILTER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let (Some(args), Some(environment)) = (args, &(*this).environment) else {
                return Ok(());
            };
            // Never an empty slice: its pointer is dangling (see util::utf16_buffer).
            let html: &[u8] = &(*this).html;
            if let Some(stream) = SHCreateMemStream((!html.is_empty()).then_some(html)) {
                if let Ok(response) = environment.CreateWebResourceResponse(
                    &stream,
                    200,
                    w!("OK"),
                    w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store"),
                ) {
                    let _ = args.SetResponse(&response);
                }
            }
            Ok(())
        }));
        let _ = webview.add_WebResourceRequested(&handler, &mut token);
        // Only the document itself may load as a page (links in it do nothing).
        let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri = PWSTR::null();
            let allowed =
                args.Uri(&mut uri).is_ok() && !uri.is_null() && take_pwstr(uri) == DOCUMENT_URL;
            if !allowed {
                let _ = args.SetCancel(true);
            }
            Ok(())
        }));
        let _ = webview.add_NavigationStarting(&handler, &mut token);
        let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut ok = windows::core::BOOL(0);
            let _ = args.IsSuccess(&mut ok);
            if !ok.as_bool() {
                (*this).complete(E_FAIL);
                return Ok(());
            }
            // Printing does not wait for web fonts (KaTeX); report readiness only once they are loaded. Every
            // declared font is loaded: a document exported for the PDF only is hidden on screen, so nothing
            // there asks for them (export.ts, printOnly).
            let probe = (*this).webview.as_ref().map(|w| {
                w.ExecuteScript(w!("Promise.all(Array.from(document.fonts, (f) => f.load().catch(() => {}))).then(() => document.fonts.ready).then(() => chrome.webview.postMessage('rustmd:ready'))"), None)
            });
            if !matches!(probe, Some(Ok(()))) {
                (*this).complete(S_OK); // print anyway
            }
            Ok(())
        }));
        let _ = webview.add_NavigationCompleted(&handler, &mut token);
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut message = PWSTR::null();
            if args.TryGetWebMessageAsString(&mut message).is_err() || message.is_null() {
                return Ok(());
            }
            match take_pwstr(message).as_str() {
                "rustmd:ready" => (*this).complete(S_OK),
                "rustmd:afterprint" => {
                    if let Some(f) = &(*this).on_after_print {
                        f();
                    }
                }
                _ => {}
            }
            Ok(())
        }));
        let _ = webview.add_WebMessageReceived(&handler, &mut token);
        // While the document loads nothing else says that its process is gone (PrintToPdf reports it itself).
        // "Unresponsive" is not one of these cases: a large document keeps the renderer busy for a long time.
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if args.ProcessFailedKind(&mut kind).is_ok()
                && (kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED)
            {
                (*this).dead = true;
                (*this).complete(E_FAIL);
            }
            Ok(())
        }));
        let _ = webview.add_ProcessFailed(&handler, &mut token);
        self.navigate();
    }

    fn navigate(&mut self) {
        // Reload even when the URL is unchanged: the content is a new document.
        let url = crate::strings::wide(DOCUMENT_URL);
        let result = match &self.webview {
            Some(w) => unsafe { w.Navigate(PCWSTR(url.as_ptr())) },
            None => Err(E_FAIL.into()),
        };
        if let Err(e) = result {
            self.complete(e.code());
        }
    }

    fn complete(&mut self, hr: HRESULT) {
        // Called once per job. The job stays busy until finish(): PrintToPdf / ShowPrintUI still run on
        // this view. (The C++ version kept a copy of the std::function; a boxed closure is taken instead.)
        let Some(mut ready) = self.ready.take() else {
            return;
        };
        let webview = if hr.is_ok() {
            self.webview.clone()
        } else {
            None
        };
        let this = self as *mut PrintView;
        crate::util::reentrant(self);
        ready(hr, webview);
        if hr.is_err() {
            // SAFETY: the owner never drops the view from inside one of its callbacks.
            unsafe { (*this).finish() };
        }
    }

    pub fn set_bounds(&mut self, bounds: RECT) {
        self.bounds = bounds;
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.SetBounds(bounds);
            }
        }
    }

    pub fn focus(&self) {
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    /// Marks the current job as finished (after PrintToPdf / ShowPrintUI completed).
    pub fn finish(&mut self) {
        self.ready = None;
        self.job = false;
        self.html = Vec::new();
    }

    /// Closes the WebView2 between jobs (it keeps a renderer process and the last document); the next load()
    /// creates it again. Not while a job runs, and not from inside one of its WebView2 callbacks.
    pub fn release(&mut self) {
        if self.job || self.creating {
            return;
        }
        if let Some(c) = self.controller.take() {
            unsafe {
                let _ = c.Close();
            }
        }
        self.webview = None;
        self.environment = None;
        self.dead = false;
    }

    /// Ends the job and closes the WebView2, at any time. load() can be called again.
    pub fn close(&mut self) {
        self.run += 1;
        self.creating = false;
        self.dead = false;
        self.ready = None;
        self.job = false;
        if let Some(c) = &self.controller {
            unsafe {
                let _ = c.Close();
            }
        }
        self.webview = None;
        self.controller = None;
        self.environment = None;
    }
}
