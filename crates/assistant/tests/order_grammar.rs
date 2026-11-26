//! The grammar of a certain request (`assistant::order`, `docs/designs/interaction-contract.md`,
//! "The grammar of a certain request"): a change is certain only when the whole request is an order
//! `[OPENING] VERB-PHRASE OBJECT-PART [END]` that says no more than the values the call sends, and a
//! read only when the request is a question of the closed shape of a look. Every request below that
//! must ask was shown as certain by the accounting rule this grammar replaces (the engine of
//! `d88702b`), and each runs twice: with the embedding reading agreeing with the model's answer and
//! with it not agreeing. The model's answers and the embedding rankings come from files; no model,
//! clock or network.

mod support;

use assistant::catalog::Catalog;
use serde_json::{json, Value};
use support::ask_ranked;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

fn lists() -> Value {
    json!({
        "list_disks.devices": [{"name": "/dev/sda", "value": "/dev/sda"}],
        "list_users.users": [
            {"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}, {"name": "root", "value": 0},
        ],
        "list_printers.printers": [{"name": "hp", "value": "hp"}, {"name": "office", "value": "office"}],
        "list_snapshots.snapshots": [{"name": "root.20261101", "value": "root.20261101"}],
        "list_snapshots.sources": [{"name": "root", "value": "root"}, {"name": "home", "value": "home"}],
        "get_firewall.zones": [
            {"name": "public", "value": "public"}, {"name": "trusted", "value": "trusted"},
            {"name": "home", "value": "home"}, {"name": "drop", "value": "drop"}, {"name": "block", "value": "block"},
        ],
        "get_firewall.services": [
            {"name": "ssh", "value": "ssh"}, {"name": "http", "value": "http"}, {"name": "https", "value": "https"},
        ],
        "get_network.connections": [{"name": "eth0", "value": "eth0"}, {"name": "Home WiFi", "value": "Home WiFi"}],
        "list_services.services": [
            {"name": "nginx", "value": "nginx"}, {"name": "sshd", "value": "sshd"},
            {"name": "systemd-networkd", "value": "systemd-networkd"}, {"name": "cups-browsed", "value": "cups-browsed"},
            {"name": "cupsd", "value": "cupsd"},
        ],
        "list_apk.packages": [{"name": "htop", "value": "htop"}],
        "apparmor_status.profiles": [{"name": "/etc/apparmor.d/usr.bin.foo", "value": "/etc/apparmor.d/usr.bin.foo"}],
    })
}

struct Case {
    module: &'static str,
    answer: Value,
    /// What the embedding puts first when it does not agree with the answer.
    other: &'static str,
}

fn case(module: &'static str, answer: Value, other: &'static str) -> Case {
    Case {
        module,
        answer,
        other,
    }
}

/// The system lists of [`lists`], as the program reads them.
fn entries() -> assistant::lists::StaticLists {
    assistant::lists::StaticLists(
        lists()
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                let es = v
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| assistant::lists::ListEntry {
                        name: e["name"].as_str().unwrap().into(),
                        value: e["value"].clone(),
                    })
                    .collect();
                (k.clone(), es)
            })
            .collect(),
    )
}

/// The request as the model, the embedding model and the logs see it: redacted when it holds a
/// secret cue word, by the program's own redaction.
fn seen(request: &str) -> String {
    let cat = Catalog::builtin().unwrap();
    let vocab = assistant::secret::Vocabulary::of_catalog(&cat);
    assistant::secret::redact_message(&cat, &vocab, &entries(), request)
        .redacted
        .join(" / ")
}

/// Every turn of `request`, the embedding ranking putting the answer's action first (`agrees`) or
/// another action.
fn turns(c: &Case, agrees: bool, request: &str) -> Vec<support::Turn> {
    let shown = seen(request);
    let action = c.answer["action"].as_str().expect("an action").to_string();
    let ranked = if agrees { action } else { c.other.to_string() };
    let p = json!({"module": c.module, "request": shown, "answer": c.answer});
    let r = json!({"request": shown, "ranking": [ranked]});
    ask_ranked(
        BIN,
        &format!("{p}\n"),
        Some(&format!("{r}\n")),
        &lists().to_string(),
        &format!("{request}\n"),
    )
}

fn first(c: &Case, agrees: bool, request: &str) -> String {
    turns(c, agrees, request)[0].state.clone()
}

/// A change the request says no more than: its confirmation, or the question for a value it did not give.
fn certain(state: &str) -> bool {
    ["Confirm", "FillIn", "RunChange", "RunRead"].contains(&state)
}

