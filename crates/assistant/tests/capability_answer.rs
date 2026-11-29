//! The capability answer (`assistant_help`, workstream 3 of `docs/designs/harness-next.md`): the groups in
//! everyday words, the follow-ups, "can you ...?", and the gate tests that keep the answer from drifting from the
//! actions. Everything here is code and data: no model, no timing.

mod acceptance;
mod standin;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use acceptance::*;
use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::json;

fn full(r: &mut Rig) -> String {
    r.say("what can you do?").text
}

/// THE CONTRACT THE RECIPE WORKSTREAMS (4 and 5 of `docs/designs/harness-next.md`) MUST MEET: every module of the
/// tool list is in exactly one group of the capability answer. A module added later (the desktop module of the
/// recipes) fails this test until it has a group in `help_groups` of the language file, so no action or recipe is
/// ever missing from the answer.
#[test]
fn every_module_is_in_exactly_one_group() {
    let cat = Catalog::builtin().unwrap();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for g in &cat.help_groups {
        for m in &g.modules {
            *seen.entry(m).or_default() += 1;
        }
    }
    for m in cat.modules() {
        assert_eq!(seen.get(m.as_str()), Some(&1), "module {m} must be in exactly one help group (`help_groups`)");
    }
    for m in seen.keys() {
        assert!(cat.modules().iter().any(|x| x == m), "group names a module that does not exist: {m}");
    }
    // so every action is covered: its module is in a group
    for a in cat.actions() {
        assert!(assistant::help::group_of(&cat, &a.module).is_some(), "{} has no group", a.name);
    }
}

/// Each group has two examples; each routes by the deterministic router (no model) to a module of its own group.
#[test]
fn every_example_routes_to_its_own_group() {
    let cat = Catalog::builtin().unwrap();
    let tools = builtin_tools();
    let descs = assistant::router::descriptions(assistant::router::STEP1, &tools);
    let lists = StaticLists::default();
    let params = Params::default();
    for g in &cat.help_groups {
        assert_eq!(g.examples.len(), 2, "{}: two examples", g.heading);
        for e in &g.examples {
            let module = deterministic_modules(&cat, &tools, &descs, &lists, &params, e);
            assert!(
                module.len() == 1 && g.modules.contains(&module[0]),
                "example `{e}` of `{}` routes to {module:?}, not to {:?}",
                g.heading,
                g.modules
            );
        }
    }
}

/// An example is a request a person types, not the sentence that describes an action; the wifi group does not
/// carry the words of the other groups (the filtered answer must stay clean of them).
#[test]
fn examples_are_requests_and_the_wifi_group_is_clean() {
    let cat = Catalog::builtin().unwrap();
    for g in &cat.help_groups {
        for e in &g.examples {
            assert!(!e.ends_with('.') && !e.contains('{'), "`{e}` reads like a description");
            let first = e.split_whitespace().next().unwrap().to_lowercase();
            assert!(
                ["list", "show", "search", "scan", "open", "check", "install", "turn", "set"].contains(&first.as_str()),
                "`{e}` does not start like an order"
            );
        }
        let n = g.heading.to_lowercase();
        assert!(!cat.module_labels.keys().any(|m| *m == n) && !cat.module_labels.values().any(|l| l.to_lowercase() == n));
    }
    let wifi = cat.help_groups.iter().find(|g| g.modules.contains(&"network".to_string())).unwrap();
    let text = format!("{} {}", wifi.heading, wifi.examples.join(" ")).to_lowercase();
    for other in ["reboot", "printer", "wallpaper", "backup"] {
        assert!(!text.contains(other), "{text}");
    }
}

#[test]
fn the_full_answer_is_the_same_every_time_and_asks_no_model() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = full(&mut r);
    for line in ["what can you do?", "help", "What do you do.", "what can i do here", "assistant", "what can you do with the weather?"] {
        assert_eq!(r.say(line).text, a, "{line}");
    }
    let cat = Catalog::builtin().unwrap();
    // opening, every group with its two examples, closing
    assert_eq!(a.lines().count(), 2 + cat.help_groups.len() * 3, "{a}");
    for g in &cat.help_groups {
        assert!(a.lines().any(|l| l == g.heading), "{}: {a}", g.heading);
        for e in &g.examples {
            assert!(a.lines().any(|l| l == format!("- {e}")), "{e}: {a}");
        }
    }
    assert!(a.contains("guided form") && a.contains("what can you do with"), "{a}");
    assert!(!a.contains("Capabilities"));
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn a_follow_up_keeps_the_groups_it_names() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let all = full(&mut r);
    for (line, kept, dropped) in [
        ("what can you do with wifi?", "Internet and Wi-Fi", "Disks and backups"),
        ("what can you do about printers", "Printers, scanners and Bluetooth", "Internet and Wi-Fi"),
        ("help with disks", "Disks and backups", "Your desktop"),
        ("What can I do with Wi-Fi", "Internet and Wi-Fi", "This computer"),
        ("what can you do with ursine's capabilities?", "This computer", "Your desktop"),
        ("what can you do with packages_apk", "Apps and packages", "Your desktop"),
        ("what can you do with Nix packages", "Apps and packages", "Users and security"),
    ] {
        let a = r.say(line);
        assert_eq!(a.tag, Tag::Info, "{line}: {}", a.text);
        assert!(a.text.lines().any(|l| l == kept), "{line}: {}", a.text);
        assert!(!a.text.lines().any(|l| l == dropped), "{line}: {}", a.text);
        assert!(a.text.lines().count() < all.lines().count(), "{line}");
        assert!(a.text.contains("what can you do?"), "{line}: {}", a.text);
    }
    // several groups at once
    let a = r.say("what can you do with printers and disks?");
    assert!(a.text.lines().any(|l| l.starts_with("Printers")) && a.text.lines().any(|l| l == "Disks and backups"), "{}", a.text);
    // no group named: the whole answer
    assert_eq!(r.say("what can you do with the weather?").text, all);
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

