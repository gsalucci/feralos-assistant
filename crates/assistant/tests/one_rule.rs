//! One rule for every change, whatever routed it (`docs/designs/dialogue-result.md`; written for the
//! accounting rule of 2026-11-25, which the grammar of a certain request replaced on 2026-11-26,
//! `order::order` and `order::look`): every action that changes something has a verb family; a
//! change is certain only when the whole request is an order of it that says no more than its
//! values; a read only when the request is a question of the closed shape of a look. The model's
//! answers and the embedding rankings come from files; no model, clock or network.
//!
//! Each request that must ask runs twice, with the embedding agreeing with the answer and with it
//! not agreeing: the rule does not depend on which reading placed the candidate. A request that
//! must stay certain runs once, with the embedding agreeing, as for a request worded plainly.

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
        "list_services.services": [
            {"name": "nginx", "value": "nginx"}, {"name": "sshd", "value": "sshd"},
            {"name": "systemd-networkd", "value": "systemd-networkd"}, {"name": "cups-browsed", "value": "cups-browsed"},
            {"name": "kill-switch", "value": "kill-switch"},
        ],
        "get_network.devices": [{"name": "eth0", "value": "eth0"}],
        "list_apk.packages": [{"name": "htop", "value": "htop"}],
        "list_groups.groups": [{"name": "wheel", "value": "wheel"}],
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
    first_seen(c, agrees, request, request)
}

/// [`first`] for a request the model sees as `seen` (a secret hidden).
fn first_seen(c: &Case, agrees: bool, request: &str, seen: &str) -> String {
    let action = c.answer["action"].as_str().expect("an action").to_string();
    let ranked = if agrees { action } else { c.other.to_string() };
    let p = json!({"module": c.module, "request": seen, "answer": c.answer});
    let r = json!({"request": seen, "ranking": [ranked]});
    // a request that names a password and gives none gets the hidden prompt first (Rule S): the value
    // typed there, the request is read as it was, and that reply is the one judged
    let t = ask_ranked(BIN, &format!("{p}\n"), Some(&format!("{r}\n")), &lists(), &format!("{request}\nZq9typedPw\n"));
    let i = usize::from(t[0].state == "Secret");
    t[i].state.clone()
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
            "could you restart nginx",
            // (`can you please restart nginx` was here until the capability answer: a line that opens with `can you`
            // is a question answered by code, and `yes` then asks the request the normal way,
            // `capability_answer::yes_after_can_you_reaches_the_normal_confirmation_and_another_line_drops_the_offer`)
            "would you restart nginx",
            // `will you restart nginx` asks since the second critic round: `will you` asks whether
            // the assistant would, it opens no order (`order_grammar::will_you_opens_no_order`)
        ],
    );
    // certain under the accounting rule, questions under the grammar of a certain request: a question
    // mark ends no order, `please` opens one only alone, a comma with a word after the order has no
    // place in it (`restart nginx now` is certain again since the second critic round: `now` is an
    // END word of an order, `order_grammar::plain_orders_with_now_and_to_are_certain`)
    must_choose(
        &restart(),
        &["could you restart nginx?", "please could you restart nginx?", "restart nginx, thanks", "will you restart nginx"],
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
    // (`will you reboot the computer` asks since the second critic round: `will you` opens no order)
    must_act(
        &reboot,
        &["could you reboot the computer", "would you please reboot the computer"],
    );
    must_choose(&reboot, &["will you reboot the computer"]);
    // a question mark ends no order, after the courtesy opening too (certain under the accounting rule)
    must_choose(&reboot, &["could you reboot the computer?"]);
    let delete = case(
        "disks",
        json!({"action": "partition_delete", "device": "/dev/sda", "number": 1}),
        "list_disks",
    );
    must_choose(&delete, &["should you delete partition 1 on /dev/sda?", "may you delete partition 1 on /dev/sda"]);
    must_act(&delete, &["delete partition 1 on /dev/sda", "could you delete partition 1 on /dev/sda"]);
}

/// A question mark ends no order, after a courtesy opening too (the accounting rule accepted it there).
#[test]
fn a_question_mark_ends_no_order() {
    let zone = case("system", json!({"action": "set_timezone", "zone": "Europe/Rome"}), "status");
    must_choose(&zone, &["set the time zone to Europe/Rome?", "should the time zone be Europe/Rome?", "could you set the time zone to Europe/Rome?"]);
    must_act(&zone, &["set the time zone to Europe/Rome", "could you set the time zone to Europe/Rome"]);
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
            // a value is a run of whole tokens: a number glued to its unit is no value (certain under the
            // accounting rule, which split words into parts)
            "create a partition on /dev/sda from 1 mib to 2000mib",
        ],
    );
    must_act(
        &create,
        &[
            "create a partition on /dev/sda from 1 mib to 2000 mib",
            "create a partition on /dev/sda from 1 to 2000 mebibytes",
        ],
    );
}

