//! Custom-drawn tab strip: unsaved mark, close buttons, middle-click close, drag to reorder, scrolling when the
//! tabs do not fit (design doc 6.2). The positions are computed by `rustmd_core::tab_layout`.
//!
//! The C++ version called back into the main window through std::function members. Here the tab bar sends
//! the notifications below to its parent instead, after it is done with its own state, so the main window
//! (which owns the tab bar) is never entered while the tab bar is still borrowed.

use rustmd_core::tab_layout::TabLayout;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateFontIndirectW, CreatePen, DeleteDC, DeleteObject, EndPaint, FillRect, GetStockObject,
    InvalidateRect, LineTo, MoveToEx, PtInRect, SelectObject, SetBkMode, SetDCBrushColor,
    SetTextColor, DC_BRUSH, DEFAULT_GUI_FONT, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetParent, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SendMessageW, SetWindowLongPtrW, CREATESTRUCTW, CS_DBLCLKS, CW_USEDEFAULT,
    GWLP_USERDATA, IDC_ARROW, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WHEEL_DELTA, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WM_CAPTURECHANGED, WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_RBUTTONUP, WM_SIZE,
    WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTM_SETMAXTIPWIDTH, TTS_ALWAYSTIP,
    TTS_NOPREFIX, TTTOOLINFOW, WM_MOUSELEAVE,
};

use crate::ui_colors::UiColors;
use crate::util::draw_text;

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

const CLASS: PCWSTR = w!("rustmd.TabBar");

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: i32,
    pub title: String,
    /// Shown when the pointer rests on the tab: the path, or the title of an untitled document.
    pub tip: String,
    pub dirty: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The empty area.
    None,
    Tab,
    Close,
    ScrollLeft,
    ScrollRight,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Hit {
    /// Tab, or -1.
    index: i32,
    part: Part,
}

const NO_HIT: Hit = Hit {
    index: -1,
    part: Part::None,
};

