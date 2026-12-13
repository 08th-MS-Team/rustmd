//! The files of the active document's folder in a TreeView (design doc 6.5): the sidebar shows it instead of
//! the outline. Folders are read when they are expanded; the filter box searches the folders below
//! (`rustmd_core::file_tree`). Nothing is read while the outline is shown, and nothing watches the disk: the
//! listing is read again when the window becomes active and when the open documents change.

use std::collections::{HashMap, HashSet};

use rustmd_core::doc_files::{is_listed_name, DirEntryInfo};
use rustmd_core::file_tree::{
    collect_files, filter_files, folder_name, folder_of, is_tree_entry, join, match_label,
    match_tip, relative_to, tree_entries, FileSearch, MAX_FOLDER_SCAN,
};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, HFONT};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::UI::Controls::{
    SetWindowTheme, HTREEITEM, NMHDR, NMTREEVIEWW, NMTVGETINFOTIPW, NM_CLICK, NM_DBLCLK, NM_RETURN,
    TREE_VIEW_ITEM_STATE_FLAGS, TVE_COLLAPSE, TVE_EXPAND, TVGN_CARET, TVGN_CHILD,
    TVGN_FIRSTVISIBLE, TVGN_NEXT, TVHITTESTINFO, TVHT_ONITEM, TVHT_ONITEMRIGHT, TVIF_CHILDREN,
    TVIF_PARAM, TVIF_STATE, TVIF_TEXT, TVINSERTSTRUCTW, TVINSERTSTRUCTW_0, TVIS_BOLD,
    TVIS_EXPANDED, TVITEMEXW_CHILDREN, TVITEMW, TVI_LAST, TVI_ROOT, TVM_DELETEITEM,
    TVM_ENSUREVISIBLE, TVM_EXPAND, TVM_GETITEMSTATE, TVM_GETITEMW, TVM_GETNEXTITEM, TVM_HITTEST,
    TVM_INSERTITEMW, TVM_SELECTITEM, TVM_SETBKCOLOR, TVM_SETEXTENDEDSTYLE, TVM_SETITEMW,
    TVM_SETLINECOLOR, TVM_SETTEXTCOLOR, TVN_GETINFOTIPW, TVN_ITEMEXPANDEDW, TVN_ITEMEXPANDINGW,
    TVS_EX_DOUBLEBUFFER, TVS_FULLROWSELECT, TVS_HASBUTTONS, TVS_INFOTIP, TVS_LINESATROOT,
    TVS_NOHSCROLL, TVS_SHOWSELALWAYS, TVS_TRACKSELECT, WC_TREEVIEWW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetCursorPos, MoveWindow, SendMessageW, ShowWindow, SW_HIDE, SW_SHOWNA,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WM_SETREDRAW, WS_CHILD, WS_CLIPSIBLINGS, WS_TABSTOP,
};

use crate::resource::*;
use crate::strings::{load_string, wide};
use crate::ui_colors::UiColors;

/// Entries of a folder that `keep` accepts (name, is a folder), without the hidden ones (dot files, hidden
/// and system files, desktop.ini, Thumbs.db), unsorted. At most `scan_limit` entries of the folder are looked
/// at, in the order the disk gives them, so the caller sorts and cuts. None when the folder cannot be read.
pub fn read_folder(
    path: &str,
    scan_limit: usize,
    keep: impl Fn(&str, bool) -> bool,
) -> Option<Vec<DirEntryInfo>> {
    use std::os::windows::fs::MetadataExt;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path).ok()?.take(scan_limit).flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // The directory listing carries the attributes: no file is opened here.
        let Ok(meta) = entry.metadata() else { continue };
        let dir = meta.is_dir();
        if !is_listed_name(&name)
            || meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0
            || !keep(&name, dir)
        {
            continue;
        }
        entries.push(DirEntryInfo { name, dir });
    }
    Some(entries)
}