/// `something` and `anything` have no place in an order: they ask, for every action (the accounting
/// rule let `something` stand for a value a change that destroys nothing asks for).
#[test]
fn a_vague_word_asks() {
    let crontab = case("crontab", json!({"action": "crontab_set"}), "crontab_get");
    must_choose(&crontab, &["wipe something in the crontab", "replace anything in the crontab"]);
    let hostname = case("system", json!({"action": "set_hostname"}), "status");
    must_choose(&hostname, &["set something as the hostname"]);
    must_act(&hostname, &["set the hostname"]);
}

/// The module's description words (`print` of the printers line, `print jobs`) account for no change.
/// (Until 2026-11-26 they accounted for a change that destroys nothing and carries a value, and the
/// description line of the system hid a second order: `set the time zone to Europe/Rome and switch off
/// the computer`; `pause printer hp print` asks now.)
#[test]
fn the_module_line_accounts_for_no_change() {
    let remove = case("printers", json!({"action": "remove_printer", "name": "hp"}), "list_printers");
    must_act(&remove, &["remove printer hp"]);
    must_choose(&remove, &["remove printer hp print"]);
    let pause = case("printers", json!({"action": "pause_printer", "name": "hp", "pause": true}), "list_printers");
    must_act(&pause, &["pause printer hp"]);
    must_choose(&pause, &["pause printer hp print"]);
}

/// The strict form applies to a change the embedding placed too: nothing is weaker for it.
#[test]
fn the_strict_form_applies_to_a_change_the_embedding_placed_too() {
    let wifi = case("network", json!({"action": "set_wifi_enabled", "enabled": false}), "get_network");
    must_act(&wifi, &["disable the wifi radio", "turn off wifi", "turn the wifi off"]);
    must_choose(&wifi, &["turn the wifi off every night", "turn off wifi and bluetooth"]);
    let apk = case("packages_apk", json!({"action": "install_apk", "package": "htop"}), "list_apk");
    must_act(&apk, &["apk install htop", "install the alpine package htop"]);
    // the name of the manager after the order is part of it since 2026-11-29 (owner decision); a second object after it
    // has no place in an order
    must_act(&apk, &["install htop with apk"]);
    must_choose(&apk, &["install htop neofetch with apk", "install htop with apk, then neofetch", "install the htop package with apk"]);
    let booster = case("booster", json!({"action": "booster_regenerate"}), "booster_config_get");
    must_act(&booster, &["rebuild the initramfs", "booster rebuild the initramfs"]);
    must_choose(&booster, &["rebuild the initramfs with booster", "run the initramfs rebuild for booster"]);
}

/// The other nouns the language file gives for what an action acts on (`object_words`), and the
/// pronouns of a request, are words of the action; the same words beside an unknown noun are not.
#[test]
fn the_other_nouns_for_the_object_and_the_pronouns_are_accounted_for() {
    let reboot = case("system", json!({"action": "reboot"}), "status");
    must_act(&reboot, &["reboot the machine", "please reboot this computer"]);
    // `reboot it` was certain until 2026-11-26: a pronoun object names nothing, and a destructive
    // action is certain only for an object the request names (`a_pronoun_object_gives_no_certain_destructive_action`)
    must_choose(&reboot, &["reboot the machine every night", "reboot the usb machine", "reboot it"]);
    let mount = case("disks", json!({"action": "mount_disk", "device": "/dev/sda"}), "list_disks");
    must_act(&mount, &["mount the drive /dev/sda", "mount /dev/sda"]);
    let radio = case("bluetooth", json!({"action": "set_bluetooth_power", "on": true}), "get_bluetooth");
    must_act(&radio, &["switch the bluetooth radio on", "turn bluetooth on"]);
    let scanner = case(
        "scanners",
        json!({"action": "set_scanner_device", "name": "hallscan", "address": "http://192.168.1.77/eSCL", "protocol": "eSCL"}),
        "list_scanners",
    );
    // (`using the eSCL protocol` asks since the second critic round: the lead of an argument names it
    // only right before its value, `using the protocol eSCL`.) Since the eleventh round the new name and
    // the address are hidden (no list holds them, the address holds numbers): each stands for its argument,
    // which is asked
    must_act(&scanner, &["add the manual scanner named hallscan at http://192.168.1.77/eSCL using the protocol eSCL"]);
    let profile = case(
        "network",
        json!({"action": "set_network_connection", "connection": "home", "up": false}),
        "get_network",
    );
    // the system lists no connection `home` here, so the connection is asked, and an argument that is
    // asked stands for no word of the request: the request asks (the accounting rule let the proposed
    // value of an asked argument account for its words)
    must_choose(&profile, &["deactivate the saved connection profile home"]);
    must_act(&profile, &["deactivate the saved connection profile"]);
}

