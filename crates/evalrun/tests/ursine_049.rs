//! The grader's validity layer for the user actions of ursine v0.49.0: exactly one of `uid` and
//! `name`. `understand` is the layer that decides whether an answer is a valid action.

use serde_json::{json, Map, Value};

fn tools() -> toolgen::ToolList {
    toolgen::load_tools(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/tools.json"),
    )
    .unwrap()
}

fn call(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn a_user_action_is_valid_with_uid_or_name_and_invalid_with_both_or_neither() {
    let tools = tools();
    for (action, extra) in [
        ("delete_user", json!({})),
        ("set_password", json!({"new_password": "x"})),
        ("set_groups", json!({"groups": ["wheel"]})),
    ] {
        let make = |who: Value| {
            let mut c = call(json!({"action": action}));
            for (k, v) in extra
                .as_object()
                .unwrap()
                .iter()
                .chain(who.as_object().unwrap())
            {
                c.insert(k.clone(), v.clone());
            }
            c
        };
        let ok = |c: &Map<String, Value>| evalrun::grade::understand("users", c, &tools).is_some();
        assert!(ok(&make(json!({"uid": 1001}))), "{action} uid");
        assert!(ok(&make(json!({"name": "bob"}))), "{action} name");
        assert!(
            !ok(&make(json!({"uid": 1001, "name": "bob"}))),
            "{action} both"
        );
        assert!(!ok(&make(json!({}))), "{action} neither");
        // null is absent
        assert!(
            ok(&make(json!({"uid": null, "name": "bob"}))),
            "{action} null uid"
        );
        assert!(
            !ok(&make(json!({"uid": null, "name": null}))),
            "{action} two nulls"
        );
    }
}
