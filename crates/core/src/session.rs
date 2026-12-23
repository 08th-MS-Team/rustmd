//! session.json: the tabs that were open when the app last exited (design doc 6.2).

use serde_json::{json, Map, Value};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionTab {
    /// UTF-8; empty = untitled.
    pub path: String,
    /// Untitled tabs: their content.
    pub text: Option<String>,
    /// Editor position (UTF-16 code units).
    pub cursor: i32,
    /// 0-based source line at the top of the editor.
    pub scroll: f64,
    /// How many starts in a row the file could not be opened (its drive or share was not there).
    pub missed: i32,
}

/// A tab whose file could not be opened is kept for this many starts.
pub const MAX_MISSED: i32 = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    /// Index into tabs.
    pub active: i32,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            tabs: Vec::new(),
            active: -1,
        }
    }
}

impl Session {
    /// Puts back the tabs that could not be opened this time, at about the place they had (`kept` is in
    /// ascending order). The active tab stays the active one.
    pub fn put_back(&mut self, kept: &[(usize, SessionTab)]) {
        for (index, tab) in kept {
            let at = (*index).min(self.tabs.len());
            self.tabs.insert(at, tab.clone());
            if self.active >= at as i32 {
                self.active += 1;
            }
        }
    }
}

const VERSION: i32 = 1;

pub fn serialize_session(session: &Session) -> String {
    let tabs: Vec<Value> = session
        .tabs
        .iter()
        .map(|tab| {
            let mut t = Map::new();
            t.insert("path".into(), json!(tab.path));
            t.insert("cursor".into(), json!(tab.cursor));
            t.insert("scroll".into(), json!(tab.scroll));
            if let Some(text) = &tab.text {
                t.insert("text".into(), json!(text));
            }
            if tab.missed > 0 {
                t.insert("missed".into(), json!(tab.missed));
            }
            Value::Object(t)
        })
        .collect();
    let root = json!({"version": VERSION, "active": session.active, "tabs": tabs});
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"\t");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    serde::Serialize::serialize(&root, &mut ser).expect("serializing a Value cannot fail");
    String::from_utf8(buf).expect("serde_json writes UTF-8")
}

fn as_int(v: &Value) -> Option<i64> {
    if v.is_i64() || v.is_u64() {
        Some(v.as_i64().unwrap_or(i64::MAX))
    } else {
        None
    }
}

/// Unknown fields are ignored; malformed tabs are skipped. None only when the text is not a session at all.
pub fn parse_session(text: &str) -> Option<Session> {
    let root: Value = serde_json::from_str(text).ok()?;
    let tabs = root.as_object()?.get("tabs")?.as_array()?;
    let mut out = Session::default();
    for t in tabs {
        let Some(t) = t.as_object() else { continue };
        let mut tab = SessionTab::default();
        if let Some(p) = t.get("path").and_then(Value::as_str) {
            tab.path = p.to_owned();
        }
        tab.text = t.get("text").and_then(Value::as_str).map(str::to_owned);
        if tab.path.is_empty() && tab.text.is_none() {
            continue; // nothing to restore
        }
        if let Some(c) = t.get("cursor").and_then(as_int) {
            tab.cursor = c.clamp(0, 0x7FFF_FFFF) as i32;
        }
        if let Some(s) = t.get("scroll").and_then(Value::as_f64) {
            tab.scroll = if s.is_finite() && s > 0.0 { s } else { 0.0 };
        }
        if let Some(n) = t.get("missed").and_then(as_int) {
            tab.missed = n.clamp(0, MAX_MISSED as i64) as i32;
        }
        out.tabs.push(tab);
    }
    if let Some(a) = root.get("active").and_then(as_int) {
        out.active = if a >= 0 && (a as usize) < out.tabs.len() {
            a as i32
        } else {
            -1
        };
    }
    Some(out)
}
