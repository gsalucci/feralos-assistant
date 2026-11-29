//! The verb condition of a destructive action ("When is a candidate certain", condition 5): a
//! destructive candidate is certain only when the request holds a word of the action's verb family
//! (`verb_families` of the language file). The scenarios come from
//! `docs/designs/destructive-certainty-diagnosis.md`. The model's answers come from a file, so no
//! test needs a model, a clock or a network.

use std::io::Write;
use std::process::{Command, Stdio};

use assistant::catalog::Catalog;
use assistant::rules;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const LISTS: &str = r#"{
 "list_users.users": [{"name": "bob", "value": 1001}],
 "get_network.connections": [{"name": "cafe-wifi", "value": "cafe-wifi"}]
}"#;

struct Turn {
    state: String,
    text: String,
    calls: Vec<String>,
}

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

/// The driver's output split into one block per message.
fn ask_with(flags: &[&str], proposals: &str, script: &str) -> Vec<Turn> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("assistant-verb-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (p, lp, rp) = (
        dir.join("proposals.jsonl"),
        dir.join("lists.json"),
        dir.join("rankings.jsonl"),
    );
    std::fs::write(&p, proposals).unwrap();
    std::fs::write(&lp, LISTS).unwrap();
    std::fs::write(&rp, rankings_of(proposals)).unwrap();
    let mut child = Command::new(BIN)
        .args(["ask", "--proposals", p.to_str().unwrap()])
        .args(["--lists", lp.to_str().unwrap()])
        .args(["--rankings", rp.to_str().unwrap()])
        .args(flags)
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
    let mut turns = Vec::new();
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

fn ask(proposals: &str, script: &str) -> Vec<Turn> {
    ask_with(&[], proposals, script)
}

const POLICIES: [&[&str]; 2] = [
    &["--confirm", "destructive", "--unconfirmed", "all"],
    &["--confirm", "every"],
];

/// A model answer `booster_regenerate` for `request`, as in `none-near-488` of the diagnosis.
fn booster(request: &str) -> String {
    format!(
        "{}\n",
        serde_json::json!({"module": "booster", "request": request, "answer": {"action": "booster_regenerate"}})
    )
}

fn offers_the_rebuild(t: &Turn) -> bool {
    t.text.contains("Rebuild the boot image")
}

#[test]
fn a_destructive_candidate_for_a_request_that_only_looks_is_a_choice() {
    let r = "list the files inside the current initramfs image";
    let t = ask(&booster(r), &format!("{r}\n"));
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].calls.is_empty());
    assert!(
        offers_the_rebuild(&t[0]),
        "reachable from the list: {}",
        t[0].text
    );
}

#[test]
fn a_request_without_a_verb_never_certifies_a_destructive_action() {
    let r = "the boot image files";
    let t = ask(&booster(r), &format!("{r}\n"));
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
}

#[test]
fn the_verb_of_another_action_does_not_certify_a_destructive_action() {
    let r = "delete the initramfs image";
    let t = ask(&booster(r), &format!("{r}\n"));
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
}

