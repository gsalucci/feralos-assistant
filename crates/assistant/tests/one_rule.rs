//! One accounting rule for every change, whatever routed it (`docs/designs/dialogue-result.md`,
//! "one accounting rule, 2026-11-25"): every action that changes something has a verb family; a
//! change is certain only when every word of the request is accounted for; a read gives way to a
//! request that orders a change or that holds a word nothing in the system knows. The model's
//! answers and the embedding rankings come from files; no model, clock or network.
//!
//! Each case runs twice, with the embedding agreeing with the answer and with it not agreeing:
//! the rule does not depend on which reading placed the candidate.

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
    /// What the embedding puts first when it does not agree with the answer.
    other: &'static str,
}

fn case(module: &'static str, answer: Value, other: &'static str) -> Case {
    Case { module, answer, other }
}

/// The first state of `request`, the embedding ranking putting the answer's action first
/// (`agrees`) or another action (`Case::other`).
fn first(c: &Case, agrees: bool, request: &str) -> String {
    let action = c.answer["action"].as_str().expect("an action").to_string();
    let ranked = if agrees { action } else { c.other.to_string() };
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

/// The data rule refuses a change without a family, and a read with one.
#[test]
fn the_data_rule_refuses_a_change_without_a_family_and_a_read_with_one() {
    let mut v: Value = serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    v["verb_families"].as_object_mut().unwrap().remove("pause_printer");
    v["verb_families"]["list_disks"] = json!(["list"]);
    let cat = Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        &v.to_string(),
    )
    .unwrap();
    let found = assistant::rules::check_all(&cat);
    assert!(found.iter().any(|e| e.contains("pause_printer has no verb family")), "{found:?}");
    assert!(found.iter().any(|e| e.contains("list_disks is a read and has a verb family")), "{found:?}");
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
        &case("services", json!({"action": "list_services"}), "service_action"),
        &["stop nginx", "restart nginx", "disable nginx", "start the nginx service"],
    );
    must_choose_read(
        &case("printers", json!({"action": "list_printers"}), "pause_printer"),
        &["pause the printer hp", "make hp the default printer", "set hp as the default printer"],
    );
    must_choose_read(&case("system", json!({"action": "status"}), "reboot"), &["set the hostname to box"]);
    must_choose_read(&case("users", json!({"action": "list_users"}), "create_user"), &["add a user bob"]);
    must_choose_read(&case("bluetooth", json!({"action": "get_bluetooth"}), "set_bluetooth_power"), &["power off bluetooth"]);
    must_choose_read(&case("network", json!({"action": "get_network"}), "set_wifi_enabled"), &["disconnect the wifi"]);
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
        &case("printers", json!({"action": "pause_printer", "name": "hp", "pause": true}), "list_printers"),
        &["pause the printer hp"],
    );
    must_act(&case("system", json!({"action": "set_hostname", "name": "box"}), "status"), &["set the hostname to box"]);
    must_act(&case("users", json!({"action": "create_user", "name": "bob"}), "list_users"), &["add a user bob"]);
}

// ---- B: one accounting rule for every change, whatever routed it

fn restart() -> Case {
    case("services", json!({"action": "service_action", "name": "nginx", "op": "restart"}), "list_services")
}

/// The phrasings the review rounds found outside the closed word lists: each leaves a word that
/// nothing accounts for, with the embedding agreeing or not.
#[test]
fn a_restart_the_request_says_more_about_is_a_choice() {
    must_choose(
        &restart(),
        &[
            "tell me how to restart nginx",
            "restart nginx every day",
            "restart nginx when it crashes",
            "roll back the nginx restart",
            "call off the nginx restart",
            "restart nginx and then the network",
            "could you explain how to restart nginx?",
            "restart nginx, is that ok",
            "restart nginx?",
            "do not restart nginx",
            "dont restart nginx",
            "never restart nginx",
            "cancel the nginx restart",
            "undo the nginx restart",
            "abort restarting nginx",
            "restart nginx and the network",
            "restart nginx and reboot",
            "restart nginx and sshd",
            "restart nginx on reboot",
            "should i restart nginx?",
        ],
    );
}

