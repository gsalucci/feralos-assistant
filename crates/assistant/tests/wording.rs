//! Wording facts checked against the daemon's handlers (ursine v0.48.0): the sentences people approve
//! must state what the daemon does with the values the type allows, empty lists included.

mod support;

use assistant::catalog::Call;
use assistant::lists::StaticLists;
use assistant::render::{ConfirmInputs, RenderOptions};
use serde_json::json;
use support::*;

fn screen(call: &Call) -> String {
    let lists = StaticLists::default();
    cat().confirmation_body(
        call,
        &ConfirmInputs {
            opts: RenderOptions::default(),
            lists: &lists,
            repeat: false,
        },
    )
}

#[test]
fn an_empty_source_list_of_delete_snapshots_is_said_to_delete_everything() {
    // snapshots/mod.rs: `sources.is_empty() || sources.contains(..)` selects every snapshot.
    let c = cat();
    let a = c.action("delete_snapshots").unwrap();
    // the guided form refuses an empty list, so "all" cannot be reached by it
    assert!(!a.arg("sources").unwrap().allow_empty);
    let text = screen(&Call::new("delete_snapshots").with("sources", json!([])));
    assert!(
        text.contains("An empty list means every snapshot of every source subvolume"),
        "{text}"
    );
}

#[test]
fn an_empty_group_list_of_set_groups_is_said_to_remove_every_other_group() {
    // users/groups.rs `set_groups` replaces the supplementary groups by exactly the list.
    let c = cat();
    assert!(
        !c.action("set_groups")
            .unwrap()
            .arg("groups")
            .unwrap()
            .allow_empty
    );
    let text = screen(
        &Call::new("set_groups")
            .with("uid", json!(1001))
            .with("groups", json!([])),
    );
    assert!(
        text.contains("an empty list removes the user from all of them"),
        "{text}"
    );
}

#[test]
fn applying_a_prune_says_it_needs_the_values_of_a_preview() {
    // packages_nix/mod.rs: an apply without `expected_current` and `expected_delete` is refused.
    let c = cat();
    let a = c.action("prune_generations").unwrap();
    for arg in ["expected_current", "expected_delete"] {
        let x = a.arg(arg).unwrap();
        assert!(!x.required);
        assert!(x
            .default_effect
            .as_deref()
            .unwrap()
            .contains("preview first"));
    }
    let text = screen(
        &Call::new("prune_generations")
            .with("keep", json!(3))
            .with("dry_run", json!(false)),
    );
    assert!(
        text.contains("values from a preview that applying needs"),
        "{text}"
    );
    assert!(text.contains("so run the preview first"), "{text}");
}