/// `help ...` is a request more often than a question: no topic of a group, no answer.
#[test]
fn a_request_that_opens_with_help_is_not_taken_for_a_question() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let all = full(&mut r);
    for line in ["help me remove the bash package", "help with installing firefox"] {
        assert_ne!(r.say(line).text, all, "{line}");
    }
}

/// Owner requirement of 2026-11-24: easy everyday requests work at once. A "can you X" line whose rest X the
/// deterministic router places gets the ordinary reply of X, with one first line, "Yes.". Nothing is only offered,
/// and nothing that changes the machine runs before its usual confirmation.
#[test]
fn a_can_you_that_routes_gets_the_reply_of_the_plain_request_with_a_yes_line() {
    let reboot = json!({"action": "reboot"});
    let restart = json!({"action": "service_action", "name": "nginx", "op": "restart"});
    let users = json!({"action": "list_users"});
    for (can, plain, proposal) in [
        ("can you reboot the computer?", "reboot the computer?", &reboot),
        ("can you reboot the computer", "reboot the computer", &reboot),
        ("Can you reboot the computer", "reboot the computer", &reboot),
        ("can you restart nginx", "restart nginx", &restart),
        ("can you please restart nginx", "please restart nginx", &restart),
        ("can you list the users", "list the users", &users),
        ("can you list the users?", "list the users?", &users),
    ] {
        let (pm, pc) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::new())));
        let want = proposing(proposal, pm.clone(), pc.clone()).message(plain, 1);
        let (cm, cc) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::new())));
        let got = proposing(proposal, cm.clone(), cc.clone()).message(can, 1);
        assert_eq!(got.text, format!("Yes.\n{}", want.text), "{can}");
        assert_eq!((got.tag, &got.options, &got.call, &got.asked, &got.typed), (want.tag, &want.options, &want.call, &want.asked, &want.typed), "{can}");
        assert_eq!(*cc.borrow(), *pc.borrow(), "{can}: the same calls reach ursine as for the plain line");
        assert_eq!(cm.get(), pm.get(), "{can}: the same model calls as the plain line");
    }
    // a change waits for its usual confirmation (with a question mark the plain line is a choice already, the
    // existing rule `one_rule::the_plain_and_courteous_restarts_stay_certain`, so the options come first), a read runs at once
    let (m, c) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::new())));
    let a = proposing(&reboot, m, c.clone()).message("can you reboot the computer", 1);
    assert_eq!(a.tag, Tag::Confirm, "{}", a.text);
    assert!(c.borrow().is_empty());
    let (m, c) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::new())));
    let a = proposing(&users, m, c.clone()).message("can you list the users", 1);
    assert!(a.text.starts_with("Yes.\n") && !c.borrow().is_empty(), "the read did not run: {}", a.text);
    // the group of the module is no longer named, and nothing is offered
    assert!(!a.text.contains("Nothing has run") && !a.text.contains("Answer yes"), "{}", a.text);
}

#[test]
fn a_can_you_that_routes_nowhere_says_not_yet_and_the_nearest_or_the_way_on() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = r.say("can you make me a coffee?");
    assert!(a.text.starts_with("Not yet"), "{}", a.text);
    assert!(a.text.contains("nearest"), "{}", a.text);
    // the nearest comes from the embedding ranking (the rig's ranker answers one fixed action), in plain words:
    // the sentence of the language file as a choice shows it, never the identifier of the action nor its description
    // for the model (release 4 replay: "Create a user; `admin` adds wheel membership. No password is set: ...")
    let cat = Catalog::builtin().unwrap();
    let nearest = cat.actions().iter().find(|x| x.name == "list_installed_nix").unwrap();
    assert!(a.text.contains("The nearest thing I do is: The packages installed in your Nix profile."), "{}", a.text);
    assert!(!a.text.contains(&nearest.description), "{}", a.text);
    assert!(!a.text.contains("list_installed_nix") && !a.text.contains('('), "{}", a.text);
    assert!(r.calls.borrow().is_empty());
    // nothing ranks (no ranking model): say not yet and point to the whole answer
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(json!({}), Rc::new(Cell::new(0)))),
        Box::new(Daemon(Rc::new(RefCell::new(Vec::new())))),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    let a = d.message("can you make me a coffee", 1);
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert!(a.text.starts_with("Not yet"), "{}", a.text);
    assert!(a.text.contains("what can you do?"), "{}", a.text);
    assert!(!a.text.contains("nearest"), "{}", a.text);
}