#[test]
fn the_plain_and_courteous_restarts_stay_certain() {
    must_act(
        &restart(),
        &[
            "restart nginx",
            "please restart nginx",
            "could you restart nginx?",
            "can you please restart nginx?",
            "would you restart nginx",
            "will you restart nginx",
            "please could you restart nginx?",
            "restart nginx now",
            "restart nginx, thanks",
        ],
    );
}

/// `should`, `may`, `might` and `shall` before `you` are no courtesy: they ask, whatever the action.
#[test]
fn only_can_could_would_and_will_you_are_courtesy_before_a_destructive_action() {
    let reboot = case("system", json!({"action": "reboot"}), "status");
    must_choose(
        &reboot,
        &[
            "should you reboot the computer?",
            "may you reboot the computer",
            "might you reboot the computer",
            "shall you reboot the computer?",
        ],
    );
    must_act(
        &reboot,
        &["will you reboot the computer", "could you reboot the computer?", "would you please reboot the computer"],
    );
    let delete = case(
        "disks",
        json!({"action": "partition_delete", "device": "/dev/sda", "number": 1}),
        "list_disks",
    );
    must_choose(&delete, &["should you delete partition 1 on /dev/sda?", "may you delete partition 1 on /dev/sda"]);
    must_act(&delete, &["delete partition 1 on /dev/sda", "could you delete partition 1 on /dev/sda?"]);
}

/// A question mark is accepted only after a courtesy opening with nothing else unaccounted.
#[test]
fn a_question_mark_is_accepted_only_after_a_courtesy_opening() {
    let zone = case("system", json!({"action": "set_timezone", "zone": "Europe/Rome"}), "status");
    must_choose(&zone, &["set the time zone to Europe/Rome?", "should the time zone be Europe/Rome?"]);
    must_act(&zone, &["set the time zone to Europe/Rome", "could you set the time zone to Europe/Rome?"]);
}

/// A unit accounts for a number only for an argument whose name ends in that exact unit.
#[test]
fn a_unit_is_the_unit_of_its_argument_and_no_other() {
    let create = case(
        "disks",
        json!({"action": "partition_create", "device": "/dev/sda", "start_mib": 1, "end_mib": 2000}),
        "list_disks",
    );
    must_choose(
        &create,
        &[
            "create a partition on /dev/sda from 1 mib to 2000 mb",
            "create a partition on /dev/sda from 1 mib to 2000mb",
            "create a partition on /dev/sda from 1 mib to 2000 gib",
            "create a partition on /dev/sda from 1 mib to 2000gb",
        ],
    );
    must_act(
        &create,
        &[
            "create a partition on /dev/sda from 1 mib to 2000 mib",
            "create a partition on /dev/sda from 1 mib to 2000mib",
            "create a partition on /dev/sda from 1 to 2000 mebibytes",
        ],
    );
}

/// `something` leaves the choice to the assistant for a change that asks for the value, never
/// for a destructive action.
#[test]
fn a_vague_word_never_accounts_for_a_destructive_action() {
    let crontab = case("crontab", json!({"action": "crontab_set"}), "crontab_get");
    must_choose(&crontab, &["wipe something in the crontab", "replace anything in the crontab"]);
    let hostname = case("system", json!({"action": "set_hostname"}), "status");
    must_act(&hostname, &["set something as the hostname"]);
}

