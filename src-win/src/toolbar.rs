//! Toolbar (ToolbarWindow32). Icons are glyphs rendered at run time, so no bitmap resources are needed
//! and they scale with the DPI.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, DeleteDC, DeleteObject, DrawTextW,
    FillRect, GdiFlush, GetDC, GetStockObject, ReleaseDC, SelectObject, SetBkMode, SetDCBrushColor,
    SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLACK_BRUSH, DC_BRUSH,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    FW_BOLD, HBITMAP, HBRUSH, HDC, HFONT, LOGFONTW, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    ImageList_Add, ImageList_Create, ImageList_Destroy, BTNS_BUTTON, BTNS_CHECK, BTNS_SEP,
    CCS_NODIVIDER, CCS_NOPARENTALIGN, CCS_NORESIZE, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDIS_CHECKED,
    CDIS_HOT, CDIS_SELECTED, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, HIMAGELIST, ILC_COLOR32,
    NMTBCUSTOMDRAW, TBBUTTON, TBCDRF_NOBACKGROUND, TBCDRF_NOEDGES, TBCDRF_NOOFFSET,
    TBSTATE_ENABLED, TBSTYLE_FLAT, TBSTYLE_TOOLTIPS, TB_ADDBUTTONSW, TB_AUTOSIZE,
    TB_BUTTONSTRUCTSIZE, TB_CHECKBUTTON, TB_GETBUTTONSIZE, TB_SETBITMAPSIZE, TB_SETBUTTONSIZE,
    TB_SETIMAGELIST, TOOLBARCLASSNAMEW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetClientRect, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD,
    WS_CLIPSIBLINGS, WS_VISIBLE,
};

use crate::resource::*;
use crate::ui_colors::{b_value, g_value, r_value, rgb, UiColors};

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlyphFont {
    Icon,
    Text,
    TextStrikeout,
}

/// Flat icon colors by kind of button, so groups are told apart at a glance.
#[derive(Clone, Copy)]
enum Tint {
    Blue,
    Amber,
    Teal,
    Purple,
    Green,
    Orange,
    Accent,
}

struct Button {
    /// 0 = separator
    command: i32,
    font: GlyphFont,
    glyph: &'static str,
    tint: Tint,
    check: bool,
}

const fn b(command: i32, font: GlyphFont, glyph: &'static str, tint: Tint) -> Button {
    Button {
        command,
        font,
        glyph,
        tint,
        check: false,
    }
}
const SEP: Button = b(0, GlyphFont::Icon, "", Tint::Accent);

/// Light-theme colors are dark enough on a light bar; dark-theme colors are their light counterparts.
fn tint_color(tint: Tint, colors: &UiColors) -> COLORREF {
    let dark = colors.dark;
    match tint {
        Tint::Blue => {
            if dark {
                rgb(76, 194, 255)
            } else {
                rgb(0, 99, 177)
            }
        }
        Tint::Amber => {
            if dark {
                rgb(255, 200, 61)
            } else {
                rgb(196, 127, 0)
            }
        }
        Tint::Teal => {
            if dark {
                rgb(62, 199, 199)
            } else {
                rgb(3, 131, 135)
            }
        }
        Tint::Purple => {
            if dark {
                rgb(182, 150, 230)
            } else {
                rgb(135, 100, 184)
            }
        }
        Tint::Green => {
            if dark {
                rgb(108, 203, 95)
            } else {
                rgb(16, 124, 16)
            }
        }
        Tint::Orange => {
            if dark {
                rgb(247, 137, 74)
            } else {
                rgb(202, 80, 16)
            }
        }
        Tint::Accent => colors.accent,
    }
}

// Icon glyphs are code points of "Segoe MDL2 Assets" (shipped with Windows 10 and 11).
const BUTTONS: &[Button] = &[
    b(CMD_FILE_NEW, GlyphFont::Icon, "\u{E8A5}", Tint::Blue),
    b(CMD_FILE_OPEN, GlyphFont::Icon, "\u{E8E5}", Tint::Amber),
    b(CMD_FILE_SAVE, GlyphFont::Icon, "\u{E74E}", Tint::Blue),
    SEP,
    b(CMD_EDIT_UNDO, GlyphFont::Icon, "\u{E7A7}", Tint::Teal),
    b(CMD_EDIT_REDO, GlyphFont::Icon, "\u{E7A6}", Tint::Teal),
    SEP,
    b(CMD_BOLD, GlyphFont::Icon, "\u{E8DD}", Tint::Purple),
    b(CMD_ITALIC, GlyphFont::Icon, "\u{E8DB}", Tint::Purple),
    b(
        CMD_STRIKETHROUGH,
        GlyphFont::TextStrikeout,
        "S",
        Tint::Purple,
    ),
    b(CMD_INLINE_CODE, GlyphFont::Icon, "\u{E943}", Tint::Purple),
    b(CMD_HEADING_1 + 1, GlyphFont::Text, "H", Tint::Purple),
    b(CMD_LINK, GlyphFont::Icon, "\u{E71B}", Tint::Green),
    b(CMD_IMAGE, GlyphFont::Icon, "\u{E91B}", Tint::Green),
    b(CMD_BULLET_LIST, GlyphFont::Icon, "\u{E8FD}", Tint::Orange),
    b(CMD_QUOTE, GlyphFont::Text, "\u{201D}", Tint::Orange),
    SEP,
    Button {
        command: CMD_TOGGLE_SYNC_SCROLL,
        font: GlyphFont::Icon,
        glyph: "\u{E895}",
        tint: Tint::Accent,
        check: true,
    },
];