#[test]
fn a_can_you_with_a_secret_or_another_word_goes_the_normal_way() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    for line in ["cancel", "can your"] {
        let a = r.say(line);
        assert!(!a.text.starts_with("Yes") && !a.text.starts_with("Not yet"), "{line}: {}", a.text);
    }
    // the password word opens the hidden prompt, as it does without "can you"
    let a = r.say("can you set the password of alice to hunter2");
    assert!(!a.text.contains("hunter2"), "{}", a.text);
    assert!(!a.text.starts_with("Yes"), "{}", a.text);
}

/// "can you" with nothing to route is a question about what the assistant can do: the capability answer.
#[test]
fn a_can_you_with_nothing_after_it_gets_the_capability_answer() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let all = full(&mut r);
    for line in ["can you", "can you?", "Can you ?", "what can you do for me", "what can you do for me?"] {
        let a = r.say(line);
        assert_eq!((a.tag, a.text.as_str()), (Tag::Info, all.as_str()), "{line}");
    }
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

struct Says(serde_json::Value, Rc<Cell<usize>>);
impl Proposer for Says {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        self.1.set(self.1.get() + 1);
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
    }
}
struct Daemon(Rc<RefCell<Vec<Call>>>);
impl Ursine for Daemon {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}
struct Ranks;
impl Ranker for Ranks {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(vec!["reboot".into()])
    }
}

/// A dialogue whose model always proposes this action, with the counts of its model and ursine calls.
fn proposing(proposal: &serde_json::Value, model: Rc<Cell<usize>>, calls: Rc<RefCell<Vec<Call>>>) -> Dialogue<'static> {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(proposal.clone(), model)),
        Box::new(Daemon(calls)),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranks));
    d
}

/// No offer is kept: a yes after the answer is no request to reboot.
#[test]
fn a_yes_after_a_can_you_is_no_request() {
    let (model, calls) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::new())));
    let mut d = proposing(&json!({"action": "reboot"}), model, calls.clone());
    d.message("can you reboot the computer?", 1);
    d.message("no", 2);
    let c = d.message("yes", 3);
    assert_ne!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(calls.borrow().is_empty());
}

/// Printed for the owner, one fresh dialogue per line (`-- --nocapture`).
#[test]
fn the_everyday_can_you_lines_as_a_person_reads_them() {
    for (line, proposal) in [
        ("can you reboot the computer?", json!({"action": "reboot"})),
        ("can you restart nginx", json!({"action": "service_action", "name": "nginx", "op": "restart"})),
        ("can you install tmux", json!({})),
        ("can you list the users", json!({"action": "list_users"})),
        ("can you make me a coffee?", json!({})),
        ("can you", json!({})),
        ("can you delete user bob", json!({"action": "delete_user", "name": "bob"})),
    ] {
        let a = proposing(&proposal, Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::new()))).message(line, 1);
        println!("=== {line} [{:?}]
{}", a.tag, a.text);
    }
}

/// The answers as a person reads them (`cargo test -p assistant --test capability_answer -- --nocapture`), pinned at
/// the words that matter so a change to the wording is a change of this test.
#[test]
fn the_answers_as_a_person_reads_them() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let all = r.say("what can you do?").text;
    let wifi = r.say("what can you do with wifi?").text;
    // a fresh rig for each: the reply of the reboot line opens a choice that would read the next line
    let reboot = rig(packages(&names(&["chromium"]), &[], &[])).say("can you reboot the computer?").text;
    let coffee = rig(packages(&names(&["chromium"]), &[], &[])).say("can you make me a coffee?").text;
    for (name, text) in [("full", &all), ("wifi", &wifi), ("reboot", &reboot), ("coffee", &coffee)] {
        println!("--- {name}\n{text}");
    }
    assert!(all.starts_with("I turn a plain request into one ursine action."), "{all}");
    assert!(wifi.contains("Internet and Wi-Fi\n- show the Wi-Fi settings\n- show the firewall zones\n"), "{wifi}");
    assert!(reboot.starts_with("Yes.\n"), "{reboot}");
    assert!(coffee.starts_with("Not yet: that is not something I do. The nearest thing I do is:"), "{coffee}");
}
