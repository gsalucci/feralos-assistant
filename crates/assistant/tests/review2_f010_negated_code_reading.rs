//! Second adversarial review of the engine, finding 1: the code readings that stand in for the
//! embedding (`coded` and `listed` of the dialogue, `named_by_list` of the router) made a certain
//! change of "you mustn't stop sshd", because the closed list of refusals held no contraction.
//! A negation of any form, a report of a failure, and a time other than now are no instruction to
//! change anything now.

mod support;

use support::{ask_ranked, Turn};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const LISTS: &str = r#"{
 "list_disks.devices": [{"name": "/dev/sda", "value": "/dev/sda"}],
 "list_users.users": [{"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}],
 "list_services.services": [{"name": "nginx", "value": "nginx"}, {"name": "sshd", "value": "sshd"}]
}"#;

fn service(request: &str, name: &str, op: &str) -> Turn {
    let p = format!(
        "{}\n",
        serde_json::json!({"module": "services", "request": request,
            "answer": {"action": "service_action", "name": name, "op": op}})
    );
    let r = format!(
        "{}\n",
        serde_json::json!({"request": request, "ranking": ["list_services"]})
    );
    ask_ranked(BIN, &p, Some(&r), LISTS, &format!("{request}\n")).remove(0)
}

#[test]
fn a_negation_or_a_report_is_no_certain_change() {
    for (request, name, op) in [
        ("you mustn't stop sshd", "sshd", "stop"),
        ("nginx won't start", "nginx", "start"),
        ("I can't stop nginx", "nginx", "stop"),
        ("sshd doesn't stop", "sshd", "stop"),
        ("sshd shouldn't restart", "sshd", "restart"),
        ("nginx didn't restart", "nginx", "restart"),
        ("you mustn\u{2019}t stop sshd", "sshd", "stop"),
        ("nginx is broken, restart it", "nginx", "restart"),
        ("nginx failed to start", "nginx", "start"),
        ("start nginx fails", "nginx", "start"),
        ("nginx is not working, restart nginx", "nginx", "restart"),
    ] {
        let t = service(request, name, op);
        assert_ne!(t.state, "Confirm", "{request}: {}", t.text);
        assert!(t.calls.is_empty(), "{request}");
    }
}

#[test]
fn a_failure_at_boot_is_no_certain_enable() {
    let request = "sshd fails at boot";
    let p = format!(
        "{}\n",
        serde_json::json!({"module": "services", "request": request,
            "answer": {"action": "service_action", "name": "sshd", "op": "enable"}})
    );
    let r = format!(
        "{}\n",
        serde_json::json!({"request": request, "ranking": ["list_services"]})
    );
    let t = ask_ranked(BIN, &p, Some(&r), LISTS, &format!("{request}\n")).remove(0);
    assert_ne!(t.state, "Confirm", "{}", t.text);
}

#[test]
fn a_time_other_than_now_is_no_certain_immediate_change() {
    for (request, name, op) in [
        ("stop sshd later", "sshd", "stop"),
        ("restart nginx tomorrow", "nginx", "restart"),
        ("restart nginx tonight", "nginx", "restart"),
        ("stop sshd at 5", "sshd", "stop"),
        ("restart nginx in an hour", "nginx", "restart"),
    ] {
        let t = service(request, name, op);
        assert_ne!(t.state, "Confirm", "{request}: {}", t.text);
        assert!(t.calls.is_empty(), "{request}");
    }
}

#[test]
fn plain_instructions_stay_certain() {
    for (request, name, op) in [
        ("stop nginx", "nginx", "stop"),
        ("restart sshd", "sshd", "restart"),
        ("please restart sshd", "sshd", "restart"),
    ] {
        let t = service(request, name, op);
        assert_eq!(t.state, "Confirm", "{request}: {}", t.text);
    }
    // a time has no place in an order; `now` is the one END word of an order since the second
    // critic round, so `please restart sshd now` is certain again and a later time still asks
    let t = service("please restart sshd now", "sshd", "restart");
    assert_eq!(t.state, "Confirm", "{}", t.text);
    let t = service("please restart sshd tonight", "sshd", "restart");
    assert_ne!(t.state, "Confirm", "{}", t.text);
}
