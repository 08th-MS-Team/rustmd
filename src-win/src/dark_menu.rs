//! Dark menu bar and popup menus.
//! Windows has no documented way to color the menu bar. This uses the undocumented UAH messages
//! (menu bar painting) and uxtheme's SetPreferredAppMode (popup menus), as Notepad++ and others do.
//! Every piece degrades to the system look when the API is unavailable.

use std::sync::OnceLock;

use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DrawTextW, FillRect, GetStockObject, GetWindowDC, MapWindowPoints, OffsetRect, ReleaseDC,
    SetBkMode, SetDCBrushColor, SetTextColor, DC_BRUSH, DT_CENTER, DT_HIDEPREFIX, DT_SINGLELINE,
    DT_VCENTER, HBRUSH, HDC, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetClientRect, GetForegroundWindow, GetMenuBarInfo, GetMenuItemInfoW,
    GetWindowRect, HMENU, MENUBARINFO, MENUITEMINFOW, MIIM_STRING, OBJID_MENU, WM_NCACTIVATE,
    WM_NCPAINT,
};

use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_HOTLIGHT, ODS_INACTIVE, ODS_NOACCEL, ODS_SELECTED,
};

use crate::ui_colors::UiColors;

// Undocumented menu bar messages and structures (stable since Windows Vista).
const WM_UAHDRAWMENU: u32 = 0x0091;
const WM_UAHDRAWMENUITEM: u32 = 0x0092;

#[repr(C)]
struct UahMenu {
    hmenu: HMENU,
    hdc: HDC,
    flags: u32,
}

/// UAHMENUITEMMETRICS is a union of 2 or 4 size pairs: 32 bytes.
#[repr(C)]
struct UahMenuItemMetrics {
    sizes: [u32; 8],
}

#[repr(C)]
struct UahMenuPopupMetrics {
    rgcx: [u32; 4],
    /// fUpdateMaxWidths : 2 (a bit field in a DWORD).
    flags: u32,
}

#[repr(C)]
struct UahMenuItem {
    position: i32,
    metrics: UahMenuItemMetrics,
    popup: UahMenuPopupMetrics,
}

#[repr(C)]
struct UahDrawMenuItem {
    dis: DRAWITEMSTRUCT,
    um: UahMenu,
    umi: UahMenuItem,
}

#[repr(i32)]
#[allow(dead_code)]
enum PreferredAppMode {
    Default = 0,
    AllowDark = 1,
    ForceDark = 2,
    ForceLight = 3,
}
type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
type FlushMenuThemesFn = unsafe extern "system" fn();
type RtlGetVersionFn = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;

fn windows_build() -> u32 {
    unsafe {
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else {
            return 0;
        };
        let Some(f) = GetProcAddress(ntdll, s!("RtlGetVersion")) else {
            return 0;
        };
        let f: RtlGetVersionFn = std::mem::transmute(f);
        let mut info = OSVERSIONINFOW {
            dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        if f(&mut info) == 0 {
            info.dwBuildNumber
        } else {
            0
        }
    }
}

fn fill(dc: HDC, rc: &RECT, color: windows::Win32::Foundation::COLORREF) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, rc, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

/// Menu bar rectangle in window coordinates.
fn menu_bar_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut info = MENUBARINFO {
            cbSize: std::mem::size_of::<MENUBARINFO>() as u32,
            ..Default::default()
        };
        GetMenuBarInfo(hwnd, OBJID_MENU, 0, &mut info).ok()?;
        let mut window = RECT::default();
        let _ = GetWindowRect(hwnd, &mut window);
        let mut out = info.rcBar;
        let _ = OffsetRect(&mut out, -window.left, -window.top);
        Some(out)
    }
}

/// The system draws a light 1px line between the menu bar and the client area; paint over it.
fn paint_menu_bar_bottom_line(hwnd: HWND, colors: &UiColors) {
    unsafe {
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let points = std::slice::from_raw_parts_mut(
            &mut client as *mut RECT as *mut windows::Win32::Foundation::POINT,
            2,
        );
        MapWindowPoints(Some(hwnd), None, points);
        let mut window = RECT::default();
        let _ = GetWindowRect(hwnd, &mut window);
        let _ = OffsetRect(&mut client, -window.left, -window.top);
        let mut line = client;
        line.bottom = line.top;
        line.top = line.bottom - 1;
        let dc = GetWindowDC(Some(hwnd));
        if dc.is_invalid() {
            return;
        }
        fill(dc, &line, colors.background);
        ReleaseDC(Some(hwnd), dc);
    }
}