fn make_font(kind: GlyphFont, pixel_height: i32) -> HFONT {
    let mut lf = LOGFONTW {
        lfHeight: -pixel_height,
        // Grayscale coverage; ClearType would give colored fringes as alpha.
        lfQuality: ANTIALIASED_QUALITY,
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    let face = if kind == GlyphFont::Icon {
        "Segoe MDL2 Assets"
    } else {
        "Segoe UI"
    };
    for (dst, src) in lf.lfFaceName.iter_mut().zip(face.encode_utf16()) {
        *dst = src;
    }
    if kind != GlyphFont::Icon {
        lf.lfWeight = FW_BOLD.0 as i32;
        lf.lfStrikeOut = (kind == GlyphFont::TextStrikeout) as u8;
    }
    unsafe { CreateFontIndirectW(&lf) }
}

/// Draws a glyph into a 32-bit premultiplied-alpha bitmap of size x size pixels.
fn render_glyph(screen: HDC, button: &Button, size: i32, color: COLORREF) -> Option<HBITMAP> {
    unsafe {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            return Some(bitmap);
        }
        let dc = CreateCompatibleDC(Some(screen));
        let old_bitmap = SelectObject(dc, bitmap.into());
        let font = make_font(
            button.font,
            if button.font == GlyphFont::Icon {
                size
            } else {
                size * 9 / 10
            },
        );
        let old_font = SelectObject(dc, font.into());
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: size,
            bottom: size,
        };
        FillRect(dc, &rc, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, rgb(255, 255, 255));
        let mut glyph: Vec<u16> = button.glyph.encode_utf16().collect();
        DrawTextW(
            dc,
            &mut glyph,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP,
        );
        let _ = GdiFlush();

        // White-on-black coverage becomes alpha; the visible color is `color`.
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        for p in pixels {
            let v = *p;
            let a = (v & 0xFF).max((v >> 8) & 0xFF).max((v >> 16) & 0xFF);
            let r = r_value(color) as u32 * a / 255;
            let g = g_value(color) as u32 * a / 255;
            let bl = b_value(color) as u32 * a / 255;
            *p = (a << 24) | (r << 16) | (g << 8) | bl;
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        Some(bitmap)
    }
}

fn mul_div(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96) as i32
}

fn makelparam(lo: i32, hi: i32) -> LPARAM {
    LPARAM(((lo as u32 & 0xFFFF) | ((hi as u32 & 0xFFFF) << 16)) as isize)
}

#[derive(Default)]
pub struct Toolbar {
    hwnd: HWND,
    images: HIMAGELIST,
    dpi: u32,
    colors: UiColors,
}

impl Drop for Toolbar {
    fn drop(&mut self) {
        if !self.images.is_invalid() {
            unsafe {
                let _ = ImageList_Destroy(Some(self.images));
            }
        }
    }
}