/// A particle after a verb of the action's family is part of the verb. (`bring up a network device`
/// was certain under the accounting rule; `a` has no place in an order.)
#[test]
fn a_particle_after_the_verb_is_part_of_it() {
    let connect = case("network", json!({"action": "connect_network"}), "get_network");
    must_act(&connect, &["bring up the network device"]);
    must_choose(&connect, &["bring a network device down", "bring up a network device again", "bring up a network device"]);
}

/// A word of the request that is a part of an entry of the list an asked value is read from settles
/// nothing and has no place in an order: the request asks. (Until 2026-11-26 any piece of an entry
/// pointed at it; the accounting rule of that day still took a whole word of an entry, `cups` of
/// `cups-browsed`, so `stop the cups service` was certain.)
#[test]
fn a_part_of_a_listed_name_asks() {
    let stop = case("services", json!({"action": "service_action", "op": "stop"}), "list_services");
    must_act(&stop, &["stop the service"]);
    // since the thirteenth fix round `cups` (a word of the vocabulary, no word of the frame of `stop`) is hidden and
    // stands for the service, which is asked as `ngin` is below
    for agrees in [true, false] {
        let s = first(&stop, agrees, "stop the cups service");
        assert!(["FillIn", "Choose"].contains(&s.as_str()), "stop the cups service (embedding agrees: {agrees}): {s}");
    }
    must_choose(
        &stop,
        &[
            "stop the cups service every day",
            "stop the network service and the system",
            "stop the network service and the cups service",
            // two words that point at two entries name two objects
            "stop the sshd service and the cups service",
            "stop the cups networkd service",
        ],
    );
    // since the eleventh round `ngin`, no name of the list and no word of the vocabulary, is hidden: it
    // stands for the service, which is asked with nothing settled (a pick that is not `ngin` goes to a
    // confirmation that says a word was not used)
    for agrees in [true, false] {
        let s = first(&stop, agrees, "stop the ngin service");
        assert!(["FillIn", "Choose"].contains(&s.as_str()), "stop the ngin service (embedding agrees: {agrees}): {s}");
    }
}

// ---- C: a read stays certain only for a request that is a plain look

