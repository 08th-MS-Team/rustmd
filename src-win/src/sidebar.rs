//! Heading outline in a TreeView (design doc 6.5): click jumps, the current heading follows the cursor,
//! expanded / collapsed state survives edits. A text box above the tree filters the headings; the context
//! menu limits the levels shown and expands / collapses everything. The sidebar can show the files of the
//! document's folder instead (`file_tree.rs`); the text box then searches them.
//!
//! The parent forwards WM_NOTIFY from the tree and EN_CHANGE / WM_CTLCOLOREDIT from the filter box here.
//! Where the C++ version called back (jump, level changed), the methods return an `Event` instead.

use std::collections::HashSet;

use rustmd_core::outline::{
    first_outline_match, outline_keys, outline_parents, same_outline_structure, visible_outline,
    OutlineItem,
};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontIndirectW, DeleteObject, GetStockObject, InvalidateRect, ScreenToClient, SetBkColor,
    SetDCBrushColor, SetTextColor, DC_BRUSH, HBRUSH, HDC, HFONT,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Controls::{
    SetWindowTheme, EM_SETCUEBANNER, EM_SETMARGINS, HTREEITEM, NMHDR, NMTREEVIEWW, NM_CLICK,
    NM_RCLICK, NM_RETURN, TVC_BYMOUSE, TVC_UNKNOWN, TVE_COLLAPSE, TVE_EXPAND, TVGN_CARET,
    TVGN_CHILD, TVGN_PARENT, TVHITTESTINFO, TVHT_ONITEM, TVIF_PARAM, TVIF_STATE, TVIF_TEXT,
    TVINSERTSTRUCTW, TVINSERTSTRUCTW_0, TVIS_EXPANDED, TVITEMW, TVI_LAST, TVI_ROOT, TVM_DELETEITEM,
    TVM_ENSUREVISIBLE, TVM_EXPAND, TVM_GETCOUNT, TVM_GETITEMSTATE, TVM_GETITEMW, TVM_GETNEXTITEM,
    TVM_HITTEST, TVM_INSERTITEMW, TVM_SELECTITEM, TVM_SETBKCOLOR, TVM_SETEXTENDEDSTYLE,
    TVM_SETLINECOLOR, TVM_SETTEXTCOLOR, TVN_ITEMEXPANDEDW, TVN_SELCHANGEDW, TVS_EX_DOUBLEBUFFER,
    TVS_FULLROWSELECT, TVS_HASBUTTONS, TVS_LINESATROOT, TVS_NOHSCROLL, TVS_SHOWSELALWAYS,
    TVS_TRACKSELECT, WC_EDITW, WC_TREEVIEWW,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_DOWN, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, GetCursorPos,
    GetParent, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, KillTimer, MoveWindow,
    SendMessageW, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, TrackPopupMenu,
    ES_AUTOHSCROLL, HMENU, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, NONCLIENTMETRICSW,
    SPI_GETNONCLIENTMETRICS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNA,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WM_SETREDRAW, WS_CHILD, WS_CLIPSIBLINGS, WS_TABSTOP,
    WS_VISIBLE,
};

use crate::file_tree::FileTree;
use crate::resource::*;
use crate::strings::{load_string, narrow, wide};
use crate::ui_colors::UiColors;
use crate::util::{makelparam, reentrant, scale};

const FILTER_HEIGHT: i32 = 26; // px at 96 DPI
const GAP: i32 = 4;
const MENU_LEVEL: u32 = 1; // ..6
const MENU_EXPAND: u32 = 10;
const MENU_COLLAPSE: u32 = 11;
const MENU_SWITCH: u32 = 20;
const MENU_REFRESH: u32 = 21;
// Filling a large outline (design doc 6.5): the first slice right away, then one slice per timer tick,
// leaving the rest of each tick to input and painting.
const FIRST_FILL_MS: u64 = 30;
const FILL_SLICE_MS: u64 = 12;
const FILL_INTERVAL_MS: u32 = 10;
// Above this many items the tree control is replaced instead of emptied (see clear_tree).
const REPLACE_TREE_AT: usize = 2000;
const EM_SETSEL: u32 = 0x00B1;
const EC_LEFTMARGIN: u32 = 1;
const EC_RIGHTMARGIN: u32 = 2;

