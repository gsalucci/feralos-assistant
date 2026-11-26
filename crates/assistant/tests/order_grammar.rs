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
        "list_users.users": [{"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}],
        "list_printers.printers": [{"name": "hp", "value": "hp"}],
        "list_snapshots.snapshots": [{"name": "root.20261101", "value": "root.20261101"}],
        "list_services.services": [
            {"name": "nginx", "value": "nginx"}, {"name": "sshd", "value": "sshd"},
            {"name": "systemd-networkd", "value": "systemd-networkd"}, {"name": "cups-browsed", "value": "cups-browsed"},
            {"name": "cupsd", "value": "cupsd"},
        ],
        "list_apk.packages": [{"name": "htop", "value": "htop"}],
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

/// The request as the model, the embedding model and the logs see it: redacted when it holds a
/// secret cue word, by the program's own redaction.
fn seen(request: &str) -> String {
    let cat = Catalog::builtin().unwrap();
    let vocab = assistant::secret::Vocabulary::of_catalog(&cat);
    let entries: assistant::lists::StaticLists = assistant::lists::StaticLists(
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
    );
    assistant::secret::redact_message(&cat, &vocab, &entries, request)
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
            "reboot the computer now",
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
            "is bluetooth on",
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
        &["show the bluetooth"],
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
        assistant::order::order(&cat, cat.action(action).unwrap(), line, None, &sent, &none)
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
