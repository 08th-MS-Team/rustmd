use rustmd_core::closed_tabs::ClosedTabs;

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

#[test]
fn pops_most_recent_first() {
    let mut tabs = ClosedTabs::new();
    assert!(tabs.pop().is_none());
    tabs.push("C:\\a.md", 0, same);
    tabs.push("C:\\b.md", 2, same);
    let b = tabs.pop().unwrap();
    assert_eq!((b.path.as_str(), b.index), ("C:\\b.md", 2));
    assert_eq!(tabs.pop().unwrap().path, "C:\\a.md");
    assert!(tabs.is_empty());
}

#[test]
fn same_file_is_kept_once() {
    let mut tabs = ClosedTabs::new();
    tabs.push("C:\\a.md", 0, same);
    tabs.push("C:\\b.md", 1, same);
    tabs.push("c:\\A.MD", 3, same);
    assert_eq!(tabs.len(), 2);
    let a = tabs.pop().unwrap();
    assert_eq!((a.path.as_str(), a.index), ("c:\\A.MD", 3));
    assert_eq!(tabs.pop().unwrap().path, "C:\\b.md");
}

#[test]
fn keeps_the_newest_up_to_the_limit() {
    let mut tabs = ClosedTabs::new();
    for i in 0..ClosedTabs::LIMIT + 5 {
        tabs.push(&format!("C:\\{i}.md"), i, same);
    }
    assert_eq!(tabs.len(), ClosedTabs::LIMIT);
    assert_eq!(
        tabs.pop().unwrap().path,
        format!("C:\\{}.md", ClosedTabs::LIMIT + 4)
    );
    let mut last = None;
    while let Some(t) = tabs.pop() {
        last = Some(t.path);
    }
    assert_eq!(last.unwrap(), "C:\\5.md");
}

#[test]
fn position_arrives_later() {
    let mut tabs = ClosedTabs::new();
    let a = tabs.push("C:\\a.md", 0, same);
    let b = tabs.push("C:\\b.md", 1, same);
    tabs.set_position(a, 120, 33.5);
    tabs.set_position(b, -4, f64::NAN);
    tabs.set_position(999, 1, 1.0); // unknown handle: ignored
    let got_b = tabs.pop().unwrap();
    assert_eq!((got_b.cursor, got_b.scroll), (0, 0.0));
    let got_a = tabs.pop().unwrap();
    assert_eq!((got_a.cursor, got_a.scroll), (120, 33.5));
    // An answer for an entry that was already reopened changes nothing.
    tabs.set_position(a, 5, 5.0);
    assert!(tabs.is_empty());
}
