//! Scenarios 12 to 18 of `docs/designs/interaction-contract.md`: what runs without a confirmation, the
//! list in force and its identity, "wrong run", the repeat rule, the rate limit and the paste markers.
//! The model's answers are scripted, ursine is a recorder, the clock is the test's own.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

#[derive(Clone, Default)]
struct Script(Rc<RefCell<BTreeMap<(String, String), Value>>>);

impl Proposer for Script {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        match self
            .0
            .borrow()
            .get(&(module.to_string(), request.to_string()))
        {
            Some(v) => Proposal::from_value(&cat, module, v),
            None => Proposal::Nothing,
        }
    }
}

/// The ranking that keeps the embedding reading neutral in these scenarios: the scripted answer
/// of the request is ranked first, so only the rule under test decides.
impl Ranker for Script {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0
            .borrow()
            .iter()
            .find(|((_, r), _)| r == request)
            .and_then(|(_, v)| v["action"].as_str())
            .map(|a| vec![a.to_string()])
    }
}

/// What the recorder answers to a change: it runs, ursine refuses it, or ursine accepts it as a background job
/// that then fails.
#[derive(Clone, Copy, Default, PartialEq)]
enum Answer {
    #[default]
    Runs,
    Refuses,
    JobFails,
}

#[derive(Clone, Default)]
struct Socket(Rc<RefCell<Vec<Call>>>, Rc<std::cell::Cell<Answer>>);

impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        match (self.1.get(), call.action.as_str()) {
            (_, "job_output") => Ok(json!({"lines": "error: unfree\n", "offset": 13, "status": "done", "exit_code": 1}).to_string()),
            (Answer::Refuses, WIFI_ACTION) => Err("no radio".into()),
            (Answer::JobFails, WIFI_ACTION) => Ok(json!({"job_id": "aab31d9e86c4e7cc"}).to_string()),
            _ => Ok("ok".into()),
        }
    }

    fn pause(&mut self, _: std::time::Duration) {}
}

struct Rig {
    d: Dialogue<'static>,
    socket: Socket,
    script: Script,
}

fn rig(params: Params, list: &[&str]) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let (script, socket) = (Script::default(), Socket::default());
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(script.clone()),
        Box::new(socket.clone()),
        Box::new(lists()),
        params,
    )
    .expect("start");
    d.set_ranker(Box::new(script.clone()));
    d.set_unconfirmed(Some(list.iter().map(|s| s.to_string()).collect()));
    Rig { d, socket, script }
}

impl Rig {
    /// The model's answer for `request`, keyed by what the model receives of it (every line is redacted since
    /// the eleventh round).
    fn teach(&self, module: &str, request: &str, answer: Value) {
        let shown = self.d.shown_request(request);
        self.script
            .0
            .borrow_mut()
            .insert((module.into(), shown), answer);
    }
    /// Calls at the socket that are not the read-back reads of a change.
    fn calls(&self) -> usize {
        let cat = Catalog::builtin().unwrap();
        self.socket
            .0
            .borrow()
            .iter()
            .filter(|c| cat.action(&c.action).is_some_and(|a| !a.read_only))
            .count()
    }
}

const WIFI: &str = "disable the wifi radio";
const WIFI_ACTION: &str = "set_wifi_enabled";

fn wifi(r: &Rig, request: &str) {
    r.teach(
        "network",
        request,
        json!({"action": WIFI_ACTION, "enabled": false}),
    );
}

#[test]
fn a_listed_change_runs_unconfirmed_and_shows_its_consequence_and_read_back_under_destructive_only()
{
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    wifi(&r, WIFI);
    let a = r.d.message(WIFI, 0);
    assert_eq!(a.tag, Tag::RunChange, "{}", a.text);
    assert_eq!(r.calls(), 1);
    assert!(
        a.text.contains("Wi-Fi connections drop"),
        "the consequence line: {}",
        a.text
    );
    assert!(a.text.contains("ursine reported success"), "{}", a.text);
    assert!(a.text.contains("wrong run 1"), "{}", a.text);
    // the same request under every_change waits for "do it"
    let mut r = rig(
        Params {
            confirm: ConfirmPolicy::EveryChange,
            ..Params::default()
        },
        &[WIFI_ACTION],
    );
    wifi(&r, WIFI);
    assert_eq!(r.d.message(WIFI, 0).tag, Tag::Confirm);
    assert_eq!(r.calls(), 0);
    // requested a second time at once: Confirm with the repeat line
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    wifi(&r, WIFI);
    r.d.message(WIFI, 0);
    let again = r.d.message(WIFI, 1);
    assert_eq!(again.tag, Tag::Confirm, "{}", again.text);
    assert!(
        again.text.contains("You ran this same change just before"),
        "{}",
        again.text
    );
    assert_eq!(r.calls(), 1);
}

