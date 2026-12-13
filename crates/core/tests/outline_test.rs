use rustmd_core::outline::*;
use serde_json::json;

fn it(level: i32, text: &str, line: i32) -> OutlineItem {
    OutlineItem::new(level, text, line)
}

#[test]
fn parse_outline_skips_malformed_entries() {
    let items = parse_outline(&json!([
        {"level": 1, "text": "A", "line": 0},
        {"level": 7, "text": "bad", "line": 1},
        {"level": 2, "text": 5, "line": 2},
        {"level": 2, "text": "B", "line": 3},
        "junk"
    ]));
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].text, "B");
    assert_eq!(items[1].line, 3);
    assert!(parse_outline(&json!({})).is_empty());
}

#[test]
fn outline_parents_builds_the_tree_from_levels() {
    //  #A  ##B  ###C  ##D  ####E  #F  ###G
    let items = [
        it(1, "A", 0),
        it(2, "B", 1),
        it(3, "C", 2),
        it(2, "D", 3),
        it(4, "E", 4),
        it(1, "F", 5),
        it(3, "G", 6),
    ];
    assert_eq!(outline_parents(&items), vec![-1, 0, 1, 0, 3, -1, 5]);
    // A document starting below level 1.
    assert_eq!(
        outline_parents(&[it(3, "x", 0), it(2, "y", 1), it(3, "z", 2)]),
        vec![-1, -1, 1]
    );
}

#[test]
fn structure_comparison_and_keys() {
    let a = vec![it(1, "A", 0), it(2, "B", 4)];
    let mut b = vec![it(1, "A", 2), it(2, "B", 9)];
    assert!(same_outline_structure(&a, &b));
    b[1].text = "C".into();
    assert!(!same_outline_structure(&a, &b));
    assert!(!same_outline_structure(&a, &[]));

    let keys = outline_keys(&a, &outline_parents(&a));
    assert_eq!(keys[0], "1A");
    assert_eq!(keys[1], "1A\x1f2B");
}

#[test]
fn visible_outline_level_limit_and_filter_keep_ancestors() {
    let items = [
        it(1, "Intro", 0),
        it(2, "Setup", 2),
        it(3, "Windows Notes", 4),
        it(2, "Usage", 6),
        it(1, "API", 8),
        it(3, "notes on api", 10),
    ];
    let parents = outline_parents(&items);
    assert_eq!(
        visible_outline(&items, &parents, "", 6),
        vec![0, 1, 2, 3, 4, 5]
    );
    assert_eq!(visible_outline(&items, &parents, "", 2), vec![0, 1, 3, 4]);
    assert_eq!(
        visible_outline(&items, &parents, "NOTES", 6),
        vec![0, 1, 2, 4, 5]
    );
    assert!(visible_outline(&items, &parents, "notes", 2).is_empty());
    assert_eq!(visible_outline(&items, &parents, "us", 6), vec![0, 3]);
}

#[test]
fn first_outline_match_skips_parents_shown_for_shape() {
    let items = vec![it(1, "Guide", 1), it(2, "Install", 3), it(2, "Usage", 5)];
    let parents = outline_parents(&items);
    let order = visible_outline(&items, &parents, "us", 6);
    assert_eq!(order, vec![0, 2]);
    assert_eq!(first_outline_match(&items, &order, "us"), Some(2));
    assert_eq!(first_outline_match(&items, &order, "US"), Some(2));
    assert_eq!(first_outline_match(&items, &order, ""), None);
    assert_eq!(first_outline_match(&items, &order, "zzz"), None);
}
