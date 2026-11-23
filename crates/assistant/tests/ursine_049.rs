//! Acceptance of the move to ursine v0.49.0, seen from the assistant: the read-only and
//! destructive sets are ursine's own marks (plus the owner's two additions), and the three user
//! actions are named by login name or by number, never one guessed from the other.

mod support;

use std::collections::{BTreeMap, BTreeSet};

use assistant::catalog::Call;
use assistant::form::{Outcome, Prompt};
use assistant::lists::{ListEntry, StaticLists};
use assistant::render::{ConfirmInputs, RenderOptions};
use serde_json::{json, Value};
use support::*;
use ursine_api::catalogue::{Effect, Gate, ACTIONS};

const USER_ACTIONS: [&str; 3] = ["delete_user", "set_password", "set_groups"];

fn additions() -> BTreeSet<String> {
    let v: Value = serde_json::from_str(&repo_file("data/destructive-additions.json")).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_read_only_set_equals_ursines() {
    let c = cat();
    let ours: BTreeSet<&str> = c
        .actions()
        .iter()
        .filter(|a| a.read_only)
        .map(|a| a.name.as_str())
        .collect();
    let theirs: BTreeSet<&str> = ACTIONS
        .iter()
        .filter(|s| s.effect == Effect::ReadOnly)
        .map(|s| s.name)
        .collect();
    // ursine's catalogue also holds the actions the daemon does not serve; the tool list has none.
    let served: BTreeSet<&str> = c.actions().iter().map(|a| a.name.as_str()).collect();
    let theirs: BTreeSet<&str> = theirs.intersection(&served).copied().collect();
    assert_eq!(ours, theirs);
    assert_eq!(
        served.len(),
        ACTIONS.len(),
        "every ursine action is in the tool list"
    );
}

#[test]
fn the_destructive_set_is_ursines_plus_exactly_the_additions() {
    let c = cat();
    let ours: BTreeSet<String> = c
        .actions()
        .iter()
        .filter(|a| a.destructive)
        .map(|a| a.name.clone())
        .collect();
    let ursine: BTreeSet<String> = ACTIONS
        .iter()
        .filter(|s| s.gate != Gate::Never)
        .map(|s| s.name.to_string())
        .collect();
    let added = additions();
    // an addition that ursine marks itself is stale: the entry must go
    let stale: Vec<_> = added.intersection(&ursine).collect();
    assert!(stale.is_empty(), "ursine now marks these itself: {stale:?}");
    let want: BTreeSet<String> = ursine.union(&added).cloned().collect();
    assert_eq!(ours, want);
}

#[test]
fn ursine_refuses_both_and_neither_and_the_project_says_so_before_it_asks() {
    let cc = cat();
    for a in USER_ACTIONS {
        let base = |extra: Value| {
            let mut c = Call::new(a);
            c.args.insert("new_password".into(), json!("x"));
            c.args.insert("groups".into(), json!(["wheel"]));
            for (k, v) in extra.as_object().unwrap() {
                c.args.insert(k.clone(), v.clone());
            }
            // parameters the action does not take are not part of the call
            let info = cc.action(a).unwrap();
            c.args.retain(|k, _| info.arg(k).is_some());
            c
        };
        assert!(cc.to_action(&base(json!({"uid": 1001}))).is_ok(), "{a} uid");
        assert!(
            cc.to_action(&base(json!({"name": "bob"}))).is_ok(),
            "{a} name"
        );
        assert!(
            cc.to_action(&base(json!({"uid": 1001, "name": "bob"})))
                .is_err(),
            "{a} both"
        );
        assert!(cc.to_action(&base(json!({}))).is_err(), "{a} neither");
    }
}

#[test]
fn the_confirmation_names_the_user_as_it_was_given() {
    let c = cat();
    let opts = RenderOptions::default();
    // (action, other arguments, sentence with a name, sentence with a number)
    let cases = [
        (
            "delete_user",
            json!({"remove_files": false}),
            "Delete the user ‹anna› ‹and keep their files›",
            "Delete the user with the number ‹1001› ‹and keep their files›",
        ),
        (
            "set_password",
            json!({"new_password": "x"}),
            "Set a new password for the user ‹anna›: [hidden]",
            "Set a new password for the user with the number ‹1001›: [hidden]",
        ),
        (
            "set_groups",
            json!({"groups": ["wheel"]}),
            "Replace the groups of the user ‹anna› by ‹wheel›",
            "Replace the groups of the user with the number ‹1001› by ‹wheel›",
        ),
    ];
    let mut entries = BTreeMap::new();
    entries.insert(
        "list_users.users".to_string(),
        vec![ListEntry {
            name: "anna".into(),
            value: json!(1001),
        }],
    );
    let listed = StaticLists(entries);
    let unlisted = StaticLists::default();
    for (a, rest, by_name, by_number) in cases {
        let make = |k: &str, v: Value| {
            let mut call = Call::new(a).with(k, v);
            for (k, v) in rest.as_object().unwrap() {
                call = call.with(k, v.clone());
            }
            call
        };
        let (named, numbered) = (make("name", json!("anna")), make("uid", json!(1001)));
        assert_eq!(c.render(&named, &opts), by_name);
        assert_eq!(c.render(&numbered, &opts), by_number);
        for s in [by_name, by_number] {
            assert!(!s.contains("[uid]") && !s.contains("[name]"), "{s}");
            assert!(!s.contains(" or "), "{s}");
        }
        // both sentences read back to the call
        let p = c.parse(by_name).unwrap();
        assert_eq!(p.args.get("name"), Some(&json!("anna")), "{a}");
        let p = c.parse(by_number).unwrap();
        assert_eq!(p.args.get("uid"), Some(&json!(1001)), "{a}");
        // the confirmation: the system's name is added beside a number, only when listed
        let body = |call: &Call, lists: &StaticLists| {
            c.confirmation_body(
                call,
                &ConfirmInputs {
                    opts,
                    lists,
                    repeat: false,
                },
            )
        };
        let first = |t: String| t.lines().next().unwrap().to_string();
        assert_eq!(
            first(body(&numbered, &listed)),
            format!("{by_number} (login name on this system: ‹anna›)")
        );
        assert_eq!(first(body(&numbered, &unlisted)), by_number);
        assert!(body(&numbered, &unlisted).contains("not checked"), "{a}");
        assert_eq!(first(body(&named, &listed)), by_name);
        assert_eq!(first(body(&named, &unlisted)), by_name);
    }
}

fn users_list() -> StaticLists {
    let mut m = BTreeMap::new();
    m.insert(
        "list_users.users".to_string(),
        vec![ListEntry {
            name: "bob".into(),
            value: json!(1001),
        }],
    );
    StaticLists(m)
}

fn field(s: &assistant::form::Screen) -> (String, bool) {
    match &s.prompt {
        Prompt::Field { arg, optional, .. } => (arg.clone(), *optional),
        other => panic!("not a field: {other:?}\n{}", s.text),
    }
}

#[test]
fn the_guided_form_asks_for_one_of_the_two_and_sends_what_was_typed() {
    let c = cat();
    for (typed, key, value) in [("bob", "name", json!("bob")), ("1001", "uid", json!(1001))] {
        let mut form = new_form(&c, users_list());
        form.start();
        let mut s = feed(&mut form, "users", 0);
        let Prompt::Action { names, .. } = &s.prompt else {
            panic!("{}", s.text)
        };
        let i = names.iter().position(|n| n == "delete_user").unwrap() + 1;
        s = feed(&mut form, &i.to_string(), 0);
        // one question for the user, not optional, and the other one is never asked
        let (arg, optional) = field(&s);
        assert_eq!(arg, "uid");
        assert!(!optional, "{}", s.text);
        s = feed(&mut form, typed, 0);
        assert_eq!(field(&s).0, "remove_files", "{}", s.text);
        s = feed(&mut form, "leave it unset", 0);
        assert!(matches!(s.prompt, Prompt::Typed), "{}", s.text);
        assert!(s.text.contains(typed), "{}", s.text);
        s = feed(&mut form, "deleteuser", 1);
        let Some(Outcome::WouldRun(call)) = s.outcome else {
            panic!("{}", s.text)
        };
        assert_eq!(call.args.get(key), Some(&value));
        assert_eq!(call.args.len(), 1, "only the one that was typed: {call:?}");
    }
}

#[test]
fn a_name_that_the_system_does_not_list_is_not_taken() {
    let c = cat();
    let mut form = new_form(&c, users_list());
    form.start();
    feed(&mut form, "users", 0);
    let s = feed(&mut form, "delete_user", 0);
    assert_eq!(field(&s).0, "uid");
    let s = feed(&mut form, "mallory", 0);
    assert_eq!(field(&s).0, "uid", "{}", s.text);
}