fn draw_item(hwnd: HWND, item: &UahDrawMenuItem, colors: &UiColors) {
    unsafe {
        let mut text = [0u16; 256];
        let mut info = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_STRING,
            dwTypeData: windows::core::PWSTR(text.as_mut_ptr()),
            cch: (text.len() - 1) as u32,
            ..Default::default()
        };
        let _ = GetMenuItemInfoW(item.um.hmenu, item.umi.position as u32, true, &mut info);

        let state = item.dis.itemState;
        let mut back = colors.background;
        if state.0 & (ODS_HOTLIGHT.0 | ODS_SELECTED.0) != 0 {
            back = colors.hover;
        }
        let mut fore = colors.text;
        if state.0 & (ODS_INACTIVE.0 | ODS_GRAYED.0 | ODS_DISABLED.0) != 0 {
            fore = colors.muted;
        }
        if GetForegroundWindow() != hwnd && state.0 & (ODS_HOTLIGHT.0 | ODS_SELECTED.0) == 0 {
            fore = colors.muted;
        }

        let mut rc = item.dis.rcItem;
        fill(item.um.hdc, &rc, back);
        SetBkMode(item.um.hdc, TRANSPARENT);
        SetTextColor(item.um.hdc, fore);
        let mut format = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
        if state.0 & ODS_NOACCEL.0 != 0 {
            format |= DT_HIDEPREFIX;
        }
        let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        DrawTextW(item.um.hdc, &mut text[..len], &mut rc, format);
    }
}

struct AppModeFns {
    set_mode: Option<SetPreferredAppModeFn>,
    flush: Option<FlushMenuThemesFn>,
}

/// Switches popup menus (all menus of the process) between dark and light. Windows 10 1903 or later.
pub fn set_dark_popup_menus(dark: bool) {
    static FNS: OnceLock<AppModeFns> = OnceLock::new();
    let fns = FNS.get_or_init(|| unsafe {
        let none = AppModeFns {
            set_mode: None,
            flush: None,
        };
        // Ordinal 135 is SetPreferredAppMode from 1903 (build 18362); before that it had another meaning.
        if windows_build() < 18362 {
            return none;
        }
        let Ok(uxtheme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return none;
        };
        AppModeFns {
            set_mode: GetProcAddress(uxtheme, PCSTR(135 as *const u8))
                .map(|f| std::mem::transmute(f)),
            flush: GetProcAddress(uxtheme, PCSTR(136 as *const u8)).map(|f| std::mem::transmute(f)),
        }
    });
    let Some(set_mode) = fns.set_mode else { return };
    unsafe {
        set_mode(if dark {
            PreferredAppMode::ForceDark as i32
        } else {
            PreferredAppMode::ForceLight as i32
        });
        if let Some(flush) = fns.flush {
            flush();
        }
    }
}

/// Handles the menu bar painting messages for `hwnd`. Returns the result when the message was handled.
/// Call it first from the window procedure; it does nothing unless `colors.dark` is set.
pub fn handle_dark_menu_bar(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    colors: &UiColors,
) -> Option<LRESULT> {
    if !colors.dark {
        return None;
    }
    unsafe {
        match message {
            WM_UAHDRAWMENU => {
                let menu = lparam.0 as *const UahMenu;
                if !menu.is_null() {
                    if let Some(bar) = menu_bar_rect(hwnd) {
                        fill((*menu).hdc, &bar, colors.background);
                    }
                }
                Some(LRESULT(1))
            }
            WM_UAHDRAWMENUITEM => {
                let item = lparam.0 as *const UahDrawMenuItem;
                if !item.is_null() {
                    draw_item(hwnd, &*item, colors);
                }
                Some(LRESULT(1))
            }
            WM_NCPAINT | WM_NCACTIVATE => {
                let result = DefWindowProcW(hwnd, message, wparam, lparam);
                paint_menu_bar_bottom_line(hwnd, colors);
                Some(result)
            }
            _ => None,
        }
    }
}