#[test]
fn an_unlisted_change_and_a_listed_change_from_a_paste_are_confirmed() {
    let mut r = rig(Params::default(), &[]);
    wifi(&r, WIFI);
    assert_eq!(r.d.message(WIFI, 0).tag, Tag::Confirm);
    assert_eq!(r.calls(), 0);
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    wifi(&r, WIFI);
    let a =
        r.d.message(&format!("who painted the mona lisa\n{WIFI}"), 0);
    // since the thirteenth critic round (F3) the listed change of the paste is first offered as a choice of one that
    // names line 1, then confirmed after the pick: picking is not confirming
    assert_eq!(a.tag, Tag::Choose, "{}", a.text);
    let a = r.d.message("1", 1);
    assert_eq!(a.tag, Tag::Confirm, "{}", a.text);
    assert_eq!(r.calls(), 0);
}

#[test]
fn a_line_with_a_paste_marker_is_confirmed_even_when_listed_and_a_plain_one_is_not() {
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    // marked by its length (over 200 characters): a pasted line carries words nothing accounts for
    // (`error`, `unreachable`, `continue` of the wording this test had), and such a line is a choice
    // before it is ever a paste; this one is fully understood (white space between its words, which
    // the grammar of a certain request reads as one break: thirty `please` before it), and only the
    // marker confirms it
    let marked = WIFI.replacen(' ', &" ".repeat(201), 1);
    let marked = marked.as_str();
    r.teach(
        "network",
        marked,
        json!({"action": WIFI_ACTION, "enabled": false}),
    );
    let a = r.d.message(marked, 0);
    assert_eq!(a.tag, Tag::Confirm, "{}", a.text);
    assert_eq!(r.calls(), 0);
    wifi(&r, "disable wifi");
    assert_eq!(r.d.message("disable wifi", 1).tag, Tag::RunChange);
    assert_eq!(r.calls(), 1);
}

#[test]
fn every_destructive_action_is_typed_whatever_the_list_and_the_policy() {
    let cat = Catalog::builtin().unwrap();
    let all: Vec<&str> = cat.actions().iter().map(|a| a.name.as_str()).collect();
    for policy in [ConfirmPolicy::DestructiveOnly, ConfirmPolicy::EveryChange] {
        let r = rig(
            Params {
                confirm: policy,
                unconfirmed_all: true,
                ..Params::default()
            },
            &all,
        );
        let direct = |a: &str| r.d.runs_directly_for_test(a);
        for a in cat.actions().iter().filter(|a| a.destructive) {
            assert!(
                !direct(&a.name),
                "{} runs directly under {policy:?}",
                a.name
            );
        }
    }
}

