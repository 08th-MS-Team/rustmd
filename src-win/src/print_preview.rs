//! Print preview window (design doc 6.8): a top-level window owned by the main window that shows the
//! exported document in a visible WebView2 and opens the browser print dialog on it, which renders the
//! pages with the chosen paper, margins and printer and can print from there.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{w, Interface, HRESULT, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{GetStockObject, GRAY_BRUSH, HBRUSH};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics, GetWindow,
    GetWindowLongPtrW, GetWindowRect, LoadCursorW, LoadIconW, LoadImageW, PostMessageW,
    RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW,
    ShowWindow, CREATESTRUCTW, GWLP_USERDATA, GW_OWNER, HICON, IDC_ARROW, IMAGE_ICON,
    LR_DEFAULTCOLOR, SM_CXSMICON, SM_CYSMICON, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWNORMAL,
    WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_NCCREATE, WM_SETFOCUS, WM_SIZE,
    WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

use crate::log;
use crate::print_view::PrintView;
use crate::resource::IDI_APP;
use crate::strings::wide;

const WINDOW_CLASS: PCWSTR = w!("mdview.PrintPreview");

/// Called when the document could not be shown or the print dialog could not be opened.
pub type Failed = Box<dyn Fn(HRESULT)>;

fn register_class(instance: HINSTANCE) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    if REGISTERED.load(Ordering::Relaxed) {
        return true;
    }
    unsafe {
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
            hbrBackground: HBRUSH(GetStockObject(GRAY_BRUSH).0),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        let ok = RegisterClassExW(&wc) != 0;
        REGISTERED.store(ok, Ordering::Relaxed);
        ok
    }
}

#[derive(Default)]
pub struct PrintPreviewWindow {
    hwnd: HWND,
    /// Boxed: its WebView2 callbacks refer to it. Kept after the window closes until the next show(),
    /// because the window may close while one of its callbacks is on the stack.
    view: Option<Box<PrintView>>,
    failed: Option<Failed>,
}

impl Drop for PrintPreviewWindow {
    fn drop(&mut self) {
        self.close();
    }
}

impl PrintPreviewWindow {
    fn create(&mut self, owner: HWND, instance: HINSTANCE) -> bool {
        if !register_class(instance) {
            return false;
        }
        unsafe {
            // Centered on the main window, slightly smaller than it.
            let mut rc = RECT::default();
            let _ = GetWindowRect(owner, &mut rc);
            let width = (rc.right - rc.left) * 4 / 5;
            let height = (rc.bottom - rc.top) * 9 / 10;
            let x = rc.left + ((rc.right - rc.left) - width) / 2;
            let y = rc.top + ((rc.bottom - rc.top) - height) / 2;
            match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WINDOW_CLASS,
                w!(""),
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                width,
                height,
                Some(owner),
                None,
                Some(instance),
                Some(self as *mut PrintPreviewWindow as *const _),
            ) {
                Ok(hwnd) => {
                    self.hwnd = hwnd;
                    true
                }
                Err(_) => false,
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.busy())
    }

    #[allow(dead_code)]
    pub fn is_open(&self) -> bool {
        !self.hwnd.is_invalid()
    }

    /// Shows `html` (UTF-8, everything embedded) and opens the print dialog. Reuses the window when it is
    /// already open. `kind` selects the browser print preview or the system print dialog.
    /// `self` must stay at the same address while the window exists.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        owner: HWND,
        instance: HINSTANCE,
        environment: &ICoreWebView2Environment,
        html: String,
        title: &str,
        dark: bool,
        kind: COREWEBVIEW2_PRINT_DIALOG_KIND,
        failed: Failed,
    ) -> bool {
        if self.busy() {
            return false;
        }
        if self.hwnd.is_invalid() {
            self.view = None; // the previous window's view (already closed) is never inside a callback here
            if !self.create(owner, instance) {
                return false;
            }
            let mut view = Box::<PrintView>::default();
            view.set_visible(true);
            let hwnd = self.hwnd;
            // Posted: the window must not be destroyed from inside a WebView2 callback.
            view.set_on_after_print(Box::new(move || {
                log::write("print preview: afterprint");
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }));
            view.set_on_escape(Box::new(move || {
                log::write("print preview: escape");
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }));
            self.view = Some(view);
            self.layout();
        }
        self.failed = Some(failed);
        let title = wide(title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(title.as_ptr()));
            let dark_mode = windows::core::BOOL::from(dark);
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_mode as *const _ as *const _,
                std::mem::size_of::<windows::core::BOOL>() as u32,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.hwnd);
        }
        let this = self as *mut PrintPreviewWindow;
        let hwnd = self.hwnd;
        let view = self.view.as_mut().unwrap();
        let view_ptr = &mut **view as *mut PrintView;
        view.load(
            hwnd,
            environment,
            html,
            Box::new(move |hr: HRESULT, webview: Option<ICoreWebView2>| {
                // SAFETY: the window object lives in the main window; the view stays until the next show().
                let mut hr = hr;
                unsafe {
                    if hr.is_ok() {
                        if let Some(webview) = webview {
                            hr = match webview.cast::<ICoreWebView2_16>() {
                                Ok(w16) => w16
                                    .ShowPrintUI(kind)
                                    .map_or_else(|e| e.code(), |_| HRESULT(0)),
                                Err(e) => e.code(),
                            };
                            log::write(&format!(
                                "print preview: ShowPrintUI kind={} hr={}",
                                kind.0, hr.0
                            ));
                            (*view_ptr).finish();
                            (*view_ptr).focus();
                        } else {
                            hr = E_FAIL;
                        }
                    }
                    if hr.is_err() {
                        log::write(&format!("print preview: failed hr={}", hr.0));
                        if let Some(failed) = &(*this).failed {
                            failed(hr);
                        }
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }),
        )
    }

    pub fn close(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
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
        if let Some(view) = &mut self.view {
            view.set_bounds(rc);
        }
    }

    fn handle_message(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match message {
                WM_SIZE => {
                    self.layout();
                    LRESULT(0)
                }
                WM_SETFOCUS => {
                    if let Some(view) = &self.view {
                        view.focus();
                    }
                    LRESULT(0)
                }
                WM_DPICHANGED => {
                    let rc = &*(lparam.0 as *const RECT);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    LRESULT(0)
                }
                WM_DESTROY => {
                    // The view object stays until the next show(): this may run while a WebView2 callback is on the stack.
                    if let Some(view) = &mut self.view {
                        view.close();
                    }
                    let owner = GetWindow(self.hwnd, GW_OWNER).unwrap_or_default();
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    self.hwnd = HWND::default();
                    if !owner.is_invalid() {
                        let _ = SetForegroundWindow(owner);
                    }
                    LRESULT(0)
                }
                _ => DefWindowProcW(self.hwnd, message, wparam, lparam),
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
    }
    let this = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PrintPreviewWindow;
    if this.is_null() || (*this).hwnd.is_invalid() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    (*this).handle_message(message, wparam, lparam)
}