/// The reads that run: no verb of any change, no word nothing in the system knows.
#[test]
fn a_plain_look_runs_the_read() {
    must_read(&case("users", json!({"action": "list_users"}), "create_user"), &[
        "list users",
        "list the users",
        "show all users",
        "could you list the users?",
    ]);
    // `are there` opens a question since the owner's decision of 2026-11-26 (it asked under the first
    // grammar)
    must_read(&case("users", json!({"action": "list_users"}), "create_user"), &["which users are there?"]);
    must_read(&case("disks", json!({"action": "list_disks"}), "mount_disk"), &["show disks", "list the disks"]);
    must_read(&case("firewall", json!({"action": "get_firewall"}), "add_firewall_port"), &[
        "which ports are open in the firewall",
        // (`list firewall zones and their open ports` was a read under the accounting rule: `and` and
        // `their` have no place in a look)
    ]);
    must_read(&case("services", json!({"action": "list_services"}), "service_action"), &[
        "which services are running",
        "list disabled services",
        // (`list the services and whether they start at boot` was a read under the accounting rule:
        // `and`, `whether`, `they` have no place in a look)
    ]);
    must_read(&case("packages_apk", json!({"action": "list_apk"}), "install_apk"), &["show installed apk packages"]);
    // the name of the read, another form of a word the system knows, a word the language file gives
    // for what the read shows, a neutral word of a question
    must_read(&case("system", json!({"action": "status"}), "reboot"), &["show system status"]);
    must_read(&case("niri", json!({"action": "validate_niri_config"}), "set_niri_section"), &["is my niri config valid"]);
    // `validate` opens no look (a read under the accounting rule)
    must_choose_read(&case("niri", json!({"action": "validate_niri_config"}), "set_niri_section"), &["validate niri config"]);
    // reads under the accounting rule that ask under the grammar of a certain request: a verb form of a
    // change and a particle (`switched on`), a contraction (`what's`), words a look has no place for
    // (`has an account`, `do i use`); `what's` opens a question since the owner's decision of 2026-11-26
    must_choose_read(&case("config", json!({"action": "get_config"}), "set_module_switch"), &["which modules are switched on"]);
    must_read(
        &case("crontab", json!({"action": "crontab_get"}), "crontab_set"),
        &["what's in my crontab", "what is in my crontab", "show my crontab"],
    );
    must_choose_read(&case("users", json!({"action": "list_users"}), "create_user"), &["who has an account on this computer"]);
    must_choose_read(&case("packages_apk", json!({"action": "list_apk_repositories"}), "add_apk_repository"), &["which alpine repositories do i use"]);
    must_read(&case("printers", json!({"action": "printer_jobs"}), "pause_printer"), &["print queue"]);
    must_read(&case("disks", json!({"action": "list_disks"}), "mount_disk"), &["give me the list of disks"]);
    must_read(&case("niri", json!({"action": "get_niri_config"}), "set_niri_section"), &["show the niri configuration"]);
    // `window` and `manager` are words of the module's line only, which a look has no place for (a
    // read under the accounting rule, which took the words of the module's line)
    must_choose_read(&case("niri", json!({"action": "get_niri_config"}), "set_niri_section"), &["show the niri window manager configuration"]);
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

// ---- E: a change is certain only as an order (2026-11-26)

/// A report of a past event or a statement in the third person is no order, destructive or not: the
/// families hold base forms, and the verb must open the request.
#[test]
fn a_report_of_a_past_event_or_a_statement_is_no_order() {
    let reboot = case("system", json!({"action": "reboot"}), "status");
    must_choose(
        &reboot,
        &[
            "the computer restarted",
            "that rebooted my computer",
            "you rebooted my computer",
            "thanks, the machine rebooted",
            "hi, my computer restarts",
            "hi, reboot the computer",
        ],
    );
    must_choose(&case("system", json!({"action": "poweroff"}), "status"), &["my computer shuts down"]);
    let disks = |answer: Value| case("disks", answer, "list_disks");
    must_choose(
        &disks(json!({"action": "format_disk", "device": "/dev/sda", "fstype": "ext4"})),
        &["my /dev/sda formatted as ext4"],
    );
    must_choose(
        &disks(json!({"action": "partition_delete", "device": "/dev/sda", "number": 1})),
        &["partition 1 on /dev/sda deleted"],
    );
    must_choose(&disks(json!({"action": "unmount_disk", "device": "/dev/sda"})), &["/dev/sda unmounted"]);
    for gc in ["store_gc_nix", "remove_all_nix"] {
        must_choose(&case("packages_nix", json!({"action": gc}), "list_installed_nix"), &["the whole nix store deleted"]);
    }
    must_choose(
        &case("firewall", json!({"action": "set_firewall_enabled", "enabled": false}), "get_firewall"),
        &["the firewall turned off"],
    );
    must_choose(&case("printers", json!({"action": "remove_printer", "name": "hp"}), "list_printers"), &["printer hp removed"]);
    must_choose(&case("booster", json!({"action": "booster_regenerate"}), "booster_config_get"), &["boot image rebuilt"]);
    must_choose(
        &case("network", json!({"action": "set_wifi_enabled", "enabled": false}), "get_network"),
        &["my wifi turned off"],
    );
    // the same orders in the imperative stay certain
    must_act(&reboot, &["reboot the computer", "please reboot the computer", "could you please reboot the machine"]);
    // a question mark ends no order (certain under the accounting rule)
    must_choose(&reboot, &["could you please reboot the machine?"]);
    must_act(&disks(json!({"action": "unmount_disk", "device": "/dev/sda"})), &["unmount /dev/sda"]);
}

/// A pronoun object (`it`, `them`, `that` with no noun after it) names no object: no certain
/// destructive action.
#[test]
fn a_pronoun_object_gives_no_certain_destructive_action() {
    let reboot = case("system", json!({"action": "reboot"}), "status");
    must_choose(&reboot, &["reboot that", "reboot them", "reboot it", "reboot that now"]);
    must_act(&reboot, &["reboot this computer"]);
    // `that` is no determiner of an order (`this computer` is the action's own phrase): certain under
    // the accounting rule
    must_choose(&reboot, &["reboot that computer"]);
}

/// A request with no verb names something; it orders nothing.
#[test]
fn a_request_with_no_verb_is_no_order() {
    let network = |action: &str| case("network", json!({"action": action, "device": "eth0"}), "get_network");
    must_choose(&network("disconnect_network"), &["the network device eth0"]);
    must_choose(&network("connect_network"), &["the network device eth0"]);
    must_choose(&case("printers", json!({"action": "set_default_printer", "name": "hp"}), "list_printers"), &["the printer hp"]);
    must_choose(&case("disks", json!({"action": "mount_disk", "device": "/dev/sda"}), "list_disks"), &["/dev/sda"]);
    let apk = case("packages_apk", json!({"action": "install_apk", "package": "htop"}), "list_apk");
    must_choose(&apk, &["the alpine package htop"]);
    must_act(&apk, &["install the alpine package htop"]);
    // the name of the module before the verb, as on a command line
    must_act(&apk, &["apk install htop"]);
    must_act(&network("disconnect_network"), &["disconnect eth0"]);
}

/// A phrasal verb of a family is the order only with its own particle: `power up` is no power off,
/// `turn on` no turn off, `bring down` no bring up.
#[test]
fn a_phrasal_verb_is_the_order_only_with_its_own_particle() {
    let off = case("system", json!({"action": "poweroff"}), "status");
    must_choose(&off, &["power up the computer", "turn on the computer", "power on the computer", "power the computer"]);
    must_act(&off, &["power off the computer", "shut down the computer", "turn the computer off", "switch off the computer"]);
    let connect = case("network", json!({"action": "connect_network"}), "get_network");
    must_choose(&connect, &["bring down a network device"]);
    must_act(&connect, &["bring up the network device", "bring the network device up"]);
    // `a` has no place in an order (certain under the accounting rule)
    must_choose(&connect, &["bring up a network device", "bring a network device up"]);
}

/// A verb of another change of the module, or a form of the family's own verb, after the order is a
/// second operation or a report: the request asks.
#[test]
fn a_second_operation_of_the_module_is_never_accounted() {
    let zone = case("system", json!({"action": "set_timezone", "zone": "Europe/Rome"}), "status");
    must_choose(
        &zone,
        &[
            "set the time zone to Europe/Rome and switch off the computer",
            "set the time zone to Europe/Rome and reboot",
            "set the time zone to Europe/Rome, it was set",
        ],
    );
    // `on` is a value of the wifi and connection switches of the network module: beside `drop` it says
    // no device, and no rule accounts for a word of another operation of the module
    let forget = case("network", json!({"action": "forget_network", "connection": "wlan1"}), "get_network");
    must_choose(&forget, &["drop the connection on wlan1"]);
    let start = case("services", json!({"action": "service_action", "name": "nginx", "op": "start"}), "list_services");
    must_choose(&start, &["start nginx, it stopped", "start nginx, it is stopping"]);
    must_act(&start, &["start nginx"]);
}

/// A question mark of any script asks, without the courtesy opening.
#[test]
fn a_question_mark_of_any_script_asks() {
    must_choose(&restart(), &["restart nginx？", "restart nginx ¿", "¿restart nginx?", "restart nginx﹖"]);
    // after the courtesy opening too (certain under the accounting rule)
    must_choose(&restart(), &["could you restart nginx？"]);
}

// ---- F: a hidden marker accounts only for the secret value

fn password() -> Case {
    case("users", json!({"action": "set_password", "name": "bob"}), "list_users")
}

/// The request as the person types it and as the model sees it, the secret hidden: a marker that
/// hides a negation, a time or a condition is no secret value.
#[test]
fn a_hidden_marker_accounts_only_for_the_secret_value() {
    let seen = |pairs: &[(&str, &str)], certain_wanted: bool| {
        let mut wrong = Vec::new();
        for agrees in [true, false].into_iter().take(if certain_wanted { 1 } else { 2 }) {
            for (r, s) in pairs {
                let state = first_seen(&password(), agrees, r, s);
                if certain(&state) != certain_wanted {
                    wrong.push(format!("{r} (seen as {s}, embedding agrees: {agrees}): {state}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    };
    seen(
        &[
            ("don't change the password of bob", "[hidden] change the password of bob"),
            ("never change the password of bob", "[hidden] change the password of bob"),
            ("change the password of bob tomorrow", "change the password of bob [hidden]"),
            ("change the password of bob if he forgets it", "change the password of bob [hidden] it"),
            ("change the password of bob in a week", "change the password of bob in a [hidden]"),
        ],
        false,
    );
    seen(
        &[
            ("change the password of bob to hunter2", "change the password of bob to [hidden]"),
            ("change the password of bob", "change the password of bob"),
        ],
        true,
    );
}

/// One marker for each secret argument the action takes from the request, never more.
#[test]
fn a_secret_argument_accounts_for_one_marker() {
    let cat = Catalog::builtin().unwrap();
    let action = cat.action("set_password").unwrap();
    let sent: assistant::catalog::Args = [("name".to_string(), json!("bob"))].into();
    let none = assistant::lists::StaticLists::default();
    // the grammar reads the redacted line, each marker covering the raw tokens given
    let left = |line: &str, covers: &[usize]| {
        let hidden = assistant::secret::Hidden { covers: covers.to_vec(), plain: true, line: line.to_string(), digits: vec![false; covers.len()], ..Default::default() };
        assistant::order::order(&cat, action, line, Some(&hidden), &sent, &none).map(|_| ())
    };
    assert_eq!(left("change the password of bob to [hidden]", &[1]), Ok(()));
    // two markers, each where a value opens, for the one secret argument
    assert_eq!(left("change the password of bob to [hidden] to [hidden]", &[1, 1]), Err("to".into()));
    assert_eq!(left("change the password of bob [hidden]", &[1]), Err("[hidden]".into()));
    // a marker that hides more than one raw token hides words of the request too
    assert_eq!(left("change the password of bob to [hidden]", &[2]), Err("to".into()));
}

// ---- G: a word inside a carried value supplies no choice

/// The cue words of a choice are read outside the values the answer carries: a name, a quoted text
/// or a listed entry that holds `admin`, `hold` or `kill` sets no choice.
#[test]
fn a_word_inside_a_carried_value_supplies_no_choice() {
    use assistant::lists::{ListEntry, StaticLists};
    let cat = Catalog::builtin().unwrap();
    let entries = |names: &[&str]| names.iter().map(|n| ListEntry { name: n.to_string(), value: json!(n) }).collect::<Vec<_>>();
    let lists = StaticLists(
        [
            ("list_users.users".to_string(), entries(&["alice"])),
            ("list_printers.printers".to_string(), entries(&["hold-tray", "resume-desk"])),
            ("list_services.services".to_string(), entries(&["kill-switch", "reload-agent", "run-checks", "boot-sync"])),
        ]
        .into(),
    );
    let sent = |action: &str, answer: Value, line: &str| {
        let a = cat.action(action).unwrap();
        let proposed = answer.as_object().unwrap().clone().into_iter().collect();
        assistant::ground::evaluate(&cat, a, &proposed, line, &lists).sent
    };
    let users = [
        (json!({"name": "admin", "admin": true}), "create the user admin"),
        (json!({"name": "bob", "fullname": "Bob, make him an admin", "admin": true}), "add a user bob with the full name 'Bob, make him an admin'"),
        (json!({"name": "bob", "fullname": "Admin Bob", "admin": true}), "create the user bob with the full name Admin Bob"),
    ];
    for (answer, line) in users {
        assert!(!sent("create_user", answer, line).contains_key("admin"), "{line}: the administrator choice was taken");
    }
    for (name, pause) in [("hold-tray", true), ("resume-desk", false)] {
        let s = sent("pause_printer", json!({"name": name, "pause": pause}), &format!("the printer {name}"));
        assert!(!s.contains_key("pause"), "{name}: {s:?}");
    }
    for (name, op) in [("kill-switch", "stop"), ("reload-agent", "restart"), ("run-checks", "start"), ("boot-sync", "enable")] {
        let s = sent("service_action", json!({"name": name, "op": op}), &format!("the service {name}"));
        assert!(!s.contains_key("op"), "{name}: {s:?}");
    }
    // a quoted text the answer does not carry, and a listed name it does not carry, set no choice either
    let s = sent("create_user", json!({"name": "bob", "admin": true}), "add a user bob with the full name 'Bob, make him an admin'");
    assert!(!s.contains_key("admin"), "{s:?}");
    let s = sent("pause_printer", json!({"pause": true}), "the printer hold-tray");
    assert!(!s.contains_key("pause"), "{s:?}");
    // the cue outside the value still says the choice
    let s = sent("create_user", json!({"name": "bob", "admin": true}), "create the user bob as an admin");
    assert_eq!(s.get("admin"), Some(&json!(true)), "{s:?}");
    let s = sent("pause_printer", json!({"name": "hold-tray", "pause": false}), "resume the printer hold-tray");
    assert_eq!(s.get("pause"), Some(&json!(false)), "{s:?}");
}

// ---- H: the families hold base forms, and words that mean the operation

#[test]
fn a_family_holds_no_word_weaker_than_its_action() {
    let cat = Catalog::builtin().unwrap();
    let lacks = |name: &str, words: &[&str]| {
        let a = cat.action(name).unwrap();
        for w in words {
            assert!(!a.verb_family.contains(*w), "{name}: {w} is in its family as a verb of its own");
        }
    };
    // replacing the whole crontab and every group of a user is no adding
    lacks("crontab_set", &["put", "install", "paste", "load", "save", "submit", "write", "edit", "update", "modify"]);
    lacks("set_groups", &["put", "give", "assign", "make", "add", "edit", "modify", "update", "alter"]);
    lacks("add_nix_repository", &["replace"]);
    lacks("reboot", &["boot"]);
    lacks("poweroff", &["power", "turn", "switch", "shut", "kill"]);
    lacks("install_apk", &["download"]);
    lacks("partition_create", &["split"]);
    lacks("partition_delete", &["uninstall"]);
    let crontab = case("crontab", json!({"action": "crontab_set", "content": "0 3 * * * backup"}), "crontab_get");
    must_choose(&crontab, &["put 0 3 * * * backup in my crontab", "install 0 3 * * * backup in my crontab"]);
    // since the eleventh round the numbers of the text are hidden, and a free text takes no hidden word: a
    // choice, the text asked after the pick (a cost of the closed redaction)
    must_choose(&crontab, &["replace my crontab with 0 3 * * * backup"]);
    let groups = case("users", json!({"action": "set_groups", "name": "bob", "groups": ["wheel"]}), "list_users");
    must_choose(&groups, &["put bob in the group wheel", "give bob the group wheel", "assign bob to the group wheel"]);
}

/// The data rule refuses a past or third-person form, a form of another verb of the family and a
/// phrase whose second word is no particle.
#[test]
fn the_data_rule_refuses_a_form_that_is_no_base_form() {
    let mut v: Value = serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    v["verb_families"]["reboot"] = json!(["reboot", "rebooted", "reboots", "built", "power sideways"]);
    let cat = Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        &v.to_string(),
    )
    .unwrap();
    let found = assistant::rules::check_all(&cat);
    for w in ["rebooted", "reboots", "built"] {
        assert!(found.iter().any(|e| e.contains(&format!("{w:?} in the verb family is no base form"))), "{w}: {found:?}");
    }
    assert!(found.iter().any(|e| e.contains("power sideways")), "{found:?}");
    assert!(!found.iter().any(|e| e.contains("\"reboot\" in the verb family")), "{found:?}");
}

// ---- I: a read gives way to a value of an on or off choice

#[test]
fn a_read_gives_way_to_an_on_or_off_value_outside_a_question() {
    let bt = case("bluetooth", json!({"action": "get_bluetooth"}), "set_bluetooth_power");
    must_choose_read(&bt, &["bluetooth off", "bluetooth off now please"]);
    must_choose_read(&case("firewall", json!({"action": "get_firewall"}), "set_firewall_enabled"), &["the firewall off please"]);
    must_read(&bt, &["show the bluetooth state", "what is the bluetooth state?"]);
    // `on` and `off` outside the slot of a preposition are particles, which a look has no place for
    // (reads under the accounting rule); in a question they are a state the read reports, since the
    // owner's decision of 2026-11-26
    must_choose_read(&bt, &["show bluetooth on or off", "show bluetooth off"]);
    must_read(&bt, &["is bluetooth off?"]);
}

/// A read takes no secret: a hidden marker in its request hides words the read cannot carry.
#[test]
fn a_read_takes_no_secret() {
    let status = case("system", json!({"action": "status"}), "reboot");
    let request = "which authentication method does the daemon use for connections";
    let seen = "which authentication method [hidden] the daemon [hidden] for connections";
    assert_ne!(first_seen(&status, true, request, seen), "RunRead");
}

/// A phrasal verb of a family counts for the code reading only with its particle: `set up` of the
/// printer's addition is no `set` of its options.
#[test]
fn a_phrasal_verb_counts_for_the_code_reading_only_with_its_particle() {
    let cat = Catalog::builtin().unwrap();
    let scorer = assistant::choose::Scorer::new(&cat);
    let at = |n: &str| cat.actions().iter().position(|a| a.name == n).unwrap();
    let req = |l: &str| assistant::choose::Scorer::request_words(&cat, l);
    assert!(scorer.names(&cat, "printers", at("set_printer_options"), &req("set the labjet printer option Duplex=DuplexNoTumble"), 1));
    assert!(!scorer.names(&cat, "printers", at("set_printer_options"), &req("set up the labjet printer option Duplex=DuplexNoTumble"), 1));
}

/// A helper verb (`do`, `run`) has no place before the verb of an order: `do something with the sshd
/// service` names no operation, and `run the initramfs rebuild for booster` (certain under the
/// accounting rule, which took a verb of the family after a helper) asks too.
#[test]
fn a_helper_verb_is_no_order() {
    let service = case("services", json!({"action": "service_action", "name": "sshd"}), "list_services");
    must_choose(&service, &["do something with the sshd service"]);
    let booster = case("booster", json!({"action": "booster_regenerate"}), "booster_config_get");
    must_choose(&booster, &["run the initramfs for booster", "run the initramfs rebuild for booster"]);
    must_act(&booster, &["rebuild the initramfs"]);
}

/// The base-form check of the families, both ways: a regular past, participle or third person and
/// a listed irregular form are refused (`halts`, `drove`), a base form that only ends like one is
/// taken (`shred`, `ping`, `embed`), and so is every base form of the irregular table.
#[test]
fn the_base_form_check_holds_both_ways() {
    let cat = Catalog::builtin().unwrap();
    let base = |w: &str| assistant::rules::base_form(&cat, w);
    for w in ["halts", "drove", "driven", "rebooted", "restarting", "restarts", "built", "went", "deleted", "installs"] {
        assert!(!base(w), "{w} was taken as a base form");
    }
    for w in ["shred", "ping", "embed", "mkfs", "bring", "build", "drive", "reboot", "halt", "press", "access", "reset"] {
        assert!(base(w), "{w} was refused as a base form");
    }
}

/// Rule 4 of the tenth critic round: a word the redaction hid stands for the object of an order (`install
/// [hidden]`) or for an argument after its cue word: that value is asked (`unstated`), and the reading says
/// which marker stood for it, so the form can compare the answer with the word. A marker over two raw
/// tokens stands for nothing: the order is not certain.
#[test]
fn a_hidden_word_stands_for_an_asked_argument() {
    let cat = Catalog::builtin().unwrap();
    let none = assistant::lists::StaticLists::default();
    let read = |line: &str, covers: &[usize]| {
        let hidden = assistant::secret::Hidden { covers: covers.to_vec(), plain: true, line: line.to_string(), digits: vec![false; covers.len()], ..Default::default() };
        assistant::order::order(&cat, cat.action("install_apk").unwrap(), line, Some(&hidden), &assistant::catalog::Args::new(), &none)
    };
    let r = read("install [hidden]", &[1]).expect("an order");
    assert_eq!(r.unstated, ["package"]);
    assert_eq!(r.stood_for, [("package".to_string(), 0)]);
    assert!(read("install [hidden]", &[2]).is_err());
    // any other argument takes a marker only after its cue words or its whole lead: `from` and `to` place the
    // start and the end of a partition, and a marker with no such word before it stands for nothing
    let disks = assistant::lists::StaticLists([("list_disks.devices".to_string(), vec![assistant::lists::ListEntry { name: "/dev/sda".into(), value: json!("/dev/sda") }])].into_iter().collect());
    let sent: assistant::catalog::Args = [("device".to_string(), json!("/dev/sda"))].into_iter().collect();
    let part = |line: &str, covers: &[usize]| {
        let hidden = assistant::secret::Hidden { covers: covers.to_vec(), plain: true, line: line.to_string(), digits: vec![true; covers.len()], ..Default::default() };
        assistant::order::order(&cat, cat.action("partition_create").unwrap(), line, Some(&hidden), &sent, &disks)
    };
    let r = part("create a partition on /dev/sda from [hidden] to [hidden] mib", &[1, 1]).expect("an order");
    assert_eq!(r.stood_for, [("start_mib".to_string(), 0), ("end_mib".to_string(), 1)]);
    assert!(part("create a partition on /dev/sda [hidden]", &[1]).is_err());
}
