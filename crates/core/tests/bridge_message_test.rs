use mdview_core::bridge_message::*;
use serde_json::{json, Value};

#[test]
fn parse_events_requests_and_responses() {
    let m = parse_bridge_message(
        r#"{"type":"event","method":"render.done","params":{"tabId":1,"renderMs":12.5}}"#,
    );
    assert_eq!(m.kind, MessageType::Event);
    assert_eq!(m.method, "render.done");
    assert_eq!(m.data["renderMs"], 12.5);

    let m = parse_bridge_message(r#"{"type":"event","method":"app.ready"}"#);
    assert_eq!(m.kind, MessageType::Event);
    assert!(m.data.is_null());

    let m = parse_bridge_message(
        r#"{"type":"request","id":42,"method":"file.save","params":{"tabId":3}}"#,
    );
    assert_eq!(m.kind, MessageType::Request);
    assert_eq!(m.id, 42);
    assert_eq!(m.data["tabId"], 3);

    let m = parse_bridge_message(r#"{"type":"response","id":7,"result":{"text":"本文"}}"#);
    assert_eq!(m.kind, MessageType::Response);
    assert_eq!(m.id, 7);
    assert!(!m.failed);
    assert_eq!(m.data["text"], "本文");

    let m = parse_bridge_message(r#"{"type":"response","id":8,"error":"boom"}"#);
    assert_eq!(m.kind, MessageType::Response);
    assert!(m.failed);
    assert_eq!(m.error, "boom");
}

#[test]
fn malformed_input_is_invalid_never_a_panic() {
    for s in [
        "",
        "not json",
        "[]",
        "42",
        r#"{"type":"event"}"#,
        r#"{"type":"event","method":""}"#,
        r#"{"type":"request","method":"x"}"#,
        r#"{"type":"request","id":"1","method":"x"}"#,
        r#"{"type":"response"}"#,
        r#"{"type":"other","method":"x"}"#,
        r#"{"type":5}"#,
    ] {
        assert_eq!(parse_bridge_message(s).kind, MessageType::Invalid, "{s}");
    }
}

fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn builders_produce_the_documented_shape() {
    assert_eq!(
        parse(&make_bridge_event(
            "doc.open",
            &json!({"tabId": 1, "text": "あ"})
        )),
        json!({"type": "event", "method": "doc.open", "params": {"tabId": 1, "text": "あ"}})
    );
    assert_eq!(
        parse(&make_bridge_event("x", &Value::Null)),
        json!({"type": "event", "method": "x"})
    );
    assert_eq!(
        parse(&make_bridge_request(5, "doc.getText", &json!({"tabId": 1}))),
        json!({"type": "request", "id": 5, "method": "doc.getText", "params": {"tabId": 1}})
    );
    assert_eq!(
        parse(&make_bridge_response(5, &json!({"ok": true}))),
        json!({"type": "response", "id": 5, "result": {"ok": true}})
    );
    assert_eq!(
        parse(&make_bridge_error(5, "nope")),
        json!({"type": "response", "id": 5, "error": "nope"})
    );
}