impl Toolbar {
    pub fn create(
        &mut self,
        parent: HWND,
        instance: windows::Win32::Foundation::HINSTANCE,
        dpi: u32,
    ) -> bool {
        self.dpi = dpi;
        unsafe {
            let style = WS_CHILD
                | WS_VISIBLE
                | WS_CLIPSIBLINGS
                | WINDOW_STYLE(
                    TBSTYLE_FLAT
                        | TBSTYLE_TOOLTIPS
                        | CCS_NOPARENTALIGN as u32
                        | CCS_NORESIZE as u32
                        | CCS_NODIVIDER as u32,
                );
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                TOOLBARCLASSNAMEW,
                PCWSTR::null(),
                style,
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(instance),
                None,
            ) else {
                return false;
            };
            self.hwnd = hwnd;
            SendMessageW(
                hwnd,
                TB_BUTTONSTRUCTSIZE,
                Some(WPARAM(std::mem::size_of::<TBBUTTON>())),
                None,
            );
            self.build_images(dpi);

            let mut buttons: Vec<TBBUTTON> = Vec::with_capacity(BUTTONS.len());
            let mut image = 0;
            for b in BUTTONS {
                let mut tb = TBBUTTON::default();
                if b.command == 0 {
                    tb.fsStyle = BTNS_SEP as u8;
                } else {
                    tb.iBitmap = image;
                    image += 1;
                    tb.idCommand = b.command;
                    tb.fsState = TBSTATE_ENABLED as u8;
                    tb.fsStyle = if b.check {
                        BTNS_CHECK as u8
                    } else {
                        BTNS_BUTTON as u8
                    };
                }
                buttons.push(tb);
            }
            SendMessageW(
                hwnd,
                TB_ADDBUTTONSW,
                Some(WPARAM(buttons.len())),
                Some(LPARAM(buttons.as_ptr() as isize)),
            );
            SendMessageW(hwnd, TB_AUTOSIZE, None, None);
        }
        true
    }

    fn build_images(&mut self, dpi: u32) {
        self.dpi = dpi;
        let size = mul_div(16, dpi);
        unsafe {
            let images = ImageList_Create(size, size, ILC_COLOR32, BUTTONS.len() as i32, 0);
            let screen = GetDC(None);
            for b in BUTTONS.iter().filter(|b| b.command != 0) {
                if let Some(bitmap) =
                    render_glyph(screen, b, size, tint_color(b.tint, &self.colors))
                {
                    ImageList_Add(images, bitmap, None);
                    let _ = DeleteObject(bitmap.into());
                }
            }
            ReleaseDC(None, screen);
            let pad = mul_div(6, dpi);
            SendMessageW(self.hwnd, TB_SETIMAGELIST, None, Some(LPARAM(images.0)));
            SendMessageW(
                self.hwnd,
                TB_SETBITMAPSIZE,
                None,
                Some(makelparam(size, size)),
            );
            SendMessageW(
                self.hwnd,
                TB_SETBUTTONSIZE,
                None,
                Some(makelparam(size + pad * 2, size + pad * 2)),
            );
            if !self.images.is_invalid() {
                let _ = ImageList_Destroy(Some(self.images));
            }
            self.images = images;
        }
    }

    /// Rebuilds icons for a new DPI.
    pub fn set_dpi(&mut self, dpi: u32) {
        if self.hwnd.is_invalid() {
            return;
        }
        self.build_images(dpi);
        unsafe {
            SendMessageW(self.hwnd, TB_AUTOSIZE, None, None);
        }
    }

    /// Icon color follows the theme; the parent paints the background (NM_CUSTOMDRAW, see on_custom_draw).
    pub fn set_colors(&mut self, colors: &UiColors) {
        self.colors = *colors;
        if self.hwnd.is_invalid() {
            return;
        }
        self.build_images(self.dpi);
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, true);
        }
    }

    pub fn on_custom_draw(&self, draw: &NMTBCUSTOMDRAW) -> LRESULT {
        unsafe {
            match draw.nmcd.dwDrawStage {
                CDDS_PREPAINT => {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(self.hwnd, &mut rc);
                    SetDCBrushColor(draw.nmcd.hdc, self.colors.background);
                    FillRect(draw.nmcd.hdc, &rc, HBRUSH(GetStockObject(DC_BRUSH).0));
                    LRESULT(CDRF_NOTIFYITEMDRAW as isize)
                }
                CDDS_ITEMPREPAINT => {
                    // Hot / checked buttons get a theme-colored plate instead of the light system highlight.
                    let state = draw.nmcd.uItemState;
                    if state.0 & (CDIS_HOT.0 | CDIS_CHECKED.0 | CDIS_SELECTED.0) != 0 {
                        let color = if state.0 & CDIS_SELECTED.0 != 0 {
                            self.colors.border
                        } else {
                            self.colors.hover
                        };
                        SetDCBrushColor(draw.nmcd.hdc, color);
                        FillRect(
                            draw.nmcd.hdc,
                            &draw.nmcd.rc,
                            HBRUSH(GetStockObject(DC_BRUSH).0),
                        );
                    }
                    LRESULT((TBCDRF_NOEDGES | TBCDRF_NOOFFSET | TBCDRF_NOBACKGROUND) as isize)
                }
                _ => LRESULT(CDRF_DODEFAULT as isize),
            }
        }
    }

    pub fn set_checked(&self, command: i32, checked: bool) {
        if !self.hwnd.is_invalid() {
            unsafe {
                SendMessageW(
                    self.hwnd,
                    TB_CHECKBUTTON,
                    Some(WPARAM(command as usize)),
                    Some(makelparam(checked as i32, 0)),
                );
            }
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Height the control wants at the current DPI.
    pub fn height(&self) -> i32 {
        if self.hwnd.is_invalid() {
            return 0;
        }
        let size = unsafe { SendMessageW(self.hwnd, TB_GETBUTTONSIZE, None, None) }.0 as u32;
        ((size >> 16) & 0xFFFF) as i32 + 4
    }
}