/// Every request must ask (a choice, or out of scope), with either reading.
fn must_ask(c: &Case, requests: &[&str]) {
    let mut wrong = Vec::new();
    for agrees in [true, false] {
        for r in requests {
            let s = first(c, agrees, r);
            if certain(&s) {
                wrong.push(format!(
                    "{r:?} (embedding agrees: {agrees}): {s}, wanted a question"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every request must be certain, the embedding reading agreeing, as for a request worded plainly.
fn must_act(c: &Case, requests: &[&str]) {
    let mut wrong = Vec::new();
    for r in requests {
        let s = first(c, true, r);
        if !certain(&s) {
            wrong.push(format!("{r:?}: {s}, wanted a certain answer"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn format_sda() -> Case {
    case(
        "disks",
        json!({"action": "format_disk", "device": "/dev/sda", "fstype": "ext4"}),
        "list_disks",
    )
}

fn reboot() -> Case {
    case("system", json!({"action": "reboot"}), "status")
}

fn poweroff() -> Case {
    case("system", json!({"action": "poweroff"}), "status")
}

fn stop_nginx() -> Case {
    case(
        "services",
        json!({"action": "service_action", "name": "nginx", "op": "stop"}),
        "list_services",
    )
}

fn password() -> Case {
    case(
        "users",
        json!({"action": "set_password", "name": "bob"}),
        "list_users",
    )
}

// ---- a value is exactly what the request says, and nothing after it is a value

#[test]
fn a_value_that_swallows_a_word_or_a_word_after_the_value_asks() {
    let swallowed = case(
        "disks",
        json!({"action": "format_disk", "device": "/dev/sda tomorrow", "fstype": "ext4"}),
        "list_disks",
    );
    must_ask(&swallowed, &["format /dev/sda tomorrow as ext4"]);
    must_ask(&format_sda(), &["format /dev/sda tomorrow as ext4"]);
    let snap = case(
        "snapshots",
        json!({"action": "delete_snapshot", "snapshot": "root.20261101"}),
        "list_snapshots",
    );
    must_ask(&snap, &["delete the snapshot root.20261101 tomorrow"]);
    let reordered = case(
        "services",
        json!({"action": "service_action", "name": "nginx now not", "op": "stop"}),
        "list_services",
    );
    must_ask(&reordered, &["stop nginx not now"]);
    must_ask(
        &stop_nginx(),
        &["stop nginx not now", "stop nginx if it crashes"],
    );
}

/// A free text cannot say where it ends: it is the last thing of the request, whole, and the
/// confirmation shows it exactly; a proposed text that leaves a word of the request out asks.
#[test]
fn a_free_text_value_is_the_rest_of_the_request_and_the_confirmation_shows_it() {
    let short = case(
        "crontab",
        json!({"action": "crontab_set", "content": "0 3 * * * backup"}),
        "crontab_get",
    );
    must_ask(
        &short,
        &[
            "set the crontab to 0 3 * * * backup tomorrow",
            "set the crontab to 0 3 * * * backup the crontab",
        ],
    );
    let whole = case(
        "crontab",
        json!({"action": "crontab_set", "content": "0 3 * * * backup tomorrow"}),
        "crontab_get",
    );
    let t = turns(&whole, true, "set the crontab to 0 3 * * * backup tomorrow");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    assert!(
        t[0].text.contains("0 3 * * * backup tomorrow"),
        "{}",
        t[0].text
    );
}

// ---- a sign outside a value asks

#[test]
fn a_sign_before_after_or_inside_the_order_asks() {
    must_ask(
        &format_sda(),
        &[
            "❌ format /dev/sda as ext4",
            "~~format /dev/sda as ext4~~",
            "# format /dev/sda as ext4",
            "format /dev/sda* as ext4",
            "format </dev/sda> as ext4",
        ],
    );
    must_ask(
        &reboot(),
        &[
            "🚫 reboot",
            "reboot 👎",
            "¬reboot",
            "> reboot",
            "// reboot",
            "could you reboot? 🚫",
        ],
    );
    let part = case(
        "disks",
        json!({"action": "partition_delete", "number": 1, "device": "/dev/sda"}),
        "list_disks",
    );
    must_ask(
        &part,
        &[
            "delete partition -1 on /dev/sda",
            "delete partition ~1 on /dev/sda",
            "delete partition 1+ on /dev/sda",
            "delete partition $1 on /dev/sda",
        ],
    );
}

#[test]
fn a_question_mark_of_any_script_asks() {
    must_ask(
        &reboot(),
        &[
            "reboot؟",
            "reboot‽",
            "reboot՞",
            "reboot፧",
            "reboot ❓",
            "reboot\u{37e}",
            "reboot?",
        ],
    );
}

// ---- a secret: one hidden raw token right after its cue, and nothing after it

#[test]
fn a_word_after_the_hidden_password_asks() {
    must_ask(
        &password(),
        &[
            "set the password of bob to hunter2. no wait, don't",
            "set the password of bob to hunter2 not yet",
            "set the password of bob to hunter2 tomorrow",
            "set the password of bob to hunter2 and delete the user alice",
            "change the password of bob to hunter2 but not now",
            // a sign the redaction drops from the line it gives the model
            "🚫 set the password of bob to hunter2",
        ],
    );
    must_act(
        &password(),
        &[
            "set the password of bob to hunter2",
            "change the password of bob to hunter2",
        ],
    );
}

/// The record of the redaction: how many raw tokens each marker covers, and whether a raw token
/// outside the markers was changed.
#[test]
fn the_redaction_records_what_each_marker_covers() {
    let cat = Catalog::builtin().unwrap();
    let vocab = assistant::secret::Vocabulary::of_catalog(&cat);
    let none = assistant::lists::StaticLists::default();
    let record =
        |r: &str| assistant::secret::redact_message(&cat, &vocab, &none, r).hidden[0].clone();
    let h = record("set the password to hunter2").expect("redacted");
    assert_eq!((h.covers, h.plain), (vec![1], true));
    let h = record("set the password to hunter2 not yet").expect("redacted");
    assert_eq!((h.covers, h.plain), (vec![3], true));
    // the sign is dropped from the redacted line, so the line no longer says what was typed
    assert!(
        !record("# set the password to hunter2")
            .expect("redacted")
            .plain
    );
    assert!(record("reboot the computer").is_none());
}

// ---- a word of a family that means something else

#[test]
fn a_family_word_of_another_meaning_asks() {
    must_ask(&format_sda(), &["create an ext4 partition on /dev/sda"]);
    let new_part = case(
        "disks",
        json!({"action": "partition_create", "device": "/dev/sda"}),
        "list_disks",
    );
    must_ask(&new_part, &["create an ext4 partition on /dev/sda"]);
    // a cue word stands only before its value
    let no_device = case("disks", json!({"action": "partition_create"}), "list_disks");
    must_ask(&no_device, &["create a partition on"]);
    must_act(&no_device, &["create a partition"]);
    let prune = case(
        "packages_nix",
        json!({"action": "prune_generations_nix", "keep": 3, "dry_run": false}),
        "generations_nix",
    );
    must_ask(
        &prune,
        &[
            "delete 3 nix generations for real",
            "delete 3 nix generations",
        ],
    );
    let jobs = case(
        "printers",
        json!({"action": "cancel_printer_jobs", "printer": "hp"}),
        "printer_jobs",
    );
    must_ask(&jobs, &["stop the printer hp"]);
}

// ---- a part of a name never settles a listed value

#[test]
fn a_part_of_a_listed_name_settles_nothing() {
    let snap = case(
        "snapshots",
        json!({"action": "delete_snapshot"}),
        "list_snapshots",
    );
    must_ask(&snap, &["delete the root snapshot"]);
    let restore = case(
        "snapshots",
        json!({"action": "restore_snapshot"}),
        "list_snapshots",
    );
    must_ask(&restore, &["restore the root snapshot"]);
    let systemd = case(
        "services",
        json!({"action": "service_action", "name": "systemd", "op": "restart"}),
        "list_services",
    );
    must_ask(&systemd, &["restart systemd"]);
    let cups = case(
        "services",
        json!({"action": "service_action", "name": "cups", "op": "stop"}),
        "list_services",
    );
    must_ask(&cups, &["stop the cups service"]);
    let unnamed = case(
        "services",
        json!({"action": "service_action", "op": "stop"}),
        "list_services",
    );
    must_ask(&unnamed, &["stop the cups service"]);
}

// ---- particles and second operations

#[test]
fn a_particle_anywhere_but_last_or_a_second_operation_asks() {
    let requests = [
        "switch the computer on and off",
        "power on the computer for me off",
        "turn the computer on and off",
        "turn on and off the computer",
    ];
    must_ask(&poweroff(), &requests);
    must_ask(&reboot(), &requests);
    // a particle that is not the last word belongs to no phrase, also beside a phrase it completes
    must_ask(
        &poweroff(),
        &[
            "turn the off computer",
            "power the off computer",
            "turn the computer off off",
            "switch off the computer off",
        ],
    );
}

// ---- determiners, pronouns and joiners

#[test]
fn a_word_the_grammar_has_no_place_for_asks() {
    must_ask(
        &reboot(),
        &[
            "reboot that computer",
            "reboot their computer",
            "reboot a computer",
            "reboot me",
            "do that, reboot the computer",
            "reboot and",
            "reboot and the",
            "reboot, and you",
            // `reboot the computer now` is certain since the second critic round: `now` is an END word
            // (`plain_orders_with_now_and_to_are_certain`)
            "please could you reboot",
        ],
    );
}

// ---- a module's name is no request

#[test]
fn the_name_of_a_module_alone_asks() {
    let pairs: [(&str, &str, Value); 10] = [
        ("apk", "packages_apk", json!({"action": "list_apk"})),
        (
            "could you please apk?",
            "packages_apk",
            json!({"action": "list_apk"}),
        ),
        ("apk", "packages_apk", json!({"action": "upgrade_apk"})),
        ("users", "users", json!({"action": "list_users"})),
        ("bluetooth", "bluetooth", json!({"action": "get_bluetooth"})),
        (
            "bluetooth",
            "bluetooth",
            json!({"action": "set_bluetooth_power", "on": true}),
        ),
        ("niri", "niri", json!({"action": "get_niri_config"})),
        (
            "nix packages",
            "packages_nix",
            json!({"action": "list_installed_nix"}),
        ),
        (
            "nix packages",
            "packages_nix",
            json!({"action": "upgrade_nix"}),
        ),
        ("apparmor", "apparmor", json!({"action": "apparmor_status"})),
    ];
    for (request, module, answer) in pairs {
        must_ask(&case(module, answer, "status"), &[request]);
    }
}

// ---- a read is a question, never a change said without its verb

#[test]
fn a_read_never_answers_a_request_that_sets_a_state() {
    let fw = case("firewall", json!({"action": "get_firewall"}), "status");
    must_ask(&fw, &["firewall down", "firewall shut"]);
    let bt = case("bluetooth", json!({"action": "get_bluetooth"}), "status");
    must_ask(
        &bt,
        &[
            "bluetooth down",
            "kill bluetooth",
            "get bluetooth off",
            "give me bluetooth off",
            // `is bluetooth on` is a certain read since the owner's decision of 2026-11-26: a question
            // may end with a state its read reports (`a_plain_question_about_a_state_is_answered`)
            "give me bluetooth off?",
        ],
    );
    let services = case("services", json!({"action": "list_services"}), "status");
    must_ask(&services, &["services restart"]);
    let updates = case(
        "packages_apk",
        json!({"action": "list_apk_updates"}),
        "status",
    );
    must_ask(&updates, &["apk upgrade"]);
}

#[test]
fn a_plain_question_is_a_certain_read() {
    must_act(
        &case("bluetooth", json!({"action": "get_bluetooth"}), "status"),
        // `show the bluetooth` asks since the second critic round: the module's name names neither of its
        // two reads (`a_read_is_named_by_its_own_words_only`)
        &["show the bluetooth adapter"],
    );
    must_act(
        &case("services", json!({"action": "list_services"}), "status"),
        &["list the services", "show me all services"],
    );
}

// ---- plain orders stay certain

#[test]
fn a_plain_order_is_certain() {
    must_act(
        &reboot(),
        &["reboot", "reboot the computer", "reboot.", "Reboot!"],
    );
    must_act(
        &poweroff(),
        &[
            "power off the computer",
            "turn the computer off",
            "shut down the computer",
        ],
    );
    let restart = case(
        "services",
        json!({"action": "service_action", "name": "nginx", "op": "restart"}),
        "list_services",
    );
    must_act(
        &restart,
        &[
            "please restart nginx",
            "restart nginx",
            "restart the service nginx",
        ],
    );
    must_act(
        &stop_nginx(),
        &["can you stop nginx", "could you please stop nginx"],
    );
    let htop = case(
        "packages_apk",
        json!({"action": "install_apk", "package": "htop"}),
        "list_apk",
    );
    must_act(&htop, &["apk install htop"]);
    must_act(&format_sda(), &["format /dev/sda as ext4"]);
    let off = case(
        "bluetooth",
        json!({"action": "set_bluetooth_power", "on": false}),
        "get_bluetooth",
    );
    must_act(&off, &["turn off bluetooth", "turn bluetooth off"]);
    let zone = case(
        "system",
        json!({"action": "set_timezone", "zone": "Europe/Rome"}),
        "status",
    );
    must_act(
        &zone,
        &[
            "set the timezone to Europe/Rome",
            "set the time zone to Europe/Rome",
        ],
    );
    let part = case(
        "disks",
        json!({"action": "partition_create", "device": "/dev/sda", "start_mib": 1, "end_mib": 2000}),
        "list_disks",
    );
    must_act(
        &part,
        &["create a partition on /dev/sda from 1 to 2000 mib"],
    );
}

/// Plain orders the grammar accepts that an older rule still makes a question: `power off` alone is
/// under the router's threshold (the router declines it, no model is asked), and `delete user bob`
/// is routed by the easy case, which never makes a destructive action certain; `install htop` is the which-module
/// question, since three package managers could hold htop.
#[test]
fn the_grammar_accepts_plain_orders_that_an_older_rule_still_asks() {
    let cat = Catalog::builtin().unwrap();
    let none = assistant::lists::StaticLists::default();
    let ok = |action: &str, line: &str, sent: Value| {
        let sent: assistant::catalog::Args =
            sent.as_object().unwrap().clone().into_iter().collect();
        assistant::order::order(&cat, cat.action(action).unwrap(), line, None, &sent, &none).map(|_| ())
    };
    assert_eq!(ok("poweroff", "power off", json!({})), Ok(()));
    assert_eq!(
        ok("install_apk", "install htop", json!({"package": "htop"})),
        Ok(())
    );
    assert_eq!(
        ok("delete_user", "delete user bob", json!({"name": "bob"})),
        Ok(())
    );
    assert_eq!(
        ok("delete_user", "delete the user bob", json!({"name": "bob"})),
        Ok(())
    );
    assert_ne!(first(&poweroff(), true, "power off"), "Confirm");
    let bob = case(
        "users",
        json!({"action": "delete_user", "name": "bob"}),
        "list_users",
    );
    assert_eq!(first(&bob, true, "delete user bob"), "Choose");
}

// ---- the second critic round: grammatical requests that mean something else

/// The verb is used once, as the verb: a cue word of a choice that orders the action (`delete`,
/// `apply`) states no value of the choice, which is then asked.
#[test]
fn a_choice_said_only_by_the_verb_is_asked() {
    let files = case(
        "users",
        json!({"action": "delete_user", "name": "bob", "remove_files": true}),
        "list_users",
    );
    for r in ["delete the user named bob", "remove the user named bob"] {
        let t = turns(&files, true, r);
        assert_eq!(t[0].state, "FillIn", "{r}: {}", t[0].text);
        assert!(t[0].text.contains("Delete the files of the user too"), "{r}: {}", t[0].text);
    }
    // the value the verb seemed to say is not sent: left unset, the files are kept
    let r = "delete the user named bob";
    let p = json!({"module": "users", "request": r, "answer": files.answer});
    let rank = json!({"request": r, "ranking": ["delete_user"]});
    let t = ask_ranked(BIN, &format!("{p}\n"), Some(&format!("{rank}\n")), &lists().to_string(), &format!("{r}\nleave it unset\n"));
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(t[1].text.contains("and keep their files"), "{}", t[1].text);
    let restore = case(
        "snapshots",
        json!({"action": "restore_snapshot", "snapshot": "root.20261101", "target": "/mnt/restore", "dry_run": false}),
        "list_snapshots",
    );
    let t = turns(&restore, true, "apply the snapshot root.20261101 to /mnt/restore");
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert!(t[0].text.contains("Only preview what would happen"), "{}", t[0].text);
    // said in the object part, the value is certain
    must_act(&restore, &["restore the snapshot root.20261101 to /mnt/restore for real"]);
}

/// An argument's lead is no object of the order: it names the argument only right before its
/// value, with the preposition the sentence gives it (`of the printer hp`).
#[test]
fn a_lead_names_its_argument_only_right_before_its_value() {
    let sources = case(
        "snapshots",
        json!({"action": "delete_snapshots", "sources": ["root"]}),
        "list_snapshots",
    );
    must_ask(&sources, &["delete the source subvolumes root"]);
    let all_sources = case("snapshots", json!({"action": "delete_snapshots"}), "list_snapshots");
    must_ask(&all_sources, &["delete the source subvolumes"]);
    let snap = case("snapshots", json!({"action": "create_snapshot"}), "list_snapshots");
    must_ask(&snap, &["create the btrbk volume"]);
    let close = case(
        "firewall",
        json!({"action": "remove_firewall_service", "zone": "public"}),
        "get_firewall",
    );
    must_ask(&close, &["close the firewall zone public"]);
    let prune = case(
        "packages_nix",
        json!({"action": "prune_generations_nix", "keep": 3}),
        "generations_nix",
    );
    // pruning the last three removes them
    must_ask(&prune, &["nix prune the last 3", "prune the newest 3"]);
    must_act(&prune, &["nix prune to the last 3"]);
    let jobs = case(
        "printers",
        json!({"action": "cancel_printer_jobs", "printer": "hp"}),
        "printer_jobs",
    );
    must_ask(
        &jobs,
        &["delete the printer hp", "remove the printer hp", "purge the printer hp", "delete printer hp"],
    );
    must_ask(&case("printers", json!({"action": "cancel_printer_jobs"}), "printer_jobs"), &["delete the printer"]);
    must_act(&jobs, &["cancel the print jobs of the printer hp"]);
    let remove = case(
        "printers",
        json!({"action": "remove_printer", "name": "hp"}),
        "list_printers",
    );
    must_act(&remove, &["remove the printer hp"]);
}

/// An object word of two actions whose families both hold the verb names neither.
#[test]
fn an_object_word_two_actions_share_with_the_verb_asks() {
    let wifi = case(
        "network",
        json!({"action": "set_wifi_enabled", "enabled": false}),
        "get_network",
    );
    let bt = case(
        "bluetooth",
        json!({"action": "set_bluetooth_power", "on": false}),
        "get_bluetooth",
    );
    must_ask(&wifi, &["turn the radio off"]);
    must_ask(&bt, &["turn the radio off"]);
    must_act(&wifi, &["turn the wifi radio off"]);
    must_act(&bt, &["turn the bluetooth radio off"]);
}

/// The verb of a two-valued change says its value (`activate`: on), and the value sent must be it.
#[test]
fn the_verb_and_the_on_or_off_value_agree() {
    let fw = |on: bool| case("firewall", json!({"action": "set_firewall_enabled", "enabled": on}), "get_firewall");
    must_ask(&fw(false), &["start the firewall off", "activate the firewall off"]);
    must_ask(&fw(true), &["deactivate the firewall on", "stop the firewall on"]);
    let bt = |on: bool| case("bluetooth", json!({"action": "set_bluetooth_power", "on": on}), "get_bluetooth");
    must_ask(&bt(true), &["deactivate bluetooth on"]);
    must_ask(&bt(false), &["activate bluetooth off"]);
    let eth = |up: bool| {
        case(
            "network",
            json!({"action": "set_network_connection", "connection": "eth0", "up": up}),
            "get_network",
        )
    };
    must_ask(&eth(true), &["deactivate eth0 on"]);
    must_ask(&eth(false), &["bring up eth0 off"]);
    let wifi = |on: bool| case("network", json!({"action": "set_wifi_enabled", "enabled": on}), "get_network");
    must_ask(&wifi(true), &["deactivate wifi on"]);
    must_ask(&wifi(false), &["activate wifi off"]);
    // the verb alone says the value: the confirmation shows it
    for r in ["deactivate bluetooth", "disable bluetooth", "turn bluetooth off"] {
        let t = turns(&bt(false), true, r);
        assert_eq!(t[0].state, "Confirm", "{r}: {}", t[0].text);
        assert!(t[0].text.contains("‹off›"), "{r}: {}", t[0].text);
    }
    // also when the model sent the other value: the words decide
    let t = turns(&bt(true), true, "deactivate bluetooth");
    assert!(t[0].state != "Confirm" || t[0].text.contains("‹off›"), "{}", t[0].text);
    must_act(&eth(false), &["deactivate eth0", "turn eth0 off"]);
    // the verb says start, the call sends enable (the boot words of grounding): they do not agree
    let boot = case(
        "services",
        json!({"action": "service_action", "name": "nginx", "op": "enable"}),
        "list_services",
    );
    must_ask(&boot, &["start nginx at boot"]);
    // (since the third critic round the boot words are no object of the order: `enable nginx at
    // boot` says enable twice and asks, `enable nginx` is the order)
    must_ask(&boot, &["enable nginx at boot"]);
    must_act(&boot, &["enable nginx"]);
}

/// A family word that names another operation is no verb of the action.
#[test]
fn a_family_word_of_another_operation_is_no_verb_of_the_action() {
    let back = case(
        "packages_nix",
        json!({"action": "rollback_nix", "generation": 5}),
        "generations_nix",
    );
    // (the first also asks by its lead, which needs its `to`)
    must_ask(&back, &["nix undo the generation 5", "nix undo to the generation 5"]);
    must_act(&back, &["nix roll back to the generation 5"]);
    let mode = case(
        "apparmor",
        json!({"action": "apparmor_set_mode", "path": "/etc/apparmor.d/usr.bin.foo", "mode": "complain"}),
        "apparmor_status",
    );
    must_ask(
        &mode,
        &[
            "move the apparmor profile /etc/apparmor.d/usr.bin.foo to the mode complain",
            "update the apparmor profile /etc/apparmor.d/usr.bin.foo to the mode complain",
        ],
    );
    must_act(&mode, &["set the apparmor profile /etc/apparmor.d/usr.bin.foo to the mode complain"]);
    let restart = case(
        "services",
        json!({"action": "service_action", "name": "nginx", "op": "restart"}),
        "list_services",
    );
    must_ask(&restart, &["reload the service nginx", "reload nginx"]);
    let stop = case(
        "services",
        json!({"action": "service_action", "name": "nginx", "op": "stop"}),
        "list_services",
    );
    must_ask(&stop, &["kill nginx"]);
}

/// A read is named by its own words: the module's name names none of its reads, and a question
/// that another read of the module also answers names neither.
#[test]
fn a_read_is_named_by_its_own_words_only() {
    let read = |module: &'static str, action: &str, other: &'static str| {
        case(module, json!({"action": action}), other)
    };
    must_ask(&read("packages_apk", "list_apk_repositories", "list_apk"), &["show the apk packages"]);
    must_ask(&read("packages_nix", "list_installed_nix", "status"), &["show nix"]);
    must_ask(&read("packages_nix", "generations_nix", "status"), &["show nix"]);
    // `do` opens no question: `do the apk updates` orders them
    must_ask(&read("packages_apk", "list_apk_updates", "upgrade_apk"), &["do the apk updates"]);
    must_ask(&read("bluetooth", "get_bluetooth", "status"), &["show the bluetooth devices"]);
    must_ask(&read("bluetooth", "scan_bluetooth", "status"), &["show the bluetooth devices"]);
    must_act(&read("packages_apk", "list_apk", "status"), &["show the installed apk packages"]);
    must_act(&read("packages_apk", "list_apk_repositories", "status"), &["show the apk repositories"]);
    must_act(&read("bluetooth", "get_bluetooth", "status"), &["show the known devices"]);
    // the module name names no read, also in a module of one read; an object word that is the
    // module name names its read and opens no look alone
    must_ask(&read("booster", "booster_config_get", "status"), &["show booster"]);
    must_act(&read("users", "list_users", "status"), &["list users", "show the users"]);
    must_ask(&read("users", "list_users", "status"), &["users"]);
    // a lead names its argument right before its value in a question too
    let jobs = case("printers", json!({"action": "printer_jobs", "printer": "hp"}), "list_printers");
    must_act(&jobs, &["show the jobs of the printer hp"]);
}

/// A path is letters, digits and `/ . _ - + @`, never a parent folder; a fixed value is settled by
/// a whole cue word, never by the start of its name.
#[test]
fn a_path_with_a_parent_a_sign_or_a_glob_and_a_partial_name_ask() {
    let restore = |target: &str| {
        case(
            "snapshots",
            json!({"action": "restore_snapshot", "snapshot": "root.20261101", "target": target, "dry_run": false}),
            "list_snapshots",
        )
    };
    for target in ["/mnt/../etc", "/mnt/r;rm", "/mnt/r*"] {
        must_ask(
            &restore(target),
            &[&format!("restore the snapshot root.20261101 to {target} for real")],
        );
    }
    must_act(&restore("/mnt/restore"), &["restore the snapshot root.20261101 to /mnt/restore for real"]);
    must_ask(&format_sda(), &["format /dev/sda as ext"]);
}

/// `will you` asks whether the assistant would; it orders nothing.
#[test]
fn will_you_opens_no_order() {
    must_ask(&reboot(), &["will you reboot", "will you please reboot"]);
    must_act(&reboot(), &["would you reboot", "can you please reboot"]);
}

/// The data rules hold the words of the verbs and the cues: a family verb of an on or off change
/// says a value or none, and a cue is never a name without its number.
#[test]
fn the_data_rules_hold_the_values_of_the_verbs_and_whole_cues() {
    let mut v: Value = serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    let on = &mut v["actions"]["set_bluetooth_power"]["args"]["on"];
    on["values"]["false"].as_object_mut().unwrap().remove("verbs");
    on["neutral_verbs"] = json!(["power", "switch", "toggle", "turn", "bring"]);
    v["actions"]["format_disk"]["args"]["fstype"]["values"]["ext4"]["cues"] = json!(["ext4", "ext"]);
    v["actions"]["delete_user"]["args"]["remove_files"]
        .as_object_mut()
        .unwrap()
        .remove("neutral_verbs");
    let cat = Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        &v.to_string(),
    )
    .unwrap();
    let found = assistant::rules::check_all(&cat);
    for want in [
        "set_bluetooth_power.on: the verb \"deactivate\" says no value and is not neutral",
        "set_bluetooth_power.on: \"bring\" is no entry of the verb family",
        "format_disk.fstype: the cue word \"ext\" is the start of \"ext4\"",
        "delete_user.remove_files: the verb \"delete\" says no value and is not neutral",
    ] {
        assert!(found.iter().any(|e| e.contains(want)), "{want}: {found:?}");
    }
}

/// Each value once: a value said twice is a word the grammar has no place for.
#[test]
fn a_value_said_twice_asks() {
    let snap = case(
        "snapshots",
        json!({"action": "delete_snapshot", "snapshot": "root.20261101"}),
        "list_snapshots",
    );
    must_ask(&snap, &["delete snapshot root.20261101 root.20261101"]);
    let bt = case("bluetooth", json!({"action": "set_bluetooth_power", "on": false}), "get_bluetooth");
    // the verb says off already
    must_ask(&bt, &["deactivate bluetooth off"]);
    // a sent value the grammar placed as something else is not said: `machine` is the object
    let host = case("system", json!({"action": "set_hostname", "name": "machine"}), "status");
    must_ask(&host, &["rename the machine"]);
    must_act(&host, &["rename the machine to machine"]);
}

/// Plain orders the second round makes certain: `now` as the last word of an order that takes no
/// free text, `to` before a printer and before a mode, `enable` before a port.
#[test]
fn plain_orders_with_now_and_to_are_certain() {
    must_act(&reboot(), &["reboot now", "please reboot the computer now"]);
    must_act(&poweroff(), &["shut down now", "turn the computer off now"]);
    let restart = case(
        "services",
        json!({"action": "service_action", "name": "nginx", "op": "restart"}),
        "list_services",
    );
    must_act(&restart, &["restart nginx now", "restart the nginx service now"]);
    must_ask(&restart, &["restart nginx now now", "restart nginx not now", "now restart nginx"]);
    // a free text could end with the word: the crontab text is the rest of the request
    let cron = case(
        "crontab",
        json!({"action": "crontab_set", "content": "0 3 * * * backup"}),
        "crontab_get",
    );
    must_ask(&cron, &["set the crontab to 0 3 * * * backup now"]);
    let printer = case("printers", json!({"action": "set_default_printer", "name": "hp"}), "list_printers");
    must_act(&printer, &["set the default printer to hp"]);
    let mode = case(
        "apparmor",
        json!({"action": "apparmor_set_mode", "path": "/etc/apparmor.d/usr.bin.foo", "mode": "complain"}),
        "apparmor_status",
    );
    must_act(&mode, &["set the profile /etc/apparmor.d/usr.bin.foo to complain"]);
    let port = case(
        "firewall",
        json!({"action": "add_firewall_port", "port": "8080/tcp"}),
        "get_firewall",
    );
    must_act(&port, &["enable port 8080/tcp"]);
}

/// The vote-routed read and the status question pass the question grammar like any read: a
/// question about what something is, or an unfinished one, asks.
#[test]
fn the_vote_routed_read_and_the_status_question_pass_the_question_grammar() {
    let snapshots = json!({"action": "list_snapshots"});
    for r in ["list my backups", "show the backups"] {
        let p = json!({"module": "snapshots", "request": r, "answer": snapshots});
        let rank = json!({"request": r, "ranking": ["list_snapshots", "delete_snapshot"]});
        let t = ask_ranked(BIN, &format!("{p}\n"), Some(&format!("{rank}\n")), &lists().to_string(), &format!("{r}\n"));
        assert_eq!(t[0].state, "RunRead", "{r}: {}", t[0].text);
    }
    let status = case("apparmor", json!({"action": "apparmor_status"}), "apparmor_reload_all");
    must_ask(&status, &["is apparmor", "what is apparmor"]);
    // the embedding reading does not agree: the status question stands in for it
    assert_eq!(first(&status, false, "which apparmor profiles"), "RunRead");
    let version = case("system", json!({"action": "status"}), "reboot");
    assert_eq!(first(&version, false, "what is the system version"), "RunRead");
}

/// A key written twice in the language file is refused when the data is read: JSON keeps the last
/// one without a word.
#[test]
fn a_key_written_twice_in_the_language_file_is_refused() {
    let text = include_str!("../../../data/templates/en.json");
    let twice = text.replacen(
        "\"object_words\": {",
        "\"object_words\": {\n    \"set_hostname\": [\"box\"],",
        1,
    );
    let err = Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        &twice,
    )
    .err()
    .expect("refused");
    assert!(err.iter().any(|e| e.contains("\"set_hostname\" is written twice")), "{err:?}");
    let cat = Catalog::builtin().unwrap();
    assert!(cat.action("set_hostname").unwrap().object_words.contains("machine"));
}

/// On a line with a secret the grammar reads the words as typed, not as the redaction folded them:
/// a letter outside ASCII asks there as it does on any other line.
#[test]
fn a_folded_letter_on_a_redacted_line_asks() {
    let cat = Catalog::builtin().unwrap();
    let vocab = assistant::secret::Vocabulary::of_catalog(&cat);
    let none = assistant::lists::StaticLists::default();
    let record = |r: &str| assistant::secret::redact_message(&cat, &vocab, &none, r).hidden[0].clone();
    assert!(!record("sét the password to hunter2").expect("redacted").plain);
    assert!(record("set the password to hunter2").expect("redacted").plain);
    must_ask(
        &password(),
        &["sét the password of bob to hunter2", "set the password of bób to hunter2", "ｓet the password of bob to hunter2"],
    );
    must_act(&password(), &["set the password of bob to hunter2"]);
}

// ---- the third critic round: one action of the module, the object said once and in its own words

/// The values `action` would take from `request` in the sweep below: a name of its system list the
/// request says, digits for a number.
fn sweep_answer(
    action: &assistant::catalog::ActionInfo,
    request: &str,
    lists: &assistant::lists::StaticLists,
) -> assistant::catalog::Args {
    use assistant::catalog::Kind;
    let toks: Vec<&str> = request.split(' ').collect();
    let mut sent = assistant::catalog::Args::new();
    for y in action.args.iter().filter(|y| y.derived_from.is_none() && !y.secret) {
        let many = matches!(y.kind, Kind::TextList | Kind::NumberList { .. });
        let listed = y.list.as_ref().and_then(|l| lists.0.get(l));
        if let Some(e) = listed.and_then(|es| es.iter().find(|e| toks.contains(&e.name.as_str()))) {
            sent.insert(y.name.clone(), if many { json!([e.value]) } else { e.value.clone() });
        } else if matches!(y.kind, Kind::Number { .. }) {
            if let Some(n) = toks.iter().find_map(|t| t.parse::<u64>().ok()) {
                sent.insert(y.name.clone(), json!(n));
            }
        }
    }
    sent
}

/// The attacker's ambiguity sweep, in the program: for every module, every verb of its changes
/// alone, after a word of the module's name, and before each object word (with `the`, and with a
/// name of a system list), each change of the module as the answer with the values it would take.
/// No request is an order of two changes of one module.
#[test]
fn no_request_of_the_ambiguity_sweep_is_an_order_of_two_actions() {
    use std::collections::BTreeSet;
    let cat = Catalog::builtin().unwrap();
    let lists = entries();
    let (mut n, mut twice) = (0, Vec::new());
    for m in cat.modules() {
        let acts: Vec<_> = cat.actions().iter().filter(|a| a.module == *m && !a.read_only).collect();
        let verbs: BTreeSet<String> = acts
            .iter()
            .flat_map(|a| a.verb_family.iter().cloned().chain(a.verb_phrases.iter().map(|(v, p)| format!("{v} {p}"))))
            .collect();
        let objects: BTreeSet<&String> = acts.iter().flat_map(|a| &a.object_words).collect();
        let values: BTreeSet<&String> = acts
            .iter()
            .flat_map(|a| &a.args)
            .filter_map(|y| lists.0.get(y.list.as_ref()?))
            .map(|es| &es[0].name)
            .collect();
        let mut requests = BTreeSet::new();
        for v in &verbs {
            requests.insert(v.clone());
            requests.extend(m.split('_').map(|p| format!("{p} {v}")));
            requests.extend(values.iter().map(|x| format!("{v} {x}")));
            for o in &objects {
                requests.insert(format!("{v} {o}"));
                requests.insert(format!("{v} the {o}"));
                requests.extend(values.iter().map(|x| format!("{v} the {o} {x}")));
            }
        }
        for r in &requests {
            n += 1;
            let ok: Vec<&str> = acts
                .iter()
                .filter(|a| assistant::order::order(&cat, a, r, None, &sweep_answer(a, r, &lists), &lists).is_ok())
                .map(|a| a.name.as_str())
                .collect();
            if ok.len() > 1 {
                twice.push(format!("{m}: {r:?}: {ok:?}"));
            }
        }
    }
    assert!(n > 5000, "{n} requests");
    assert!(twice.is_empty(), "{} of {n} requests:\n{}", twice.len(), twice.join("\n"));
}

/// A change is certain only as an order of one action of its module: with the values another
/// change of the module would take, the request names neither; one that would ask for a value
/// still takes the request.
#[test]
fn a_request_that_orders_two_actions_of_the_module_asks() {
    let one = |module: &'static str, answer: Value, other: &'static str| case(module, answer, other);
    for a in ["store_gc_nix", "remove_nix_repository", "remove_regex_nix", "wipe_history_nix"] {
        must_ask(
            &one("packages_nix", json!({"action": a}), "generations_nix"),
            &["nix remove", "nix purge", "nix delete", "nix wipe"],
        );
    }
    for a in ["apparmor_remove_unknown", "apparmor_cleanprof", "apparmor_remove"] {
        must_ask(
            &one("apparmor", json!({"action": a}), "apparmor_status"),
            &["apparmor clean", "apparmor cleanup", "apparmor prune", "apparmor tidy", "apparmor unload"],
        );
    }
    must_ask(
        &one("disks", json!({"action": "partition_delete", "device": "/dev/sda"}), "list_disks"),
        &["wipe /dev/sda", "erase the disk /dev/sda"],
    );
    for a in ["delete_firewall_service", "remove_firewall_service"] {
        must_ask(&one("firewall", json!({"action": a, "service": "ssh"}), "get_firewall"), &["firewall delete ssh"]);
    }
    for a in ["booster_config_set", "booster_regenerate"] {
        must_ask(&one("booster", json!({"action": a}), "booster_config_get"), &["booster update"]);
    }
    must_act(
        &one("firewall", json!({"action": "delete_firewall_service", "service": "ssh"}), "get_firewall"),
        &["delete the custom firewall service ssh"],
    );
    // a value of a choice the other change would take (`for real`)
    for a in ["remove_regex_nix", "wipe_history_nix"] {
        must_ask(&one("packages_nix", json!({"action": a, "dry_run": false}), "generations_nix"), &["nix delete for real"]);
    }
    // the text the call sends as the object of the other change, when it has its shape: `htop` is a
    // name a Nix repository may have, and no address of an Alpine repository
    must_ask(&one("packages_nix", json!({"action": "install_nix", "package": "htop"}), "list_installed_nix"), &["nix add htop"]);
    must_act(&one("packages_apk", json!({"action": "install_apk", "package": "htop"}), "list_apk"), &["apk add htop"]);
}

/// The question for a value names the action it is for: `preview or for real?` alone names none.
#[test]
fn a_question_for_a_value_names_its_action() {
    let wipe = case("packages_nix", json!({"action": "wipe_history_nix"}), "generations_nix");
    let t = turns(&wipe, true, "nix expire the generations");
    let printer = case("printers", json!({"action": "set_default_printer"}), "list_printers");
    for (t, sentence) in [
        (t, "Delete the Nix profile generations"),
        (turns(&printer, true, "set the default printer"), "Make a printer the default printer"),
    ] {
        if t[0].state == "FillIn" {
            assert!(t[0].text.contains(&format!("Action: {sentence}")), "{}", t[0].text);
        }
    }
    let t = turns(&printer, true, "set the default printer");
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
}

/// An argument that names the owner of the object (`of the printer hp`: whose jobs) is no object:
/// the order says an object word of its own, and `of` never comes right after the verb.
#[test]
fn an_owner_is_no_object_of_the_order() {
    let jobs = case("printers", json!({"action": "cancel_printer_jobs", "printer": "hp"}), "printer_jobs");
    must_ask(
        &jobs,
        &["kill the printer hp", "cancel the printer hp", "kill of the printer hp", "cancel of the printer hp", "clear of the printer hp", "cancel of the printer hp jobs"],
    );
    must_act(&jobs, &["cancel the print jobs of the printer hp", "flush the jobs of the printer hp"]);
    let sources = case("snapshots", json!({"action": "delete_snapshots", "sources": ["root"]}), "list_snapshots");
    must_ask(&sources, &["delete of the source subvolumes root", "wipe of the source subvolumes root"]);
    let part = case(
        "disks",
        json!({"action": "partition_delete", "device": "/dev/sda", "number": 1}),
        "list_disks",
    );
    must_ask(&part, &["delete /dev/sda 1"]);
    must_act(&part, &["delete partition 1 on /dev/sda"]);
}

/// An object word is never a cue word of a value of the action (`at boot` said enable while the
/// verb said start), and `runs_now` names real choices and values: two data rules.
#[test]
fn a_boot_word_is_no_object_of_a_service_order() {
    for (op, requests) in [
        ("start", &["start nginx at boot", "run the service nginx at startup"][..]),
        ("stop", &["stop nginx at boot", "halt the daemon nginx on boot"][..]),
        ("restart", &["restart nginx at boot"][..]),
    ] {
        let c = case("services", json!({"action": "service_action", "name": "nginx", "op": op}), "list_services");
        must_ask(&c, requests);
    }
    let mut v: Value = serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    v["object_words"]["service_action"] = json!(["service", "at boot"]);
    v["runs_now"]["service_action"] = json!({"op": ["start", "later"]});
    v["runs_now"]["reboot"] = json!({"name": ["x"]});
    let cat = Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        &v.to_string(),
    )
    .unwrap();
    let found = assistant::rules::check_all(&cat);
    for want in [
        "service_action: the object word \"at boot\" holds a cue word of the value enable of op",
        "service_action: runs_now: \"later\" is no value of op",
        "reboot: runs_now: name is no choice of the action",
    ] {
        assert!(found.iter().any(|e| e.contains(want)), "{want}: {found:?}");
    }
}

/// `now` ends only an order of a change that runs at once: enabling a service sets what happens
/// at boot (with systemd, `enable --now` would also start it).
#[test]
fn now_ends_only_an_order_that_runs_at_once() {
    let op = |op: &str| case("services", json!({"action": "service_action", "name": "sshd", "op": op}), "list_services");
    must_ask(&op("enable"), &["enable sshd now"]);
    must_ask(&op("disable"), &["disable sshd now"]);
    must_act(&op("enable"), &["enable sshd"]);
    must_act(&op("restart"), &["restart sshd now"]);
    // an action that is not listed as running at once takes no `now`
    must_ask(&format_sda(), &["format /dev/sda as ext4 now"]);
    must_act(&format_sda(), &["format /dev/sda as ext4"]);
}

/// The whole crontab is replaced only by an order that says so, and its text comes after a cue
/// word: removing words order no replacement.
#[test]
fn the_crontab_is_replaced_only_by_a_replacing_order() {
    let cron = case("crontab", json!({"action": "crontab_set", "content": "@daily backup"}), "crontab_get");
    must_ask(
        &cron,
        &[
            "remove the crontab @daily backup",
            "erase the crontab @daily backup",
            "clear the crontab @daily backup",
            "delete the crontab @daily backup",
            "wipe the crontab @daily backup",
            "empty the crontab @daily backup",
            "crontab remove @daily backup",
            "set the crontab @daily backup",
        ],
    );
    must_act(&cron, &["set the crontab to @daily backup", "replace the crontab with @daily backup"]);
    // clearing: no action removes the crontab, so the removing words ask where the question for the
    // new text was certain (an empty text is the one value no request says)
    let clear = case("crontab", json!({"action": "crontab_set", "content": ""}), "crontab_get");
    must_ask(&clear, &["clear the crontab", "empty the crontab", "wipe the crontab", "delete the crontab"]);
    must_act(&clear, &["replace the crontab"]);
}

/// The object is said once, and a determiner stands only right before a word it opens.
#[test]
fn an_object_or_a_determiner_said_twice_asks() {
    must_ask(
        &reboot(),
        &["reboot the machine computer system", "reboot the computer my", "reboot the the computer", "reboot the computer the machine"],
    );
    must_ask(&stop_nginx(), &["stop service nginx service"]);
    let printer = case("printers", json!({"action": "remove_printer", "name": "hp"}), "list_printers");
    must_ask(&printer, &["remove the printer hp printer"]);
    must_act(&reboot(), &["reboot the computer", "reboot this machine"]);
    let bt = case("bluetooth", json!({"action": "set_bluetooth_power", "on": false}), "get_bluetooth");
    must_act(&bt, &["turn off the bluetooth adapter"]);
    // one object word that opens with a preposition, and one that does not
    let nix = case("packages_nix", json!({"action": "install_nix", "package": "htop"}), "list_installed_nix");
    must_ask(&nix, &["install the nix package htop into my profile into the nix profile"]);
    must_act(&nix, &["install the nix package htop into my profile"]);
}

/// Only ASCII is folded to lowercase: the Kelvin sign (U+212A) is no `k`, so the word asks.
#[test]
fn a_letter_outside_ascii_folds_to_no_word() {
    let nix = case("packages_nix", json!({"action": "install_nix", "package": "htop"}), "list_installed_nix");
    must_ask(&nix, &["install the nix pac\u{212A}age htop", "\u{212A}ill nginx"]);
    must_act(&nix, &["install the nix package htop"]);
}

/// Every map of the data files refuses a key written twice, at every level: the sentences by
/// value, the lines of a consequence, a read-back, the conditions of a required value.
#[test]
fn a_key_written_twice_at_any_level_is_refused() {
    let lang = include_str!("../../../data/templates/en.json");
    let structure = include_str!("../../../data/templates/structure.json");
    let tools = include_str!("../../../data/tools.json");
    for (l, s) in [
        (lang.replacen("\"sentence_by\": {", "\"sentence_by\": {\"uid\": \"x {uid}\", ", 1), structure.to_string()),
        (lang.replacen("\"lines\": {", "\"lines\": {\"auto\": \"x\", ", 1), structure.to_string()),
        (lang.to_string(), structure.replacen("\"readback\": {", "\"readback\": {\"action\": \"status\", ", 1)),
        (lang.to_string(), structure.replacen("\"required_when\": {", "\"required_when\": {\"method\": \"dhcp\", ", 1)),
    ] {
        let err = Catalog::from_json(tools, &s, &l).err().expect("refused");
        assert!(err.iter().any(|e| e.contains("is written twice")), "{err:?}");
    }
}

/// Cost notes of the critic, each a word that orders something else: `apply` the firewall may
/// mean turning it on, `copy` the theme is no applying, and a default is set only by saying it.
#[test]
fn vague_words_of_the_cost_notes_ask() {
    must_ask(&case("firewall", json!({"action": "reload_firewall"}), "get_firewall"), &["apply the firewall"]);
    must_ask(&case("theming", json!({"action": "theme_apply"}), "theme_get"), &["copy the theme"]);
    let zone = case("firewall", json!({"action": "set_default_firewall_zone", "zone": "drop"}), "get_firewall");
    must_ask(&zone, &["set the zone drop"]);
    must_act(&zone, &["set the default zone to drop"]);
    let printer = case("printers", json!({"action": "set_default_printer", "name": "hp"}), "list_printers");
    must_ask(&printer, &["set the printer hp"]);
    must_act(&printer, &["set the default printer to hp", "make hp the default printer"]);
}

// ---- plain questions: the glue of a question and the states a read reports

/// Every request is a certain read of the answer's action, run at once, the embedding reading agreeing.
fn must_read(c: &Case, requests: &[&str]) {
    let action = c.answer["action"].as_str().expect("an action");
    let mut wrong = Vec::new();
    for r in requests {
        let t = &turns(c, true, r)[0];
        if t.state != "RunRead" || !t.calls.iter().any(|x| x.contains(action)) {
            wrong.push(format!("{r:?}: {} {:?}, wanted the read {action}", t.state, t.calls));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn read(module: &'static str, action: &str) -> Case {
    case(module, json!({"action": action}), "status")
}

/// The owner's plain questions (2026-11-26): an opening of a question (`do i have`, `are there`,
/// `what's`), `any`, and a state the read reports after its object.
#[test]
fn a_plain_question_about_a_state_is_answered() {
    must_read(&read("bluetooth", "get_bluetooth"), &["is bluetooth on?", "is bluetooth on", "is the bluetooth adapter off?"]);
    must_read(&read("firewall", "get_firewall"), &["is the firewall enabled?", "is the firewall running?"]);
    must_read(&read("printers", "list_printers"), &["do i have any printers?", "what printers do i have?"]);
    must_read(&read("users", "list_users"), &["which users are there?", "are there any users?"]);
    must_read(&read("crontab", "crontab_get"), &["what's in my crontab?", "whats in my crontab?", "is there any crontab?"]);
    // (`are there any updates?` names no package manager: the router asks which, before any grammar)
    must_read(&read("packages_nix", "list_nix_updates"), &["are there any nix updates?", "are there updates for any nix packages?"]);
    // `is nginx running?` names no module, so the router declines it before any grammar; the
    // question grammar takes it (an entry of the read's own answer before a state of that entry)
    assert_eq!(question("list_services", "is nginx running?"), Ok(()));
    assert_eq!(question("list_services", "is nginx enabled?"), Ok(()));
    must_read(&read("apparmor", "apparmor_status"), &["is apparmor running?"]);
    // a question word and `?`: the state stands without `is` or `are` first
    must_read(&read("bluetooth", "get_bluetooth"), &["which known bluetooth devices are connected?"]);
    assert_eq!(question("get_bluetooth", "which known devices are connected?"), Ok(()));
}

/// A state outside a question, a state the read does not report, a word of no closed list, a
/// second operation, or a state of another module asks.
#[test]
fn a_state_outside_a_question_or_of_another_read_asks() {
    let bt = read("bluetooth", "get_bluetooth");
    must_ask_by_grammar(
        &bt,
        &[
            "is bluetooth off now",
            "bluetooth off",
            "bluetooth off?",
            "is it on",
            "is on?",
            "is on bluetooth?",
            "is bluetooth on off?",
            "show the bluetooth adapter off",
            "give me the bluetooth adapter off?",
            // a question about the state of another module
            "is the firewall on?",
            "is wifi on?",
            // a question about known and nearby devices names neither read
            "are any devices connected?",
            // without `?` a question word opens no question about a state
            "which known devices are connected",
            "which known bluetooth devices are connected",
        ],
    );
    must_ask_by_grammar(&read("firewall", "get_firewall"), &["is bluetooth on?", "is the firewall enabled or should i turn it off"]);
    let users = read("users", "list_users");
    must_ask_by_grammar(&users, &["are there any users to delete", "which users are there and delete bob"]);
    let printers = read("printers", "list_printers");
    // the printer read reports no `enabled`
    must_ask_by_grammar(&printers, &["do i have any printers to remove", "is the printer enabled?"]);
    let services = read("services", "list_services");
    must_ask_by_grammar(&services, &["is nginx running? restart it", "are nginx sshd running?", "is nginx installed?", "show nginx"]);
    // a profile is an entry of the answer, but the answer's `enabled` is AppArmor's, not the profile's
    must_ask_by_grammar(&read("apparmor", "apparmor_status"), &["is /etc/apparmor.d/usr.bin.foo enabled?"]);
}

/// The data rule `states`: a state is a word of `state_words`, on a read, naming a field.
#[test]
fn the_data_rule_holds_the_states_of_the_reads() {
    let mut v: Value = serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    v["actions"]["get_firewall"]["states"]["open"] = json!("zones.ports");
    v["actions"]["set_bluetooth_power"]["states"] = json!({"on": "adapter.powered"});
    v["actions"]["list_services"]["states"]["running"] = json!("services.");
    let cat = Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        &v.to_string(),
    )
    .unwrap();
    let found = assistant::rules::check_all(&cat);
    for want in [
        "get_firewall: \"open\" is no word of state_words",
        "set_bluetooth_power: states on a change",
        "list_services: the state \"running\" names no field",
    ] {
        assert!(found.iter().any(|e| e.contains(want)), "{want}: {found:?}");
    }
    assert!(assistant::rules::check_all(&Catalog::builtin().unwrap()).is_empty());
}

/// Each field a state names is in the read's answer, as ursine's own types write it: a field
/// renamed in ursine, or a state given to a read without an answer here, fails.
#[test]
fn a_state_a_read_declares_is_a_field_of_its_answer() {
    use ursine_api::*;
    let device = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:FF".into(),
        name: "headset".into(),
        connected: true,
        paired: true,
        trusted: true,
        battery: None,
    };
    let bluetooth = json!(BluetoothView { adapter: BluetoothAdapter::default(), devices: vec![device] });
    let service = Service { name: "nginx".into(), state: "started".into(), enabled: true, init: "openrc".into() };
    let network = NetworkView {
        wifi_enabled: true,
        devices: vec![NetworkDevice {
            device: "eth0".into(),
            kind: "ethernet".into(),
            state: "connected".into(),
            connection: None,
            ip4: Vec::new(),
            gateway: None,
            dns: Vec::new(),
            ipv4_settings: None,
        }],
        wifi: Vec::new(),
        profiles: vec![NetworkProfile { name: "eth0".into(), kind: "ethernet".into(), active: true }],
    };
    let apk = ApkPackage {
        id: "htop-3.3".into(),
        name: "htop".into(),
        version: "3.3".into(),
        description: None,
        protected: false,
        origin: None,
        origin_label: None,
    };
    let nix = InstalledPackage {
        name: "ripgrep".into(),
        attr_path: None,
        original_url: None,
        url: None,
        description: None,
        version: None,
        store_paths: Vec::new(),
        active: true,
    };
    // the answers as the daemon sends them (`ursine-core/src/modules`)
    let answers: std::collections::BTreeMap<&str, Value> = [
        ("get_bluetooth", bluetooth.clone()),
        ("scan_bluetooth", bluetooth),
        ("get_firewall", json!(FirewallStatus::default())),
        ("list_services", json!({"services": [service]})),
        ("get_network", json!(network)),
        ("apparmor_status", json!(ApparmorView::default())),
        ("list_apk", json!({"packages": [apk]})),
        ("list_installed_nix", json!([nix])),
        ("validate_niri_config", json!({"valid": true, "stdout": "", "stderr": "", "errors": Vec::<NiriValidateError>::new()})),
    ]
    .into_iter()
    .collect();
    fn walk<'v>(v: &'v Value, path: &[&str]) -> Vec<&'v Value> {
        match (v, path.split_first()) {
            (Value::Array(a), _) => a.iter().flat_map(|x| walk(x, path)).collect(),
            (_, None) => vec![v],
            (_, Some((f, rest))) => v.get(*f).map_or(Vec::new(), |x| walk(x, rest)),
        }
    }
    let cat = Catalog::builtin().unwrap();
    let mut wrong = Vec::new();
    for a in cat.actions().iter().filter(|a| !a.states.is_empty()) {
        let Some(answer) = answers.get(a.name.as_str()) else {
            wrong.push(format!("{}: states, and no answer of it here", a.name));
            continue;
        };
        for (w, field) in &a.states {
            let path: Vec<&str> = field.split('.').collect();
            if walk(answer, &path).is_empty() {
                wrong.push(format!("{}: the state {w:?} names {field:?}, which its answer does not have", a.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The question grammar of `action` alone, on [`lists`], with no value sent.
fn question(action: &str, line: &str) -> Result<(), String> {
    let cat = Catalog::builtin().unwrap();
    let none = assistant::catalog::Args::default();
    assistant::order::look(&cat, cat.action(action).unwrap(), line, None, &none, &entries()).map(|_| ())
}

/// [`must_ask`], and the question grammar of the read refuses each request itself, so that no other
/// rule (the router, a read giving way to a change) stands in for it.
fn must_ask_by_grammar(c: &Case, requests: &[&str]) {
    must_ask(c, requests);
    let action = c.answer["action"].as_str().expect("an action");
    let taken: Vec<&&str> = requests.iter().filter(|r| question(action, r).is_ok()).collect();
    assert!(taken.is_empty(), "the question grammar of {action} takes {taken:?}");
}


/// Critic round on the plain questions: an opening of a yes or no question asks whether the object
/// is in a state, so `is the users` is no question; no read answers how, when or where, and `does`
/// needs a verb the look has no place for. Each opening, object word, module word and value is
/// said once, and a determiner never right after another one.
#[test]
fn a_question_has_the_shape_of_a_question_and_says_each_word_once() {
    let users = read("users", "list_users");
    must_ask_by_grammar(
        &users,
        &[
            "how are the users",
            "when are the users",
            "where are the users",
            "does the users",
            "is the users",
            "are the users?",
            "show the users users",
            "list users users",
            "show the the users",
            "show my the users",
            "show show the users",
            "which users are there are there",
        ],
    );
    must_read(&users, &["show the users", "which users are there?"]);
    must_ask_by_grammar(&read("firewall", "get_firewall"), &["is the firewall", "is the firewall firewall on?"]);
    must_ask_by_grammar(&read("bluetooth", "get_bluetooth"), &["is the bluetooth bluetooth adapter on?"]);
    let check = read("niri", "validate_niri_config");
    must_read(&check, &["is my niri config valid"]);
    must_ask_by_grammar(&check, &["is my niri config", "niri config valid"]);
    let jobs = case("printers", json!({"action": "printer_jobs", "printer": "hp"}), "list_printers");
    must_read(&jobs, &["show the jobs of the printer hp"]);
    must_ask_by_grammar(&jobs, &["show the jobs of the printer hp hp"]);
}

/// The name of a read stops before the lead of its argument: `the queued print jobs of the
/// printer` names no printer, so it asks; the jobs of every printer are asked for without the lead.
#[test]
fn the_name_of_a_read_stops_before_the_lead_of_its_argument() {
    let all = read("printers", "printer_jobs");
    must_ask_by_grammar(&all, &["show the queued print jobs of the printer", "show the queued print jobs of the"]);
    must_read(&all, &["show the queued print jobs"]);
    let one = case("printers", json!({"action": "printer_jobs", "printer": "hp"}), "list_printers");
    must_read(&one, &["show the queued print jobs of the printer hp"]);
}