/// While a tab is dragged past an end of the strip, it moves one place at most this often (ms).
const DRAG_SCROLL_MS: u64 = 120;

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
    /// Pixels scrolled off to the left.
    scroll: i32,
    /// Wheel movement not used yet, in pixels * WHEEL_DELTA.
    wheel: i32,
    /// When the dragged tab last moved past an end of the strip (GetTickCount64).
    drag_scrolled: u64,
    /// The tooltip window, and the areas it has now.
    tip_hwnd: HWND,
    tips: Vec<(RECT, String)>,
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
            scroll: 0,
            wheel: 0,
            drag_scrolled: 0,
            tip_hwnd: HWND::default(),
            tips: Vec::new(),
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
            let created = CreateWindowExW(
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
            .is_ok();
            if created {
                self.create_tip(instance);
            }
            created
        }
    }

    /// The tooltip window; the strip works without one. Owned by the strip, so it is destroyed with it.
    fn create_tip(&mut self, instance: HINSTANCE) {
        let tip = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                PCWSTR::null(),
                WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                Some(self.hwnd),
                None,
                Some(instance),
                None,
            )
        };
        self.tip_hwnd = tip.unwrap_or_default();
        // Long paths wrap instead of running off the screen.
        self.tip_message(TTM_SETMAXTIPWIDTH, 0, self.scale(600) as isize);
    }

    fn tip_message(&mut self, message: u32, wparam: usize, lparam: isize) {
        if self.tip_hwnd.is_invalid() {
            return;
        }
        crate::util::reentrant(self); // the tooltip notifies the strip
        unsafe {
            SendMessageW(
                self.tip_hwnd,
                message,
                Some(WPARAM(wparam)),
                Some(LPARAM(lparam)),
            );
        }
    }

    /// Gives the tooltip one area per visible tab. Does nothing when they are the same as before, so that a tip
    /// on screen stays there while the document is edited.
    fn sync_tips(&mut self) {
        if self.tip_hwnd.is_invalid() {
            return;
        }
        let layout = self.layout();
        let tips: Vec<(RECT, String)> = (0..layout.count)
            .map(|i| (self.tab_rect(i, &layout), i))
            .filter(|(rc, _)| rc.right > 0 && rc.left < layout.view_width())
            .map(|(rc, i)| {
                let visible = RECT {
                    left: rc.left.max(0),
                    right: rc.right.min(layout.view_width()),
                    ..rc
                };
                (visible, self.items[i as usize].tip.clone())
            })
            .collect();
        if tips == self.tips {
            return;
        }
        let tool = |id: usize| TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: self.hwnd,
            uId: id,
            ..Default::default()
        };
        let old: Vec<TTTOOLINFOW> = (0..self.tips.len()).map(tool).collect();
        let new: Vec<TTTOOLINFOW> = (0..tips.len()).map(tool).collect();
        for info in &old {
            self.tip_message(TTM_DELTOOLW, 0, info as *const _ as isize);
        }
        for (mut info, (rect, text)) in new.into_iter().zip(&tips) {
            let mut text = crate::strings::wide(text);
            info.rect = *rect;
            info.lpszText = PWSTR(text.as_mut_ptr()); // copied by the control
            self.tip_message(TTM_ADDTOOLW, 0, &info as *const _ as isize);
        }
        self.tips = tips;
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        unsafe {
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            self.font = create_ui_font(dpi);
        }
        self.tip_message(TTM_SETMAXTIPWIDTH, 0, self.scale(600) as isize);
        self.show_active();
    }

    pub fn set_items(&mut self, items: Vec<Item>, active_id: i32) {
        let place = |items: &[Item], id| items.iter().position(|i| i.id == id);
        // Only a change of the active tab scrolls: an edit elsewhere (●) must not undo the user's scrolling.
        let moved = active_id != self.active_id
            || place(&items, active_id) != place(&self.items, self.active_id);
        self.items = items;
        self.active_id = active_id;
        self.hover = NO_HIT;
        self.pressed_close = -1;
        if moved {
            self.show_active();
        } else {
            self.scroll_to(self.scroll);
        }
    }

    /// Scrolls as little as needed to show the active tab, and redraws.
    fn show_active(&mut self) {
        let layout = self.layout();
        let scroll = match self.items.iter().position(|i| i.id == self.active_id) {
            Some(index) => layout.show(index as i32, self.scroll),
            None => self.scroll,
        };
        self.scroll_to(scroll);
    }

    fn scroll_to(&mut self, scroll: i32) {
        self.scroll = self.layout().clamp_scroll(scroll);
        if self.hwnd.is_invalid() {
            return;
        }
        self.sync_tips();
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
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
        crate::util::scale(value, self.dpi)
    }

    fn layout(&self) -> TabLayout {
        let mut client = RECT::default();
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut client);
            }
        }
        TabLayout {
            count: self.items.len() as i32,
            width: client.right,
            max_tab: self.scale(200),
            min_tab: self.scale(110),
            buttons: 2 * self.scale(22),
        }
    }

    fn tab_rect(&self, index: i32, layout: &TabLayout) -> RECT {
        let left = layout.left(index, self.scroll);
        RECT {
            left,
            top: 0,
            right: left + layout.tab_width(),
            bottom: self.height(),
        }
    }

    /// The scroll buttons at the right end (left, right), when the tabs do not fit.
    fn scroll_buttons(&self, layout: &TabLayout) -> Option<[RECT; 2]> {
        if !layout.overflows() {
            return None;
        }
        let half = layout.buttons / 2;
        let button = |left| RECT {
            left,
            top: 0,
            right: left + half,
            bottom: self.height(),
        };
        let left = layout.view_width();
        Some([button(left), button(left + half)])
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
        let layout = self.layout();
        if pt.y < 0 || pt.y >= self.height() {
            return NO_HIT;
        }
        let within = |rc: &RECT| unsafe { PtInRect(rc, pt).as_bool() };
        if let Some([left, right]) = self.scroll_buttons(&layout) {
            for (rc, part) in [(left, Part::ScrollLeft), (right, Part::ScrollRight)] {
                if within(&rc) {
                    return Hit { index: -1, part };
                }
            }
        }
        let Some(index) = layout.index_at(pt.x, self.scroll) else {
            return NO_HIT;
        };
        let close = self.close_rect(&self.tab_rect(index, &layout));
        Hit {
            index,
            part: if within(&close) {
                Part::Close
            } else {
                Part::Tab
            },
        }
    }

    /// Where the dragged tab goes for the pointer at `pt`, or None to leave it.
    fn drag_target(&mut self, pt: POINT, hit: Hit) -> Option<i32> {
        if self.drag_id == 0 {
            return None;
        }
        if hit.index >= 0 {
            return (self.id_at(hit.index) != self.drag_id).then_some(hit.index);
        }
        // Past an end of a strip that scrolls: one place further, which also scrolls (set_items).
        let layout = self.layout();
        let step = match pt.x {
            _ if !layout.overflows() => return None,
            x if x < 0 => -1,
            x if x >= layout.view_width() => 1,
            _ => return None,
        };
        let now = unsafe { GetTickCount64() };
        if now - self.drag_scrolled < DRAG_SCROLL_MS {
            return None;
        }
        let from = self.items.iter().position(|i| i.id == self.drag_id)? as i32;
        let to = from + step;
        if to < 0 || to >= layout.count {
            return None;
        }
        self.drag_scrolled = now;
        Some(to)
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

            let layout = self.layout();
            for (i, item) in self.items.iter().enumerate() {
                let i = i as i32;
                let rc = self.tab_rect(i, &layout);
                if rc.right <= 0 || rc.left >= layout.view_width() {
                    continue;
                }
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
                SetTextColor(
                    dc,
                    if active {
                        self.colors.content_text
                    } else {
                        self.colors.muted
                    },
                );
                draw_text(
                    dc,
                    &label,
                    &mut text,
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                );

                // The close button is shown on the active tab and on the tab under the pointer.
                if active || self.hover.index == i {
                    if self.hover.index == i && self.hover.part == Part::Close {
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
                    draw_text(
                        dc,
                        "×",
                        &mut glyph,
                        DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
                    );
                }
            }
            if let Some(buttons) = self.scroll_buttons(&layout) {
                let ends = [self.scroll > 0, self.scroll < layout.max_scroll()];
                let parts = [Part::ScrollLeft, Part::ScrollRight];
                for (i, mut rc) in buttons.into_iter().enumerate() {
                    let hot = ends[i] && self.hover.part == parts[i];
                    // Also covers the tab that is cut off here.
                    fill(
                        &rc,
                        if hot {
                            self.colors.hover
                        } else {
                            self.colors.background
                        },
                    );
                    SetTextColor(
                        dc,
                        if ends[i] {
                            self.colors.text
                        } else {
                            self.colors.border
                        },
                    );
                    draw_text(
                        dc,
                        ["‹", "›"][i],
                        &mut rc,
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
                    // The owner calls set_items(); the drag continues (wnd_proc restores drag_id).
                    let notify = self
                        .drag_target(pt, hit)
                        .map(|to| Notify::Move(self.drag_id, to));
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
                WM_SIZE => {
                    self.show_active();
                    (zero, None)
                }
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    // Up and left are towards the first tab. Small movements (touchpads) add up.
                    let delta = (wparam.0 >> 16) as u16 as i16 as i32;
                    let delta = if message == WM_MOUSEWHEEL {
                        -delta
                    } else {
                        delta
                    };
                    self.wheel += delta * self.layout().tab_width();
                    let pixels = self.wheel / WHEEL_DELTA as i32;
                    self.wheel %= WHEEL_DELTA as i32;
                    self.scroll_to(self.scroll + pixels);
                    (zero, None)
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    // The second of two quick clicks arrives as a double click; on a tab it is just a click.
                    let hit = self.hit_test(pt);
                    match hit.part {
                        Part::None if message == WM_LBUTTONDBLCLK => {
                            return (zero, Some(Notify::New));
                        }
                        Part::None => return (zero, None),
                        Part::ScrollLeft | Part::ScrollRight => {
                            let by = self.layout().tab_width();
                            let left = hit.part == Part::ScrollLeft;
                            self.scroll_to(self.scroll + if left { -by } else { by });
                            return (zero, None);
                        }
                        Part::Tab | Part::Close => {}
                    }
                    SetCapture(self.hwnd);
                    if hit.part == Part::Close {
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
                    if pressed >= 0 && hit.part == Part::Close && hit.index == pressed {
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
