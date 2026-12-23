use rustmd_core::file_change::FileStamp;
use rustmd_core::unsaved::*;

fn tab(file: &str) -> UnsavedTab {
    UnsavedTab {
        file: file.to_owned(),
        ..UnsavedTab::default()
    }
}

#[test]
fn index_round_trips() {
    let tabs = vec![
        UnsavedTab {
            path: "C:\\文書\\a.md".into(),
            title: "a.md".into(),
            stamp: FileStamp {
                exists: true,
                write_time: u64::MAX, // more than a JSON double can hold
                size: 12,
            },
            ..tab("12-345-1.txt")
        },
        UnsavedTab {
            title: "無題 1".into(),
            origin: Some(text_hash("本文")),
            ..tab("12-345-2.txt")
        },
    ];
    assert_eq!(parse_unsaved(&serialize_unsaved(&tabs)), tabs);
}

#[test]
fn a_damaged_index_gives_what_is_left() {
    assert!(parse_unsaved("").is_empty());
    assert!(parse_unsaved("{\"tabs\": 1}").is_empty());
    let mixed = r#"{"tabs": [1, {}, {"file": "1-2-3.txt", "time": "x", "size": 1},
        {"file": "..\\1-2-3.txt"}, {"file": "1-2-3.txt\\..\\x"}, {"file": "session.json"}]}"#;
    assert_eq!(parse_unsaved(mixed), [tab("1-2-3.txt")]);
}

/// ファイル名から、どの起動のものかが分かる
#[test]
fn files_belong_to_a_run() {
    let run = "120-3456";
    for name in [
        index_name(run),
        text_name(run, 7),
        format!("{}.~rustmd-120.tmp", index_name(run)),
        format!("{}.~rustmd-120.tmp", text_name(run, 7)),
    ] {
        assert_eq!(run_of(&name), Some(run), "{name}");
    }
    assert_eq!(run_of(&text_name("120-34", 56)), Some("120-34"));
    for name in [
        "",
        "120.json",
        "a-b.json",
        "120-.txt",
        "notes.txt",
        "-1-2.txt",
    ] {
        assert_eq!(run_of(name), None, "{name}");
    }
}

#[test]
fn hash_is_stable() {
    assert_eq!(text_hash(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(text_hash("a"), 0xaf63_dc4c_8601_ec8c);
    assert_ne!(text_hash("a\n"), text_hash("a"));
}