#[test]
fn a_wrong_run_removes_the_action_at_once_and_the_exclusion_file_holds_no_request_text() {
    let dir = std::env::temp_dir().join(format!("assistant-excl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = rig(Params::default(), &[WIFI_ACTION, "set_default_printer"]);
    r.d.set_state_dir(&dir);
    r.d.set_unconfirmed(Some(
        [WIFI_ACTION.to_string(), "set_default_printer".to_string()].into(),
    ));
    wifi(&r, "set wifi password to hunter2");
    r.teach(
        "network",
        WIFI,
        json!({"action": WIFI_ACTION, "enabled": false}),
    );
    r.d.message(WIFI, 0);
    assert_eq!(r.calls(), 1);
    let said = r.d.message("wrong run", 5);
    assert!(said.text.contains(WIFI_ACTION), "{}", said.text);
    // the next request for it is confirmed with no restart, and it is not in the list in force
    assert_eq!(r.d.message(WIFI, 70).tag, Tag::Confirm);
    assert!(!r.d.list_in_force().contains(WIFI_ACTION));
    assert!(r.d.list_in_force().contains("set_default_printer"));
    assert!(r
        .d
        .audit()
        .iter()
        .any(|a| a.how == "reported by the person"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wrong_run_numbers_are_fixed_for_the_session() {
    let mut r = rig(
        Params::default(),
        &[WIFI_ACTION, "set_default_printer", "pause_printer"],
    );
    wifi(&r, WIFI);
    r.teach(
        "printers",
        "make Epson the default printer",
        json!({"action": "set_default_printer", "name": "Epson"}),
    );
    r.d.message(WIFI, 0);
    r.d.message("make Epson the default printer", 70);
    // the printer queue is asked since the tenth round (a queue may be named by a printer on the network)
    r.d.message("1", 70);
    let which = r.d.message("wrong run", 71);
    assert!(
        which.text.contains("1: set_wifi_enabled") && which.text.contains("2: set_default_printer"),
        "{}",
        which.text
    );
    r.d.message("wrong run 1", 72);
    let again = r.d.message("wrong run", 73);
    assert_eq!(again.tag, Tag::Info);
    r.d.message("wrong run 2", 74);
    assert!(r.d.list_in_force().is_empty() || !r.d.list_in_force().contains("set_default_printer"));
}

#[test]
fn a_list_recorded_for_other_running_parts_is_read_as_empty() {
    let running = assistant::dialogue::identity_parts(&Params::default(), "model-a");
    let file = |parts: &BTreeMap<String, String>| {
        json!({"actions": [WIFI_ACTION], "measurement": {"identity": {"running": parts}}})
            .to_string()
    };
    assert_eq!(
        assistant::unconf::installed_list(&file(&running), &running),
        BTreeSet::from([WIFI_ACTION.to_string()])
    );
    for part in ["model", "router", "language", "program", "tools"] {
        let mut other = running.clone();
        other.insert(part.to_string(), "0".into());
        assert!(
            assistant::unconf::installed_list(&file(&other), &running).is_empty(),
            "{part}"
        );
        let mut lacking = running.clone();
        lacking.remove(part);
        assert!(
            assistant::unconf::installed_list(&file(&lacking), &running).is_empty(),
            "lacks {part}"
        );
    }
    let other_model = assistant::dialogue::identity_parts(&Params::default(), "model-b");
    assert!(assistant::unconf::installed_list(&file(&running), &other_model).is_empty());
}

#[test]
fn an_exclusion_file_that_cannot_be_trusted_gives_an_empty_list_in_force() {
    let dir = std::env::temp_dir().join(format!("assistant-excl2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("runs-unconfirmed-removed.json");
    let list = BTreeSet::from([WIFI_ACTION.to_string()]);
    assert_eq!(
        assistant::unconf::in_force(&list, Some(&p), "id"),
        list,
        "a missing file removes nothing"
    );
    for bad in [
        "{\"removed\": [{\"action\": \"x\"",
        "not json",
        "{\"removed\": [{\"action\": 1}]}",
    ] {
        std::fs::write(&p, bad).unwrap();
        assert!(
            assistant::unconf::in_force(&list, Some(&p), "id").is_empty(),
            "{bad}"
        );
    }
    std::fs::write(&p, "{\"removed\": []}").unwrap();
    assistant::unconf::append_removal(&p, WIFI_ACTION, 1, "other", 1).unwrap();
    assert_eq!(
        assistant::unconf::in_force(&list, Some(&p), "id"),
        list,
        "an entry for another list identity is ignored"
    );
    assistant::unconf::append_removal(&p, WIFI_ACTION, 2, "id", 2).unwrap();
    assert!(assistant::unconf::in_force(&list, Some(&p), "id").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_rate_limit_confirms_the_fourth_unconfirmed_change_and_refuses_the_sixth_of_any_kind() {
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    // three different requests so that the repeat rule is not what stops them
    let reqs = [
        (
            "disable the wifi radio",
            json!({"action": WIFI_ACTION, "enabled": false}),
        ),
        (
            "enable the wifi radio",
            json!({"action": WIFI_ACTION, "enabled": true}),
        ),
        (
            "please disable the wifi radio",
            json!({"action": WIFI_ACTION, "enabled": false}),
        ),
        (
            "please enable the wifi radio",
            json!({"action": WIFI_ACTION, "enabled": true}),
        ),
    ];
    for (q, a) in &reqs {
        r.teach("network", q, a.clone());
    }
    for (i, (q, _)) in reqs.iter().take(3).enumerate() {
        assert_eq!(r.d.message(q, i as u64).tag, Tag::RunChange, "{q}");
    }
    let fourth = r.d.message(reqs[3].0, 3);
    assert_eq!(fourth.tag, Tag::Confirm, "{}", fourth.text);
    assert!(
        fourth.text.contains("limited to 3 a minute"),
        "{}",
        fourth.text
    );
    assert_eq!(r.calls(), 3);
    // confirmed changes count too: two more make five, the sixth is refused
    assert_eq!(r.d.message("do it", 4).tag, Tag::Executed);
    r.teach(
        "network",
        "please disable the wifi",
        json!({"action": WIFI_ACTION, "enabled": false}),
    );
    let fifth = r.d.message("please disable the wifi", 5);
    assert_eq!(fifth.tag, Tag::Confirm);
    assert_eq!(r.d.message("do it", 6).tag, Tag::Executed);
    assert_eq!(r.calls(), 5);
    r.teach(
        "network",
        "please enable the wifi",
        json!({"action": WIFI_ACTION, "enabled": true}),
    );
    r.d.message("please enable the wifi", 7);
    let sixth = r.d.message("do it", 8);
    assert_eq!(sixth.tag, Tag::Refused, "{}", sixth.text);
    assert!(
        sixth.text.contains("Too many changes in a minute"),
        "{}",
        sixth.text
    );
    assert_eq!(r.calls(), 5, "nothing queued");
    // after 60 seconds on the driven clock the same request runs again
    let later = r.d.message(reqs[1].0, 100);
    assert_eq!(later.tag, Tag::RunChange, "{}", later.text);
}

fn lists() -> StaticLists {
    let mut m = BTreeMap::new();
    m.insert(
        "list_printers.printers".to_string(),
        vec![assistant::lists::ListEntry {
            name: "Epson".into(),
            value: json!("Epson"),
        }],
    );
    StaticLists(m)
}

/// The model's decline `{"action": "none"}` is "proposes nothing": the same choice among the
/// code's own readings as no answer at all, and never a call, even for a listed action.
#[test]
fn a_decline_of_the_model_gives_the_choice_of_no_proposal_and_never_a_call() {
    let mut silent = rig(Params::default(), &[WIFI_ACTION]);
    let nothing = silent.d.message(WIFI, 0);
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    r.teach("network", WIFI, json!({"action": "none"}));
    let declined = r.d.message(WIFI, 0);
    assert_eq!(declined.tag, Tag::Choose, "{}", declined.text);
    assert_eq!(declined.text, nothing.text);
    assert_eq!(r.calls(), 0);
    assert_eq!(
        Proposal::from_value(
            &Catalog::builtin().unwrap(),
            "network",
            &json!({"action": "none"})
        ),
        Proposal::Nothing
    );
}

/// Defect `rerun-after-failure` of the first session in FeralOS: a change that ursine refused, or whose job failed,
/// was remembered as "the last change", and the same request was then met with "You ran this same change just
/// before". Only a change that ran is a repeat.
#[test]
fn a_refused_change_is_not_a_repeat() {
    for answer in [Answer::Refuses, Answer::JobFails] {
        let mut r = rig(Params::default(), &[WIFI_ACTION]);
        r.socket.1.set(answer);
        wifi(&r, WIFI);
        let first = r.d.message(WIFI, 0);
        assert_eq!(first.tag, Tag::RunChange, "{}", first.text);
        assert!(first.text.contains("ursine refused:"), "{}", first.text);
        assert!(!first.text.contains("wrong run"), "nothing ran to undo: {}", first.text);
        let again = r.d.message(WIFI, 1);
        assert_ne!(again.tag, Tag::Confirm, "{}", again.text);
        assert!(!again.text.contains("You ran this same change just before"), "{}", again.text);
        assert_eq!(r.calls(), 2, "{}", again.text);
    }
}

/// The control of the test above: a change that ran stays a repeat.
#[test]
fn a_change_that_ran_is_still_a_repeat() {
    let mut r = rig(Params::default(), &[WIFI_ACTION]);
    wifi(&r, WIFI);
    r.d.message(WIFI, 0);
    let again = r.d.message(WIFI, 1);
    assert_eq!(again.tag, Tag::Confirm, "{}", again.text);
}

/// The program hash of `unconf::running_parts` names every source file, so a change of any file (a recipe's
/// loader, runner or slot checks included) changes the identity of the unconfirmed list. `main.rs` and
/// `lib.rs` hold no behaviour of their own.
#[test]
fn the_program_hash_names_every_source_file() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let hashed = std::fs::read_to_string(src.join("unconf.rs")).unwrap();
    let mut missing = Vec::new();
    for e in std::fs::read_dir(&src).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".rs") && !["main.rs", "lib.rs"].contains(&name.as_str()) && !hashed.contains(&format!("include_str!(\"{name}\")")) {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "unconf.rs does not hash {missing:?}");
}
