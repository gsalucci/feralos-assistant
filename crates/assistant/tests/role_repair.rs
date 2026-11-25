//! Role repair in grounding: a value the line holds but the model put in the wrong argument goes
//! to the one other required argument whose strict shape it has, so the form asks only what is
//! truly missing. Never for a word, never when two arguments fit.

use assistant::catalog::{Args, Catalog};
use assistant::ground::evaluate;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

fn run(action: &str, proposed: Value, line: &str) -> assistant::ground::Eval {
    let cat = Catalog::builtin().unwrap();
    let args: Args = proposed.as_object().unwrap().clone().into_iter().collect();
    evaluate(&cat, cat.action(action).unwrap(), &args, line, &StaticLists::default())
}

#[test]
fn flake_reference_in_the_name_slot_becomes_the_address() {
    let line = "register github:NixOS/nixpkgs/release-25.05 as a nix repository";
    let ev = run(
        "add_nix_repository",
        json!({"name": "github:NixOS/nixpkgs/release-25.05",
               "url": "https://github.com/NixOS/nixpkgs/releases/download/release-25.05"}),
        line,
    );
    assert_eq!(ev.sent.get("url"), Some(&json!("github:NixOS/nixpkgs/release-25.05")));
    assert_eq!(ev.fill, vec!["name".to_string()]);
}

#[test]
fn an_optional_argument_is_never_a_repair_target() {
    // gateway and dns both have the shape ip but are optional, and two fit: nothing is moved
    let ev = run(
        "set_network_ipv4",
        json!({"connection": "10.0.0.1", "method": "manual"}),
        "set the network to 10.0.0.1",
    );
    assert!(ev.sent.get("gateway").is_none() && ev.sent.get("dns").is_none(), "{ev:?}");
}

#[test]
fn a_plain_word_is_never_moved() {
    // `name` has the shape word, not a strict shape: the invented address stays unsent
    let ev = run(
        "add_nix_repository",
        json!({"name": "mine", "url": "https://invented.example/x"}),
        "add mine as a nix repository",
    );
    assert!(ev.sent.get("url").is_none(), "{ev:?}");
}
