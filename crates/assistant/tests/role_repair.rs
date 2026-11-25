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
    evaluate(
        &cat,
        cat.action(action).unwrap(),
        &args,
        line,
        &StaticLists::default(),
    )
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
    assert_eq!(
        ev.sent.get("url"),
        Some(&json!("github:NixOS/nixpkgs/release-25.05"))
    );
    assert_eq!(ev.fill, vec!["name".to_string()]);
}

#[test]
fn a_plain_word_is_never_moved() {
    // `name` takes a word and is required and empty; `url` holds a word its own shape refuses.
    // Only a strict shape (address, path, ip, port) is a reason to move a value: a word is not
    let ev = run(
        "add_nix_repository",
        json!({"url": "mine"}),
        "add mine as a nix repository",
    );
    assert!(ev.sent.get("name").is_none(), "{ev:?}");
}

#[test]
fn an_optional_argument_is_never_a_repair_target() {
    // `gateway` is the one empty single-text argument with the shape ip, but it is optional;
    // `connection` holds an address that is no connection of the system. The address is not moved
    // to `gateway`: the form asks for the connection.
    let ev = run(
        "set_network_ipv4",
        json!({"connection": "10.0.0.2", "method": "manual"}),
        "set the network to manual with 10.0.0.2",
    );
    assert!(ev.sent.get("gateway").is_none(), "{ev:?}");
    assert!(ev.fill.contains(&"connection".to_string()), "{ev:?}");
}