/// Folders and documents of a folder for the tree and the search (all of it up to `MAX_FOLDER_SCAN`).
fn read_tree_folder(path: &str, extensions: &[String]) -> Option<Vec<DirEntryInfo>> {
    read_folder(path, MAX_FOLDER_SCAN, |name, dir| {
        is_tree_entry(name, dir, extensions)
    })
}

/// Absolute path of a '/'-separated path relative to `root`.
fn absolute(root: &str, rel: &str) -> String {
    if rel.is_empty() {
        return root.to_owned();
    }
    let sep = if root.ends_with(['\\', '/']) {
        ""
    } else {
        "\\"
    };
    format!("{root}{sep}{}", rel.replace('/', "\\"))
}

fn key(path: &str) -> String {
    path.to_lowercase()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The document's folder.
    Root,
    Folder,
    File,
    /// A line of text (nothing to open).
    Note,
}

struct Node {
    kind: Kind,
    /// Relative to the root, '/'-separated.
    rel: String,
    /// Folder: its children are in the tree.
    filled: bool,
}

/// A folder as read: what the tree shows and how many entries the limit left out.
#[derive(Clone, PartialEq, Eq)]
struct Listing {
    entries: Vec<DirEntryInfo>,
    more: usize,
}

fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> LRESULT {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))) }
}

fn tree_next(tree: HWND, item: HTREEITEM, flag: u32) -> HTREEITEM {
    HTREEITEM(send(tree, TVM_GETNEXTITEM, flag as usize, item.0).0)
}

#[derive(Default)]
pub struct FileTree {
    tree: HWND,
    /// Folder of the active document; empty when it is untitled or there is none.
    root: String,
    /// Active document (absolute path, empty when untitled).
    active: String,
    /// Open documents, lower case.
    open: HashSet<String>,
    extensions: Vec<String>,
    /// Folders read, by relative path.
    listings: HashMap<String, Listing>,
    /// Expanded folders of the current root, by relative path; kept per root while the window lives.
    expanded: HashSet<String>,
    remembered: HashMap<String, HashSet<String>>,
    nodes: Vec<Node>,
    /// Files in the tree: lower-case relative path -> item.
    file_items: HashMap<String, HTREEITEM>,
    filter: String,
    search: Option<FileSearch>,
    /// The tree is on screen (the sidebar is shown and set to files).
    visible: bool,
    /// The tree no longer matches root / listings / filter; rebuilt when it is shown.
    stale: bool,
    /// Expansions and selections made by code are not user actions.
    updating: bool,
}

