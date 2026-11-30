//! Custom-drawn tab strip: unsaved mark, close buttons, middle-click close, drag to reorder (design doc 6.2).
//!
//! The C++ version called back into the main window through std::function members. Here the tab bar sends
//! the notifications below to its parent instead, after it is done with its own state, so the main window
//! (which owns the tab bar) is never entered while the tab bar is still borrowed.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateFontIndirectW, CreatePen, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetStockObject, InvalidateRect, LineTo, MoveToEx, PtInRect, SelectObject, SetBkMode,
    SetDCBrushColor, SetTextColor, DC_BRUSH, DEFAULT_GUI_FONT, DT_CENTER, DT_END_ELLIPSIS,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, PAINTSTRUCT, PS_SOLID, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetParent, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SendMessageW, SetWindowLongPtrW, CREATESTRUCTW, CS_DBLCLKS, GWLP_USERDATA,
    IDC_ARROW, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WINDOW_EX_STYLE, WM_APP, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT, WM_RBUTTONUP, WNDCLASSEXW,
    WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
};

use windows::Win32::UI::Controls::WM_MOUSELEAVE;

use crate::ui_colors::UiColors;

/// Sent to the parent: wParam = tab id.
pub const WM_TAB_SELECT: u32 = WM_APP + 20;
/// Sent to the parent: wParam = tab id.
pub const WM_TAB_CLOSE: u32 = WM_APP + 21;
/// Sent to the parent: wParam = tab id, lParam = screen point (x low word, y high word, signed).
pub const WM_TAB_CONTEXT_MENU: u32 = WM_APP + 22;
/// Sent to the parent: the tab wParam was dragged to position lParam.
pub const WM_TAB_MOVE: u32 = WM_APP + 23;
/// Sent to the parent: double click on the empty area.
pub const WM_TAB_NEW: u32 = WM_APP + 24;

const CLASS: PCWSTR = w!("mdview.TabBar");

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: i32,
    pub title: String,
    pub dirty: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Hit {
    index: i32,
    close: bool,
}

const NO_HIT: Hit = Hit {
    index: -1,
    close: false,
};

pub fn create_ui_font(dpi: u32) -> HFONT {
    unsafe {
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some(&mut metrics as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0).0,
            dpi,
        )
        .is_err()
        {
            return HFONT(GetStockObject(DEFAULT_GUI_FONT).0);
        }
        CreateFontIndirectW(&metrics.lfMessageFont)
    }
}

pub fn x_lparam(lparam: LPARAM) -> i32 {
    (lparam.0 as u32 & 0xFFFF) as i16 as i32
}
pub fn y_lparam(lparam: LPARAM) -> i32 {
    ((lparam.0 as u32 >> 16) & 0xFFFF) as i16 as i32
}
pub fn point_lparam(pt: POINT) -> LPARAM {
    LPARAM(((pt.x as u16 as u32) | ((pt.y as u16 as u32) << 16)) as i32 as isize)
}

enum Notify {
    Select(i32),
    Close(i32),
    ContextMenu(i32, POINT),
    Move(i32, i32),
    New,
}

pub struct TabBar {
    hwnd: HWND,
    dpi: u32,
    font: HFONT,
    colors: UiColors,
    items: Vec<Item>,
    active_id: i32,
    hover: Hit,
    /// Index whose close button is held down.
    pressed_close: i32,
    /// Tab being dragged.
    drag_id: i32,
    tracking: bool,
}

impl Default for TabBar {
    fn default() -> Self {
        TabBar {
            hwnd: HWND::default(),
            dpi: 96,
            font: HFONT::default(),
            colors: UiColors::default(),
            items: Vec::new(),
            active_id: 0,
            hover: NO_HIT,
            pressed_close: -1,
            drag_id: 0,
            tracking: false,
        }
    }
}

impl Drop for TabBar {
    fn drop(&mut self) {
        if !self.font.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.font.into());
            }
        }
    }
}