/// What the main window has to do after a notification.
pub enum Event {
    /// Go to the heading on this 0-based source line. `focus`: also hand the keyboard to the document (a click or
    /// Enter); moving through the outline with the arrow keys keeps it in the tree.
    Jump {
        line: i32,
        focus: bool,
    },
    LevelChanged(i32),
    /// Open this file (a click or Enter in the file list).
    Open(String),
    /// The context menu switched between headings (false) and files (true).
    ModeChanged(bool),
}

/// Replaced tree controls (hidden) still being emptied; see clear_tree.
struct Retired {
    tree: HWND,
    /// Document order, deleted from the back.
    handles: Vec<HTREEITEM>,
    deleted: usize,
}

pub struct Sidebar {
    parent: HWND,
    instance: HINSTANCE,
    /// Replaced by a new control when a large outline is rebuilt.
    tree: HWND,
    filter: HWND,
    font: HFONT,
    dpi: u32,
    bounds: RECT,
    colors: UiColors,
    items: Vec<OutlineItem>,
    parents: Vec<i32>,
    /// Null for hidden items.
    handles: Vec<HTREEITEM>,
    keys: Vec<String>,
    /// Headings to show, in document order; [0, filled) are in the tree. Large outlines are filled in on a
    /// timer so the window keeps responding (design doc 6.5).
    order: Vec<i32>,
    filled: usize,
    filling: bool,
    retired: Vec<Retired>,
    collapsed: HashSet<String>,
    filter_text: String,
    max_level: i32,
    current: i32,
    /// Selection changes made by code do not jump.
    updating: bool,
    files: FileTree,
    /// Shows the files instead of the outline.
    files_mode: bool,
    /// Text of the filter box while the files are shown (`filter_text` is the outline's).
    files_filter: String,
    /// The sidebar is on screen.
    shown: bool,
}

impl Default for Sidebar {
    fn default() -> Self {
        Sidebar {
            parent: HWND::default(),
            instance: HINSTANCE::default(),
            tree: HWND::default(),
            filter: HWND::default(),
            font: HFONT::default(),
            dpi: 96,
            bounds: RECT::default(),
            colors: UiColors::default(),
            items: Vec::new(),
            parents: Vec::new(),
            handles: Vec::new(),
            keys: Vec::new(),
            order: Vec::new(),
            filled: 0,
            filling: false,
            retired: Vec::new(),
            collapsed: HashSet::new(),
            filter_text: String::new(),
            max_level: 6,
            current: -1,
            updating: false,
            files: FileTree::default(),
            files_mode: false,
            files_filter: String::new(),
            shown: true,
        }
    }
}

fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> LRESULT {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))) }
}

fn tree_next(tree: HWND, item: HTREEITEM, flag: u32) -> HTREEITEM {
    HTREEITEM(send(tree, TVM_GETNEXTITEM, flag as usize, item.0).0)
}

fn colorref_lparam(c: COLORREF) -> isize {
    c.0 as isize
}

impl Sidebar {
    /// `self` must stay at the same address while the controls exist: it is the id of its timers.
    pub fn create(&mut self, parent: HWND, instance: HINSTANCE) -> bool {
        self.parent = parent;
        self.instance = instance;
        unsafe {
            self.filter = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_EDITW,
                PCWSTR::null(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_CLIPSIBLINGS
                    | WS_TABSTOP
                    | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(instance),
                None,
            )
            .unwrap_or_default();
            self.tree = self.create_tree(true);
            if self.tree.is_invalid()
                || self.filter.is_invalid()
                || !self.files.create(parent, instance)
            {
                return false;
            }
            let cue = wide(&load_string(IDS_OUTLINE_FILTER_CUE, &[]));
            send(self.filter, EM_SETCUEBANNER, 0, cue.as_ptr() as isize);
            self.set_dpi(GetDpiForWindow(parent));
        }
        true
    }

