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
    let a = c.action("prune_generations_nix").unwrap();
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
        &Call::new("prune_generations_nix")
            .with("keep", json!(3))
            .with("dry_run", json!(false)),
    );
    // the values that were not given are not in the sentence: their lines say what is missing
    assert_eq!(
        text.matches("ursine refuses to apply the prune without it")
            .count(),
        2,
        "{text}"
    );
    assert!(text.contains("so run the preview first"), "{text}");
}

/// The line of a choice and the confirmation of every action, as a person sees them: with no
/// value, and with an example of every value (the system lists readable). Printed for a reading
/// by a person: `cargo test -p assistant --test wording every_choice -- --nocapture`.
fn every_choice_line_and_confirmation() -> String {
    let c = cat();
    let opts = RenderOptions::default();
    let mut out = String::new();
    for a in c.actions() {
        let full = example_call(a, true);
        let lists = lists_for(a, &full);
        let inputs = ConfirmInputs {
            opts,
            lists: &lists,
            repeat: false,
        };
        out.push_str(&format!(
            "== {} ({})\n{}\n",
            a.name,
            if a.read_only { "read" } else { "change" },
            c.render_shown(&Call::new(&a.name), &opts)
        ));
        if !a.args.is_empty() {
            out.push_str(&format!("{}\n", c.confirmation_body(&full, &inputs)));
        } else if !a.read_only {
            let body = c.confirmation_body(&full, &inputs);
            out.push_str(
                &body
                    .lines()
                    .skip(1)
                    .map(|l| format!("{l}\n"))
                    .collect::<String>(),
            );
        }
        for x in &a.args {
            out.push_str(&format!("  ? {}\n", x.ask));
        }
    }
    out
}

#[test]
fn every_choice_line_and_confirmation_can_be_printed_for_a_reading() {
    let text = every_choice_line_and_confirmation();
    println!("{text}");
    assert_eq!(text.matches("\n== ").count() + 1, cat().actions().len());
}

/// The hard wordings of the third round of real conversations, as they read now: a line of a
/// choice says nothing about values nobody gave, and a listed value is said to be found.
#[test]
fn the_hard_wordings_of_the_third_round_read_plainly() {
    let c = cat();
    let opts = RenderOptions::default();
    let line = |call: &Call| c.render_shown(call, &opts);
    assert_eq!(
        line(&Call::new("set_network_ipv4")),
        "Set how a connection gets its internet addresses: automatic or fixed"
    );
    let fixed = Call::new("set_network_ipv4")
        .with("connection", json!("home"))
        .with("method", json!("static"))
        .with("addresses", json!(["10.1.2.40/24"]));
    assert_eq!(
        line(&fixed),
        "Set how the connection ‹home› gets its internet addresses: ‹fixed›, addresses ‹10.1.2.40/24›"
    );
    // what leaving the gateway and the name servers out does is still said on the confirmation
    let body = screen(&fixed);
    assert!(
        body.contains("The connection gets no gateway; one it had is removed."),
        "{body}"
    );
    assert!(
        body.contains("The connection gets no name servers of its own"),
        "{body}"
    );
    let all = Call::new("upgrade_nix").with("all", json!(true));
    assert_eq!(line(&all), "Upgrade ‹every package› in your Nix profile");
    let one = Call::new("upgrade_nix")
        .with("all", json!(false))
        .with("package", json!("htop"));
    assert_eq!(
        line(&one),
        "Upgrade ‹only the one named› in your Nix profile, package: ‹htop›"
    );
    assert_eq!(
        line(&Call::new("prune_generations_nix")),
        "Prune your Nix profile history to a number of the last generations, as a preview only or for real"
    );
    let mut lists = StaticLists::default();
    let zone = assistant::lists::ListEntry {
        name: "public".into(),
        value: json!("public"),
    };
    lists.0.insert("get_firewall.zones".into(), vec![zone]);
    let inputs = |lists| ConfirmInputs {
        opts,
        lists,
        repeat: false,
    };
    let close = |zone: &str| {
        Call::new("remove_firewall_port")
            .with("zone", json!(zone))
            .with("port", json!("23/tcp"))
    };
    let found = c.confirmation_body(&close("public"), &inputs(&lists));
    assert!(
        found.contains("\nFound on this computer: ‹public›."),
        "{found}"
    );
    assert!(
        found.contains("\nThe change stays after a restart. The firewall is reloaded, and rules that were only temporary are dropped."),
        "{found}"
    );
    let missing = c.confirmation_body(&close("nosuch"), &inputs(&lists));
    assert!(
        missing.contains("\nNot found on this computer: ‹nosuch›."),
        "{missing}"
    );
    let unchecked = c.confirmation_body(&close("public"), &inputs(&StaticLists::default()));
    assert!(
        unchecked
            .contains("\nThis computer could not say what it has, so ‹public› was not checked."),
        "{unchecked}"
    );
}
