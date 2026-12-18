//! Reading values from the JSON the page sends: checked types, never a panic (CLAUDE.md).

use super::*;

pub(super) fn int_of(v: &Value) -> Option<i64> {
    if v.is_i64() || v.is_u64() {
        v.as_i64()
    } else {
        None
    }
}

/// `params[key]` as an int when it is one (nlohmann's `value(key, default)` for ints).
pub(super) fn int_or(p: &Value, key: &str, default: i32) -> i32 {
    p.get(key).and_then(int_of).map_or(default, |v| {
        v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
    })
}

pub(super) fn f64_or(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}

pub(super) fn bool_or(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

pub(super) fn str_of<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}
