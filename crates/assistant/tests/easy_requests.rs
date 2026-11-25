//! Easy requests work out of the box (`docs/designs/interaction-contract.md`, "When is a candidate
//! certain", amendment "easy requests"; measured in `docs/designs/routed-strategy.md`, "Easy
//! requests, 2026-11-24"). Three rules, each with the control that shows where it stops: the name
//! of a read is a reading of its own; a request that is the name of a read, or that is short and
//! names its module, is routed under the threshold; and such a route is never certain for a
//! destructive action.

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

/// `list services` is the name of `list_services`. The embedding model ranks it third, behind two
/// changes, and the request got a choice of five although the model answered the read.
#[test]
fn the_name_of_a_read_stands_in_for_the_embedding_reading() {
    let ranking = ["service_action", "set_firewall_enabled", "list_services"];
    let says = json!({"action": "list_services"});
    let r = first("list services", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    // a request with a word beyond the name is read by the embedding model as before
    let r = first("which services are running", says, &ranking);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // the model answers another read than the one named: no reading agrees with it
    let r = first(
        "list groups",
        json!({"action": "list_users"}),
        &["set_groups", "create_user", "list_users"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// The name of a change is no reading: `create a snapshot` behind another action stays a choice.
#[test]
fn the_name_of_a_change_is_no_reading() {
    let r = first(
        "create snapshot",
        json!({"action": "create_snapshot"}),
        &["list_snapshots", "create_snapshot"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert_eq!(offered(&r)[0], "create_snapshot");
}

/// `list_flatpak_remotes` is in a similar pair, so every request that landed on it was a choice
/// between the pair. The request that is its name runs it.
#[test]
fn the_name_of_a_read_passes_the_similar_pair_rule() {
    let says = json!({"action": "list_flatpak_remotes"});
    let ranking = ["list_flatpak_remotes", "add_flatpak_remote"];
    let r = first("flatpak remotes", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    let r = first("which flatpak remotes are set up", says, &ranking);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// `list users` scores 3.27 for the users module, under the 4.5 of the router, and the embedding
/// ranking does not vote for the module (its second action is of another one): the request was
/// declined and got the choice list of a declined request.
#[test]
fn a_request_that_is_the_name_of_a_read_runs_under_the_threshold() {
    let says = json!({"action": "list_users"});
    let ranking = ["create_user", "list_disks", "list_users"];
    for request in ["list users", "users", "what users do i have"] {
        let r = first(request, says.clone(), &ranking);
        assert_eq!(r.tag, Tag::RunRead, "{request}: {}", r.text);
    }
    // not the name of a read and no module named in three words: declined as before
    let r = first("who can log in on this computer today", says, &ranking);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// `add user maria` names the users module (3.45): it goes there, the model answers, and the
/// change reaches its first question, where it was a choice of five before, also when the
/// embedding vote would have routed it (a change of a voted request is never certain).
#[test]
fn a_short_request_that_names_its_module_reaches_its_change() {
    let says = json!({"action": "create_user", "name": "maria"});
    for ranking in [["create_user", "list_disks"], ["create_user", "list_users"]] {
        let r = first("add user maria", says.clone(), &ranking);
        assert_eq!(r.tag, Tag::FillIn, "{}", r.text);
    }
    // the embedding reading still has to agree: the easy route adds no reading for a change
    let r = first("add user maria", says, &["list_users", "create_user"]);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// A request the easy case routed is under the threshold all the same: its destructive candidate
/// is never certain, with every reading agreeing and the verb in the request. The person picks it
/// from the list, first line, and confirms as always.
#[test]
fn a_destructive_action_of_an_easy_route_is_never_certain() {
    let r = first(
        "delete user tom",
        json!({"action": "delete_user", "name": "tom"}),
        &["delete_user", "list_disks"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert_eq!(offered(&r)[0], "delete_user");
}

/// `printer_jobs` and `cancel_printer_jobs` are a similar pair, so `show print jobs` was a choice
/// between the two although the model and the embedding model both read "show". A read whose
/// partners all change something runs when the embedding model ranks it first.
#[test]
fn a_read_paired_with_changes_only_runs_when_the_embedding_ranks_it_first() {
    let says = json!({"action": "printer_jobs"});
    let r = first(
        "show print jobs",
        says.clone(),
        &["printer_jobs", "cancel_printer_jobs"],
    );
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    // behind its partner the embedding model reads "change it": the pair is a choice
    let r = first(
        "show print jobs",
        says,
        &["cancel_printer_jobs", "printer_jobs"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // the changing partner is never helped
    let r = first(
        "cancel the print jobs",
        json!({"action": "cancel_printer_jobs"}),
        &["cancel_printer_jobs", "printer_jobs"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // a read with a read among its partners stays a choice between the pair
    let r = first(
        "which flatpak remotes are set up",
        json!({"action": "list_flatpak_remotes"}),
        &["list_flatpak_remotes", "add_flatpak_remote"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// A package manager's name places a request under the threshold, but a change that only the name
/// places is not certain: `get me an alpine hut` scores 3.29 for the Alpine packages by the word
/// `alpine` alone, and the model and the embedding ranking (written here) both name an install.
/// Under the floor of out-of-scope requests the name places nothing at all.
#[test]
fn a_change_only_a_manager_name_placed_is_not_certain() {
    let says = json!({"action": "install_apk", "package": "hut"});
    let ranking = ["install_apk", "search_apk", "list_apk"];
    for request in ["get me an alpine hut", "book an alpine hut for the weekend"] {
        let r = first(request, says.clone(), &ranking);
        assert_eq!(r.tag, Tag::Choose, "{request}: {}", r.text);
    }
    // a name with the words of the request above the threshold is as certain as before
    let r = first("install hut from alpine", says, &ranking);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
}
