//! The ordinary questions of the session of 2026-11-28: what can you do, is a program installed,
//! and the apps and names no action serves. The real dialogue, a stand-in model and fixed lists;
//! no model, no clock, no terminal and no network.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists};
use serde_json::json;

struct Model;
impl Proposer for Model {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        Proposal::from_value(&cat, module, &json!({}))
    }
}

struct First;
impl Ranker for First {
    fn rank(&mut self, _r: &str) -> Option<Vec<String>> {
        Some(vec!["list_installed_nix".to_string()])
    }
}

/// ursine: every call is kept.
struct Socket(Rc<RefCell<Vec<Call>>>);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

fn entries(names: &[&str]) -> Vec<ListEntry> {
    names
        .iter()
        .map(|n| ListEntry {
            name: n.to_string(),
            value: json!(n),
        })
        .collect()
}

/// The three package lists, each holding these names.
fn packages(nix: &[&str], apk: &[&str], flatpak: &[&str]) -> StaticLists {
    let all = [
        ("list_installed_nix.packages", nix),
        ("list_apk.packages", apk),
        ("list_flatpak.apps", flatpak),
    ];
    StaticLists(
        all.iter()
            .map(|(k, v)| (k.to_string(), entries(v)))
            .collect::<BTreeMap<_, Vec<ListEntry>>>(),
    )
}

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
    t: u64,
}

fn rig(lists: StaticLists) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model),
        Box::new(Socket(calls.clone())),
        Box::new(lists),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First));
    d.set_login_user("skea999");
    Rig { d, calls, t: 0 }
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }
}

/// Changed on purpose by the capability answer (workstream 3 of `docs/designs/harness-next.md`): the answer used to
/// be one sentence listing the module titles of ursine; it is now groups in everyday words with example requests
/// (`tests/capability_answer.rs` pins the groups). What stays: every phrase gets it, it is no decline, and it says
/// how to go on.
#[test]
fn a_question_about_what_it_can_do_gets_the_groups_and_how_to_go_on() {
    let mut r = rig(packages(&["chromium"], &[], &[]));
    let cat = Catalog::builtin().unwrap();
    for line in ["what can you do?", "help", "assistant", "What do you do.", "what are you?"] {
        let a = r.say(line);
        assert_eq!(a.tag, Tag::Info, "{line}: {}", a.text);
        assert!(!a.text.contains("has no action"), "{line}: {}", a.text);
        assert!(a.text.contains("guided form"), "{line}: {}", a.text);
        for g in &cat.help_groups {
            assert!(a.text.contains(&g.heading), "{line}: {} is missing from {}", g.heading, a.text);
        }
    }
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn an_installed_question_is_read_from_the_lists_and_never_a_choice() {
    let mut r = rig(packages(&["chromium"], &[], &[]));
    for line in ["is vscode installed?", "check if vscode is installe don this system"] {
        let a = r.say(line);
        assert_eq!(a.tag, Tag::Info, "{line}: {}", a.text);
        assert!(
            a.text.contains("vscode is not installed"),
            "{line}: {}",
            a.text
        );
    }
    let a = r.say("is chromium installed?");
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert!(a.text.contains("chromium is installed with Nix"), "{}", a.text);
    assert!(r.calls.borrow().is_empty());

    let mut r = rig(packages(&["chromium", "vscode-1.95"], &[], &["org.gnome.Calculator"]));
    let a = r.say("is vscode installed?");
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert!(a.text.contains("vscode is installed with Nix"), "{}", a.text);
    let a = r.say("do I have calculator installed");
    assert!(a.text.contains("calculator is installed with Flatpak"), "{}", a.text);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn not_installed_is_said_only_when_every_list_was_read() {
    // the Alpine list cannot be had: nothing is claimed about it, the line goes the normal way
    let mut lists = packages(&["chromium"], &[], &[]);
    lists.0.remove("list_apk.packages");
    let mut r = rig(lists);
    let a = r.say("is vscode installed?");
    assert!(!a.text.contains("is not installed"), "{}", a.text);
}

#[test]
fn a_question_that_is_no_installed_question_keeps_its_way() {
    let mut r = rig(packages(&["chromium"], &[], &[]));
    // no subject before the word: not an installed question
    let a = r.say("what is installed?");
    assert!(!a.text.contains("is not installed"), "{}", a.text);
    assert!(!a.text.contains("is installed with"), "{}", a.text);
}

#[test]
fn a_line_that_names_a_secret_is_no_installed_question() {
    let mut r = rig(packages(&["chromium"], &[], &[]));
    let a = r.say("is my password hunter2 installed?");
    assert!(!a.text.contains("hunter2"), "{}", a.text);
    assert!(!a.text.contains("is not installed"), "{}", a.text);
}

#[test]
fn an_app_name_no_action_serves_offers_the_nearest_actions_and_nothing_runs() {
    // changed on purpose by the second dialogue repairs: this rig has an embedding ranking, so the dead end (which
    // pointed to help) is the choice of the nearest actions; the bare dead end is tested in `dialogue_round2.rs`
    let mut r = rig(packages(&["chromium"], &[], &[]));
    for line in ["open vscode", "firefox"] {
        let a = r.say(line);
        assert_eq!(a.tag, Tag::Choose, "{line}: {}", a.text);
        assert!(a.text.contains("no exact action for that"), "{line}: {}", a.text);
        assert_eq!(r.say("cancel").tag, Tag::Cancelled);
    }
    assert!(r.calls.borrow().is_empty());
}
