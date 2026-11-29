//! The second dialogue repairs of `docs/designs/harness-next.md`, workstream 2: the question about the transcript of
//! the conversation is answered by code (line 237 of the first session), and a request with no action of its own
//! offers the nearest actions as the usual choice when the embedding ranking has any (line 146, "open vscode").
//! The real dialogue with a stand-in model and ranker; no clock, no network, nothing waits for a time.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use assistant_service::debug::Recorder;
use serde_json::json;

struct CountingModel(Rc<Cell<usize>>);
impl Proposer for CountingModel {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        self.0.set(self.0.get() + 1);
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &json!({}))
    }
}

/// A ranking that is fixed; `None` is a ranking that cannot be had.
struct Ranking(Option<Vec<&'static str>>);
impl Ranker for Ranking {
    fn rank(&mut self, _r: &str) -> Option<Vec<String>> {
        self.0.as_ref().map(|v| v.iter().map(|s| s.to_string()).collect())
    }
}

struct Socket(Rc<RefCell<Vec<Call>>>);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
    model_calls: Rc<Cell<usize>>,
    t: u64,
}

fn rig(ranking: Option<Vec<&'static str>>) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let model_calls = Rc::new(Cell::new(0));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(CountingModel(model_calls.clone())),
        Box::new(Socket(calls.clone())),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranking(ranking)));
    d.set_login_user("skea999");
    Rig { d, calls, model_calls, t: 0 }
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }
}

const ASK: &str = "this is frustrating. where are the transcriptions of this conversation?";

fn folder(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("fa-round2-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    p
}

// ---- point 1: the transcript question

#[test]
fn the_transcript_question_names_the_file_of_the_debug_record_when_it_is_on() {
    let dir = folder("kept").join("debug");
    let recorder = Recorder::open(&dir).unwrap();
    let file = recorder.path().unwrap().display().to_string();
    let mut r = rig(None);
    r.d.set_recorder(recorder);
    let a = r.say(ASK);
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert!(a.text.contains(&file), "{}", a.text);
    assert!(a.text.contains("--no-debug"), "{}", a.text);
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_transcript_question_says_that_none_is_kept_when_the_debug_record_is_off() {
    let mut r = rig(None);
    let a = r.say(ASK);
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert!(a.text.contains("No transcript of this conversation is kept"), "{}", a.text);
    assert!(a.text.contains("--debug"), "{}", a.text);
    assert_eq!(r.model_calls.get(), 0);
    // a record that was switched on and cannot be written keeps nothing either
    let mut r = rig(None);
    r.d.set_recorder(Recorder::unavailable("no folder"));
    let a = r.say(ASK);
    assert!(a.text.contains("No transcript of this conversation is kept"), "{}", a.text);
}

#[test]
fn a_line_with_a_secret_is_not_answered_as_the_transcript_question() {
    let mut r = rig(None);
    let a = r.say("where are the transcripts of this conversation, the password is hunter2");
    assert!(!a.text.contains("transcript of this conversation is kept"), "{}", a.text);
    assert!(!a.text.contains("No transcript of this conversation"), "{}", a.text);
    assert!(!a.text.contains("hunter2"), "{}", a.text);
}

// ---- point 2: the nearest actions instead of a dead end

#[test]
fn a_request_with_no_action_offers_the_nearest_actions_as_a_choice_when_the_ranking_has_them() {
    let mut r = rig(Some(vec!["list_installed_nix", "list_apk", "list_flatpak_remotes", "list_users"]));
    let a = r.say("open vscode");
    assert_eq!(a.tag, Tag::Choose, "{}", a.text);
    assert!(a.text.starts_with("ursine has no exact action for that."), "{}", a.text);
    assert!(a.text.contains("nothing runs until you pick one"), "{}", a.text);
    assert!(a.text.contains("Which of these do you mean?"), "{}", a.text);
    let names: Vec<&str> = a.options.iter().map(|c| c.action.as_str()).collect();
    assert_eq!(names, ["list_installed_nix", "list_apk", "list_flatpak_remotes"], "the three nearest, in ranking order");
    // never certain: nothing was sent, no model answered
    assert!(r.calls.borrow().is_empty());
    assert_eq!(r.model_calls.get(), 0);
    // the choice can be dropped like any other
    let a = r.say("cancel");
    assert_eq!(a.tag, Tag::Cancelled, "{}", a.text);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn a_request_with_no_action_and_no_ranking_keeps_the_bare_dead_end() {
    for ranking in [None, Some(vec![]), Some(vec!["not_an_action"])] {
        let mut r = rig(ranking);
        let a = r.say("open vscode");
        assert_eq!(a.tag, Tag::OutOfScope, "{}", a.text);
        assert_eq!(
            a.text,
            "ursine has no action for that. Say help to see what it can do, or guided form to pick an action yourself."
        );
    }
}

#[test]
fn the_nearest_actions_leave_out_a_destructive_one_the_request_has_no_verb_for() {
    let mut r = rig(Some(vec!["partition_delete", "list_apk"]));
    let a = r.say("open vscode");
    assert_eq!(a.tag, Tag::Choose, "{}", a.text);
    let names: Vec<&str> = a.options.iter().map(|c| c.action.as_str()).collect();
    assert_eq!(names, ["list_apk"]);
}

#[test]
fn a_dead_line_of_a_paste_stays_unplaced_and_is_not_offered_as_a_choice() {
    let mut r = rig(Some(vec!["list_apk"]));
    let a = r.say("open vscode\nopen the moon");
    assert_eq!(a.tag, Tag::OutOfScope, "{}", a.text);
    assert!(!a.text.contains("no exact action"), "{}", a.text);
}

// ---- point 3: `code` in a product name opens no hidden prompt (replay of line 146)

#[test]
fn the_replay_line_with_visual_studio_code_opens_no_hidden_prompt() {
    for line in ["search alpine packages for matches on \"visual studio code\"", "install visual studio code", "install VS Code"] {
        let mut r = rig(Some(vec!["list_apk"]));
        let a = r.say(line);
        assert_ne!(a.tag, Tag::Secret, "{line}: {}", a.text);
        assert!(!a.text.contains("Type the code"), "{line}: {}", a.text);
    }
}

#[test]
fn the_same_line_with_code_outside_a_product_name_still_opens_the_hidden_prompt() {
    let mut r = rig(Some(vec!["list_apk"]));
    let a = r.say("search alpine packages for matches on \"the code\"");
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
}

// ---- the notice of an unused hidden value comes before a choice, never between its question and its options

#[test]
fn a_hidden_value_no_prompt_takes_is_noted_before_the_choice_and_not_inside_it() {
    // replay of release 3: "code" opens the hidden prompt, the value then reaches no hidden prompt and the line
    // ends as the nearest actions; the front ends print the options after the text, so a notice appended to the
    // text landed between "Which of these do you mean?" and option 1
    let mut r = rig(Some(vec!["list_apk"]));
    let a = r.say("code");
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
    let a = r.say("hunter2");
    assert_eq!(a.tag, Tag::Choose, "{}", a.text);
    assert!(!a.text.contains("hunter2"), "{}", a.text);
    let at = |s: &str| a.text.lines().position(|l| l.contains(s)).unwrap_or_else(|| panic!("no `{s}`: {}", a.text));
    assert!(at("was not used for this") < at("Which of these do you mean?"), "{}", a.text);
    assert!(r.calls.borrow().is_empty());
}