impl TabBar {
    /// `self` must stay at the same address while the window exists (the main window keeps it boxed).
    pub fn create(&mut self, parent: HWND, instance: HINSTANCE, dpi: u32) -> bool {
        self.dpi = dpi;
        self.font = create_ui_font(dpi);
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassExW(&wc); // fails harmlessly when already registered
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(instance),
                Some(self as *mut TabBar as *const _),
            )
            .is_ok()
        }
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        unsafe {
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            self.font = create_ui_font(dpi);
            if !self.hwnd.is_invalid() {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn set_items(&mut self, items: Vec<Item>, active_id: i32) {
        self.items = items;
        self.active_id = active_id;
        self.hover = NO_HIT;
        self.pressed_close = -1;
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn set_colors(&mut self, colors: &UiColors) {
        self.colors = *colors;
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn height(&self) -> i32 {
        self.scale(30)
    }

    fn scale(&self, value: i32) -> i32 {
        (value as i64 * self.dpi as i64 / 96) as i32
    }

    fn tab_width(&self, client_width: i32) -> i32 {
        if self.items.is_empty() {
            return 0;
        }
        let fair = client_width / self.items.len() as i32;
        fair.clamp(self.scale(40), self.scale(200))
    }

    fn tab_rect(&self, index: i32, client_width: i32) -> RECT {
        let w = self.tab_width(client_width);
        RECT {
            left: index * w,
            top: 0,
            right: (index + 1) * w,
            bottom: self.height(),
        }
    }

    fn close_rect(&self, tab: &RECT) -> RECT {
        let size = self.scale(16);
        let right = tab.right - self.scale(6);
        let top = (tab.bottom - tab.top - size) / 2;
        RECT {
            left: right - size,
            top,
            right,
            bottom: top + size,
        }
    }

    fn hit_test(&self, pt: POINT) -> Hit {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
            for i in 0..self.items.len() as i32 {
                let rc = self.tab_rect(i, client.right);
                if !PtInRect(&rc, pt).as_bool() {
                    continue;
                }
                let close = self.close_rect(&rc);
                return Hit {
                    index: i,
                    close: PtInRect(&close, pt).as_bool(),
                };
            }
        }
        NO_HIT
    }

    fn id_at(&self, index: i32) -> i32 {
        if index >= 0 && (index as usize) < self.items.len() {
            self.items[index as usize].id
        } else {
            0
        }
    }

    fn paint(&self, dc: HDC, client: &RECT) {
        let fill = |rc: &RECT, color| unsafe {
            SetDCBrushColor(dc, color);
            FillRect(dc, rc, HBRUSH(GetStockObject(DC_BRUSH).0));
        };
        fill(client, self.colors.background);
        unsafe {
            let old_font = SelectObject(dc, self.font.into());
            SetBkMode(dc, TRANSPARENT);
            let border = CreatePen(PS_SOLID, 1, self.colors.border);
            let old_pen = SelectObject(dc, border.into());

            for (i, item) in self.items.iter().enumerate() {
                let i = i as i32;
                let rc = self.tab_rect(i, client.right);
                let active = item.id == self.active_id;
                if active {
                    fill(&rc, self.colors.selected);
                    fill(
                        &RECT {
                            bottom: rc.top + self.scale(2),
                            ..rc
                        },
                        self.colors.accent,
                    );
                } else if self.hover.index == i {
                    fill(&rc, self.colors.hover);
                }
                let _ = MoveToEx(dc, rc.right - 1, rc.top + self.scale(5), None);
                let _ = LineTo(dc, rc.right - 1, rc.bottom - self.scale(5));

                let close = self.close_rect(&rc);
                let mut text = RECT {
                    left: rc.left + self.scale(10),
                    top: rc.top,
                    right: close.left - self.scale(4),
                    bottom: rc.bottom,
                };
                let label = format!("{}{}", if item.dirty { "● " } else { "" }, item.title);
                let mut label: Vec<u16> = label.encode_utf16().collect();
                SetTextColor(
                    dc,
                    if active {
                        self.colors.content_text
                    } else {
                        self.colors.muted
                    },
                );
                DrawTextW(
                    dc,
                    &mut label,
                    &mut text,
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                );

                // The close button is shown on the active tab and on the tab under the pointer.
                if active || self.hover.index == i {
                    if self.hover.index == i && self.hover.close {
                        fill(&close, self.colors.border);
                    }
                    let mut glyph = close;
                    SetTextColor(
                        dc,
                        if active {
                            self.colors.content_text
                        } else {
                            self.colors.text
                        },
                    );
                    let mut x: Vec<u16> = "×".encode_utf16().collect();
                    DrawTextW(
                        dc,
                        &mut x,
                        &mut glyph,
                        DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
                    );
                }
            }
            let _ = MoveToEx(dc, client.left, client.bottom - 1, None);
            let _ = LineTo(dc, client.right, client.bottom - 1);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_font);
            let _ = DeleteObject(border.into());
        }
    }

    fn handle_message(
        &mut self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (LRESULT, Option<Notify>) {
        let pt = POINT {
            x: x_lparam(lparam),
            y: y_lparam(lparam),
        };
        let zero = LRESULT(0);
        unsafe {
            match message {
                WM_ERASEBKGND => (LRESULT(1), None),
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(self.hwnd, &mut ps);
                    let mut client = RECT::default();
                    let _ = GetClientRect(self.hwnd, &mut client);
                    // Double buffered to avoid flicker while hovering / dragging.
                    let mem = CreateCompatibleDC(Some(dc));
                    let bitmap =
                        CreateCompatibleBitmap(dc, client.right.max(1), client.bottom.max(1));
                    let old = SelectObject(mem, bitmap.into());
                    self.paint(mem, &client);
                    let _ = BitBlt(
                        dc,
                        0,
                        0,
                        client.right,
                        client.bottom,
                        Some(mem),
                        0,
                        0,
                        SRCCOPY,
                    );
                    SelectObject(mem, old);
                    let _ = DeleteObject(bitmap.into());
                    let _ = DeleteDC(mem);
                    let _ = EndPaint(self.hwnd, &ps);
                    (zero, None)
                }
                WM_MOUSEMOVE => {
                    if !self.tracking {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.hwnd,
                            dwHoverTime: 0,
                        };
                        self.tracking = TrackMouseEvent(&mut track).is_ok();
                    }
                    let hit = self.hit_test(pt);
                    let mut notify = None;
                    if self.drag_id != 0 && hit.index >= 0 && self.id_at(hit.index) != self.drag_id
                    {
                        // The owner calls set_items(); the drag continues (wnd_proc restores drag_id).
                        notify = Some(Notify::Move(self.drag_id, hit.index));
                    }
                    if hit != self.hover {
                        self.hover = hit;
                        let _ = InvalidateRect(Some(self.hwnd), None, false);
                    }
                    (zero, notify)
                }
                WM_MOUSELEAVE => {
                    self.tracking = false;
                    self.hover = NO_HIT;
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                    (zero, None)
                }
                WM_LBUTTONDOWN => {
                    let hit = self.hit_test(pt);
                    if hit.index < 0 {
                        return (zero, None);
                    }
                    SetCapture(self.hwnd);
                    if hit.close {
                        self.pressed_close = hit.index;
                        (zero, None)
                    } else {
                        let id = self.id_at(hit.index);
                        self.drag_id = id;
                        (zero, Some(Notify::Select(id)))
                    }
                }
                WM_LBUTTONUP => {
                    let pressed = std::mem::replace(&mut self.pressed_close, -1);
                    self.drag_id = 0;
                    if GetCapture() == self.hwnd {
                        let _ = ReleaseCapture();
                    }
                    let hit = self.hit_test(pt);
                    if pressed >= 0 && hit.close && hit.index == pressed {
                        return (zero, Some(Notify::Close(self.id_at(pressed))));
                    }
                    (zero, None)
                }
                WM_CAPTURECHANGED => {
                    self.pressed_close = -1;
                    self.drag_id = 0;
                    (zero, None)
                }
                WM_MBUTTONUP => {
                    let hit = self.hit_test(pt);
                    if hit.index >= 0 {
                        return (zero, Some(Notify::Close(self.id_at(hit.index))));
                    }
                    (zero, None)
                }
                WM_RBUTTONUP => {
                    let hit = self.hit_test(pt);
                    if hit.index >= 0 {
                        let mut screen = pt;
                        let _ = ClientToScreen(self.hwnd, &mut screen);
                        return (
                            zero,
                            Some(Notify::ContextMenu(self.id_at(hit.index), screen)),
                        );
                    }
                    (zero, None)
                }
                WM_LBUTTONDBLCLK => {
                    if self.hit_test(pt).index < 0 {
                        return (zero, Some(Notify::New));
                    }
                    (zero, None)
                }
                _ => (DefWindowProcW(self.hwnd, message, wparam, lparam), None),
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
    let this: *mut TabBar = if message == WM_NCCREATE {
        let create = &*(lparam.0 as *const CREATESTRUCTW);
        let this = create.lpCreateParams as *mut TabBar;
        (*this).hwnd = hwnd;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, this as isize);
        this
    } else {
        GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TabBar
    };
    if this.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let (result, notify) = (*this).handle_message(message, wparam, lparam);
    // The tab bar's own work is done; the parent may now change it (set_items).
    if let Some(notify) = notify {
        let parent = GetParent(hwnd).unwrap_or_default();
        let send = |msg: u32, w: usize, l: isize| {
            SendMessageW(parent, msg, Some(WPARAM(w)), Some(LPARAM(l)));
        };
        match notify {
            Notify::Select(id) => send(WM_TAB_SELECT, id as usize, 0),
            Notify::Close(id) => send(WM_TAB_CLOSE, id as usize, 0),
            Notify::ContextMenu(id, screen) => {
                send(WM_TAB_CONTEXT_MENU, id as usize, point_lparam(screen).0)
            }
            Notify::New => send(WM_TAB_NEW, 0, 0),
            Notify::Move(id, index) => {
                send(WM_TAB_MOVE, id as usize, index as isize);
                (*this).drag_id = id;
            }
        }
    }
    result
}