    fn create_tree(&self, visible: bool) -> HWND {
        unsafe {
            let style = WS_CHILD
                | if visible { WS_VISIBLE } else { WINDOW_STYLE(0) }
                | WS_CLIPSIBLINGS
                | WS_TABSTOP
                | WINDOW_STYLE(
                    TVS_HASBUTTONS
                        | TVS_LINESATROOT
                        | TVS_SHOWSELALWAYS
                        | TVS_FULLROWSELECT
                        | TVS_TRACKSELECT
                        | TVS_NOHSCROLL,
                );
            let tree = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_TREEVIEWW,
                PCWSTR::null(),
                style,
                0,
                0,
                0,
                0,
                Some(self.parent),
                None,
                Some(self.instance),
                None,
            )
            .unwrap_or_default();
            if !tree.is_invalid() {
                send(
                    tree,
                    TVM_SETEXTENDEDSTYLE,
                    TVS_EX_DOUBLEBUFFER as usize,
                    TVS_EX_DOUBLEBUFFER as isize,
                );
            }
            tree
        }
    }

    /// The tree (WM_NOTIFY source).
    pub fn hwnd(&self) -> HWND {
        self.tree
    }

    /// True for the trees of the sidebar (WM_NOTIFY sources).
    pub fn owns(&self, hwnd: HWND) -> bool {
        hwnd == self.tree || hwnd == self.files.hwnd()
    }

    /// The filter box (WM_COMMAND / WM_CTLCOLOREDIT source).
    pub fn filter_hwnd(&self) -> HWND {
        self.filter
    }

    pub fn bounds(&self) -> RECT {
        self.bounds
    }

    fn timer_id(&self) -> usize {
        self as *const Sidebar as usize
    }

    /// Font and colors of the tree.
    fn style_tree(&self) {
        unsafe {
            if !self.font.is_invalid() {
                send(self.tree, WM_SETFONT, self.font.0 as usize, 0);
            }
            send(
                self.tree,
                TVM_SETBKCOLOR,
                0,
                colorref_lparam(self.colors.content),
            );
            send(
                self.tree,
                TVM_SETTEXTCOLOR,
                0,
                colorref_lparam(self.colors.content_text),
            );
            send(
                self.tree,
                TVM_SETLINECOLOR,
                0,
                colorref_lparam(self.colors.border),
            );
            // Dark scroll bars and expand buttons (Explorer's own dark variant).
            let _ = SetWindowTheme(
                self.tree,
                if self.colors.dark {
                    w!("DarkMode_Explorer")
                } else {
                    w!("Explorer")
                },
                PCWSTR::null(),
            );
        }
    }

    fn clear_tree(&mut self) {
        // Deleting TreeView items costs about 0.3-0.5 ms each however it is done (DeleteAllItems, one by one from
        // the back, or destroying the control): seconds for 10,000 headings, which blocked switching tabs. A
        // large tree is therefore swapped for a new, empty control at once, and the old one, hidden, is emptied
        // a slice at a time on a timer and then destroyed (on_retire_timer).
        send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, 0); // otherwise each deletion also moves the selection
        let tvi_root = TVI_ROOT.0;
        if (send(self.tree, TVM_GETCOUNT, 0, 0).0 as usize) < REPLACE_TREE_AT {
            send(self.tree, TVM_DELETEITEM, 0, tvi_root);
            return;
        }
        unsafe {
            let old = self.tree;
            let tree = self.create_tree(IsWindowVisible(old).as_bool());
            if tree.is_invalid() {
                send(self.tree, TVM_DELETEITEM, 0, tvi_root);
                return;
            }
            let focused = GetFocus() == old;
            self.tree = tree;
            send(self.tree, WM_SETREDRAW, 0, 0); // like the old one: rebuild() turns it back on
            self.style_tree();
            let _ = SetWindowPos(
                self.tree,
                Some(old),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            ); // same tab order
            self.move_to(self.bounds);
            let _ = ShowWindow(old, SW_HIDE);
            if focused {
                let _ = SetFocus(Some(self.tree));
            }
            self.retired.push(Retired {
                tree: old,
                handles: std::mem::take(&mut self.handles),
                deleted: 0,
            });
            SetTimer(
                Some(self.filter),
                self.timer_id(),
                FILL_INTERVAL_MS,
                Some(on_retire_timer),
            );
        }
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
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
            .is_ok()
            {
                let font = CreateFontIndirectW(&metrics.lfMessageFont);
                if !font.is_invalid() {
                    send(self.filter, WM_SETFONT, font.0 as usize, 1);
                    send(self.tree, WM_SETFONT, font.0 as usize, 1);
                    self.files.set_font(font);
                    if !self.font.is_invalid() {
                        let _ = DeleteObject(self.font.into());
                    }
                    self.font = font;
                }
            }
        }
        let margin = scale(4, dpi);
        send(
            self.filter,
            EM_SETMARGINS,
            (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
            makelparam(margin, margin).0,
        );
        self.move_to(self.bounds);
    }

    pub fn move_to(&mut self, bounds: RECT) {
        self.bounds = bounds;
        let width = bounds.right - bounds.left;
        let filter_height = scale(FILTER_HEIGHT, self.dpi);
        let gap = scale(GAP, self.dpi);
        unsafe {
            let _ = MoveWindow(
                self.filter,
                bounds.left,
                bounds.top,
                width,
                filter_height,
                true,
            );
            let tree_top = bounds.top + filter_height + gap;
            let tree_height = (bounds.bottom - tree_top).max(0);
            let _ = MoveWindow(self.tree, bounds.left, tree_top, width, tree_height, true);
            self.files
                .move_to(bounds.left, tree_top, width, tree_height);
        }
    }

    pub fn show(&mut self, visible: bool) {
        self.shown = visible;
        unsafe {
            let cmd = if visible { SW_SHOWNA } else { SW_HIDE };
            let _ = ShowWindow(self.filter, cmd);
            let _ = ShowWindow(
                self.tree,
                if visible && !self.files_mode {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
        }
        self.files.show(visible && self.files_mode);
    }

    /// Shows the files of the document's folder (true) or the outline (false) in the sidebar. The filter box
    /// keeps a text for each.
    pub fn set_files_mode(&mut self, files: bool) {
        if files == self.files_mode {
            return;
        }
        let focused = unsafe { GetFocus() };
        let had_focus = focused == self.tree || focused == self.files.hwnd();
        self.files_mode = files;
        let (text, cue) = if files {
            (self.files_filter.clone(), IDS_FILES_FILTER_CUE)
        } else {
            (self.filter_text.clone(), IDS_OUTLINE_FILTER_CUE)
        };
        unsafe {
            // EN_CHANGE comes back to on_filter_changed (through the main window), which finds the text
            // unchanged.
            let text = wide(&text);
            reentrant(self);
            let _ = SetWindowTextW(self.filter, PCWSTR(text.as_ptr()));
            let cue = wide(&load_string(cue, &[]));
            send(self.filter, EM_SETCUEBANNER, 0, cue.as_ptr() as isize);
            let _ = InvalidateRect(Some(self.filter), None, true);
        }
        self.show(self.shown);
        if had_focus {
            self.focus_tree();
        }
    }

    /// Enter or Down pressed in the filter box (design doc 6.5, 6.5.1). Enter opens the first matching file or
    /// goes to the first matching heading; otherwise the keyboard moves to the list, at the first match while
    /// filtering. None for other keys, which the box handles; Some(event) when the key was used.
    pub fn on_filter_key(&mut self, vk: u16) -> Option<Option<Event>> {
        if vk != VK_RETURN.0 && vk != VK_DOWN.0 {
            return None;
        }
        let enter = vk == VK_RETURN.0;
        if self.files_mode {
            if let Some(path) = self.files.enter_from_filter(enter) {
                return Some(Some(Event::Open(path)));
            }
        } else if let Some(i) = first_outline_match(&self.items, &self.order, &self.filter_text) {
            if enter {
                return Some(Some(Event::Jump {
                    line: self.items[i].line,
                    focus: true,
                }));
            }
            // Not yet in the tree while a large outline is still being filled: the selection stays.
            let item = self.handles.get(i).copied().unwrap_or_default();
            if item.0 != 0 {
                self.updating = true;
                send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, item.0);
                self.updating = false;
            }
        }
        reentrant(self); // the box and the tree are told of the focus change
        self.focus_tree();
        Some(None)
    }

    /// Gives the keyboard to the tree that is shown.
    pub fn focus_tree(&self) {
        unsafe {
            let _ = SetFocus(Some(if self.files_mode {
                self.files.hwnd()
            } else {
                self.tree
            }));
        }
    }

    /// The active document and the open ones, for the file list (absolute paths, empty for untitled).
    pub fn set_documents(&mut self, active: &str, open: &[String]) {
        self.files.set_documents(active, open);
    }

    /// Document extensions for the file list.
    pub fn set_extensions(&mut self, extensions: &[String]) {
        self.files.set_extensions(extensions);
    }

    /// Reads the folders of the file list again (the window became active).
    pub fn refresh_files(&mut self) {
        self.files.refresh();
    }

    /// Replaces the outline. Rebuilds the tree only when headings were added, removed or renamed.
    pub fn set_items(&mut self, items: Vec<OutlineItem>) {
        if same_outline_structure(&items, &self.items) {
            self.items = items; // only line numbers moved
            return;
        }
        self.items = items;
        self.rebuild();
    }

    pub fn set_max_level(&mut self, level: i32) {
        let level = level.clamp(1, 6);
        if level == self.max_level {
            return;
        }
        self.max_level = level;
        self.rebuild();
    }

    pub fn on_filter_changed(&mut self) {
        let text = unsafe {
            let n = GetWindowTextLengthW(self.filter);
            let mut buffer = vec![0u16; n as usize + 1];
            let got = GetWindowTextW(self.filter, &mut buffer);
            narrow(&buffer[..got.max(0) as usize])
        };
        if self.files_mode {
            if text != self.files_filter {
                self.files_filter = text;
                self.files.set_filter(&self.files_filter);
            }
            return;
        }
        if text == self.filter_text {
            return;
        }
        self.filter_text = text;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.tree), self.timer_id());
        }
        self.filling = false;
        self.updating = true;
        send(self.tree, WM_SETREDRAW, 0, 0);
        self.clear_tree();
        send(self.tree, WM_SETREDRAW, 1, 0);
        self.updating = false;
        self.parents = outline_parents(&self.items);
        self.keys = outline_keys(&self.items, &self.parents);
        self.handles = vec![HTREEITEM::default(); self.items.len()];
        self.order = visible_outline(
            &self.items,
            &self.parents,
            &self.filter_text,
            self.max_level,
        );
        self.filled = 0;
        // The first headings (what fits on screen and more) right away, the rest on a timer.
        if !self.fill(FIRST_FILL_MS) {
            self.filling = true;
            unsafe {
                SetTimer(
                    Some(self.tree),
                    self.timer_id(),
                    FILL_INTERVAL_MS,
                    Some(on_fill_timer),
                );
            }
        }
        self.set_current(self.current);
    }

    /// Inserts the next headings of `order` for at most `budget_ms`; true when all are in.
    fn fill(&mut self, budget_ms: u64) -> bool {
        let deadline = unsafe { GetTickCount64() }.saturating_add(budget_ms);
        self.updating = true;
        send(self.tree, WM_SETREDRAW, 0, 0);
        while self.filled < self.order.len() {
            let i = self.order[self.filled] as usize;
            self.filled += 1;
            let mut text = wide(&self.items[i].text);
            // The nearest shown ancestor (every ancestor of a shown item is shown, so this is the direct parent).
            let parent = self.parents[i];
            let parent_handle = if parent >= 0 && self.handles[parent as usize].0 != 0 {
                self.handles[parent as usize]
            } else {
                TVI_ROOT
            };
            // Everything starts expanded except what the user collapsed; while filtering, all matches are visible.
            // Set at insertion: expanding each item afterwards costs about as much as inserting it.
            let expanded = !self.filter_text.is_empty() || !self.collapsed.contains(&self.keys[i]);
            let insert = TVINSERTSTRUCTW {
                hParent: parent_handle,
                hInsertAfter: TVI_LAST,
                Anonymous: TVINSERTSTRUCTW_0 {
                    item: TVITEMW {
                        mask: TVIF_TEXT | TVIF_PARAM | TVIF_STATE,
                        pszText: PWSTR(text.as_mut_ptr()),
                        lParam: LPARAM(i as isize),
                        stateMask: TVIS_EXPANDED,
                        state: if expanded {
                            TVIS_EXPANDED
                        } else {
                            Default::default()
                        },
                        ..Default::default()
                    },
                },
            };
            self.handles[i] =
                HTREEITEM(send(self.tree, TVM_INSERTITEMW, 0, &insert as *const _ as isize).0);
            if self.filled & 0x1F == 0 && unsafe { GetTickCount64() } >= deadline {
                break;
            }
        }
        send(self.tree, WM_SETREDRAW, 1, 0);
        unsafe {
            let _ = InvalidateRect(Some(self.tree), None, true);
        }
        self.updating = false;
        self.filled >= self.order.len()
    }

    fn finish_fill(&mut self) {
        if !self.filling {
            return;
        }
        unsafe {
            let _ = KillTimer(Some(self.tree), self.timer_id());
        }
        self.filling = false;
        self.fill(u64::MAX);
        self.set_current(self.current);
    }

    /// Highlights the heading at `index` (-1 = none) without jumping.
    pub fn set_current(&mut self, index: i32) {
        self.current = index;
        self.updating = true;
        let mut index = index;
        // A hidden heading is represented by its nearest shown ancestor.
        while index >= 0
            && (index as usize) < self.handles.len()
            && self.handles[index as usize].0 == 0
        {
            index = if (index as usize) < self.parents.len() {
                self.parents[index as usize]
            } else {
                -1
            };
        }
        if index >= 0 && (index as usize) < self.handles.len() {
            // Selecting a node inside a collapsed branch would expand it; select the visible ancestor instead.
            let mut item = self.handles[index as usize];
            let mut parent = tree_next(self.tree, item, TVGN_PARENT);
            while parent.0 != 0 {
                let state = send(
                    self.tree,
                    TVM_GETITEMSTATE,
                    parent.0 as usize,
                    TVIS_EXPANDED.0 as isize,
                )
                .0 as u32;
                if state & TVIS_EXPANDED.0 == 0 {
                    item = parent;
                }
                parent = tree_next(self.tree, parent, TVGN_PARENT);
            }
            send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, item.0);
            send(self.tree, TVM_ENSUREVISIBLE, 0, item.0);
        } else {
            send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, 0);
        }
        self.updating = false;
    }

    fn expand_all(&mut self, expand: bool) {
        self.finish_fill(); // every heading must be in the tree to record its state
        self.updating = true;
        send(self.tree, WM_SETREDRAW, 0, 0);
        for i in 0..self.handles.len() {
            let handle = self.handles[i];
            if handle.0 == 0 {
                continue;
            }
            send(
                self.tree,
                TVM_EXPAND,
                (if expand { TVE_EXPAND } else { TVE_COLLAPSE }).0 as usize,
                handle.0,
            );
            if expand {
                self.collapsed.remove(&self.keys[i]);
            } else if tree_next(self.tree, handle, TVGN_CHILD).0 != 0 {
                self.collapsed.insert(self.keys[i].clone());
            }
        }
        send(self.tree, WM_SETREDRAW, 1, 0);
        unsafe {
            let _ = InvalidateRect(Some(self.tree), None, true);
        }
        self.updating = false;
        self.set_current(self.current);
    }

    fn show_menu(&mut self) -> Option<Event> {
        let command = unsafe {
            let menu = CreatePopupMenu().ok()?;
            if self.files_mode {
                let text = wide(&load_string(IDS_SIDEBAR_SHOW_OUTLINE, &[]));
                let _ = AppendMenuW(menu, MF_STRING, MENU_SWITCH as usize, PCWSTR(text.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let text = wide(&load_string(IDS_FILES_REFRESH, &[]));
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    MENU_REFRESH as usize,
                    PCWSTR(text.as_ptr()),
                );
            } else {
                let text = wide(&load_string(IDS_SIDEBAR_SHOW_FILES, &[]));
                let _ = AppendMenuW(menu, MF_STRING, MENU_SWITCH as usize, PCWSTR(text.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                self.append_outline_items(menu)?;
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let owner = GetParent(self.tree).unwrap_or_default();
            reentrant(self); // the menu loop runs the fill timers
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                None,
                owner,
                None,
            )
            .0 as u32;
            let _ = DestroyMenu(menu); // destroys the submenu too
            command
        };
        if command == MENU_SWITCH {
            let files = !self.files_mode;
            self.set_files_mode(files);
            return Some(Event::ModeChanged(files));
        }
        if command == MENU_REFRESH {
            self.files.refresh();
            return None;
        }
        if (MENU_LEVEL..MENU_LEVEL + 6).contains(&command) {
            self.set_max_level((command - MENU_LEVEL) as i32 + 1);
            return Some(Event::LevelChanged(self.max_level));
        }
        if command == MENU_EXPAND || command == MENU_COLLAPSE {
            self.expand_all(command == MENU_EXPAND);
        }
        None
    }

    /// Heading levels and expand / collapse all.
    unsafe fn append_outline_items(&self, menu: HMENU) -> Option<()> {
        unsafe {
            let levels = CreatePopupMenu().ok()?;
            for level in 1..=6u32 {
                let flags = if level as i32 == self.max_level {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                let text = wide(&load_string(IDS_OUTLINE_LEVEL, &[&level.to_string()]));
                let _ = AppendMenuW(
                    levels,
                    flags,
                    (MENU_LEVEL + level - 1) as usize,
                    PCWSTR(text.as_ptr()),
                );
            }
            let text = wide(&load_string(IDS_OUTLINE_LEVELS, &[]));
            let _ = AppendMenuW(menu, MF_POPUP, levels.0 as usize, PCWSTR(text.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let text = wide(&load_string(IDS_OUTLINE_EXPAND_ALL, &[]));
            let _ = AppendMenuW(menu, MF_STRING, MENU_EXPAND as usize, PCWSTR(text.as_ptr()));
            let text = wide(&load_string(IDS_OUTLINE_COLLAPSE_ALL, &[]));
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                MENU_COLLAPSE as usize,
                PCWSTR(text.as_ptr()),
            );
        }
        Some(())
    }

    pub fn set_colors(&mut self, colors: &UiColors) {
        self.colors = *colors;
        self.style_tree();
        self.files.set_colors(colors);
        unsafe {
            let _ = SetWindowTheme(
                self.filter,
                if colors.dark {
                    w!("DarkMode_CFD")
                } else {
                    PCWSTR::null()
                },
                PCWSTR::null(),
            );
            let _ = InvalidateRect(Some(self.filter), None, true);
        }
    }

    pub fn on_ctl_color(&self, dc: HDC) -> HBRUSH {
        unsafe {
            SetTextColor(dc, self.colors.content_text);
            SetBkColor(dc, self.colors.content);
            SetDCBrushColor(dc, self.colors.content);
            HBRUSH(GetStockObject(DC_BRUSH).0)
        }
    }

    /// Source line of a tree item (None for no item or one without a heading).
    unsafe fn item_line(&self, item: HTREEITEM) -> Option<i32> {
        if item.0 == 0 {
            return None;
        }
        let mut tv = TVITEMW {
            mask: TVIF_PARAM,
            hItem: item,
            ..Default::default()
        };
        if send(self.tree, TVM_GETITEMW, 0, &mut tv as *mut _ as isize).0 == 0 {
            return None;
        }
        self.items.get(tv.lParam.0 as usize).map(|it| it.line)
    }

    /// # Safety
    /// `header` must point to the NMHDR (or the larger structure its code implies) of a WM_NOTIFY.
    pub unsafe fn on_notify(&mut self, header: *const NMHDR) -> (LRESULT, Option<Event>) {
        let code = (*header).code;
        if (*header).hwndFrom == self.files.hwnd() {
            if code == NM_RCLICK {
                let event = self.show_menu();
                return (LRESULT(1), event);
            }
            let (result, open) = self.files.on_notify(header);
            return (result, open.map(Event::Open));
        }
        match code {
            TVN_SELCHANGEDW => {
                let info = &*(header as *const NMTREEVIEWW);
                // Keyboard and mouse selection jump; code-driven selection does not.
                if !self.updating && info.action != TVC_UNKNOWN && info.itemNew.hItem.0 != 0 {
                    let index = info.itemNew.lParam.0 as usize;
                    if let Some(item) = self.items.get(index) {
                        let focus = info.action == TVC_BYMOUSE;
                        return (
                            LRESULT(0),
                            Some(Event::Jump {
                                line: item.line,
                                focus,
                            }),
                        );
                    }
                }
                (LRESULT(0), None)
            }
            NM_CLICK => {
                // Clicking the already selected heading jumps again.
                let mut hit = TVHITTESTINFO::default();
                let _ = GetCursorPos(&mut hit.pt);
                let _ = ScreenToClient(self.tree, &mut hit.pt);
                let item =
                    HTREEITEM(send(self.tree, TVM_HITTEST, 0, &mut hit as *mut _ as isize).0);
                if item.0 != 0
                    && hit.flags.0 & TVHT_ONITEM.0 != 0
                    && item == tree_next(self.tree, HTREEITEM::default(), TVGN_CARET)
                {
                    if let Some(line) = self.item_line(item) {
                        return (LRESULT(0), Some(Event::Jump { line, focus: true }));
                    }
                }
                (LRESULT(0), None)
            }
            NM_RETURN => {
                // Enter on the selected heading: go there and continue in the document.
                let item = tree_next(self.tree, HTREEITEM::default(), TVGN_CARET);
                match self.item_line(item) {
                    Some(line) => (LRESULT(1), Some(Event::Jump { line, focus: true })),
                    None => (LRESULT(0), None),
                }
            }
            NM_RCLICK => {
                let event = self.show_menu();
                (LRESULT(1), event) // handled: no WM_CONTEXTMENU
            }
            TVN_ITEMEXPANDEDW => {
                if self.updating || !self.filter_text.is_empty() {
                    return (LRESULT(0), None); // states made while filtering are not remembered
                }
                let info = &*(header as *const NMTREEVIEWW);
                let index = info.itemNew.lParam.0 as usize;
                if index >= self.keys.len() {
                    return (LRESULT(0), None);
                }
                if info.action == TVE_COLLAPSE {
                    self.collapsed.insert(self.keys[index].clone());
                } else if info.action == TVE_EXPAND {
                    self.collapsed.remove(&self.keys[index]);
                }
                (LRESULT(0), None)
            }
            _ => (LRESULT(0), None),
        }
    }

    /// Selects the whole filter text (used after focusing it).
    #[allow(dead_code)]
    pub fn select_filter_text(&self) {
        send(self.filter, EM_SETSEL, 0, -1);
    }
}

impl Drop for Sidebar {
    fn drop(&mut self) {
        unsafe {
            for r in self.retired.drain(..) {
                let _ = DestroyWindow(r.tree);
            }
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
        }
    }
}

unsafe extern "system" fn on_retire_timer(hwnd: HWND, _: u32, id: usize, _: u32) {
    let this = &mut *(id as *mut Sidebar);
    if hwnd != this.filter {
        return;
    }
    let deadline = GetTickCount64() + FILL_SLICE_MS;
    while !this.retired.is_empty() && GetTickCount64() < deadline {
        let r = &mut this.retired[0];
        // From the last item: what follows a deleted item is what the TreeView has to renumber.
        let mut n = 0;
        while r.deleted < r.handles.len() && n < 16 {
            let item = r.handles[r.handles.len() - 1 - r.deleted];
            r.deleted += 1;
            if item.0 != 0 {
                send(r.tree, TVM_DELETEITEM, 0, item.0);
            }
            n += 1;
        }
        if r.deleted >= r.handles.len() {
            let _ = DestroyWindow(r.tree);
            this.retired.remove(0);
        }
    }
    if this.retired.is_empty() {
        let _ = KillTimer(Some(hwnd), id);
    }
}

unsafe extern "system" fn on_fill_timer(hwnd: HWND, _: u32, id: usize, _: u32) {
    let this = &mut *(id as *mut Sidebar);
    if !this.filling || hwnd != this.tree {
        return;
    }
    if this.fill(FILL_SLICE_MS) {
        let _ = KillTimer(Some(hwnd), id);
        this.filling = false;
        // The current heading may have been one of those not yet in the tree.
        this.set_current(this.current);
    }
}
