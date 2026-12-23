use rustmd_core::session::*;

#[test]
fn session_round_trip() {
    let s = Session {
        tabs: vec![
            SessionTab {
                path: "C:\\docs\\a.md".into(),
                text: None,
                cursor: 12,
                scroll: 3.5,
                missed: 2,
            },
            SessionTab {
                path: String::new(),
                text: Some("# 無題\n本文".into()),
                cursor: 4,
                scroll: 0.0,
                missed: 0,
            },
        ],
        active: 1,
    };
    let r = parse_session(&serialize_session(&s)).unwrap();
    assert_eq!(r.tabs.len(), 2);
    assert_eq!(r.tabs[0].path, "C:\\docs\\a.md");
    assert!(r.tabs[0].text.is_none());
    assert_eq!(r.tabs[0].cursor, 12);
    assert_eq!(r.tabs[0].scroll, 3.5);
    assert_eq!((r.tabs[0].missed, r.tabs[1].missed), (2, 0));
    assert_eq!(r.tabs[1].text.as_deref(), Some("# 無題\n本文"));
    assert_eq!(r.active, 1);
}

#[test]
fn malformed_sessions() {
    assert!(parse_session("").is_none());
    assert!(parse_session("[1,2]").is_none());
    assert!(parse_session("{\"tabs\": 3}").is_none());
    let r = parse_session(
        r#"{"active": 5, "tabs": [1, {}, {"path": 3}, {"path": "a.md", "cursor": -4, "scroll": "x"},
                           {"text": "t", "cursor": 1e12}]}"#,
    )
    .unwrap();
    assert_eq!(r.tabs.len(), 2);
    assert_eq!(r.tabs[0].path, "a.md");
    assert_eq!(r.tabs[0].cursor, 0);
    assert_eq!(r.tabs[0].scroll, 0.0);
    assert_eq!(r.tabs[1].text.as_deref(), Some("t"));
    assert_eq!(r.active, -1); // out of range
}

#[test]
fn tabs_that_could_not_be_opened_go_back_to_their_place() {
    let tab = |path: &str| SessionTab {
        path: path.into(),
        ..SessionTab::default()
    };
    let paths = |s: &Session| -> Vec<String> { s.tabs.iter().map(|t| t.path.clone()).collect() };
    // "a" and "d" of a, b, c, d were not there; b and c are open, c is active.
    let mut s = Session {
        tabs: vec![tab("b"), tab("c")],
        active: 1,
    };
    s.put_back(&[(0, tab("a")), (3, tab("d"))]);
    assert_eq!(paths(&s), ["a", "b", "c", "d"]);
    assert_eq!(s.active, 2);
    // Fewer tabs are open now than there were.
    let mut s = Session {
        tabs: vec![tab("b")],
        active: 0,
    };
    s.put_back(&[(5, tab("f"))]);
    assert_eq!(paths(&s), ["b", "f"]);
    assert_eq!(s.active, 0);
    // Nothing is open: no active tab.
    let mut s = Session::default();
    s.put_back(&[(1, tab("a"))]);
    assert_eq!((paths(&s), s.active), (vec!["a".to_owned()], -1));
}

#[test]
fn serialized_session_is_tab_indented() {
    let text = serialize_session(&Session::default());
    assert_eq!(
        text,
        "{\n\t\"active\": -1,\n\t\"tabs\": [],\n\t\"version\": 1\n}"
    );
}
