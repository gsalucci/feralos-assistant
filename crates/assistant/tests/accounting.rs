//! What makes a change certain (`order::order`, the grammar of a certain request,
//! `docs/designs/interaction-contract.md`; these tests were written for the accounting rule it
//! replaced): the whole request is an order of the action that says no more than its values.
//! A time, a condition, a question, an undo, a report of a failure or a second object is a
//! meaning the candidate does not carry: the request is a choice, never a certain change. The
//! model's answers and the embedding rankings come from files; no model, clock or network.

mod support;

use serde_json::{json, Value};
use support::ask_ranked;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

fn lists(local: bool) -> String {
    let mut services = vec![json!({"name": "nginx", "value": "nginx"}), json!({"name": "sshd", "value": "sshd"})];
    if local {
        services.push(json!({"name": "local", "value": "local"}));
    }
    json!({
        "list_disks.devices": [{"name": "/dev/sda", "value": "/dev/sda"}],
        "list_users.users": [{"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}],
        "list_printers.printers": [{"name": "hp", "value": "hp"}],
        "list_snapshots.snapshots": [{"name": "root.20261101", "value": "root.20261101"}],
        "list_services.services": services,
    })
    .to_string()
}

/// The first state of `request`, the model answering `answer` from `module` and the embedding
/// ranking `ranking` first.
fn first(module: &str, answer: &Value, ranking: &[&str], lists: &str, request: &str) -> String {
    let p = json!({"module": module, "request": request, "answer": answer});
    let r = json!({"request": request, "ranking": ranking});
    let t = ask_ranked(BIN, &format!("{p}\n"), Some(&format!("{r}\n")), lists, &format!("{request}\n"));
    t[0].state.clone()
}

/// A change the request says no more than: its confirmation, or the question for a missing value.
fn certain(state: &str) -> bool {
    ["Confirm", "FillIn", "RunChange"].contains(&state)
}

struct Case {
    module: &'static str,
    answer: Value,
    ranking: Vec<&'static str>,
    local: bool,
}

fn restart() -> Case {
    Case {
        module: "services",
        answer: json!({"action": "service_action", "name": "nginx", "op": "restart"}),
        ranking: vec!["list_services"],
        local: false,
    }
}

fn check(case: &Case, choose: &[&str], keep: &[&str]) {
    let lists = lists(case.local);
    let mut wrong = Vec::new();
    for r in choose {
        let s = first(case.module, &case.answer, &case.ranking, &lists, r);
        if s != "Choose" {
            wrong.push(format!("{r}: {s}, wanted Choose"));
        }
    }
    for r in keep {
        let s = first(case.module, &case.answer, &case.ranking, &lists, r);
        if !certain(&s) {
            wrong.push(format!("{r}: {s}, wanted a certain change"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_time_a_condition_a_question_or_an_undo_makes_a_restart_a_choice() {
    check(
        &restart(),
        &[
            "restart nginx next week",
            "restart nginx every hour",
            "restart nginx daily",
            "restart nginx in five minutes",
            "restart nginx at five",
            "restart nginx after lunch",
            "restart nginx on reboot",
            "restart nginx this evening",
            "restart nginx tomorow",
            "restart nginx if it crashes",
            "restart nginx only if needed",
            "restart nginx when you can",
            "should i restart nginx",
            "can i restart nginx",
            "tell me how to restart nginx",
            "explain restart nginx",
            "maybe restart nginx",
            "restart nginx gives an error",
            "nginx restart errors out",
            "nginx dies on restart",
            "nginx crashes when I restart it",
            "cancel the nginx restart",
            "undo the nginx restart",
            "restart nginx, just kidding",
            // the grammar of an order has no place for a time other than `now`, which is an END word
            // of an order since the second critic round (`restart nginx now` is certain again)
            "restart nginx tonight",
        ],
        &[
            "restart nginx now",
            "restart nginx",
            "please restart nginx",
            "could you restart nginx",
        ],
    );
}

#[test]
fn a_word_of_another_meaning_beside_the_service_makes_a_choice() {
    let stop = Case {
        answer: json!({"action": "service_action", "name": "nginx", "op": "stop"}),
        ..restart()
    };
    check(&stop, &["stop nginx caching"], &["stop nginx"]);
    let enable = Case {
        answer: json!({"action": "service_action", "name": "nginx", "op": "enable"}),
        ..restart()
    };
    check(&enable, &["enable nginx gzip"], &[]);
    for (request, op) in [
        ("stop local backups", "stop"),
        ("restart local printing", "restart"),
        ("disable local login", "disable"),
        ("stop the local network", "stop"),
    ] {
        let local = Case {
            answer: json!({"action": "service_action", "name": "local", "op": op}),
            local: true,
            ..restart()
        };
        // `login` is a secret word: the message names a secret object and gives no value for it, so the
        // reply is the hidden prompt for that value (Rule S, the ninth round), which is no certain change
        if request.contains("login") {
            let s = first(local.module, &local.answer, &local.ranking, &lists(true), request);
            assert_eq!(s, "Secret", "{request}");
            continue;
        }
        check(&local, &[request], &[]);
    }
    let pause = Case {
        module: "printers",
        answer: json!({"action": "pause_printer", "name": "hp", "pause": true}),
        ranking: vec!["list_printers"],
        local: false,
    };
    check(&pause, &["pause printer hp every evening"], &[]);
    let wifi = Case {
        module: "network",
        answer: json!({"action": "set_wifi_enabled", "enabled": false}),
        ranking: vec!["set_wifi_enabled"],
        local: false,
    };
    check(&wifi, &[], &["disable the wifi radio"]);
}

#[test]
fn a_statement_or_a_question_about_the_time_zone_is_no_change_of_it() {
    let zone = Case {
        module: "system",
        answer: json!({"action": "set_timezone", "zone": "Europe/Rome"}),
        ranking: vec!["status"],
        local: false,
    };
    check(
        &zone,
        &[
            "who set the time zone to Europe/Rome",
            "someone set the time zone to Europe/Rome",
            "my time zone is Europe/Rome",
            "the time zone is set to Europe/Rome",
            // a comma and a word after the value: the grammar places neither (certain under the
            // accounting rule, which let courtesy through anywhere)
            "set the time zone to Europe/Rome, thanks",
        ],
        &["set the time zone to Europe/Rome"],
    );
}

/// A second object, however it is joined, is more than the candidate carries.
#[test]
fn a_second_object_makes_a_choice() {
    let apk = Case {
        module: "packages_apk",
        answer: json!({"action": "install_apk", "package": "htop"}),
        ranking: vec!["install_apk"],
        local: false,
    };
    check(
        &apk,
        &[
            "install htop neofetch with apk",
            "install htop with apk; install neofetch with apk",
            "install htop with apk. and neofetch",
            "install htop with apk, then neofetch",
            // (the object word `package` before the name leaves the manager after it unplaced: still a choice)
            "install the htop package with apk",
        ],
        // the name of the manager after the order (`with`, `using` or `via` and the action's own manager) is part of the
        // order since 2026-11-29 (owner decision; it was a choice on purpose before, commit c664c00)
        &["apk install htop", "install htop with apk", "install htop using apk", "install htop via apk"],
    );
    let nix = Case {
        module: "packages_nix",
        answer: json!({"action": "install_nix", "package": "hello"}),
        ranking: vec!["install_nix"],
        local: false,
    };
    check(
        &nix,
        &["install hello cowsay with nix", "install hello with nix + cowsay"],
        &["nix install hello", "install hello with nix"],
    );
}

/// A destructive action, whatever routed it: a second object, a second name, more than the one
/// carried, or a choice the request states that the candidate does not carry.
#[test]
fn a_destructive_action_says_exactly_what_it_carries() {
    let user = Case {
        module: "users",
        answer: json!({"action": "delete_user", "name": "alice"}),
        ranking: vec!["delete_user"],
        local: false,
    };
    check(
        &user,
        &[
            "delete user alice; delete user bob",
            "delete user alice. also delete bob",
            "delete user alice and her files",
            "delete user alice, do not keep her files",
        ],
        // (`delete user alice` alone was a choice before the rule too: the router places it under
        // its threshold, and a destructive action placed so is never certain)
        &[],
    );
    let printer = Case {
        module: "printers",
        answer: json!({"action": "remove_printer", "name": "hp"}),
        ranking: vec!["remove_printer"],
        local: false,
    };
    check(
        &printer,
        &["remove printer hp; remove printer canon"],
        &["remove printer hp"],
    );
    let snapshot = Case {
        module: "snapshots",
        answer: json!({"action": "delete_snapshot", "snapshot": "root.20261101"}),
        ranking: vec!["delete_snapshot"],
        local: false,
    };
    check(
        &snapshot,
        &[
            "delete snapshot root.20261101 and older",
            "delete snapshot root.20261101 plus the older ones",
        ],
        &["delete snapshot root.20261101"],
    );
    let partition = Case {
        module: "disks",
        answer: json!({"action": "partition_delete", "device": "/dev/sda", "number": 1}),
        ranking: vec!["partition_delete"],
        local: false,
    };
    check(
        &partition,
        &["delete partition 1 on /dev/sda and on sdb too"],
        &["delete partition 1 on /dev/sda"],
    );
}

fn system(action: &str, ranking: &[&'static str]) -> Case {
    Case {
        module: "system",
        answer: json!({ "action": action }),
        ranking: ranking.to_vec(),
        local: false,
    }
}

fn firewall_off(ranking: &[&'static str]) -> Case {
    Case {
        module: "firewall",
        answer: json!({"action": "set_firewall_enabled", "enabled": false}),
        ranking: ranking.to_vec(),
        local: false,
    }
}

/// The words of the module's description line (`daemon`, `background job`, `ports`) name other
/// actions of the module, not the object of an action that carries none.
#[test]
fn module_words_do_not_account_for_an_action_that_carries_no_object() {
    check(
        &system("poweroff", &["status"]),
        &["power off the daemon", "power off the background job"],
        &["power off the computer"],
    );
    check(
        &system("reboot", &["reboot"]),
        &["reboot the daemon", "reboot the background job"],
        &["reboot the computer"],
    );
    check(
        &firewall_off(&["set_firewall_enabled"]),
        &["disable the firewall ports", "disable the firewall services"],
        &["disable the firewall"],
    );
}


fn partition_delete() -> Case {
    Case {
        module: "disks",
        answer: json!({"action": "partition_delete", "device": "/dev/sda", "number": 1}),
        ranking: vec!["partition_delete"],
        local: false,
    }
}

/// A modal counts as courtesy only before `you` or `please`; a question stays a question.
#[test]
fn a_modal_question_is_no_change() {
    check(
        &system("reboot", &["status"]),
        &["could the computer reboot?", "would the computer reboot", "can the computer reboot"],
        // (`can you please reboot the computer` was in this list until the capability answer: a line that opens with
        // `can you` is now a question answered by code, `capability_answer::a_can_you_that_routes_says_yes_by_code_alone`)
        &["please reboot the computer"],
    );
    check(&system("reboot", &["status"]), &["could you reboot the computer?"], &[]);
    check(
        &system("reboot", &["status"]),
        &[],
        &["could you reboot the computer"],
    );
    check(
        &firewall_off(&["set_firewall_enabled"]),
        &["could the firewall disable my services?", "could you disable the firewall?"],
        &["could you disable the firewall"],
    );
    check(
        &partition_delete(),
        &["can partition 1 on /dev/sda delete my data?"],
        &["delete partition 1 on /dev/sda"],
    );
}


/// A unit after a number says a size; the argument that carries the number must be one.
#[test]
fn a_unit_word_word_does_not_turn_a_size_into_an_index() {
    check(
        &partition_delete(),
        &[
            "delete the 1 gb partition on /dev/sda",
            "delete the 1 mb partition on /dev/sda",
            "delete the 1 tb partition on /dev/sda",
            "delete partition 1 percent on /dev/sda",
            "delete the 1gib partition on /dev/sda",
        ],
        &["delete partition 1 on /dev/sda"],
    );
    let create = Case {
        module: "disks",
        answer: json!({"action": "partition_create", "device": "/dev/sda", "start_mib": 1, "end_mib": 2000}),
        ranking: vec!["partition_create"],
        local: false,
    };
    check(
        &create,
        &["create a partition on /dev/sda from 1 mib to 2000 gb"],
        &["create a partition on /dev/sda from 1 mib to 2000 mib", "create a partition on /dev/sda from 1 to 2000 mebibytes"],
    );
}


/// The weak form (the embedding reading agrees) keeps the words that change the meaning.
#[test]
fn the_weak_form_form_keeps_negations_questions_reversals_and_second_objects() {
    let restart = Case { ranking: vec!["service_action"], ..restart() };
    check(
        &restart,
        &[
            "do not restart nginx",
            "don't restart nginx",
            "dont restart nginx",
            "never restart nginx",
            "no restart nginx",
            "should i restart nginx?",
            "restart nginx?",
            "cancel the nginx restart",
            "undo the nginx restart",
            "abort restarting nginx",
            "restart nginx and the network",
            "restart nginx and reboot",
            "restart nginx and sshd",
            // a question mark or a comma and a word after the order: certain under the accounting rule
            "could you restart nginx?",
            "restart nginx, thanks",
        ],
        &["restart nginx", "please restart nginx", "could you restart nginx"],
    );
    let zone = Case {
        module: "system",
        answer: json!({"action": "set_timezone", "zone": "Europe/Rome"}),
        ranking: vec!["set_timezone"],
        local: false,
    };
    check(
        &zone,
        &["should the time zone be Europe/Rome?"],
        &["set the time zone to Europe/Rome"],
    );
    let wifi = Case {
        module: "network",
        answer: json!({"action": "set_wifi_enabled", "enabled": false}),
        ranking: vec!["set_wifi_enabled"],
        local: false,
    };
    check(&wifi, &["do not turn wifi off", "never turn the wifi off"], &["turn the wifi off"]);
}


/// What a request must not be read as, whatever its first screen: a state that acts or asks to
/// act (`RunRead` for a read).
fn check_state(case: &Case, requests: &[&str], states: &[&str], wanted: bool) {
    let lists = lists(case.local);
    let mut wrong = Vec::new();
    for r in requests {
        let s = first(case.module, &case.answer, &case.ranking, &lists, r);
        if states.contains(&s.as_str()) != wanted {
            wrong.push(format!("{r}: {s}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}


/// A read does not answer a request for a change, nor one about an account somewhere else.
#[test]
fn a_read_runs_only_for_a_request_that_asks_for_one() {
    let users = Case {
        module: "users",
        answer: json!({"action": "list_users"}),
        ranking: vec!["list_users"],
        local: false,
    };
    check_state(
        &users,
        &[
            "delete all users",
            "please delete all users",
            "could you delete all users?",
            "list the users of my github account",
            "list the users of my gmail account",
        ],
        &["RunRead"],
        false,
    );
    check_state(&users, &["list the users", "show all users", "which users"], &["RunRead"], true);
    // `are there` opens a question since the owner's decision of 2026-11-26 (`there` stands only in it)
    check_state(&users, &["which users are there?"], &["RunRead"], true);
    check_state(&users, &["which users are there and delete bob"], &["RunRead"], false);
}

/// A helper verb before the verb of the order has no place in its grammar: the request asks, and so
/// do `do you`, `do i`. (The accounting rule took `run restart nginx` and `please do restart nginx`
/// as orders; the plain order says the same.)
#[test]
fn a_helper_verb_before_the_verb_asks() {
    let restart = Case { ranking: vec!["service_action"], ..restart() };
    check(
        &restart,
        &["do you restart nginx", "do i restart nginx", "run nginx and do restart sshd", "run restart nginx", "please do restart nginx"],
        &["restart nginx"],
    );
}

/// F3 of the thirteenth critic round: a paste whose other line no request is read from (`don't`, `never mind`, `but
/// only on friday`) was confirmed as if that line were not there. It asks now, naming the lines it could not place, and
/// nothing runs.
#[test]
fn a_paste_with_a_line_no_request_is_read_from_asks_and_names_it() {
    let lists = lists(false);
    let stop = ("services", json!({"action": "service_action", "name": "nginx", "op": "stop"}), "service_action", "stop nginx");
    let reboot = ("system", json!({"action": "reboot"}), "reboot", "reboot");
    let snapshot = ("snapshots", json!({"action": "delete_snapshot", "snapshot": "root.20261101"}), "delete_snapshot", "delete the snapshot root.20261101");
    let mut wrong = Vec::new();
    for ((module, answer, ranking, request), message, unplaced) in [
        (&stop, "stop nginx\\ndon't", "2"),
        (&reboot, "reboot\\nnever mind", "2"),
        (&stop, "stop nginx\\nbut only on friday", "2"),
        (&stop, "stop nginx\\nexcept sshd", "2"),
        (&stop, "not now\\nstop nginx", "1"),
        (&snapshot, "delete the snapshot root.20261101\\nno", "2"),
    ] {
        let p = json!({"module": module, "request": request, "answer": answer});
        let r = json!({"request": request, "ranking": [ranking]});
        let t = ask_ranked(BIN, &format!("{p}\n"), Some(&format!("{r}\n")), &lists, &format!("@multi {message}\n"));
        let named = format!("No request was read from these lines, and they may change what the rest means: {unplaced}.");
        if t[0].state != "Choose" || !t[0].text.contains(&named) || !t[0].calls.is_empty() {
            wrong.push(format!("{message}: {} {}", t[0].state, t[0].text));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
