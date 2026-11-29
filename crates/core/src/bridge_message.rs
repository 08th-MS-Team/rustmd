//! JSON messages exchanged with the web side (design doc ch.9).

use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MessageType {
    #[default]
    Invalid,
    Request,
    Response,
    Event,
}

#[derive(Clone, Debug, Default)]
pub struct BridgeMessage {
    pub kind: MessageType,
    /// Request / Response.
    pub id: i64,
    /// Request / Event.
    pub method: String,
    /// params (Request / Event) or result (Response).
    pub data: Value,
    /// Response: non-empty when the request failed.
    pub error: String,
    /// Response: true when `error` was present.
    pub failed: bool,
}

/// Never panics; malformed input yields `MessageType::Invalid`.
pub fn parse_bridge_message(text: &str) -> BridgeMessage {
    let mut m = BridgeMessage::default();
    let Ok(Value::Object(j)) = serde_json::from_str::<Value>(text) else {
        return m;
    };
    let Some(t) = j.get("type").and_then(Value::as_str) else {
        return m;
    };
    let id = j.get("id").and_then(|v| {
        if v.is_i64() || v.is_u64() {
            v.as_i64()
        } else {
            None
        }
    });
    let method = j
        .get("method")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    match t {
        "event" => {
            let Some(method) = method else { return m };
            m.method = method.to_owned();
            m.data = j.get("params").cloned().unwrap_or(Value::Null);
            m.kind = MessageType::Event;
        }
        "request" => {
            let (Some(id), Some(method)) = (id, method) else {
                return m;
            };
            m.id = id;
            m.method = method.to_owned();
            m.data = j.get("params").cloned().unwrap_or(Value::Null);
            m.kind = MessageType::Request;
        }
        "response" => {
            let Some(id) = id else { return m };
            m.id = id;
            if let Some(e) = j.get("error").filter(|e| !e.is_null()) {
                m.failed = true;
                m.error = match e.as_str() {
                    Some(s) => s.to_owned(),
                    None => e.to_string(),
                };
            }
            m.data = j.get("result").cloned().unwrap_or(Value::Null);
            m.kind = MessageType::Response;
        }
        _ => {}
    }
    m
}

/// Builders return UTF-8 JSON text. (Rust strings are always valid UTF-8, so nothing needs replacing.)
pub fn make_bridge_event(method: &str, params: &Value) -> String {
    let mut j = json!({"type": "event", "method": method});
    if !params.is_null() {
        j["params"] = params.clone();
    }
    j.to_string()
}

pub fn make_bridge_request(id: i64, method: &str, params: &Value) -> String {
    let mut j = json!({"type": "request", "id": id, "method": method});
    if !params.is_null() {
        j["params"] = params.clone();
    }
    j.to_string()
}

pub fn make_bridge_response(id: i64, result: &Value) -> String {
    json!({"type": "response", "id": id, "result": result}).to_string()
}

pub fn make_bridge_error(id: i64, error: &str) -> String {
    json!({"type": "response", "id": id, "error": error}).to_string()
}
