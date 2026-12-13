use std::collections::HashMap;

use rustmd_core::doc_files::DirEntryInfo;
use rustmd_core::file_tree::*;

fn exts() -> Vec<String> {
    [".md", ".markdown", ".txt"].map(String::from).to_vec()
}

fn e(name: &str, dir: bool) -> DirEntryInfo {
    DirEntryInfo {
        name: name.to_owned(),
        dir,
    }
}

#[test]
fn natural_order_ignores_case_and_compares_numbers() {
    let mut names = vec!["b.md", "10.md", "2.md", "A.md", "a10.md", "a9.md", "02.md"];
    names.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(
        names,
        vec!["02.md", "2.md", "10.md", "A.md", "a9.md", "a10.md", "b.md"]
    );
}

#[test]
fn tree_shows_folders_first_then_documents_only() {
    let (shown, more) = tree_entries(
        vec![
            e("z.md", false),
            e("image.png", false),
            e("Notes", true),
            e("README.MD", false),
            e("assets", true),
            e("memo.txt", false),
        ],
        &exts(),
    );
    let names: Vec<&str> = shown.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["assets", "Notes", "memo.txt", "README.MD", "z.md"]
    );
    assert_eq!(more, 0);
}

#[test]
fn tree_counts_what_the_limit_leaves_out() {
    let entries = (0..MAX_FOLDER_ENTRIES + 7)
        .map(|i| e(&format!("{i}.md"), false))
        .collect();
    let (shown, more) = tree_entries(entries, &exts());
    assert_eq!(shown.len(), MAX_FOLDER_ENTRIES);
    assert_eq!(more, 7);
    assert_eq!(shown[0].name, "0.md");
}

fn fake_fs(folders: &[(&str, &[(&str, bool)])]) -> HashMap<String, Vec<DirEntryInfo>> {
    folders
        .iter()
        .map(|(dir, entries)| {
            (
                dir.to_string(),
                entries.iter().map(|(n, d)| e(n, *d)).collect(),
            )
        })
        .collect()
}

#[test]
fn collects_documents_below_the_folder() {
    let fs = fake_fs(&[
        (
            "",
            &[
                ("a.md", false),
                ("docs", true),
                ("x.png", false),
                ("node_modules", true),
            ],
        ),
        ("docs", &[("b.md", false), ("sub", true)]),
        ("docs/sub", &[("c.markdown", false)]),
        ("node_modules", &[("pkg.md", false)]),
    ]);
    let mut asked = Vec::new();
    let found = collect_files(
        |dir| {
            asked.push(dir.to_owned());
            fs.get(dir).cloned()
        },
        &exts(),
    );
    assert_eq!(
        found.files,
        vec!["a.md", "docs/b.md", "docs/sub/c.markdown"]
    );
    assert!(!found.incomplete);
    assert!(!asked.contains(&"node_modules".to_owned()));
}

#[test]
fn collecting_stops_at_the_limits() {
    // A chain of folders deeper than the limit.
    let found = collect_files(
        |dir| Some(vec![e("d", true), e(&format!("{}.md", dir.len()), false)]),
        &exts(),
    );
    assert!(found.incomplete);
    assert_eq!(found.files.len(), SEARCH_MAX_DEPTH + 1);

    // Wide: more folders than the limit.
    let mut folders = 0;
    let found = collect_files(
        |_| {
            folders += 1;
            Some((0..50).map(|i| e(&format!("f{i}"), true)).collect())
        },
        &exts(),
    );
    assert!(found.incomplete);
    assert_eq!(folders, SEARCH_MAX_FOLDERS);

    // An unreadable subfolder.
    let found = collect_files(
        |dir| {
            if dir.is_empty() {
                Some(vec![e("locked", true), e("a.md", false)])
            } else {
                None
            }
        },
        &exts(),
    );
    assert_eq!(found.files, vec!["a.md"]);
    assert!(found.incomplete);
}

#[test]
fn filter_matches_every_word_and_puts_name_matches_first() {
    let files: Vec<String> = [
        "design/plan.md",
        "notes/design-ideas.md",
        "Readme.md",
        "notes/todo.md",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(filter_files(&files, "design"), vec![1, 0]);
    assert_eq!(filter_files(&files, "NOTES todo"), vec![3]);
    assert_eq!(filter_files(&files, "readme"), vec![2]);
    assert!(filter_files(&files, "  ").is_empty());
    assert!(filter_files(&files, "nothing").is_empty());
    let many: Vec<String> = (0..MAX_MATCHES + 5).map(|i| format!("{i}.md")).collect();
    assert_eq!(filter_files(&many, ".md").len(), MAX_MATCHES);
}

#[test]
fn labels_and_folder_names() {
    assert_eq!(match_label("a.md"), "a.md");
    assert_eq!(match_label("docs/a.md"), "a.md — docs");
    assert_eq!(match_label("docs/sub/a.md"), "a.md — …\\sub");
    assert_eq!(match_tip("docs/sub/a.md"), "docs\\sub\\a.md");
    assert!(is_tree_entry("sub", true, &exts()));
    assert!(is_tree_entry("a.MD", false, &exts()));
    assert!(!is_tree_entry("a.png", false, &exts()));
    assert_eq!(folder_name("C:\\docs\\notes"), "notes");
    assert_eq!(folder_name("C:\\docs\\notes\\"), "notes");
    assert_eq!(folder_name("\\\\srv\\share"), "share");
    assert_eq!(folder_name("C:\\"), "C:");
    assert_eq!(join("", "a.md"), "a.md");
    assert_eq!(join("docs", "a.md"), "docs/a.md");
    assert!(has_extension("A.MD", &exts()));
    assert!(!has_extension("a.md.bak", &exts()));
}

#[test]
fn folders_and_relative_paths() {
    assert_eq!(folder_of("C:\\docs\\a.md"), "C:\\docs");
    assert_eq!(folder_of("C:\\a.md"), "C:\\");
    assert_eq!(folder_of("\\\\srv\\share\\a.md"), "\\\\srv\\share");
    assert_eq!(folder_of(""), "");

    assert_eq!(
        relative_to("C:\\docs", "C:\\Docs\\sub\\a.md").as_deref(),
        Some("sub/a.md")
    );
    assert_eq!(relative_to("C:\\", "C:\\a.md").as_deref(), Some("a.md"));
    assert_eq!(
        relative_to("C:\\docs\\", "C:\\docs\\a.md").as_deref(),
        Some("a.md")
    );
    assert_eq!(relative_to("C:\\docs", "C:\\docs2\\a.md"), None);
    assert_eq!(relative_to("C:\\docs", "D:\\docs\\a.md"), None);
    assert_eq!(relative_to("", "C:\\a.md"), None);
}
