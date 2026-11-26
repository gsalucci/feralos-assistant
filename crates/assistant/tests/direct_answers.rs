//! Direct answers for clear, short requests (`docs/designs/interaction-contract.md`, "When is a
//! candidate certain", amendment of 2026-11-24; measured in `docs/designs/dialogue-result.md`).
//! Three rules, each with the control that shows where it stops:
//! a read in the second place of the embedding ranking, behind a changing action of its own module;
//! a read of a request the embedding vote routed; and the place of a destructive action the request
//! has no verb for in a choice list.

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

struct Says(Value);
impl Proposer for Says {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
    }
}

struct Ranks(Vec<&'static str>);
impl Ranker for Ranks {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(self.0.iter().map(|s| s.to_string()).collect())
    }
}

struct Daemon;
impl Ursine for Daemon {
    fn execute(&mut self, _call: &Call) -> Result<String, String> {
        Ok("ok".into())
    }
}

/// The first screen for `request` when the model answers `answer` and the embedding ranking is
/// `ranking`.
fn first(request: &str, answer: Value, ranking: &[&'static str]) -> Reply {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(answer)),
        Box::new(Daemon),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranks(ranking.to_vec())));
    d.message(request, 1)
}

fn offered(r: &Reply) -> Vec<&str> {
    r.options.iter().map(|c| c.action.as_str()).collect()
}

/// The wording is not the bare name of the read (`is bluetooth on?` is, and runs by the rule of
/// `easy_requests.rs` whatever the ranking), so the embedding reading decides here.
#[test]
fn a_read_runs_from_the_second_place_behind_a_change_of_its_module() {
    let says = json!({"action": "get_bluetooth"});
    // (`is the bluetooth adapter on?` before the grammar of a certain request: `on` at the end is a
    // particle, which a look has no place for, so that request asks whatever the ranking)
    let r = first(
        "show the bluetooth adapter",
        says.clone(),
        &["set_bluetooth_power", "get_bluetooth"],
    );
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    // behind a change of another module the two readings do not agree on the module
    let r = first(
        "show the bluetooth adapter",
        says.clone(),
        &["set_wifi_enabled", "get_bluetooth"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // behind another read the embedding reading names a different answer to the question
    let r = first(
        "show the bluetooth adapter",
        says.clone(),
        &["list_disks", "get_bluetooth"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // the third place is not the second
    let r = first(
        "show the bluetooth adapter",
        says,
        &["set_bluetooth_power", "bluetooth_action", "get_bluetooth"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

#[test]
fn a_change_is_never_certain_from_the_second_place() {
    let says = json!({"action": "set_wifi_enabled", "enabled": false});
    let r = first(
        "turn off the wifi",
        says.clone(),
        &["set_wifi_enabled", "get_network"],
    );
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    let r = first(
        "turn off the wifi",
        says,
        &["connect_wifi", "set_wifi_enabled"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

#[test]
fn a_request_the_vote_routed_is_a_read_only_as_a_question() {
    // (the wording was `any snapshots from last week`: `week` is a word nothing in the system knows,
    // a time the read cannot apply, so that request is a choice since the one accounting rule)
    // the router declines this one (one word that only one module has, four content words, so
    // the easy case does not route it), the first two actions of the embedding ranking are in
    // its best module: the vote routes it
    let says = json!({"action": "list_snapshots"});
    let r = first(
        "any snapshots from the system",
        says.clone(),
        &["list_snapshots", "delete_snapshot"],
    );
    // since the grammar of a certain request (2026-11-26) a read is certain only as a question of
    // the closed shape of a look: `any`, `from` and `system` have no place in it, so the request the
    // vote routes asks; the vote rule stays, a request it routes still passes the grammar too
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // without the vote the request stays declined: the model is not asked, the person chooses
    let r = first(
        "any snapshots from the system",
        says,
        &["list_snapshots", "list_disks"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

#[test]
fn a_request_that_asks_which_manager_never_shows_a_change_as_certain() {
    let r = first(
        "put gimp on this box from the system packages",
        json!({"action": "install_apk", "package": "gimp"}),
        &["install_apk", "upgrade_apk_package", "list_apk"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert_eq!(offered(&r)[0], "install_apk");
}

#[test]
fn a_destructive_action_the_request_has_no_verb_for_comes_last() {
    let ranking = ["partition_delete", "format_disk", "list_disks"];
    let r = first(
        "how much space is left on my disk",
        json!({"action": "none"}),
        &ranking,
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    let o = offered(&r);
    assert_eq!(o[0], "list_disks", "{o:?}");
    let place = |a: &str| o.iter().position(|x| *x == a).expect(a);
    let cat = Catalog::builtin().unwrap();
    for (i, a) in o.iter().enumerate() {
        if !cat.action(a).unwrap().destructive {
            assert!(
                i < place("partition_delete") && i < place("format_disk"),
                "{o:?}"
            );
        }
    }
    // the two keep the order they had
    assert!(place("partition_delete") < place("format_disk"), "{o:?}");
}

#[test]
fn a_destructive_action_keeps_its_place_with_its_verb_or_as_the_models_answer() {
    let ranking = ["partition_delete", "format_disk", "list_disks"];
    // the request holds a word of the verb family of the first action
    let r = first(
        "delete partition 2 of my disk",
        json!({"action": "none"}),
        &ranking,
    );
    assert_eq!(offered(&r)[0], "partition_delete", "{}", r.text);
    // the model's own answer leads the list, as "The 'choose' list" has it
    let r = first(
        "how much space is left on my disk",
        json!({"action": "format_disk"}),
        &ranking,
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert_eq!(offered(&r)[0], "format_disk", "{}", r.text);
}

#[test]
fn a_destructive_action_of_a_request_routed_under_the_threshold_by_a_name_is_never_certain() {
    // the name of the manager routes `clean nix` although its score is under the threshold: the
    // garbage collection of the whole store is not shown as the one certain candidate
    let r = first(
        "clean nix",
        json!({"action": "store_gc_nix"}),
        &["store_gc_nix", "list_installed_nix"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

#[test]
fn a_change_of_a_request_the_router_declined_and_the_vote_routed_is_never_certain() {
    // the router declines this wording (no name of a manager, no cue, one module word, four content
    // words); the first two actions of the embedding ranking are in its best module: the vote routes it
    let r = first(
        "any snapshots from the system",
        json!({"action": "create_snapshot"}),
        &["create_snapshot", "list_snapshots"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}