impl FileTree {
    pub fn create(&mut self, parent: HWND, instance: HINSTANCE) -> bool {
        unsafe {
            let style = WS_CHILD
                | WS_CLIPSIBLINGS
                | WS_TABSTOP
                | WINDOW_STYLE(
                    TVS_HASBUTTONS
                        | TVS_INFOTIP
                        | TVS_LINESATROOT
                        | TVS_SHOWSELALWAYS
                        | TVS_FULLROWSELECT
                        | TVS_TRACKSELECT
                        | TVS_NOHSCROLL,
                );
            self.tree = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_TREEVIEWW,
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
            )
            .unwrap_or_default();
        }
        if self.tree.is_invalid() {
            return false;
        }
        send(
            self.tree,
            TVM_SETEXTENDEDSTYLE,
            TVS_EX_DOUBLEBUFFER as usize,
            TVS_EX_DOUBLEBUFFER as isize,
        );
        self.stale = true;
        true
    }

    pub fn hwnd(&self) -> HWND {
        self.tree
    }

    pub fn set_font(&self, font: HFONT) {
        send(self.tree, WM_SETFONT, font.0 as usize, 1);
    }

    pub fn set_colors(&self, colors: &UiColors) {
        let c = |c: COLORREF| c.0 as isize;
        send(self.tree, TVM_SETBKCOLOR, 0, c(colors.content));
        send(self.tree, TVM_SETTEXTCOLOR, 0, c(colors.content_text));
        send(self.tree, TVM_SETLINECOLOR, 0, c(colors.border));
        unsafe {
            let _ = SetWindowTheme(
                self.tree,
                if colors.dark {
                    w!("DarkMode_Explorer")
                } else {
                    w!("Explorer")
                },
                PCWSTR::null(),
            );
        }
    }

    pub fn move_to(&self, x: i32, y: i32, width: i32, height: i32) {
        unsafe {
            let _ = MoveWindow(self.tree, x, y, width, height, true);
        }
    }

    /// Shows or hides the tree. A tree that went out of date while hidden is read again and rebuilt first.
    pub fn show(&mut self, visible: bool) {
        let was = self.visible;
        self.visible = visible;
        if visible && !was {
            self.refresh();
        }
        unsafe {
            let _ = ShowWindow(self.tree, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }

    /// Document extensions (lower case, with the dot), from `[General] Extensions`.
    pub fn set_extensions(&mut self, extensions: &[String]) {
        if self.extensions != extensions {
            self.extensions = extensions.to_vec();
            self.listings.clear();
            self.search = None;
            self.update();
        }
    }

    /// The active document and the open ones (absolute paths; untitled documents are empty and left out).
    /// Changing the folder shows the new one; changing the open documents reads the folders again (a document
    /// saved under a new name is a new file).
    pub fn set_documents(&mut self, active: &str, open: &[String]) {
        let open: HashSet<String> = open
            .iter()
            .filter(|p| !p.is_empty())
            .map(|p| key(p))
            .collect();
        if active == self.active && open == self.open {
            return;
        }
        self.active = active.to_owned();
        self.open = open;
        let root = folder_of(active);
        if key(&root) != key(&self.root) {
            if !self.root.is_empty() {
                self.remembered
                    .insert(key(&self.root), std::mem::take(&mut self.expanded));
            }
            self.expanded = self.remembered.remove(&key(&root)).unwrap_or_default();
            self.root = root;
            self.listings.clear();
            self.search = None;
            self.stale = true;
            self.update();
            return;
        }
        // Same folder: read it again (a new file may have been saved there) and mark the open documents.
        self.refresh();
        if !self.stale {
            self.mark_documents();
        }
    }

    /// Reads the shown folders again and rebuilds the tree when anything changed.
    pub fn refresh(&mut self) {
        if !self.visible {
            self.stale = true;
            return;
        }
        let mut changed = self.stale;
        if !self.root.is_empty() {
            if self.filter.is_empty() {
                let mut dirs: Vec<String> = self.expanded.iter().cloned().collect();
                dirs.push(String::new());
                for dir in dirs {
                    let fresh = self.read_listing(&dir);
                    if self.listings.get(&dir) != fresh.as_ref() {
                        changed = true;
                        match fresh {
                            Some(l) => self.listings.insert(dir, l),
                            None => self.listings.remove(&dir),
                        };
                    }
                }
                // Folders read earlier and collapsed since are read again when they are expanded.
                let expanded = &self.expanded;
                self.listings
                    .retain(|dir, _| dir.is_empty() || expanded.contains(dir));
            } else {
                let fresh = self.collect();
                if self.search.as_ref() != Some(&fresh) {
                    self.search = Some(fresh);
                    changed = true;
                }
            }
        }
        if changed {
            self.rebuild();
        }
    }

    pub fn set_filter(&mut self, text: &str) {
        if text == self.filter {
            return;
        }
        let was_empty = self.filter.trim().is_empty();
        self.filter = text.trim().to_owned();
        if self.filter.is_empty() {
            self.search = None;
        } else if was_empty {
            // Read once when the search starts; the next letters only filter what was found.
            self.search = None;
        }
        self.update();
    }

    /// Rebuilds now when shown, or later when it is shown.
    fn update(&mut self) {
        self.stale = true;
        if self.visible {
            self.rebuild();
        }
    }

    fn read_listing(&self, rel: &str) -> Option<Listing> {
        let entries = read_tree_folder(&absolute(&self.root, rel), &self.extensions)?;
        let (entries, more) = tree_entries(entries, &self.extensions);
        Some(Listing { entries, more })
    }

    fn collect(&self) -> FileSearch {
        let root = self.root.clone();
        let extensions = &self.extensions;
        collect_files(
            |rel| read_tree_folder(&absolute(&root, rel), extensions),
            extensions,
        )
    }

    fn insert(&mut self, parent: HTREEITEM, text: &str, node: Node, bold: bool) -> HTREEITEM {
        let mut text = wide(text);
        let has_children = matches!(node.kind, Kind::Root | Kind::Folder);
        let expanded = match node.kind {
            Kind::Root => true,
            Kind::Folder => self.expanded.contains(&node.rel),
            _ => false,
        };
        let mut state = 0;
        if expanded {
            state |= TVIS_EXPANDED.0;
        }
        if bold {
            state |= TVIS_BOLD.0;
        }
        let index = self.nodes.len();
        self.nodes.push(node);
        let insert = TVINSERTSTRUCTW {
            hParent: parent,
            hInsertAfter: TVI_LAST,
            Anonymous: TVINSERTSTRUCTW_0 {
                item: TVITEMW {
                    mask: TVIF_TEXT | TVIF_PARAM | TVIF_STATE | TVIF_CHILDREN,
                    pszText: PWSTR(text.as_mut_ptr()),
                    lParam: LPARAM(index as isize),
                    stateMask: TREE_VIEW_ITEM_STATE_FLAGS(TVIS_EXPANDED.0 | TVIS_BOLD.0),
                    state: TREE_VIEW_ITEM_STATE_FLAGS(state),
                    cChildren: TVITEMEXW_CHILDREN(has_children as i32),
                    ..Default::default()
                },
            },
        };
        HTREEITEM(send(self.tree, TVM_INSERTITEMW, 0, &insert as *const _ as isize).0)
    }

    fn note(&mut self, parent: HTREEITEM, text: &str) {
        self.insert(
            parent,
            text,
            Node {
                kind: Kind::Note,
                rel: String::new(),
                filled: false,
            },
            false,
        );
    }

    /// Inserts the entries of the folder `rel` under `item` (and of its expanded subfolders).
    /// Returns false when the folder cannot be read or is empty.
    fn fill_folder(&mut self, item: HTREEITEM, rel: &str) -> bool {
        if !self.listings.contains_key(rel) {
            match self.read_listing(rel) {
                Some(l) => {
                    self.listings.insert(rel.to_owned(), l);
                }
                None => return false,
            }
        }
        let listing = self.listings[rel].clone();
        for e in &listing.entries {
            let path = join(rel, &e.name);
            if e.dir {
                let expanded = self.expanded.contains(&path);
                let child = self.insert(
                    item,
                    &e.name,
                    Node {
                        kind: Kind::Folder,
                        rel: path.clone(),
                        filled: expanded,
                    },
                    false,
                );
                if expanded && !self.fill_folder(child, &path) {
                    self.set_children(child, false);
                }
            } else {
                let bold = self.open.contains(&key(&absolute(&self.root, &path)));
                let child = self.insert(
                    item,
                    &e.name,
                    Node {
                        kind: Kind::File,
                        rel: path.clone(),
                        filled: false,
                    },
                    bold,
                );
                self.file_items.insert(key(&path), child);
            }
        }
        if listing.more > 0 {
            self.note(
                item,
                &load_string(IDS_FILES_MORE, &[&listing.more.to_string()]),
            );
        }
        !listing.entries.is_empty() || listing.more > 0
    }

    fn set_children(&self, item: HTREEITEM, has: bool) {
        let tv = TVITEMW {
            mask: TVIF_CHILDREN,
            hItem: item,
            cChildren: TVITEMEXW_CHILDREN(has as i32),
            ..Default::default()
        };
        send(self.tree, TVM_SETITEMW, 0, &tv as *const _ as isize);
    }

    fn rebuild(&mut self) {
        self.stale = false;
        self.updating = true;
        // Keep the scroll position across a rebuild of the same folder.
        let top = tree_next(self.tree, HTREEITEM::default(), TVGN_FIRSTVISIBLE);
        let top_rel = self.node_of(top).map(|n| n.rel.clone());
        send(self.tree, WM_SETREDRAW, 0, 0);
        send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, 0); // no selection moves while deleting
        send(self.tree, TVM_DELETEITEM, 0, TVI_ROOT.0);
        self.nodes.clear();
        self.file_items.clear();
        if self.root.is_empty() {
            self.note(TVI_ROOT, &load_string(IDS_FILES_UNTITLED, &[]));
        } else {
            let root_text = folder_name(&self.root).to_owned();
            let root = self.insert(
                TVI_ROOT,
                &root_text,
                Node {
                    kind: Kind::Root,
                    rel: String::new(),
                    filled: true,
                },
                false,
            );
            if self.filter.is_empty() {
                if !self.fill_folder(root, "") && !self.listings.contains_key("") {
                    self.note(root, &load_string(IDS_FILES_UNREADABLE, &[]));
                }
            } else {
                if self.search.is_none() {
                    self.search = Some(self.collect());
                }
                let search = self.search.clone().unwrap_or_default();
                let matches = filter_files(&search.files, &self.filter);
                for &i in &matches {
                    let rel = &search.files[i];
                    let bold = self.open.contains(&key(&absolute(&self.root, rel)));
                    let item = self.insert(
                        root,
                        &match_label(rel),
                        Node {
                            kind: Kind::File,
                            rel: rel.clone(),
                            filled: false,
                        },
                        bold,
                    );
                    self.file_items.insert(key(rel), item);
                }
                if matches.is_empty() {
                    self.note(root, &load_string(IDS_FILES_NO_MATCH, &[]));
                }
                if search.incomplete {
                    self.note(root, &load_string(IDS_FILES_PARTIAL, &[]));
                }
            }
        }
        if let Some(rel) = top_rel {
            if let Some(item) = self.find_item(&rel) {
                send(
                    self.tree,
                    TVM_SELECTITEM,
                    TVGN_FIRSTVISIBLE as usize,
                    item.0,
                );
            }
        }
        send(self.tree, WM_SETREDRAW, 1, 0);
        unsafe {
            let _ = InvalidateRect(Some(self.tree), None, true);
        }
        self.updating = false;
        self.select_active();
    }

    /// Item of a folder or file by relative path (any shown item when there are duplicates).
    fn find_item(&self, rel: &str) -> Option<HTREEITEM> {
        if let Some(&item) = self.file_items.get(&key(rel)) {
            return Some(item);
        }
        // Folders: walk the tree (only expanded parts are in it).
        let mut stack = vec![tree_next(self.tree, HTREEITEM::default(), TVGN_CHILD)];
        while let Some(item) = stack.pop() {
            if item.0 == 0 {
                continue;
            }
            if self.node_of(item).is_some_and(|n| n.rel == rel) {
                return Some(item);
            }
            stack.push(tree_next(self.tree, item, TVGN_NEXT));
            stack.push(tree_next(self.tree, item, TVGN_CHILD));
        }
        None
    }

    /// Bold for the open documents, and the active one selected.
    fn mark_documents(&mut self) {
        let items: Vec<(String, HTREEITEM)> = self
            .file_items
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        for (rel, item) in items {
            let bold = self.open.contains(&key(&absolute(&self.root, &rel)));
            let tv = TVITEMW {
                mask: TVIF_STATE,
                hItem: item,
                stateMask: TVIS_BOLD,
                state: if bold { TVIS_BOLD } else { Default::default() },
                ..Default::default()
            };
            send(self.tree, TVM_SETITEMW, 0, &tv as *const _ as isize);
        }
        self.select_active();
    }

    fn select_active(&mut self) {
        let rel = relative_to(&self.root, &self.active);
        let item = rel
            .and_then(|r| self.file_items.get(&key(&r)).copied())
            .unwrap_or_default();
        self.updating = true;
        send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, item.0);
        if item.0 != 0 {
            send(self.tree, TVM_ENSUREVISIBLE, 0, item.0);
        }
        self.updating = false;
    }

    fn node_index(&self, item: HTREEITEM) -> Option<usize> {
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
        let index = tv.lParam.0 as usize;
        (index < self.nodes.len()).then_some(index)
    }

    fn node_of(&self, item: HTREEITEM) -> Option<&Node> {
        self.node_index(item).map(|i| &self.nodes[i])
    }

    /// Absolute path of a file item.
    fn file_path(&self, item: HTREEITEM) -> Option<String> {
        let node = self.node_of(item)?;
        (node.kind == Kind::File).then(|| absolute(&self.root, &node.rel))
    }

    /// Opening a folder: its entries are read now (and read again if they changed since).
    fn on_expanding(&mut self, item: HTREEITEM, index: usize) {
        let rel = self.nodes[index].rel.clone();
        if self.nodes[index].kind != Kind::Folder {
            return;
        }
        let fresh = self.read_listing(&rel);
        if self.nodes[index].filled && self.listings.get(&rel) == fresh.as_ref() {
            return;
        }
        self.updating = true;
        send(self.tree, WM_SETREDRAW, 0, 0);
        let mut child = tree_next(self.tree, item, TVGN_CHILD);
        while child.0 != 0 {
            let next = tree_next(self.tree, child, TVGN_NEXT);
            send(self.tree, TVM_DELETEITEM, 0, child.0);
            child = next;
        }
        self.file_items
            .retain(|k, _| !k.starts_with(&key(&format!("{rel}/"))));
        match fresh {
            Some(l) => self.listings.insert(rel.clone(), l),
            None => self.listings.remove(&rel),
        };
        self.nodes[index].filled = true;
        let has = self.fill_folder(item, &rel);
        if !has {
            self.set_children(item, false);
        }
        send(self.tree, WM_SETREDRAW, 1, 0);
        self.updating = false;
        self.select_active();
    }

    /// Item under the mouse, unless the click was on the expand button or the indent.
    fn hit_item(&self) -> Option<HTREEITEM> {
        let mut hit = TVHITTESTINFO::default();
        unsafe {
            let _ = GetCursorPos(&mut hit.pt);
            let _ = ScreenToClient(self.tree, &mut hit.pt);
        }
        let item = HTREEITEM(send(self.tree, TVM_HITTEST, 0, &mut hit as *mut _ as isize).0);
        (item.0 != 0 && hit.flags.0 & (TVHT_ONITEM.0 | TVHT_ONITEMRIGHT.0) != 0).then_some(item)
    }

    /// Clicking or pressing Enter: a file is opened (its absolute path is returned), a folder opens or closes.
    fn activate_item(&mut self, item: HTREEITEM) -> Option<String> {
        let kind = self.node_of(item)?.kind;
        match kind {
            Kind::File => self.file_path(item),
            Kind::Folder => {
                // TVM_EXPAND notifies only the first time, so the state is kept here too.
                let index = self.node_index(item)?;
                let rel = self.nodes[index].rel.clone();
                let state = send(
                    self.tree,
                    TVM_GETITEMSTATE,
                    item.0 as usize,
                    TVIS_EXPANDED.0 as isize,
                )
                .0 as u32;
                let expand = state & TVIS_EXPANDED.0 == 0;
                if expand {
                    self.on_expanding(item, index);
                }
                self.updating = true;
                send(
                    self.tree,
                    TVM_EXPAND,
                    (if expand { TVE_EXPAND } else { TVE_COLLAPSE }).0 as usize,
                    item.0,
                );
                self.updating = false;
                if expand {
                    self.expanded.insert(rel);
                } else {
                    self.expanded.remove(&rel);
                }
                None
            }
            _ => None,
        }
    }

    /// # Safety
    /// `header` must point to the NMHDR (or the larger structure its code implies) of a WM_NOTIFY.
    /// Returns the result and the file to open, if any.
    pub unsafe fn on_notify(&mut self, header: *const NMHDR) -> (LRESULT, Option<String>) {
        match (*header).code {
            NM_CLICK => match self.hit_item() {
                Some(item) => (LRESULT(0), self.activate_item(item)),
                None => (LRESULT(0), None),
            },
            NM_DBLCLK => {
                // The first click already opened the file or toggled the folder.
                let handled = self.hit_item().is_some();
                (LRESULT(handled as isize), None)
            }
            NM_RETURN => {
                let item = tree_next(self.tree, HTREEITEM::default(), TVGN_CARET);
                (LRESULT(1), self.activate_item(item))
            }
            TVN_ITEMEXPANDINGW => {
                let info = &*(header as *const NMTREEVIEWW);
                if !self.updating && info.action == TVE_EXPAND {
                    if let Some(index) = self.node_index(info.itemNew.hItem) {
                        self.on_expanding(info.itemNew.hItem, index);
                    }
                }
                (LRESULT(0), None)
            }
            TVN_ITEMEXPANDEDW => {
                let info = &*(header as *const NMTREEVIEWW);
                if !self.updating {
                    if let Some(node) = self.node_of(info.itemNew.hItem) {
                        if node.kind == Kind::Folder {
                            let rel = node.rel.clone();
                            if info.action == TVE_COLLAPSE {
                                self.expanded.remove(&rel);
                            } else if info.action == TVE_EXPAND {
                                self.expanded.insert(rel);
                            }
                        }
                    }
                }
                (LRESULT(0), None)
            }
            TVN_GETINFOTIPW => {
                // A search match shows only its last folder (match_label); the tooltip has the whole path.
                // Other items keep the default (their text when it is cut off).
                let info = &*(header as *const NMTVGETINFOTIPW);
                if !self.filter.is_empty() && !info.pszText.is_null() && info.cchTextMax > 1 {
                    if let Some(node) = self.node_of(info.hItem) {
                        if node.kind == Kind::File {
                            let tip: Vec<u16> = match_tip(&node.rel).encode_utf16().collect();
                            let n = tip.len().min(info.cchTextMax as usize - 1);
                            std::ptr::copy_nonoverlapping(tip.as_ptr(), info.pszText.0, n);
                            *info.pszText.0.add(n) = 0;
                        }
                    }
                }
                (LRESULT(0), None)
            }
            _ => (LRESULT(0), None),
        }
    }

    /// Enter or Down pressed in the filter box (design doc 6.5.1). With `open` and a search showing, returns
    /// the first match to open. Otherwise selects where the keyboard goes on: the first match while searching,
    /// else the selected item or the first entry. The caller then gives the tree the keyboard.
    pub fn enter_from_filter(&mut self, open: bool) -> Option<String> {
        let root = tree_next(self.tree, HTREEITEM::default(), TVGN_CHILD);
        let first = if root.0 != 0 {
            tree_next(self.tree, root, TVGN_CHILD)
        } else {
            root
        };
        let first_file = (first.0 != 0
            && self.node_of(first).is_some_and(|n| n.kind == Kind::File))
        .then_some(first);
        if open && !self.filter.is_empty() {
            if let Some(item) = first_file {
                return self.file_path(item);
            }
        }
        let caret = tree_next(self.tree, HTREEITEM::default(), TVGN_CARET);
        let target = if !self.filter.is_empty() {
            first_file.unwrap_or(root)
        } else if caret.0 != 0 {
            caret
        } else if first.0 != 0 {
            first
        } else {
            root
        };
        if target.0 != 0 {
            self.updating = true;
            send(self.tree, TVM_SELECTITEM, TVGN_CARET as usize, target.0);
            send(self.tree, TVM_ENSUREVISIBLE, 0, target.0);
            self.updating = false;
        }
        None
    }
}
