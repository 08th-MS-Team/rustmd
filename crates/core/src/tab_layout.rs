//! Where the tabs are in the tab strip, and how far it is scrolled (design doc 6.2). Pixels of the window.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabLayout {
    /// Number of tabs.
    pub count: i32,
    /// Width of the whole strip.
    pub width: i32,
    /// Widest and narrowest a tab gets.
    pub max_tab: i32,
    pub min_tab: i32,
    /// Width of the scroll buttons (both together), shown at the right end when the tabs do not fit.
    pub buttons: i32,
}

impl TabLayout {
    /// The tabs do not fit even at their narrowest: the strip scrolls.
    pub fn overflows(&self) -> bool {
        self.count > 0 && self.count * self.min_tab > self.width
    }

    pub fn tab_width(&self) -> i32 {
        if self.count <= 0 {
            return 0;
        }
        (self.width / self.count).clamp(self.min_tab, self.max_tab)
    }

    /// Width of the part that shows tabs.
    pub fn view_width(&self) -> i32 {
        if self.overflows() {
            (self.width - self.buttons).max(0)
        } else {
            self.width
        }
    }

    pub fn max_scroll(&self) -> i32 {
        (self.count * self.tab_width() - self.view_width()).max(0)
    }

    pub fn clamp_scroll(&self, scroll: i32) -> i32 {
        scroll.clamp(0, self.max_scroll())
    }

    /// Left edge of a tab in the window.
    pub fn left(&self, index: i32, scroll: i32) -> i32 {
        index * self.tab_width() - scroll
    }

    /// The tab at `x`, or None (empty area, scroll buttons).
    pub fn index_at(&self, x: i32, scroll: i32) -> Option<i32> {
        if self.count <= 0 || x < 0 || x >= self.view_width() {
            return None;
        }
        let index = (x + scroll) / self.tab_width().max(1);
        (index < self.count).then_some(index)
    }

    /// The scroll position nearest to `scroll` that shows the whole tab.
    pub fn show(&self, index: i32, scroll: i32) -> i32 {
        let left = index * self.tab_width();
        let right = left + self.tab_width();
        // A strip narrower than one tab shows its beginning.
        self.clamp_scroll(scroll.max(right - self.view_width()).min(left))
    }
}
