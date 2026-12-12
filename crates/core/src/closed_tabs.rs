//! Recently closed tabs for "Reopen closed tab" (Ctrl+Shift+T, design doc 6.2).
//! Only tabs with a file are kept: an untitled tab's text is discarded when it is closed.

#[derive(Clone, Debug, PartialEq)]
pub struct ClosedTab {
    pub path: String,
    /// Position in the tab bar when it was closed.
    pub index: usize,
    /// Cursor offset and 0-based top line, filled in when the page answers (0 until then).
    pub cursor: i32,
    pub scroll: f64,
    serial: u64,
}

#[derive(Debug, Default)]
pub struct ClosedTabs {
    items: Vec<ClosedTab>,
    next_serial: u64,
}

impl ClosedTabs {
    /// The oldest entries are dropped beyond this.
    pub const LIMIT: usize = 20;

    pub fn new() -> ClosedTabs {
        ClosedTabs::default()
    }

    /// Records a closed tab and returns a handle for `set_position`. An older entry for the same file
    /// (`same` compares paths) is replaced, so reopening never brings a file back twice.
    pub fn push(&mut self, path: &str, index: usize, same: impl Fn(&str, &str) -> bool) -> u64 {
        self.items.retain(|t| !same(&t.path, path));
        if self.items.len() >= Self::LIMIT {
            self.items.remove(0);
        }
        let serial = self.next_serial;
        self.next_serial += 1;
        self.items.push(ClosedTab {
            path: path.to_owned(),
            index,
            cursor: 0,
            scroll: 0.0,
            serial,
        });
        serial
    }

    /// Stores the position the page reported for an entry; ignored when the entry is already gone.
    pub fn set_position(&mut self, serial: u64, cursor: i32, scroll: f64) {
        if let Some(tab) = self.items.iter_mut().find(|t| t.serial == serial) {
            tab.cursor = cursor.max(0);
            tab.scroll = if scroll.is_finite() {
                scroll.max(0.0)
            } else {
                0.0
            };
        }
    }

    /// The most recently closed tab.
    pub fn pop(&mut self) -> Option<ClosedTab> {
        self.items.pop()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
}
