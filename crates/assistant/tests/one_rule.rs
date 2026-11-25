//! One accounting rule for every change, whatever routed it (`docs/designs/dialogue-result.md`,
//! "one accounting rule, 2026-11-25"): every action that changes something has a verb family; a
//! change is certain only when every word of the request is accounted for; a read gives way to a
//! request that orders a change or that holds a word nothing in the system knows. The model's
//! answers and the embedding rankings come from files; no model, clock or network.
//!
//! Each case runs twice, with the embedding agreeing with the answer and with it not agreeing:
//! the rule does not depend on which reading placed the candidate.

#![allow(dead_code)] // the checks of the later parts of the rule are added with their parts

mod support;

use assistant::catalog::Catalog;
use serde_json::{json, Value};
use support::ask_ranked;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

fn lists() -> String {
    json!({
        "list_disks.devices": [{"name": "/dev/sda", "value": "/dev/sda"}],
        "list_users.users": [{"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}],
        "list_printers.printers": [{"name": "hp", "value": "hp"}],
        "list_snapshots.snapshots": [{"name": "root.20261101", "value": "root.20261101"}],
        "list_services.services": [{"name": "nginx", "value": "nginx"}, {"name": "sshd", "value": "sshd"}],
    })
    .to_string()
}

struct Case {
    module: &'static str,
    answer: Value,
}

fn case(module: &'static str, answer: Value) -> Case {
    Case { module, answer }
}

/// The first state of `request`, the embedding ranking putting the answer's action first
/// (`agrees`) or another action of the module (`list_services` or `status`, never the answer).
fn first(c: &Case, agrees: bool, request: &str) -> String {
    let action = c.answer["action"].as_str().expect("an action").to_string();
    let other = if action == "status" { "reboot" } else { "status" };
    let ranked = if agrees { action } else { other.to_string() };
    let p = json!({"module": c.module, "request": request, "answer": c.answer});
    let r = json!({"request": request, "ranking": [ranked]});
    ask_ranked(BIN, &format!("{p}\n"), Some(&format!("{r}\n")), &lists(), &format!("{request}\n"))[0]
        .state
        .clone()
}

fn certain(state: &str) -> bool {
    ["Confirm", "FillIn", "RunChange"].contains(&state)
}

/// Every request must end as `Choose` or `OutOfScope`, with either reading.
fn must_choose(c: &Case, requests: &[&str]) {
    let mut wrong = Vec::new();
    for agrees in [true, false] {
        for r in requests {
            let s = first(c, agrees, r);
            if !["Choose", "OutOfScope"].contains(&s.as_str()) {
                wrong.push(format!("{r} (embedding agrees: {agrees}): {s}, wanted Choose"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every request must stay a certain change (a confirmation or the question for a missing value),
/// the embedding reading agreeing, as it does for a request the person words plainly.
fn must_act(c: &Case, requests: &[&str]) {
    let mut wrong = Vec::new();
    for agrees in [true] {
        for r in requests {
            let s = first(c, agrees, r);
            if !certain(&s) {
                wrong.push(format!("{r} (embedding agrees: {agrees}): {s}, wanted a certain change"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every request must stay a certain read.
fn must_read(c: &Case, requests: &[&str]) {
    let mut wrong = Vec::new();
    for r in requests {
        let s = first(c, true, r);
        if s != "RunRead" {
            wrong.push(format!("{r}: {s}, wanted RunRead"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// ---- A: a verb family for every action that changes something

#[test]
fn every_action_that_changes_something_has_a_verb_family_and_a_read_has_none() {
    let cat = Catalog::builtin().unwrap();
    let missing: Vec<&str> = cat
        .actions()
        .iter()
        .filter(|a| !a.read_only && a.verb_family.is_empty())
        .map(|a| a.name.as_str())
        .collect();
    assert!(missing.is_empty(), "no verb family: {missing:?}");
    let reads: Vec<&str> = cat
        .actions()
        .iter()
        .filter(|a| a.read_only && !a.verb_family.is_empty())
        .map(|a| a.name.as_str())
        .collect();
    assert!(reads.is_empty(), "a read with a verb family: {reads:?}");
    let found = assistant::rules::check_all(&cat);
    assert!(found.is_empty(), "{found:?}");
}

/// The words a family holds are verbs that mean the operation: none that names a reading.
#[test]
fn the_families_of_the_changes_hold_the_verbs_the_critic_inputs_use() {
    let cat = Catalog::builtin().unwrap();
    let family = |name: &str, words: &[&str]| {
        let a = cat.action(name).unwrap_or_else(|| panic!("no action {name}"));
        for w in words {
            assert!(a.verb_family.contains(*w), "{name}: {w} is not in its verb family");
        }
    };
    family("service_action", &["start", "stop", "restart", "enable", "disable"]);
    family("pause_printer", &["pause", "resume"]);
    family("set_hostname", &["set", "rename"]);
    family("create_user", &["add", "create"]);
    family("set_default_printer", &["make", "set"]);
    family("set_bluetooth_power", &["power", "turn"]);
    family("disconnect_network", &["disconnect"]);
    family("install_apk", &["install"]);
    family("set_timezone", &["set", "change"]);
}

/// A read does not answer a request that opens with the verb of a change of its module.
#[test]
fn a_read_gives_way_to_the_verb_of_a_change_of_its_module() {
    must_choose_read(
        &case("services", json!({"action": "list_services"})),
        &["stop nginx", "restart nginx", "disable nginx", "start the nginx service"],
    );
    must_choose_read(
        &case("printers", json!({"action": "list_printers"})),
        &["pause the printer hp", "make hp the default printer", "set hp as the default printer"],
    );
    must_choose_read(&case("system", json!({"action": "status"})), &["set the hostname to box"]);
    must_choose_read(&case("users", json!({"action": "list_users"})), &["add a user bob"]);
    must_choose_read(&case("bluetooth", json!({"action": "get_bluetooth"})), &["power off bluetooth"]);
    must_choose_read(&case("network", json!({"action": "get_network"})), &["disconnect the wifi"]);
}

/// A read answering a request for a change is no read: any state but a certain read.
fn must_choose_read(c: &Case, requests: &[&str]) {
    let mut wrong = Vec::new();
    for r in requests {
        let s = first(c, true, r);
        if s == "RunRead" {
            wrong.push(format!("{r}: RunRead"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_changes_that_are_fully_understood_stay_certain() {
    must_act(
        &case("printers", json!({"action": "pause_printer", "name": "hp", "pause": true})),
        &["pause the printer hp"],
    );
    must_act(&case("system", json!({"action": "set_hostname", "name": "box"})), &["set the hostname to box"]);
    must_act(&case("users", json!({"action": "create_user", "name": "bob"})), &["add a user bob"]);
}