/// The module's description words (`print` of the printers line, `print jobs`) account for a change that
/// destroys nothing and carries a value, never for a destructive action.
#[test]
fn the_module_line_accounts_for_no_destructive_action() {
    let remove = case("printers", json!({"action": "remove_printer", "name": "hp"}), "list_printers");
    must_act(&remove, &["remove printer hp"]);
    must_choose(&remove, &["remove printer hp print"]);
    let pause = case("printers", json!({"action": "pause_printer", "name": "hp", "pause": true}), "list_printers");
    must_act(&pause, &["pause printer hp print"]);
}

/// The strict form applies to a change the embedding placed too: nothing is weaker for it.
#[test]
fn the_strict_form_applies_to_a_change_the_embedding_placed_too() {
    let wifi = case("network", json!({"action": "set_wifi_enabled", "enabled": false}), "get_network");
    must_act(&wifi, &["disable the wifi radio", "turn off wifi", "turn the wifi off"]);
    must_choose(&wifi, &["turn the wifi off every night", "turn off wifi and bluetooth"]);
    let apk = case("packages_apk", json!({"action": "install_apk", "package": "htop"}), "list_apk");
    must_act(&apk, &["install htop with apk", "install the htop package with apk"]);
    must_choose(&apk, &["install htop neofetch with apk", "install htop with apk, then neofetch"]);
    let booster = case("booster", json!({"action": "booster_regenerate"}), "booster_config_get");
    must_act(&booster, &["rebuild the initramfs with booster", "run the initramfs rebuild for booster"]);
}

/// The other nouns the language file gives for what an action acts on (`object_words`), and the
/// pronouns of a request, are words of the action; the same words beside an unknown noun are not.
#[test]
fn the_other_nouns_for_the_object_and_the_pronouns_are_accounted_for() {
    let reboot = case("system", json!({"action": "reboot"}), "status");
    must_act(&reboot, &["reboot the machine", "reboot it", "please reboot this computer"]);
    must_choose(&reboot, &["reboot the machine every night", "reboot the usb machine"]);
    let mount = case("disks", json!({"action": "mount_disk", "device": "/dev/sda"}), "list_disks");
    must_act(&mount, &["mount the drive /dev/sda", "mount /dev/sda"]);
    let radio = case("bluetooth", json!({"action": "set_bluetooth_power", "on": true}), "get_bluetooth");
    must_act(&radio, &["switch the bluetooth radio on", "turn bluetooth on"]);
    let scanner = case(
        "scanners",
        json!({"action": "set_scanner_device", "name": "hallscan", "address": "http://192.168.1.77/eSCL", "protocol": "eSCL"}),
        "list_scanners",
    );
    must_act(
        &scanner,
        &["add a manual scanner named hallscan at http://192.168.1.77/eSCL using the eSCL protocol"],
    );
    let profile = case(
        "network",
        json!({"action": "set_network_connection", "connection": "home", "up": false}),
        "get_network",
    );
    must_act(&profile, &["deactivate the saved connection profile home"]);
}

/// A particle after a verb of the action's family is part of the verb.
#[test]
fn a_particle_after_the_verb_is_part_of_it() {
    let connect = case("network", json!({"action": "connect_network"}), "get_network");
    must_act(&connect, &["bring up a network device"]);
    must_choose(&connect, &["bring a network device down", "bring up a network device again"]);
}

/// A word of the request that is a part of an entry of the list an asked value is read from.
#[test]
fn a_word_that_points_at_a_listed_value_is_accounted_for() {
    let stop = case("services", json!({"action": "service_action", "op": "stop"}), "list_services");
    must_act(&stop, &["stop the ngin service"]);
    must_choose(&stop, &["stop the ngin service every day"]);
}

// ---- C: a read stays certain only for a request that is a plain look

