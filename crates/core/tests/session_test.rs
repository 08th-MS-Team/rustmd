use mdview_core::session::*;

#[test]
fn session_round_trip() {
    let s = Session {
        tabs: vec![
            SessionTab {
                path: "C:\\docs\\a.md".into(),
                text: None,
                cursor: 12,
                scroll: 3.5,
            },
            SessionTab {
                path: String::new(),
                text: Some("# 無題\n本文".into()),
                cursor: 4,
                scroll: 0.0,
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
fn serialized_session_is_tab_indented() {
    let text = serialize_session(&Session::default());
    assert_eq!(
        text,
        "{\n\t\"active\": -1,\n\t\"tabs\": [],\n\t\"version\": 1\n}"
    );
}
