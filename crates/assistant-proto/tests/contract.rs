//! The contract of the line protocol, the front end's half: `contract.jsonl` is one recorded
//! conversation between a front end and the service. Here every line must be a message of this
//! version that writes back to the same JSON, and the front end's model (`View`), fed the
//! service's lines, must send the front end's lines. The service's half is
//! `crates/assistant-service/tests/service_contract.rs`: the real service, sent the front end's lines,
//! must answer with the service's lines.

use assistant_proto::view::View;
use assistant_proto::{Event, Request, MAIN};
use serde_json::Value;

const LINES: &str = include_str!("contract.jsonl");

#[test]
fn every_line_is_a_message_of_this_version_and_writes_back_unchanged() {
    for line in LINES.lines() {
        let v: Value = serde_json::from_str(line).expect(line);
        if let Some(front) = v.get("front") {
            let r: Request = serde_json::from_value(front.clone()).expect(line);
            assert_eq!(&serde_json::to_value(&r).unwrap(), front, "{line}");
        } else {
            let service = v.get("service").expect(line);
            let e: Event = serde_json::from_value(service.clone()).expect(line);
            assert_eq!(&serde_json::to_value(&e).unwrap(), service, "{line}");
        }
    }
}

#[test]
fn the_conversation_names_every_kind_of_message_block_and_input() {
    let mut seen = std::collections::BTreeSet::new();
    fn walk(v: &Value, seen: &mut std::collections::BTreeSet<String>) {
        match v {
            Value::Object(o) => {
                for key in ["type", "kind"] {
                    if let Some(Value::String(s)) = o.get(key) {
                        seen.insert(format!("{key}:{s}"));
                    }
                }
                o.values().for_each(|v| walk(v, seen));
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, seen)),
            _ => {}
        }
    }
    LINES
        .lines()
        .for_each(|l| walk(&serde_json::from_str(l).unwrap(), &mut seen));
    // `progress` and `close` need model servers and a second front end: the service's own tests
    let want = [
        "type:hello",
        "type:open",
        "type:say",
        "type:cancel",
        "type:size",
        "type:toggle",
        "type:status",
        "type:stop",
        "type:welcome",
        "type:screen",
        "type:notice",
        "type:toggled",
        "type:status",
        "type:error",
        "type:bye",
        "kind:person",
        "kind:assistant",
        "kind:untrusted",
        "kind:table",
        "kind:line",
        "kind:hidden",
        "kind:choice",
        "kind:typed_word",
        "kind:busy",
    ];
    for w in want {
        assert!(seen.contains(w), "{w} is in no line of the contract");
    }
}

#[test]
fn the_model_of_a_front_end_fed_the_services_lines_sends_the_front_ends_lines() {
    let mut view = View::new(MAIN);
    for line in LINES.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        if let Some(service) = v.get("service") {
            view.apply(serde_json::from_value(service.clone()).unwrap());
            continue;
        }
        if v.get("by_hand").is_some() {
            continue; // a line no well-behaved front end sends
        }
        let sent = match serde_json::from_value(v["front"].clone()).unwrap() {
            Request::Say { text, .. } => view.say(&text.0),
            Request::Cancel { .. } => view.cancel(),
            _ => continue,
        };
        assert_eq!(serde_json::to_value(sent).unwrap(), v["front"], "{line}");
    }
    assert!(view.ended.is_some());
    // the value typed at the hidden prompt is in no block and in no debug print of the model
    assert!(!format!("{view:?}").contains("hunter2-secret"));
}

#[test]
fn another_protocol_version_and_an_unknown_message_do_not_parse_as_something_else() {
    assert!(serde_json::from_str::<Request>(r#"{"type":"shutdown_everything"}"#).is_err());
    // a field this version does not know is ignored
    let r: Request = serde_json::from_str(r#"{"type":"status","since":"2.0"}"#).unwrap();
    assert_eq!(r, Request::Status);
}
