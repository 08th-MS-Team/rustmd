//! Colors of the native UI parts, derived from the active theme.

use mdview_core::theme::Theme;
use windows::Win32::Foundation::COLORREF;

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

pub fn r_value(c: COLORREF) -> u8 {
    (c.0 & 0xFF) as u8
}
pub fn g_value(c: COLORREF) -> u8 {
    ((c.0 >> 8) & 0xFF) as u8
}
pub fn b_value(c: COLORREF) -> u8 {
    ((c.0 >> 16) & 0xFF) as u8
}

#[derive(Clone, Copy, Debug)]
pub struct UiColors {
    pub dark: bool,
    /// Toolbar, tab strip, status bar.
    pub background: COLORREF,
    pub text: COLORREF,
    pub muted: COLORREF,
    pub border: COLORREF,
    pub hover: COLORREF,
    /// Active tab = editor background.
    pub selected: COLORREF,
    pub accent: COLORREF,
    /// Sidebar / WebView background.
    pub content: COLORREF,
    pub content_text: COLORREF,
}

impl Default for UiColors {
    fn default() -> Self {
        UiColors {
            dark: false,
            background: rgb(243, 243, 243),
            text: rgb(31, 35, 40),
            muted: rgb(101, 109, 118),
            border: rgb(208, 215, 222),
            hover: rgb(229, 229, 229),
            selected: rgb(255, 255, 255),
            accent: rgb(0, 120, 212),
            content: rgb(255, 255, 255),
            content_text: rgb(31, 35, 40),
        }
    }
}

fn to_colorref(rgb_value: u32) -> COLORREF {
    rgb(
        (rgb_value >> 16) as u8,
        (rgb_value >> 8) as u8,
        rgb_value as u8,
    )
}

/// Linear mix: weight 0 = a, 1 = b.
pub fn mix_color(a: COLORREF, b: COLORREF, weight: f64) -> COLORREF {
    let mix = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * weight + 0.5) as u8;
    rgb(
        mix(r_value(a), r_value(b)),
        mix(g_value(a), g_value(b)),
        mix(b_value(a), b_value(b)),
    )
}

impl UiColors {
    pub fn from_theme(theme: &Theme) -> UiColors {
        let background = to_colorref(theme.color("UiBackground"));
        let text = to_colorref(theme.color("UiForeground"));
        UiColors {
            dark: theme.dark,
            background,
            text,
            muted: mix_color(background, text, 0.6),
            border: mix_color(background, text, 0.18),
            hover: mix_color(background, text, 0.08),
            selected: to_colorref(theme.color("EditorBackground")),
            accent: to_colorref(theme.color("Accent")),
            content: to_colorref(theme.color("EditorBackground")),
            content_text: to_colorref(theme.color("EditorForeground")),
        }
    }
}
