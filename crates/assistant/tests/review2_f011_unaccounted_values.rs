//! Second adversarial review of the engine, finding 2: a request that names more than the answer
//! carries is no certain call. The first fix saw only "X and Y" with Y ending the phrase. Every
//! value-like word of the request (a number, a path, a word the templates do not know, a name of
//! a system list) must be carried by the answer or be a word the action knows; a plural noun of
//! the carried kind next to one carried value, and a range, are more than one object.

mod support;

use support::{ask, Turn};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const LISTS: &str = r#"{
 "list_disks.devices": [{"name": "/dev/sda", "value": "/dev/sda"}],
 "list_users.users": [{"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}],
 "list_printers.printers": [{"name": "hp", "value": "hp"}],
 "list_snapshots.snapshots": [{"name": "root.20261101", "value": "root.20261101"}],
 "list_services.services": [{"name": "nginx", "value": "nginx"}, {"name": "sshd", "value": "sshd"}]
}"#;

fn one(module: &str, request: &str, answer: serde_json::Value) -> Turn {
    let p = format!(
        "{}\n",
        serde_json::json!({"module": module, "request": request, "answer": answer})
    );
    ask(BIN, &p, LISTS, &format!("{request}\n")).remove(0)
}

fn partition(request: &str) -> Turn {
    one(
        "disks",
        request,
        serde_json::json!({"action": "partition_delete", "device": "/dev/sda", "number": 1}),
    )
}

fn user(request: &str) -> Turn {
    one(
        "users",
        request,
        serde_json::json!({"action": "delete_user", "name": "alice"}),
    )
}

fn nix(request: &str) -> Turn {
    one(
        "packages_nix",
        request,
        serde_json::json!({"action": "install_nix", "package": "hello"}),
    )
}

fn uncertain(t: &Turn, request: &str) {
    assert_ne!(t.state, "Confirm", "{request}: {}", t.text);
    assert!(t.calls.is_empty(), "{request}");
}

#[test]
fn a_second_partition_the_answer_leaves_out_is_no_certain_delete() {
    for request in [
        "delete partition 1 and partition 2 on /dev/sda",
        "delete partitions 1,2 on /dev/sda",
        "delete partitions 1 2 on /dev/sda",
        "delete partitions 1 to 3 on /dev/sda",
        "delete partitions 1 through 3 on /dev/sda",
        "delete partitions 1-3 on /dev/sda",
        "delete partition 1 and also 2 on /dev/sda",
        "delete partitions 1 on /dev/sda",
    ] {
        uncertain(&partition(request), request);
    }
}

#[test]
fn a_second_user_the_answer_leaves_out_is_no_certain_delete() {
    for request in [
        "delete user alice and user bob",
        "delete the alice and bob accounts",
        "delete the accounts alice",
        "delete users alice bob",
    ] {
        uncertain(&user(request), request);
    }
}

#[test]
fn a_second_package_the_answer_leaves_out_is_no_certain_install() {
    for request in [
        "install hello and ripgrep packages with nix",
        "install hello and also ripgrep with nix",
        "install hello as well as ripgrep with nix",
        "install hello and the ripgrep package with nix",
        "with nix install hello and then ripgrep",
        "install the packages hello with nix",
    ] {
        uncertain(&nix(request), request);
    }
}

/// What the review checked and found right stays as it was.
#[test]
fn one_object_with_words_the_action_knows_stays_certain() {
    let cases: Vec<(Turn, &str)> = vec![
        // (`install hello with nix` and `set the time zone to Europe/Rome, thanks` were certain under the
        // accounting rule: the name of the manager after the order, a comma and a word after it have
        // no place in the grammar of a certain request)
        (nix("install the nix package hello"), "install the nix package hello"),
        (
            one(
                "services",
                "stop nginx",
                serde_json::json!({"action": "service_action", "name": "nginx", "op": "stop"}),
            ),
            "stop nginx",
        ),
        (
            one(
                "snapshots",
                "delete snapshot root.20261101",
                serde_json::json!({"action": "delete_snapshot", "snapshot": "root.20261101"}),
            ),
            "delete snapshot root.20261101",
        ),
        (
            partition("delete partition 1 on /dev/sda"),
            "delete partition 1 on /dev/sda",
        ),
        (
            one(
                "system",
                "set the time zone to Europe/Rome",
                serde_json::json!({"action": "set_timezone", "zone": "Europe/Rome"}),
            ),
            "set the time zone to Europe/Rome",
        ),
    ];
    // certain: the confirmation, or (since the eleventh round) the question for a value the redaction hid
    // from the model (`hello`, `1`, `Europe/Rome`: no list holds them), the action already settled
    for (t, request) in cases {
        assert!(t.state == "Confirm" || t.state == "FillIn", "{request}: {} {}", t.state, t.text);
    }
    // since the tenth round a printer queue may be named by a printer on the network (Rule N): the order
    // is certain, and the printer is asked, never taken from the words
    let t = one("printers", "remove printer hp", serde_json::json!({"action": "remove_printer", "name": "hp"}));
    assert!(t.state == "FillIn" && t.text.contains("‹hp› (a printer queue"), "{}: {}", t.state, t.text);
}
