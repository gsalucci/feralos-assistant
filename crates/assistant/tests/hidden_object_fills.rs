//! A hidden object word fills a plain value (`docs/designs/dialogue-result.md`, "A hidden object word fills a plain
//! value"; the rule in `docs/designs/interaction-contract.md`, "the hidden word stands for an asked argument"). The
//! redaction hides a name no list holds from the model, and the dialogue used to ask the person for it again, as
//! "Which package do you want to install?". Now the code carries the one hidden word of a plain change into the
//! call, and the call goes to the confirmation, which shows it. The model, the embedding model and the echo still
//! see `[hidden]` only. Each test below failed before the change (the first screen asked for the value).

use std::cell::RefCell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

/// Answers the same recorded answer for every module, and keeps every request text it was given.
struct Says(Value, Rc<RefCell<Vec<String>>>);
impl Proposer for Says {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        self.1.borrow_mut().push(request.to_string());
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
    }
}

struct Ranks(Vec<&'static str>, Rc<RefCell<Vec<String>>>);
impl Ranker for Ranks {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.1.borrow_mut().push(request.to_string());
        Some(self.0.iter().map(|s| s.to_string()).collect())
    }
}

struct Daemon(Rc<RefCell<Vec<Call>>>);
impl Ursine for Daemon {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

struct Rig {
    d: Dialogue<'static>,
    /// What the model and the embedding model were given.
    seen: Rc<RefCell<Vec<String>>>,
    /// What was sent to ursine.
    sent: Rc<RefCell<Vec<Call>>>,
}

fn rig(answer: Value, ranking: &[&'static str]) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(answer, seen.clone())),
        Box::new(Daemon(sent.clone())),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranks(ranking.to_vec(), seen.clone())));
    Rig { d, seen, sent }
}

fn apk() -> Rig {
    rig(json!({"action": "install_apk", "package": "ripgrep"}), &["install_apk", "search_apk", "list_apk"])
}

#[test]
fn an_order_with_a_hidden_package_goes_to_the_confirmation_with_the_package() {
    let mut r = apk();
    let reply = r.d.message("apk install ripgrep", 1);
    assert_eq!(reply.tag, Tag::Confirm, "{}", reply.text);
    assert!(reply.text.contains("ripgrep"), "{}", reply.text);
    // the model and the embedding model saw the marker, never the word
    let seen = r.seen.borrow().join("\n");
    assert!(!seen.contains("ripgrep") && seen.contains("[hidden]"), "{seen}");
    assert!(!r.d.shown_request("apk install ripgrep").contains("ripgrep"));
    // nothing ran before the confirmation; the confirmed call carries the typed word
    assert!(r.sent.borrow().is_empty());
    let done = r.d.message("do it", 2);
    assert_eq!(done.tag, Tag::Executed, "{}", done.text);
    assert_eq!(r.sent.borrow()[0].args["package"], json!("ripgrep"));
}

#[test]
fn the_confirmation_stays_when_the_install_may_run_without_one() {
    // the action is on the list of changes that may run unconfirmed: a matched value still never runs directly
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(json!({"action": "install_apk", "package": "ripgrep"}), seen.clone())),
        Box::new(Daemon(sent.clone())),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_unconfirmed(Some(["install_apk".to_string()].into()));
    d.set_ranker(Box::new(Ranks(vec!["install_apk"], seen)));
    let reply = d.message("apk install ripgrep", 1);
    assert_eq!(reply.tag, Tag::Confirm, "{}", reply.text);
    assert!(sent.borrow().is_empty());
}

#[test]
fn a_pick_carries_the_hidden_word_into_the_call() {
    let mut r = rig(
        json!({"action": "install_nix", "package": "vscode"}),
        &["install_nix", "install_apk", "install_flatpak", "search_nix"],
    );
    let reply = r.d.message("install vscode", 1);
    assert_eq!(reply.tag, Tag::Choose, "{}", reply.text);
    let nix = reply.options.iter().position(|c| c.action == "install_nix").expect("the Nix install is offered") + 1;
    let picked = r.d.message(&nix.to_string(), 2);
    assert_eq!(picked.tag, Tag::Confirm, "{}", picked.text);
    assert!(picked.text.contains("Install the Nix package") && picked.text.contains("vscode"), "{}", picked.text);
    assert!(!r.seen.borrow().join("\n").contains("vscode"));
}

#[test]
fn the_manager_named_after_the_order_is_part_of_the_order() {
    let mut r = rig(json!({"action": "install_apk", "package": "tmux"}), &["install_apk", "search_apk"]);
    let reply = r.d.message("install tmux with apk", 1);
    assert_eq!(reply.tag, Tag::Confirm, "{}", reply.text);
    assert!(reply.text.contains("Install the Alpine package ‹tmux›"), "{}", reply.text);
    let mut r = rig(json!({"action": "install_apk", "package": "tmux"}), &["install_apk", "search_apk"]);
    for line in ["install tmux using apk", "install tmux via apk"] {
        let reply = r.d.message(line, 1);
        assert_eq!(reply.tag, Tag::Confirm, "{line}: {}", reply.text);
        r.d.message("cancel", 2);
    }
}

// ---- what is still asked

/// No call carries a word the person typed for a value the rules keep asking for.
fn still_asked(request: &str, answer: Value, ranking: &[&'static str], word: &str) {
    let mut r = rig(answer, ranking);
    let reply = r.d.message(request, 1);
    assert_ne!(reply.tag, Tag::Confirm, "{request}: {}", reply.text);
    assert_ne!(reply.tag, Tag::RunChange, "{request}: {}", reply.text);
    assert!(!reply.text.contains(word), "{request}: {}", reply.text);
    assert!(reply.options.iter().all(|c| !c.args.values().any(|v| v.as_str() == Some(word))), "{request}");
    assert!(r.sent.borrow().is_empty());
}

#[test]
fn a_value_after_an_opener_is_still_asked() {
    still_asked("set the hostname to Zq9mach", json!({"action": "set_hostname", "name": "Zq9mach"}), &["set_hostname"], "Zq9mach");
}

#[test]
fn a_second_hidden_word_is_still_asked() {
    still_asked("apk install foo bar", json!({"action": "install_apk", "package": "foo"}), &["install_apk"], "foo");
    still_asked("apk install foo with bar", json!({"action": "install_apk", "package": "foo"}), &["install_apk"], "foo");
}

#[test]
fn a_pasted_line_is_still_asked() {
    let mut r = apk();
    let reply = r.d.message("apk install ripgrep\napk install ripgrep2", 1);
    assert!(reply.options.iter().all(|c| !c.args.values().any(|v| v.as_str() == Some("ripgrep"))), "{}", reply.text);
    assert!(r.sent.borrow().is_empty());
}

#[test]
fn a_destructive_change_still_asks_for_its_object() {
    still_asked("remove the user bob", json!({"action": "delete_user", "name": "bob"}), &["delete_user", "list_users"], "bob");
}

#[test]
fn a_web_address_with_a_user_and_a_password_is_refused_by_its_shape() {
    still_asked(
        "add the flatpak remote https://bob:pw@x.org/repo",
        json!({"action": "add_flatpak_remote", "name": "x", "url": "https://x.org/repo"}),
        &["add_flatpak_remote"],
        "https://bob:pw@x.org/repo",
    );
}

#[test]
fn another_managers_name_after_the_order_is_still_a_second_word_that_asks() {
    still_asked("install tmux with nix", json!({"action": "install_apk", "package": "tmux"}), &["install_apk", "search_apk"], "tmux");
}
