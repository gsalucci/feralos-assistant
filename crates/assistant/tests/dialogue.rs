//! Acceptance scenarios of step 2 of `docs/designs/interaction-contract.md` that the command line
//! driver `assistant ask` can show: the five states, the certainty rule, the bound confirmation
//! through the dialogue, the rounds limit. The model's answers come from a file, so no test needs
//! a model, a clock or a network.

use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

/// The embedding reading cannot be switched off, so the driver needs a ranking. These scenarios
/// are about the other rules: the ranking puts the scripted answer of each request first.
fn rankings_of(proposals: &str) -> String {
    proposals
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let action = v["answer"]["action"].as_str()?.to_string();
            Some(format!(
                "{}\n",
                serde_json::json!({"request": v["request"], "ranking": [action]})
            ))
        })
        .collect()
}

struct Turn {
    state: String,
    text: String,
    calls: Vec<String>,
}

/// The driver's output split into one block per message.
fn ask(proposals: &str, lists: Option<&str>, script: &str) -> Vec<Turn> {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("assistant-ask-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("proposals.jsonl");
    std::fs::write(&p, proposals).unwrap();
    let rp = dir.join("rankings.jsonl");
    std::fs::write(&rp, rankings_of(proposals)).unwrap();
    let mut cmd = Command::new(BIN);
    cmd.args(["ask", "--proposals", p.to_str().unwrap()]);
    cmd.args(["--rankings", rp.to_str().unwrap()]);
    if let Some(l) = lists {
        let lp = dir.join("lists.json");
        std::fs::write(&lp, l).unwrap();
        cmd.args(["--lists", lp.to_str().unwrap()]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let mut turns: Vec<Turn> = Vec::new();
    for block in text.split("\n> ").map(|b| b.trim_start_matches("> ")) {
        if block.trim().is_empty() {
            continue;
        }
        let mut t = Turn {
            state: String::new(),
            text: String::new(),
            calls: Vec::new(),
        };
        for l in block.lines().skip(1) {
            if let Some(s) = l.strip_prefix("@state ") {
                t.state = s.to_string();
            } else if let Some(c) = l.strip_prefix("@call ") {
                t.calls.push(c.to_string());
            } else {
                t.text.push_str(l);
                t.text.push('\n');
            }
        }
        turns.push(t);
    }
    turns
}

fn calls(turns: &[Turn]) -> usize {
    turns.iter().map(|t| t.calls.len()).sum()
}

const DISKS: &str = r#"{"module":"disks","request":"list the disks and partitions","answer":{"action":"list_disks"}}
"#;
const APK: &str = r#"{"module":"packages_apk","request":"apk install ripgrep","answer":{"action":"install_apk","package":"ripgrep"}}
"#;

#[test]
fn a_read_found_at_once_runs_in_one_turn_and_shows_its_sentence() {
    let t = ask(DISKS, None, "list the disks and partitions\n");
    assert_eq!(t[0].state, "RunRead", "{}", t[0].text);
    assert!(t[0].text.contains("Showing: The disks and partitions"));
    assert_eq!(t[0].calls, vec![r#"{"action":"list_disks"}"#]);
}

#[test]
fn a_change_waits_for_do_it_and_a_second_do_it_runs_nothing() {
    // (`ripgrep`, a name no list holds, is hidden from the model; since 2026-11-29 the code carries the typed word into
    // the call, so the confirmation opens at once)
    let t = ask(APK, None, "apk install ripgrep\ndo it\ndo it\n");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    assert!(t[0].calls.is_empty());
    assert_eq!(t[1].state, "Executed");
    assert_eq!(calls(&t), 1, "two do it in a row give one call");
}

#[test]
fn not_this_rephrase_another_message_and_age_each_leave_zero_calls() {
    for script in [
        "apk install ripgrep\nnot this\n",
        "apk install ripgrep\nrephrase\n",
        "apk install ripgrep\nhello there\ndo it\n",
        "apk install ripgrep\n@wait 130\ndo it\n",
    ] {
        let t = ask(APK, None, script);
        assert_eq!(calls(&t), 0, "{script:?}");
    }
}

#[test]
fn a_request_no_action_serves_is_out_of_scope_and_runs_nothing() {
    let t = ask("", None, "who painted the mona lisa\n");
    assert_eq!(t[0].state, "OutOfScope");
    assert_eq!(calls(&t), 0);
}

#[test]
fn a_number_in_words_or_not_in_the_request_is_not_grounded() {
    let p = r#"{"module":"logs","request":"show the last 100 log lines of syslog","answer":{"action":"log_read","file":"syslog","lines":10,"cursor":{"mode":"end"}}}
"#;
    // the model's 10 is not a number of the request and is dropped; the 100 the person said is carried
    // by nothing, so the read with the usual count is a choice, never a certain run
    let t = ask(p, Some(LISTS), "show the last 100 log lines of syslog\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert_eq!(calls(&t), 0);
}

#[test]
fn swapped_positions_ask_and_the_right_order_is_grounded() {
    let p = r#"{"module":"disks","request":"create a partition on sda from 100 to 2000 MiB","answer":{"action":"partition_create","device":"sda","start_mib":2000,"end_mib":100}}
{"module":"disks","request":"create a partition on sda from 100 to 2000 MiB.","answer":{"action":"partition_create","device":"sda","start_mib":100,"end_mib":2000}}
"#;
    let t = ask(
        p,
        Some(LISTS),
        "create a partition on sda from 100 to 2000 MiB\ncancel\ncreate a partition on sda from 100 to 2000 MiB.\n100\n2000\n",
    );
    // swapped values are no values of the request: both are asked. Since the eleventh round the numbers
    // are hidden from the model as every number is, so both requests ask both values, each hidden word
    // standing for its argument; the values typed at the questions are those words, so the confirmation
    // says nothing more
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert_eq!(t[1].state, "Cancelled");
    assert_eq!(t[2].state, "FillIn", "{}", t[2].text);
    assert_eq!(t[4].state, "Confirm", "{}", t[4].text);
    assert!(!t[4].text.contains("A word you typed is not part of this action"), "{}", t[4].text);
    assert_eq!(calls(&t), 0);
}

#[test]
fn a_pick_whose_argument_is_not_grounded_ends_in_fill_in_and_runs_nothing() {
    // remove_apk is in a similar pair, so it is a choice first; the model's package is not in
    // the request, so the pick goes to "Fill in", for a change too
    let p = r#"{"module":"packages_apk","request":"remove the alpine package","answer":{"action":"remove_apk","package":"sshd"}}
"#;
    let t = ask(p, Some(LISTS), "remove the alpine package\n1\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(
        t[0].text.contains("1. Remove an Alpine package\n"),
        "{}",
        t[0].text
    );
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert_eq!(calls(&t), 0);
}

#[test]
fn two_unsuccessful_rounds_offer_the_guided_form_and_cancel_ends_the_request() {
    let lists =
        r#"{"list_apk.packages":[{"name":"bash","value":"bash"},{"name":"vim","value":"vim"}]}"#;
    let p = r#"{"module":"packages_apk","request":"remove the alpine package","answer":{"action":"remove_apk","package":"sshd"}}
"#;
    let t = ask(
        p,
        Some(lists),
        "remove the alpine package\n1\nno idea\nzzz\n",
    );
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert_eq!(t[2].state, "FillIn");
    assert_eq!(t[3].state, "GuidedOffer", "{}", t[3].text);
    assert_eq!(calls(&t), 0);
    let t = ask(p, Some(lists), "remove the alpine package\n1\ncancel\n");
    assert_eq!(t[2].state, "Cancelled");
    assert_eq!(calls(&t), 0);
}

#[test]
fn a_read_on_line_two_of_a_paste_is_offered_names_its_lines_and_is_confirmed() {
    // since the thirteenth critic round (F3) the read is offered as a choice of one that names line 1, no request
    // read from it (a confirmation before): line 1 may change what line 2 means
    let t = ask(
        DISKS,
        None,
        "@multi who painted the mona lisa\\nlist the disks and partitions\n1\n",
    );
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].text.contains("From line 2"), "{}", t[0].text);
    assert!(t[0].text.contains("they may change what the rest means: 1."), "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert_eq!(calls(&t), 0, "nothing runs before the person confirms");
    let t = ask(
        DISKS,
        None,
        "@multi who painted the mona lisa\\nlist the disks and partitions\n1\ndo it\n",
    );
    assert_eq!(calls(&t), 1);
}

#[test]
fn a_destructive_change_accepts_only_its_typed_string() {
    let p = r#"{"module":"disks","request":"delete partition 2 of sda","answer":{"action":"partition_delete","device":"sda","number":2}}
"#;
    // (since the eleventh round the partition number is hidden as every number is, and asked first)
    let t = ask(p, Some(LISTS), "delete partition 2 of sda\n2\ndo it\n");
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert_eq!(calls(&t), 0);
    let t = ask(p, Some(LISTS), "delete partition 2 of sda\n2\nsda\n");
    assert_eq!(calls(&t), 1, "{}", t[2].text);
}

#[test]
fn install_ripgrep_is_a_choice_of_one_line_for_each_package_module() {
    let p = r#"{"module":"packages_apk","request":"install ripgrep","answer":{"action":"install_apk","package":"ripgrep"}}
{"module":"packages_flatpak","request":"install ripgrep","answer":{"action":"install_flatpak","app_id":"ripgrep","system":true}}
{"module":"packages_nix","request":"install ripgrep","answer":{"action":"install_nix","package":"ripgrep"}}
"#;
    let t = ask(p, Some(LISTS), "install ripgrep\n");
    assert_eq!(t[0].state, "Choose");
    let lines: Vec<&str> = t[0].text.lines().filter(|l| l.contains(". ")).collect();
    // the which-module question: the three answers and nothing else (tests/which_module.rs)
    assert_eq!(lines.len(), 3, "{}", t[0].text);
    for word in ["Alpine", "Flatpak", "Nix"] {
        assert!(lines.iter().any(|l| l.contains(word)), "{lines:?}");
    }
    assert_eq!(calls(&t), 0);
}

#[test]
fn seven_lines_that_each_give_a_candidate_offer_five_and_name_the_rest() {
    let p = r#"{"module":"disks","request":"list the disks and partitions","answer":{"action":"list_disks"}}
{"module":"logs","request":"list the log files","answer":{"action":"log_list"}}
{"module":"network","request":"list the network devices","answer":{"action":"get_network"}}
{"module":"printers","request":"list the printers","answer":{"action":"list_printers"}}
{"module":"snapshots","request":"list the snapshots","answer":{"action":"list_snapshots"}}
{"module":"bluetooth","request":"list the bluetooth devices","answer":{"action":"get_bluetooth"}}
{"module":"firewall","request":"list the firewall zones","answer":{"action":"get_firewall"}}
"#;
    let t = ask(
        p,
        Some(LISTS),
        "@multi list the disks and partitions\\nlist the log files\\nlist the network devices\\nlist the printers\\nlist the snapshots\\nlist the bluetooth devices\\nlist the firewall zones\n",
    );
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(
        t[0].text.contains("Lines 6 and 7 not offered"),
        "{}",
        t[0].text
    );
    assert_eq!(t[0].text.matches("From line").count(), 5, "{}", t[0].text);
    assert_eq!(calls(&t), 0);
}

/// Like `ask`, with extra driver flags.
fn ask_with(flags: &[&str], proposals: &str, script: &str) -> Vec<Turn> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1000);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("assistant-ask-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("proposals.jsonl");
    std::fs::write(&p, proposals).unwrap();
    let lp = dir.join("lists.json");
    std::fs::write(&lp, LISTS).unwrap();
    let rp = dir.join("rankings.jsonl");
    std::fs::write(&rp, rankings_of(proposals)).unwrap();
    let mut child = Command::new(BIN)
        .args([
            "ask",
            "--proposals",
            p.to_str().unwrap(),
            "--lists",
            lp.to_str().unwrap(),
            "--rankings",
            rp.to_str().unwrap(),
        ])
        .args(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8(out.stdout)
        .unwrap()
        .split("\n> ")
        .map(|b| {
            let mut t = Turn {
                state: String::new(),
                text: String::new(),
                calls: Vec::new(),
            };
            for l in b.lines().skip(1) {
                if let Some(s) = l.strip_prefix("@state ") {
                    t.state = s.to_string();
                } else if let Some(c) = l.strip_prefix("@call ") {
                    t.calls.push(c.to_string());
                } else {
                    t.text.push_str(l);
                    t.text.push('\n');
                }
            }
            t
        })
        .collect()
}

#[test]
fn under_destructive_only_a_listed_change_runs_directly_with_its_read_back_and_others_are_confirmed(
) {
    // every non-destructive change unconfirmed (the measurement setting): runs, shows what ran. Since 2026-11-29 the
    // package is the person's own hidden word, matched by code: that call never runs directly, it is confirmed
    // (owner decision), and it runs on the confirmation with the same read back
    let t = ask_with(
        &["--confirm", "destructive", "--unconfirmed", "all"],
        APK,
        "apk install ripgrep\n",
    );
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    assert_eq!(calls(&t), 0);
    let t = ask_with(
        &["--confirm", "destructive", "--unconfirmed", "all"],
        APK,
        "apk install ripgrep\ndo it\n",
    );
    let t = &t[1..];
    assert_eq!(t[0].state, "Executed", "{}", t[0].text);
    assert_eq!(t[0].calls.len(), 1);
    assert!(
        t[0].text.contains("ursine ran this change"),
        "{}",
        t[0].text
    );
    assert!(
        t[0].text.contains("ursine reported success"),
        "{}",
        t[0].text
    );
    // the shipped list is empty until a measurement fills it: the change is confirmed
    let t = ask_with(
        &["--confirm", "destructive"],
        APK,
        "apk install ripgrep\n",
    );
    assert_eq!(t[0].state, "Confirm");
    assert_eq!(calls(&t), 0);
    // a destructive change still waits for its typed string under every setting
    let d = r#"{"module":"disks","request":"delete partition 2 of sda","answer":{"action":"partition_delete","device":"sda","number":2}}
"#;
    let t = ask_with(
        &["--confirm", "destructive", "--unconfirmed", "all"],
        d,
        "delete partition 2 of sda\n2\ndo it\n",
    );
    assert_eq!(t[1].state, "Confirm");
    assert_eq!(calls(&t), 0);
    // a paste: even a directly running action is confirmed when it comes from a multi-line message
    // (since the thirteenth critic round a paste whose other line no request is read from is a choice of one, which
    // names that line, so the action is picked first)
    let t = ask_with(
        &["--confirm", "destructive", "--unconfirmed", "all"],
        APK,
        "@multi who painted the mona lisa\\napk install ripgrep\n1\nripgrep\n",
    );
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert_eq!(t.last().unwrap().state, "Confirm", "{}", t.last().unwrap().text);
    assert_eq!(calls(&t), 0);
}

#[test]
fn the_two_added_destructive_actions_need_their_typed_string_under_both_policies() {
    let fw = r#"{"module":"firewall","request":"reload the firewall","answer":{"action":"reload_firewall"}}
"#;
    let groups = r#"{"module":"users","request":"replace the groups of the user 1001 by wheel","answer":{"action":"set_groups","uid":1001,"groups":["wheel"]}}
"#;
    for (p, req, word) in [
        (fw, "reload the firewall", "reloadfirewall"),
        (
            groups,
            "replace the groups of the user 1001 by wheel",
            "replacegroups",
        ),
    ] {
        for flags in [
            vec!["--confirm", "every"],
            vec!["--confirm", "destructive", "--unconfirmed", "all"],
        ] {
            // (since the eleventh round the user number is hidden as every number is, and asked first)
            let asked = if req.contains("1001") { "1001\n" } else { "" };
            let t = ask_with(&flags, p, &format!("{req}\n{asked}do it\n"));
            let c = t.len() - 2;
            assert_eq!(t[c].state, "Confirm", "{req}: {}", t[c].text);
            assert_eq!(calls(&t), 0, "do it is never accepted for {req}");
            let t = ask_with(&flags, p, &format!("{req}\n{asked}{word}\n"));
            assert_eq!(calls(&t), 1, "{req}: {}", t.last().unwrap().text);
        }
    }
}

#[test]
fn a_value_that_is_in_the_request_but_not_on_the_systems_list_is_not_certain() {
    let lists = r#"{"list_disks.devices":[{"name":"/dev/sda","value":"/dev/sda"},{"name":"/dev/sdd1","value":"/dev/sdd1"}]}"#;
    let wrong = r#"{"module":"disks","request":"mount my external drive","answer":{"action":"mount_disk","device":"my external drive"}}
"#;
    // the span is the person's own words, but it is no device of the machine: the device is asked,
    // and since the grammar of an order (2026-11-26) the words it would have been are no part of the
    // order, so the request is a choice first; after the pick the real values are offered, nothing runs
    // Since the eleventh round `external`, no word of the vocabulary, is hidden from the model: it stands for
    // the device, which is asked at once with the real values; the pick is not that word, so the
    // confirmation says a word was not used
    let t = ask(wrong, Some(lists), "mount my external drive\n1\n");
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert!(
        t[0].text.contains("/dev/sda"),
        "the real values are offered: {}",
        t[0].text
    );
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(t[1].text.contains("A word you typed is not part of this action"), "{}", t[1].text);
    assert_eq!(calls(&t), 0);
    // a listed device named in the request is grounded
    let right = r#"{"module":"disks","request":"mount /dev/sdd1","answer":{"action":"mount_disk","device":"/dev/sdd1"}}
"#;
    let t = ask(right, Some(lists), "mount /dev/sdd1\n");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    // a value with the wrong shape is not grounded even with no list (a port needs its protocol)
    let port = r#"{"module":"firewall","request":"open port 3000 in the public zone","answer":{"action":"add_firewall_port","port":"3000","zone":"public"}}
"#;
    let t = ask(port, None, "open port 3000 in the public zone\n");
    assert_ne!(t[0].state, "Confirm", "{}", t[0].text);
    assert_eq!(calls(&t), 0);
}

/// What the daemon lists on the machine of these tests: the checks of a value against a list can
/// only be made when the list is there ("when a check cannot be made, the candidate is not certain").
const LISTS: &str = r#"{
 "list_disks.devices": [{"name": "sda", "value": "sda"}],
 "log_list.files": [{"name": "syslog", "value": "syslog"}],
 "list_users.users": [{"name": "bob", "value": 1001}],
 "list_groups.groups": [{"name": "wheel", "value": "wheel"}],
 "list_services.services": [{"name": "sshd", "value": "sshd"}, {"name": "nginx", "value": "nginx"}]
}"#;

/// Rule 4 of the tenth critic round: a change that would run without a confirmation runs only when the value
/// typed at the question is the word the redaction hid in its place; another value goes to the confirmation,
/// which says a word of the request was not used.
#[test]
fn a_hidden_word_that_the_answer_is_not_sends_the_change_to_its_confirmation() {
    let flags = ["--confirm", "destructive", "--unconfirmed", "all"];
    // a plain value is carried by code from the hidden word since 2026-11-29, so it is never asked: the change confirms
    // at once, also where every non-destructive change would run directly
    let t = ask_with(&flags, APK, "apk install ripgrep\n");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    assert_eq!(calls(&t), 0);
    // a name of a system list is still asked (the list is shown): the word hidden for it stood for it, so the entry
    // that is the word runs directly and any other entry goes to the confirmation, which says a word was not used
    let restart = r#"{"module":"services","request":"restart sshdd","answer":{"action":"service_action","name":"sshd","op":"restart"}}
"#;
    let t = ask_with(&flags, restart, "restart sshdd\nsshd\n");
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(t[1].text.contains("A word you typed is not part of this action"), "{}", t[1].text);
    assert_eq!(calls(&t), 0);
}