#[test]
fn a_request_that_orders_the_destructive_action_is_still_confirmed() {
    let r = "rebuild the initramfs";
    let t = ask(&booster(r), &format!("{r}\nrebuildboot\n"));
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    assert!(t[0].text.contains("rebuildboot"), "{}", t[0].text);
    assert_eq!(t[1].calls, vec![r#"{"action":"booster_regenerate"}"#]);
}

#[test]
fn a_word_of_the_family_certifies_the_action() {
    let fw = r#"{"module":"firewall","request":"reread firewalld","answer":{"action":"reload_firewall"}}
"#;
    let t = ask(fw, "reread firewalld\n");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
    // (`drop` left the family of forgetting a connection in the fifth critic round: it may mean disconnect)
    let net = r#"{"module":"network","request":"please delete the saved network connection cafe-wifi","answer":{"action":"forget_network","connection":"cafe-wifi"}}
"#;
    let t = ask(net, "please delete the saved network connection cafe-wifi\n");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
}

#[test]
fn the_rule_holds_under_both_confirmation_policies() {
    let look = "list the files inside the current initramfs image";
    let order = "rebuild the initramfs";
    for flags in POLICIES {
        let t = ask_with(flags, &booster(look), &format!("{look}\n"));
        assert_eq!(t[0].state, "Choose", "{flags:?}: {}", t[0].text);
        let t = ask_with(flags, &booster(order), &format!("{order}\n"));
        assert_eq!(t[0].state, "Confirm", "{flags:?}: {}", t[0].text);
    }
}

#[test]
fn a_read_and_a_non_destructive_change_are_not_tested_for_the_verb() {
    let r = "list the boot image configuration";
    let read = format!(
        "{}\n",
        serde_json::json!({"module": "booster", "request": r, "answer": {"action": "booster_config_get"}})
    );
    let t = ask(&read, &format!("{r}\n"));
    assert_eq!(t[0].state, "RunRead", "{}", t[0].text);
    // a change that is not destructive is confirmed or run as before, with no verb of a family
    let apk = r#"{"module":"packages_apk","request":"apk install ripgrep","answer":{"action":"install_apk","package":"ripgrep"}}
"#;
    // (since 2026-11-29 the typed package is carried into the call: the confirmation opens at once)
    let t = ask(apk, "apk install ripgrep\n");
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
}

#[test]
fn a_pick_of_a_destructive_action_from_the_list_goes_to_confirmation_without_the_verb() {
    let r = "list the files inside the current initramfs image";
    let first = ask(&booster(r), &format!("{r}\n"));
    // the number of the rebuild in the list as shown
    let n = first[0]
        .text
        .lines()
        .find(|l| l.contains("Rebuild the boot image"))
        .and_then(|l| l.trim_start().split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|d| d.parse::<u32>().ok())
        .unwrap_or_else(|| panic!("no numbered line: {}", first[0].text));
    for flags in POLICIES {
        let t = ask_with(flags, &booster(r), &format!("{r}\n{n}\n"));
        assert_eq!(t[1].state, "Confirm", "{flags:?}: {}", t[1].text);
        assert!(t.iter().all(|x| x.calls.is_empty()));
    }
}

#[test]
fn a_verb_on_another_line_than_the_object_is_no_order_of_it() {
    let obj = "the initramfs image for booster";
    let p = booster(obj);
    // the verb is on line 1, the candidate comes from line 2: until 2026-11-26 certain as a pasted line
    // is (confirmed); a change is certain only as an order now, and line 2 opens with no verb
    let t = ask(&p, &format!("@multi redo it please\\n{obj}\n"));
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    // no verb on any line: a choice
    let t = ask(&p, &format!("@multi thanks a lot\\n{obj}\n"));
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
}

#[test]
fn a_secret_that_is_a_family_word_is_not_matched() {
    // "change" is a word of the family of `set_password`; after the cue it is the secret, which the
    // model and the engine never see: no word of the request is left, so the candidate is a choice
    let p = r#"{"module":"users","request":"the new password for bob is [hidden]","answer":{"action":"set_password","name":"bob"}}
"#;
    // since the thirteenth fix round a secret word opens the hidden prompt whatever follows it, so the value is asked
    // hidden again; the request read with it is a choice, the family word of the first value never read
    let t = ask(p, "the new password for bob is change\nZq9typedPw\n");
    assert_eq!(t[0].state, "Secret", "{}", t[0].text);
    assert_eq!(t[1].state, "Choose", "{}", t[1].text);
    // the same words with the family word outside the secret: the value is asked by the hidden prompt
    // (Rule S), and with it typed the action is certain and goes to its confirmation
    let p = r#"{"module":"users","request":"set the new password for bob","answer":{"action":"set_password","name":"bob"}}
"#;
    let t = ask(p, "set the new password for bob\nZq9typedPw\n");
    assert_eq!(t[0].state, "Secret", "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
}

// ---- the data and the check on whole words

#[test]
fn every_destructive_action_has_a_verb_family() {
    let cat = Catalog::builtin().unwrap();
    let mut n = 0;
    for a in cat.actions().iter().filter(|a| a.destructive) {
        n += 1;
        assert!(!a.verb_family.is_empty(), "{} has no verb family", a.name);
    }
    assert_eq!(n, 51);
    assert!(
        rules::check_all(&cat).is_empty(),
        "{:?}",
        rules::check_all(&cat)
    );
}

#[test]
fn the_noun_settings_does_not_satisfy_a_family_that_holds_set() {
    let cat = Catalog::builtin().unwrap();
    let a = cat.action("set_network_ipv4").unwrap();
    assert!(a.verb_family.contains("set"));
    assert!(!a.verb_in(&["show the network settings of eth0".to_string()]));
    assert!(a.verb_in(&["Set the address of eth0".to_string()]));
    // whole words after case and punctuation, no stemming
    assert!(a.verb_in(&["eth0: SET!".to_string()]));
    assert!(!a.verb_in(&["offset the address".to_string()]));
}

fn lang_without(action: &str) -> String {
    let mut v: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    v["verb_families"].as_object_mut().unwrap().remove(action);
    v.to_string()
}

fn from(lang: &str) -> Result<Catalog, Vec<String>> {
    Catalog::from_json(
        include_str!("../../../data/tools.json"),
        include_str!("../../../data/templates/structure.json"),
        lang,
    )
}

#[test]
fn the_data_rules_refuse_a_destructive_action_without_a_family_and_a_family_that_is_not_verb_forms()
{
    let cat = from(&lang_without("booster_regenerate")).unwrap();
    let found = rules::check_all(&cat);
    assert!(
        found.iter().any(|e| e.contains("booster_regenerate")),
        "{found:?}"
    );
    // a family holds one word per entry, lowercase letters only
    let mut v: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/templates/en.json")).unwrap();
    v["verb_families"]["booster_regenerate"] = serde_json::json!(["rebuild the", "Rebuild", "re4"]);
    let found = rules::check_all(&from(&v.to_string()).unwrap());
    assert!(
        found
            .iter()
            .filter(|e| e.contains("booster_regenerate"))
            .count()
            >= 3,
        "{found:?}"
    );
    // a family of an action that is not destructive is dead data
    v["verb_families"]["booster_regenerate"] = serde_json::json!(["rebuild"]);
    v["verb_families"]["list_disks"] = serde_json::json!(["list"]);
    let found = rules::check_all(&from(&v.to_string()).unwrap());
    assert!(found.iter().any(|e| e.contains("list_disks")), "{found:?}");
    // a family of an action the tool list does not have is refused when the data is read
    v["verb_families"]["no_such_action"] = serde_json::json!(["x"]);
    assert!(from(&v.to_string()).is_err());
}

#[test]
fn the_dialogue_refuses_to_start_when_a_destructive_action_has_no_family() {
    use assistant::dialogue::{Dialogue, Params};
    let cat = from(&lang_without("booster_regenerate")).unwrap();
    let ok = Catalog::builtin().unwrap();
    for (c, expect_ok) in [(&cat, false), (&ok, true)] {
        let r = Dialogue::new(
            c,
            assistant::catalog::builtin_tools(),
            assistant::router::STEP1,
            Box::new(Nobody),
            Box::new(NoSocket),
            Box::new(assistant::lists::StaticLists::default()),
            Params::default(),
        );
        match (r, expect_ok) {
            (Ok(_), true) => {}
            (Err(e), false) => assert!(e.contains("booster_regenerate"), "{e}"),
            (Ok(_), false) => panic!("started without a family"),
            (Err(e), true) => panic!("{e}"),
        }
    }
}

struct Nobody;
impl assistant::dialogue::Proposer for Nobody {
    fn propose(&mut self, _module: &str, _request: &str) -> assistant::dialogue::Proposal {
        assistant::dialogue::Proposal::Nothing
    }
}
struct NoSocket;
impl assistant::dialogue::Ursine for NoSocket {
    fn execute(&mut self, _call: &assistant::catalog::Call) -> Result<String, String> {
        Err("no socket".into())
    }
}

// ---- the control that the condition is not vacuous

struct Rebuild;
impl assistant::dialogue::Proposer for Rebuild {
    fn propose(&mut self, module: &str, _request: &str) -> assistant::dialogue::Proposal {
        let cat = Catalog::builtin().unwrap();
        assistant::dialogue::Proposal::from_value(
            &cat,
            module,
            &serde_json::json!({"action": "booster_regenerate"}),
        )
    }
}
struct RebuildFirst;
impl assistant::dialogue::Ranker for RebuildFirst {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(vec!["booster_regenerate".into()])
    }
}

#[test]
fn a_build_without_the_verb_condition_shows_the_look_only_request_as_certain() {
    use assistant::dialogue::{Dialogue, Mutant, Params, Tag};
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let tag_of = |mutant: Mutant, request: &str| {
        let mut d = Dialogue::new(
            cat,
            assistant::catalog::builtin_tools(),
            assistant::router::STEP1,
            Box::new(Rebuild),
            Box::new(NoSocket),
            Box::new(assistant::lists::StaticLists::default()),
            Params {
                mutant,
                ..Params::default()
            },
        )
        .unwrap();
        d.set_ranker(Box::new(RebuildFirst));
        d.message(request, 1).tag
    };
    // a request with no word of the family that says nothing else: the verb condition stops it, and so
    // does the grammar of a certain request (no verb of the family opens it). Each stops it on its own:
    // without the grammar the verb condition still does, without both the request is certain
    for r in ["the initramfs image", "the boot image"] {
        assert_eq!(tag_of(Mutant::None, r), Tag::Choose, "{r}");
        assert_eq!(tag_of(Mutant::NoVerbTest, r), Tag::Choose, "{r}");
        assert_eq!(tag_of(Mutant::NoAccounting, r), Tag::Choose, "{r}");
        assert_eq!(tag_of(Mutant::NoVerbNoAccounting, r), Tag::Confirm, "{r}");
    }
    // a request that says more (a look, another verb) is stopped by the grammar as well
    for r in [
        "list the files inside the current initramfs image",
        "delete the initramfs image",
    ] {
        assert_eq!(tag_of(Mutant::None, r), Tag::Choose, "{r}");
        assert_eq!(tag_of(Mutant::NoVerbTest, r), Tag::Choose, "{r}");
    }
    let order = "rebuild the initramfs";
    assert_eq!(tag_of(Mutant::None, order), Tag::Confirm);
}

/// Words that are common in a request that does not order the action; a family holds none of them
/// (a read-only request such as "what went wrong with the nix profile" must not certify a rollback).
const NOT_VERB_FORMS: [&str; 12] = [
    "go", "goes", "going", "went", "free", "freed", "frees", "freeing", "use", "used", "uses",
    "using",
];

#[test]
fn a_family_holds_no_word_that_is_common_in_a_request_that_does_not_order_the_action() {
    let cat = Catalog::builtin().unwrap();
    for a in cat.actions() {
        for w in &a.verb_family {
            assert!(
                !NOT_VERB_FORMS.contains(&w.as_str()),
                "{}: {w:?} is not a verb form of the action",
                a.name
            );
        }
    }
}

#[test]
fn a_read_only_request_with_a_loose_word_does_not_certify_a_rollback() {
    let r = "what went wrong with the nix profile";
    let p = format!(
        "{}\n",
        serde_json::json!({"module": "packages_nix", "request": r, "answer": {"action": "rollback_nix"}})
    );
    for flags in POLICIES {
        let t = ask_with(flags, &p, &format!("{r}\n"));
        assert_ne!(t[0].state, "Confirm", "{flags:?}: {}", t[0].text);
    }
}

/// Review finding F002, once a known limit: "clean" and "empty" are verbs of the action `store_gc`
/// and also adjectives, so a question about the state of the store passes the verb condition. The
/// accounting rule closes it: `is` is a word nothing accounts for, so the question is a choice,
/// and nothing runs without the person.
#[test]
fn a_question_with_a_word_that_is_also_a_verb_of_the_action_is_a_choice() {
    let r = "is my nix store clean";
    let p = format!(
        "{}\n",
        serde_json::json!({"module": "packages_nix", "request": r, "answer": {"action": "store_gc_nix"}})
    );
    for flags in POLICIES {
        let t = ask_with(flags, &p, &format!("{r}\nnot this\n"));
        assert_eq!(t[0].state, "Choose", "{flags:?}: {}", t[0].text);
        assert_eq!(calls(&t), 0, "nothing runs without the person's yes");
        let t = ask_with(flags, &p, &format!("{r}\ndo it\n"));
        assert_eq!(
            calls(&t),
            0,
            "\"do it\" never confirms a destructive action"
        );
    }
}

fn calls(turns: &[Turn]) -> usize {
    turns.iter().map(|t| t.calls.len()).sum()
}

const PLAN: &str = include_str!("../../../docs/designs/interaction-contract.md");

/// Review finding F003: the plan names the exclusion list this test enforces.
#[test]
fn the_plan_names_the_exclusion_list() {
    let list = PLAN
        .lines()
        .find(|l| l.contains("named exclusion list of twelve forms"))
        .expect("the plan names the exclusion list");
    for w in NOT_VERB_FORMS {
        assert!(
            list.contains(&format!("`{w}`")),
            "the plan does not name {w}"
        );
    }
}

/// A destructive action whose pair is settled by the request (a value the partners do not take)
/// still needs a word of its verb family: without one the request stays a choice.
#[test]
fn a_settled_destructive_pair_member_without_a_verb_stays_a_choice() {
    let answer = |r: &str| {
        format!(
            "{}\n",
            serde_json::json!({"module": "printers", "request": r, "answer": {"action": "cancel_printer_jobs"}})
        )
    };
    let r = "all print jobs";
    let t = ask(&answer(r), &format!("{r}\n"));
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    let r = "cancel the queued print jobs";
    let t = ask(&answer(r), &format!("{r}\ncancelprinterjobs\n"));
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
}
