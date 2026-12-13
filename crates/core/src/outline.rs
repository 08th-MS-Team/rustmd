//! Heading outline shown in the sidebar (design doc 6.5).

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    /// 1..6
    pub level: i32,
    pub text: String,
    /// 0-based source line.
    pub line: i32,
}

impl OutlineItem {
    pub fn new(level: i32, text: &str, line: i32) -> OutlineItem {
        OutlineItem {
            level,
            text: text.to_owned(),
            line,
        }
    }
}

fn as_int(v: Option<&Value>) -> Option<i64> {
    v.filter(|v| v.is_i64() || v.is_u64())
        .and_then(Value::as_i64)
}

/// Reads the `items` array of `outline.changed`; malformed entries are skipped.
pub fn parse_outline(items: &Value) -> Vec<OutlineItem> {
    let Some(arr) = items.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let (Some(level), Some(text), Some(line)) = (
            as_int(item.get("level")),
            item.get("text").and_then(Value::as_str),
            as_int(item.get("line")),
        ) else {
            continue;
        };
        if !(1..=6).contains(&level) {
            continue;
        }
        out.push(OutlineItem {
            level: level as i32,
            text: text.to_owned(),
            line: line.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        });
    }
    out
}

/// Parent index of each item in the tree (-1 = top level): the nearest earlier item with a smaller level.
pub fn outline_parents(items: &[OutlineItem]) -> Vec<i32> {
    let mut parents = vec![-1; items.len()];
    let mut stack: Vec<usize> = Vec::new(); // indices with strictly increasing levels
    for (i, item) in items.iter().enumerate() {
        while let Some(&top) = stack.last() {
            if items[top].level >= item.level {
                stack.pop();
            } else {
                break;
            }
        }
        parents[i] = stack.last().map_or(-1, |&p| p as i32);
        stack.push(i);
    }
    parents
}

/// True when both lists have the same headings (level and text) in the same order; lines may differ.
pub fn same_outline_structure(a: &[OutlineItem], b: &[OutlineItem]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.level == y.level && x.text == y.text)
}

/// A key per item that survives edits elsewhere in the document (path of heading texts), used to keep
/// the expanded / collapsed state of tree nodes when the outline is rebuilt.
pub fn outline_keys(items: &[OutlineItem], parents: &[i32]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let mut key = if parents[i] >= 0 {
            keys[parents[i] as usize].clone() + "\x1f"
        } else {
            String::new()
        };
        key.push_str(&item.level.to_string());
        key.push_str(&item.text);
        keys.push(key);
    }
    keys
}

/// Items shown in the sidebar: headings up to `max_level` and, when `filter` is not empty, those whose text contains
/// it (ASCII case-insensitive) together with their ancestors so the tree keeps its shape. Ascending indices.
pub fn visible_outline(
    items: &[OutlineItem],
    parents: &[i32],
    filter: &str,
    max_level: i32,
) -> Vec<i32> {
    let mut show = vec![false; items.len()];
    let needle = filter.to_ascii_lowercase();
    for (i, item) in items.iter().enumerate() {
        if item.level > max_level {
            continue;
        }
        if !needle.is_empty() && !item.text.to_ascii_lowercase().contains(&needle) {
            continue;
        }
        // Mark the item and its ancestors.
        let mut j = i as i32;
        while j >= 0 && !show[j as usize] {
            show[j as usize] = true;
            j = parents[j as usize];
        }
    }
    (0..items.len())
        .filter(|&i| show[i])
        .map(|i| i as i32)
        .collect()
}

/// The heading the filter box's Enter goes to: the first shown heading that matches `filter` itself (not a
/// parent shown only to keep the tree's shape). `order` is what [`visible_outline`] returned. None with an
/// empty filter or no match.
pub fn first_outline_match(items: &[OutlineItem], order: &[i32], filter: &str) -> Option<usize> {
    let needle = filter.to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    order
        .iter()
        .map(|&i| i as usize)
        .find(|&i| items[i].text.to_ascii_lowercase().contains(&needle))
}