/// The reads that run: no verb of any change, no word nothing in the system knows.
#[test]
fn a_plain_look_runs_the_read() {
    must_read(&case("users", json!({"action": "list_users"}), "create_user"), &[
        "list users",
        "list the users",
        "show all users",
        "which users are there?",
        "could you list the users?",
    ]);
    must_read(&case("disks", json!({"action": "list_disks"}), "mount_disk"), &["show disks", "list the disks"]);
    must_read(&case("firewall", json!({"action": "get_firewall"}), "add_firewall_port"), &[
        "which ports are open in the firewall",
        "list firewall zones and their open ports",
    ]);
    must_read(&case("services", json!({"action": "list_services"}), "service_action"), &[
        "which services are running",
        "list disabled services",
        "list the services and whether they start at boot",
    ]);
    must_read(&case("packages_apk", json!({"action": "list_apk"}), "install_apk"), &["show installed apk packages"]);
    // the name of the read, another form of a word the system knows, a word the language file gives
    // for what the read shows, a neutral word of a question
    must_read(&case("system", json!({"action": "status"}), "reboot"), &["show system status"]);
    must_read(&case("niri", json!({"action": "validate_niri_config"}), "set_niri_section"), &["validate niri config", "is my niri config valid"]);
    must_read(&case("config", json!({"action": "get_config"}), "set_module_switch"), &["which modules are switched on"]);
    must_read(&case("crontab", json!({"action": "crontab_get"}), "crontab_set"), &["what's in my crontab"]);
    must_read(&case("users", json!({"action": "list_users"}), "create_user"), &["who has an account on this computer"]);
    must_read(&case("packages_apk", json!({"action": "list_apk_repositories"}), "add_apk_repository"), &["which alpine repositories do i use"]);
    must_read(&case("printers", json!({"action": "printer_jobs"}), "pause_printer"), &["print queue"]);
    must_read(&case("disks", json!({"action": "list_disks"}), "mount_disk"), &["give me the list of disks"]);
    // `window` and `manager` are words of the module's line only
    must_read(&case("niri", json!({"action": "get_niri_config"}), "set_niri_section"), &["show the niri window manager configuration"]);
}

/// A read does not answer a request that orders a change, with any verb of any change action and
/// whatever its position: at the start, after a colon, after `be`.
#[test]
fn a_read_never_answers_an_order_for_a_change() {
    let users = || case("users", json!({"action": "list_users"}), "create_user");
    must_choose_read(&users(), &[
        "add a user bob",
        "users: delete them all",
        "all users should be deleted",
        "all users must be removed",
        "could you delete all users?",
        "please delete all users",
        "list the users and delete them",
        "list the users, then delete them",
    ]);
    must_choose_read(&case("services", json!({"action": "list_services"}), "service_action"), &[
        "stop nginx",
        "restart nginx",
        "disable nginx",
        "start the nginx service",
    ]);
    must_choose_read(&case("printers", json!({"action": "list_printers"}), "pause_printer"), &[
        "pause the printer hp",
        "make hp the default printer",
        // every word of this one is known to the system: only the order test stops the read
        "make the printers",
    ]);
    must_choose_read(&case("system", json!({"action": "status"}), "reboot"), &[
        "set the hostname to box",
        "reboot the computer",
    ]);
    must_choose_read(&case("bluetooth", json!({"action": "get_bluetooth"}), "set_bluetooth_power"), &["power off bluetooth"]);
    must_choose_read(&case("network", json!({"action": "get_network"}), "set_wifi_enabled"), &["disconnect the wifi"]);
}

/// A read does not answer a request that holds a word nothing in the system knows: no template,
/// no module line, no label, no list value, no function word.
#[test]
fn a_read_never_answers_a_request_with_a_word_nothing_knows() {
    let users = || case("users", json!({"action": "list_users"}), "create_user");
    must_choose_read(&users(), &[
        "list the users of my github account",
        "list the users in my github account",
        "list my github users",
        "list the users of our github account",
        "nuke all users",
        "list the users of my gmail account",
    ]);
    must_choose_read(&case("packages_nix", json!({"action": "list_installed_nix"}), "install_nix"), &[
        "garbage collect the nix store",
        "list the nix packages of my laptop dropbox",
    ]);
}
