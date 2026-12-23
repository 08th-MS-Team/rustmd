use rustmd_core::tab_layout::TabLayout;

fn layout(count: i32, width: i32) -> TabLayout {
    TabLayout {
        count,
        width,
        max_tab: 200,
        min_tab: 90,
        buttons: 40,
    }
}

#[test]
fn tabs_share_the_width_until_they_are_too_narrow() {
    assert_eq!(layout(0, 1000).tab_width(), 0);
    assert_eq!(layout(2, 1000).tab_width(), 200);
    assert_eq!(layout(10, 1000).tab_width(), 100);
    assert!(!layout(11, 1000).overflows());
    assert_eq!(layout(11, 1000).max_scroll(), 0);
    let many = layout(30, 1000);
    assert!(many.overflows());
    assert_eq!(many.tab_width(), 90);
    assert_eq!(many.view_width(), 960);
    assert_eq!(many.max_scroll(), 30 * 90 - 960);
}

/// どのタブも、スクロールすれば全体が見えて、その場所をクリックできる
#[test]
fn every_tab_can_be_reached() {
    for l in [layout(30, 1000), layout(11, 1000), layout(5, 130)] {
        let mut scroll = 0;
        for index in (0..l.count).chain((0..l.count).rev()) {
            scroll = l.show(index, scroll);
            assert_eq!(l.clamp_scroll(scroll), scroll);
            let left = l.left(index, scroll);
            assert!(left >= 0 && left + l.tab_width() <= l.view_width().max(l.tab_width()));
            assert_eq!(l.index_at(left, scroll), Some(index));
        }
    }
}

#[test]
fn show_moves_no_more_than_needed() {
    let l = layout(30, 1000);
    assert_eq!(l.show(3, 0), 0);
    assert_eq!(l.show(3, 100), 100);
    assert_eq!(l.show(0, 100), 0);
    assert_eq!(l.show(11, 0), 12 * 90 - 960);
}

#[test]
fn outside_the_tabs() {
    let l = layout(30, 1000);
    assert_eq!(l.index_at(-1, 0), None);
    assert_eq!(l.index_at(960, 0), None); // the scroll buttons
    assert_eq!(layout(2, 1000).index_at(400, 0), None);
    assert_eq!(layout(0, 1000).index_at(0, 0), None);
    // The window got wider: no gap stays at the right end.
    assert_eq!(layout(30, 2700).clamp_scroll(500), 0);
    assert_eq!(layout(0, 0).clamp_scroll(500), 0);
}
