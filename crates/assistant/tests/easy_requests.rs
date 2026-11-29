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
    first_with(request, answer, ranking, StaticLists::default())
}

fn first_with(request: &str, answer: Value, ranking: &[&'static str], lists: StaticLists) -> Reply {
    first_params(request, answer, ranking, lists, Params::default())
}

fn first_params(
    request: &str,
    answer: Value,
    ranking: &[&'static str],
    lists: StaticLists,
    params: Params,
) -> Reply {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(answer)),
        Box::new(Daemon),
        Box::new(lists),
        params,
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
    // a request with a word beyond the name that the router did not choose by its score is read
    // by the embedding model as before (one the router did choose is named by the code reading)
    let r = first_params(
        "which services are running",
        says,
        &ranking,
        StaticLists::default(),
        Params {
            router_threshold: 9.0,
            ..Params::default()
        },
    );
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
    // the route is the easy case here (the threshold above the score)
    let r = first_params(
        "create snapshot",
        json!({"action": "create_snapshot"}),
        &["list_snapshots", "create_snapshot"],
        StaticLists::default(),
        Params {
            router_threshold: 9.0,
            ..Params::default()
        },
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
    for request in ["list users", "show the users"] {
        let r = first(request, says.clone(), &ranking);
        assert_eq!(r.tag, Tag::RunRead, "{request}: {}", r.text);
    }
    // the name of the module alone is no question: it ran the read before the grammar of a certain
    // request (2026-11-26); `do i have` opens a question since the owner's decision of the same day
    let r = first("users", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::Choose, "users: {}", r.text);
    let r = first("what users do i have", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::RunRead, "what users do i have: {}", r.text);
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
    // the changing partner is helped only by what the request says: the order to cancel is a word
    // of it that its partner lacks, so its confirmation opens (the destructive verb is there)
    let order = json!({"action": "cancel_printer_jobs"});
    let r = first(
        "cancel the print jobs",
        order.clone(),
        &["cancel_printer_jobs", "printer_jobs"],
    );
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    let r = first(
        "print jobs",
        order,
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
    // a name with the words of the request above the threshold is as certain as before (`install hut
    // from alpine` asks since the grammar of a certain request: the name of the manager after the
    // order is no part of it)
    // (since the eleventh round `hut`, a name no list holds, is hidden from the model: the order is certain;
    // since 2026-11-29 the code carries the typed word into the call, which goes to its confirmation)
    let r = first("install the alpine package hut", says, &ranking);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert!(r.text.contains("Install the Alpine package ‹hut›"), "{}", r.text);
}

/// A similar pair is settled by what the request itself says. Installing by a reverse-domain
/// identifier names no remote, no update and no information request, so `install_flatpak` is the
/// only action that fits and its confirmation opens; one word of a partner (`update`) makes it a
/// choice again.
#[test]
fn a_pair_is_settled_by_the_word_of_the_action() {
    let says = json!({"action": "install_flatpak", "app_id": "org.example.Viewer"});
    let ranking = ["install_flatpak", "remove_flatpak"];
    // (since the eleventh round the identifier is hidden from the model, no list holding it: the order is
    // certain by the words of the action; since 2026-11-29 the typed identifier is carried into the call and
    // confirmed)
    let r = first(
        "install the flatpak org.example.Viewer",
        says.clone(),
        &ranking,
    );
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert!(r.text.contains("org.example.Viewer"), "{}", r.text);
    let r = first(
        "update and install the flatpak org.example.Viewer",
        says,
        &ranking,
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // a bare verb says nothing that tells one action of the family from another
    let r = first(
        "remove",
        json!({"action": "remove_flatpak"}),
        &["remove_flatpak", "remove_flatpak_remote"],
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// An action with a port value is told from the service action by the value of a shape the
/// partner does not take; naming a service brings the pair back as a choice.
#[test]
fn a_port_request_is_told_from_the_service_request() {
    let public = || assistant::lists::ListEntry {
        name: "public".into(),
        value: json!("public"),
    };
    let zones = || {
        StaticLists(
            [
                ("get_firewall.zones".to_string(), vec![public()]),
                ("get_firewall.default_zone".to_string(), vec![public()]),
            ]
            .into(),
        )
    };
    let says = json!({"action": "add_firewall_port", "port": "8080/tcp"});
    let ranking = ["add_firewall_port", "add_firewall_service"];
    // (since the eleventh round the port is hidden as every number is: the order is certain by the word
    // `port`; since 2026-11-29 the typed port, a plain text with a shape check, is carried into the call and confirmed)
    let r = first_with("open port 8080/tcp", says.clone(), &ranking, zones());
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert!(r.text.contains("‹8080/tcp›"), "{}", r.text);
    let r = first_with("open the service port 8080/tcp", says, &ranking, zones());
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// The model answers the list of users for an order to add one, and the embedding ranking puts the
/// change of the module first: the read passes behind the change only for a request that is no
/// command.
#[test]
fn a_read_never_passes_behind_a_change_for_an_order() {
    let says = json!({"action": "list_users"});
    let ranking = ["create_user", "list_users"];
    let r = first("add user maria", says.clone(), &ranking);
    assert_ne!(r.tag, Tag::RunRead, "{}", r.text);
    // a question about the users still runs the read (`which users are there` asks since the
    // grammar of a certain request: `there` has no place in a look)
    let r = first("show the users", says, &ranking);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
}

/// A turn-on request for a flag says "on": the flag is grounded true and the change is one
/// confirm screen. A request that says both values grounds nothing and asks.
#[test]
fn a_turn_on_request_for_a_flag_grounds_true() {
    let ranking = ["set_bluetooth_power"];
    let says = json!({"action": "set_bluetooth_power", "on": true});
    let r = first("turn on bluetooth", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert_eq!(r.call.as_ref().unwrap().args["on"], json!(true));
    let r = first("turn bluetooth on or off", says, &ranking);
    assert_ne!(r.tag, Tag::Confirm, "{}", r.text);
}

/// A read whose model answer asks an optional value runs directly; a change that asks one still asks.
#[test]
fn an_optional_value_is_asked_for_a_change_and_not_for_a_read() {
    let says = json!({"action": "diff_closures_nix", "ask": "generation"});
    let r = first("show the closure diff", says, &["diff_closures_nix"]);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
}

#[test]
fn a_change_still_asks_an_optional_value_the_model_asks() {
    let says = json!({"action": "upgrade_nix", "ask": "package"});
    let r = first("upgrade nix packages", says, &["upgrade_nix"]);
    assert_eq!(r.tag, Tag::FillIn, "{}", r.text);
}

/// The router chose the module by its score and the request says the action in the action's own
/// words (a nix install of a package), but the embedding model ranks `install_nix` seventh. The
/// code reading of the request stands in for the embedding reading: one confirm screen, not a
/// choice. It never stands in where the route is the easy case, where two actions tie, or where a
/// destructive action has no word of its verb family in the request.
#[test]
fn the_code_reading_stands_in_when_the_router_chose_the_module() {
    let ranking = [
        "list_installed_nix",
        "search_nix",
        "list_nix_repositories",
        "add_nix_repository",
        "remove_nix_repository",
        "list_nix_updates",
        "install_nix",
    ];
    let says = json!({"action": "install_nix", "package": "ripgrep"});
    // (`install ripgrep with nix` before the grammar of a certain request: the name of the manager
    // after the order is no part of it)
    let request = "install the nix package ripgrep";
    let r = first(request, says.clone(), &ranking);
    // (since the eleventh round the package, a name no list holds, is hidden; since 2026-11-29 it is carried
    // into the call and confirmed)
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert!(r.text.contains("‹ripgrep›"), "{}", r.text);
    // the same request routed by the easy case (the threshold above its score): a choice. (Changed
    // in the second critic round: a nix request under the threshold is placed by the manager's name,
    // which the vote condition already refuses for a change, so it never reached the clause of the
    // easy case; the request below does, and is certain without that clause.)
    let ranking = [
        "get_bluetooth",
        "scan_bluetooth",
        "bluetooth_action",
        "list_printers",
        "get_network",
        "status",
        "set_bluetooth_power",
    ];
    let says = json!({"action": "set_bluetooth_power", "on": false});
    let request = "turn bluetooth off";
    let r = first(request, says.clone(), &ranking);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    let params = Params {
        router_threshold: 20.0,
        ..Params::default()
    };
    let r = first_params(request, says, &ranking, StaticLists::default(), params);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// Two actions of the module the code count cannot tell apart stay a choice.
#[test]
fn a_tie_in_the_code_reading_stays_a_choice() {
    let ranking = [
        "list_installed_nix",
        "search_nix",
        "remove_nix",
        "remove_all_nix",
    ];
    let r = first(
        "remove ripgrep with nix",
        json!({"action": "remove_nix", "package": "ripgrep"}),
        &ranking,
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// A destructive answer needs a word of its verb family in the request, also when the code reading
/// names it: `Mutant::NoVerbTest` is the control that shows the verb condition is what decides.
#[test]
fn the_code_reading_never_replaces_the_verb_of_a_destructive_action() {
    let ranking = [
        "list_installed_nix",
        "search_nix",
        "list_nix_repositories",
        "add_nix_repository",
        "remove_nix_repository",
        "list_nix_updates",
        "install_nix",
        "remove_nix",
        "store_gc_nix",
    ];
    let says = json!({"action": "store_gc_nix"});
    // (the store is no object of the collection since the fifth critic round: it deletes the unused files)
    let r = first("clean the unused files in the nix store", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    let r = first("the nix store", says.clone(), &ranking);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    // the grammar of a certain request asks for the verb as the order too (`the nix store` has none):
    // without the grammar the verb condition still stops the request on its own, and only without
    // both is it certain
    let with = |mutant: Mutant| {
        let params = Params { mutant, ..Params::default() };
        first_params("the nix store", says.clone(), &ranking, StaticLists::default(), params).tag
    };
    assert_eq!(with(Mutant::NoAccounting), Tag::Choose, "the verb condition alone");
    assert_eq!(with(Mutant::NoVerbNoAccounting), Tag::Confirm, "control");
}

/// A machine that lists the made-up service `zorbd`.
fn zorb_lists() -> StaticLists {
    StaticLists(std::collections::BTreeMap::from([
        (
            "list_services.services".to_string(),
            vec![assistant::lists::ListEntry {
                name: "zorbd".into(),
                value: json!("zorbd"),
            }],
        ),
        (
            "list_disks.devices".to_string(),
            vec![assistant::lists::ListEntry {
                name: "/dev/sdz".into(),
                value: json!("/dev/sdz"),
            }],
        ),
    ]))
}

/// `restart zorbd` names a service the machine lists next to the cue of a service operation: one
/// confirm screen with the right action, although the embedding ranking is led by a firewall
/// action. A name the machine does not list, or a list that cannot be read, stays a choice.
#[test]
fn a_listed_service_with_an_operation_is_one_confirm_screen() {
    let ranking = ["reload_firewall", "service_action"];
    let says = |name: &str| json!({"action": "service_action", "name": name, "op": "restart"});
    let r = first_with("restart zorbd", says("zorbd"), &ranking, zorb_lists());
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert!(
        r.text.contains("zorbd") && r.text.contains("estart"),
        "{}",
        r.text
    );
    let r = first_with("restart yarbd", says("yarbd"), &ranking, zorb_lists());
    assert_eq!(r.tag, Tag::Choose, "unlisted: {}", r.text);
    let r = first_with(
        "restart zorbd",
        says("zorbd"),
        &ranking,
        StaticLists::default(),
    );
    assert_eq!(r.tag, Tag::Choose, "unreadable list: {}", r.text);
    // the model answers a different operation than the one the request cues: no cue grounds it
    let r = first_with(
        "restart zorbd",
        json!({"action": "service_action", "name": "zorbd", "op": "stop"}),
        &ranking,
        zorb_lists(),
    );
    assert_eq!(r.tag, Tag::Choose, "operation not in the words: {}", r.text);
}

/// The clause names no destructive action: `format /dev/sdz ext4` has a listed device and the cue
/// of a filesystem, and still names no module.
#[test]
fn a_destructive_action_with_a_listed_value_names_no_module() {
    let cat = Catalog::builtin().unwrap();
    let lists = zorb_lists();
    let named = |m: &str, r: &str| assistant::router::named_by_list(&cat, &lists, m, r);
    assert!(named("services", "restart zorbd"));
    assert!(!named("services", "restart yarbd"));
    assert!(!named("disks", "format /dev/sdz ext4"));
    let none = StaticLists::default();
    assert!(!assistant::router::named_by_list(
        &cat,
        &none,
        "services",
        "restart zorbd"
    ));
}

/// A yes or no question about a state of a module with one status read is the name of that read:
/// the read runs although the embedding model ranks a change first. An order is not a question.
#[test]
fn a_status_question_runs_the_status_read() {
    let says = json!({"action": "apparmor_status"});
    let ranking = ["apparmor_set_mode", "apparmor_status"];
    for request in ["show the apparmor state", "what is the apparmor state"] {
        let r = first(request, says.clone(), &ranking);
        assert_eq!(r.tag, Tag::RunRead, "{request}: {}", r.text);
    }
    // the rule names the read; the question grammar decides: `on` is a state the read reports since
    // the owner's decision of 2026-11-26, `enforcing` is no word of `state_words`, so it asks
    for (request, tag) in [("is apparmor on", Tag::RunRead), ("are my apparmor profiles enforcing", Tag::Choose)] {
        assert!(assistant::router::status_question(&builtin_tools(), request).is_some(), "{request}");
        let r = first(request, says.clone(), &ranking);
        assert_eq!(r.tag, tag, "{request}: {}", r.text);
    }
    // an extra word that is neither the module, its sentence nor a state: not this rule
    assert!(assistant::router::status_question(
        &builtin_tools(),
        "is apparmor going to crash my banana"
    )
    .is_none());
    // an order never opens with a question word
    assert!(assistant::router::status_question(&builtin_tools(), "turn apparmor on").is_none());
    let r = first(
        "turn apparmor on",
        json!({"action": "apparmor_set_mode", "mode": "enforce"}),
        &ranking,
    );
    assert_ne!(r.tag, Tag::RunRead, "{}", r.text);
}

/// A module with no single status read is left alone: `users` has none.
#[test]
fn a_question_about_a_module_without_a_status_read_is_unchanged() {
    assert!(assistant::router::status_question(&builtin_tools(), "are the users enabled").is_none());
}

/// A plural noun is the same word as its singular for the code reading: "delete old snapshots"
/// matches `delete_snapshot` as well as `delete_snapshots`, so nothing stands in for the embedding
/// and the destructive delete-all is not shown as the single candidate.
#[test]
fn a_plural_noun_does_not_tell_one_delete_from_delete_all() {
    let ranking = [
        "list_snapshots",
        "delete_snapshot",
        "delete_snapshots",
        "create_snapshot",
    ];
    let r = first(
        "delete old snapshots",
        json!({"action": "delete_snapshots"}),
        &ranking,
    );
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
}

/// A password policy is no matter of a system account: the router leaves the request to the
/// embedding vote and no change of a password stands as the single candidate. The control, a plain
/// request to change a password, still reaches the form of the password change.
#[test]
fn a_password_policy_is_no_request_to_set_a_password() {
    let says = json!({"action": "set_password"});
    let ranking = ["set_password", "list_users", "create_user"];
    let r = first(
        "change the root password policy to require twelve characters",
        says.clone(),
        &ranking,
    );
    assert_ne!(r.tag, Tag::FillIn, "{}", r.text);
    assert_ne!(r.tag, Tag::Confirm, "{}", r.text);
    // the control names a password and gives none: the hidden prompt for it (Rule S)
    let r = first("change my password", says, &ranking);
    assert_eq!(r.tag, Tag::Secret, "control: {}", r.text);
}

/// The sign "all" settles a similar pair only when every word of the request is accounted for: a
/// qualifier after it (`except firefox`, `but keep`, `but not`) turns "all" into "some".
#[test]
fn a_qualifier_after_all_keeps_a_destructive_pair_a_choice() {
    let nix = ["remove_all_nix", "remove_nix", "list_installed_nix", "search_nix"];
    let says = json!({"action": "remove_all_nix"});
    for request in [
        "remove all nix packages except firefox",
        "remove all my nix packages but keep firefox",
    ] {
        let r = first(request, says.clone(), &nix);
        assert_eq!(r.tag, Tag::Choose, "{request}: {}", r.text);
    }
    let apk = ["upgrade_apk", "upgrade_apk_package", "list_apk_updates"];
    let says = json!({"action": "upgrade_apk"});
    for request in [
        "upgrade all apk packages except linux-lts",
        "upgrade all apk packages but not the kernel",
    ] {
        let r = first(request, says.clone(), &apk);
        assert_eq!(r.tag, Tag::Choose, "{request}: {}", r.text);
    }
}

/// A question or a refusal asks for no change: the code reading and the list reading do not make
/// a change certain for it.
#[test]
fn a_question_or_a_refusal_is_never_a_certain_change_by_the_code() {
    let ranking = [
        "list_installed_nix",
        "search_nix",
        "list_nix_repositories",
        "add_nix_repository",
        "remove_nix_repository",
        "list_nix_updates",
        "install_nix",
    ];
    let says = json!({"action": "install_nix", "package": "ripgrep"});
    for request in [
        "can i install ripgrep with nix?",
        "did i install ripgrep with nix",
        "do not install ripgrep with nix",
    ] {
        let r = first(request, says.clone(), &ranking);
        assert_eq!(r.tag, Tag::Choose, "{request}: {}", r.text);
    }
    let ranking = ["list_services", "reload_firewall", "set_firewall_enabled"];
    for (request, op) in [
        ("why did zorbd restart", "restart"),
        ("do not restart zorbd", "restart"),
        ("never stop zorbd", "stop"),
    ] {
        let says = json!({"action": "service_action", "name": "zorbd", "op": op});
        let r = first_with(request, says, &ranking, zorb_lists());
        assert_eq!(r.tag, Tag::Choose, "{request}: {}", r.text);
    }
    // (the router may name the services module by the listed `zorbd`: the accounting rule of
    // the change, not a list of words in the router, keeps each of these a choice)
}

fn two_services() -> StaticLists {
    let entry = |n: &str| assistant::lists::ListEntry {
        name: n.into(),
        value: json!(n),
    };
    StaticLists(std::collections::BTreeMap::from([(
        "list_services.services".to_string(),
        vec![entry("sshd"), entry("cupsd")],
    )]))
}

/// A change that drops a service the person named is no certain action: `stop sshd and cupsd`
/// answered by the stop of `sshd` alone is a choice, by either reading. The control names one.
#[test]
fn a_listed_name_the_answer_drops_keeps_the_change_a_choice() {
    let says = json!({"action": "service_action", "name": "sshd", "op": "stop"});
    for ranking in [
        &["service_action", "list_services"][..],
        &["list_services"][..],
    ] {
        for request in ["stop sshd and cupsd", "stop sshd cupsd"] {
            let r = first_with(request, says.clone(), ranking, two_services());
            assert_eq!(r.tag, Tag::Choose, "{request} {ranking:?}: {}", r.text);
        }
    }
    let r = first_with(
        "stop sshd",
        says,
        &["service_action", "list_services"],
        two_services(),
    );
    assert_eq!(r.tag, Tag::Confirm, "control: {}", r.text);
}

/// A word the system module only counts double (`computer`, `shutdown`, `power`) is no name of it:
/// a yes or no question about power is no question for the version read `status`. The embedding
/// reading stays, so the request is a choice between the power actions and the daemon.
#[test]
fn a_question_about_power_is_no_state_question_for_the_status_read() {
    let ranking = ["poweroff", "reboot"];
    for request in ["is the computer shutting down", "is the machine powered on"] {
        let r = first(request, json!({"action": "status"}), &ranking);
        assert_ne!(r.tag, Tag::RunRead, "{request}: {}", r.text);
    }
}
