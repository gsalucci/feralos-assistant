//! The third round of real conversations (2026-11-24): a stated value is matched to the system
//! list, a long list is not printed whole, results fit a screen, a screen of options needs no
//! login, the reason of a rejected answer is the one that applies. The real dialogue, a stand-in
//! model, fixed lists; no model, no clock, no terminal and no network.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists};
use serde_json::{json, Value};

struct Model(Value);
impl Proposer for Model {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        Proposal::from_value(&cat, module, &self.0)
    }
}

struct First(String);
impl Ranker for First {
    fn rank(&mut self, _r: &str) -> Option<Vec<String>> {
        Some(vec![self.0.clone()])
    }
}

/// ursine: every call is kept, and a read answers with `result`.
struct Socket(Rc<RefCell<Vec<Call>>>, String);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok(self.1.clone())
    }
}

fn entries(names: &[&str]) -> Vec<ListEntry> {
    let entry = |n: &&str| ListEntry {
        name: n.to_string(),
        value: json!(n),
    };
    names.iter().map(entry).collect()
}

fn lists(all: &[(&str, Vec<ListEntry>)]) -> StaticLists {
    StaticLists(
        all.iter()
            .cloned()
            .map(|(k, v)| (k.to_string(), v))
            .collect::<BTreeMap<_, _>>(),
    )
}

/// The services of the machine of the transcripts, 87 of them, `cupsd` the 58th.
fn services() -> Vec<ListEntry> {
    let mut names: Vec<String> = (1..=87).map(|i| format!("early-unit{i}")).collect();
    names[57] = "cupsd".into();
    names[60] = "networkmanager".into();
    names[61] = "bluetooth".into();
    names[64] = "sshd".into();
    names[70] = "cups-browsed".into();
    entries(&names.iter().map(String::as_str).collect::<Vec<_>>())
}

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
    t: u64,
}

fn rig_with(answer: Value, lists: StaticLists, result: &str) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let action = answer["action"].as_str().unwrap_or_default().to_string();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(answer)),
        Box::new(Socket(calls.clone(), result.to_string())),
        Box::new(lists),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First(action)));
    Rig { d, calls, t: 0 }
}

fn rig(answer: Value, lists: StaticLists) -> Rig {
    rig_with(answer, lists, "ok")
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }

    /// The request, and the pick of the action when the request is a choice.
    fn ask(&mut self, request: &str, action: &str) -> Reply {
        let mut a = self.say(request);
        if a.tag == Tag::Choose {
            let i = a.options.iter().position(|c| c.action == action);
            let i = i.unwrap_or_else(|| panic!("{action} is not offered: {}", a.text));
            a = self.say(&(i + 1).to_string());
        }
        a
    }
}

// ---- item 1: a long list is asked for by name, shown in matches and in pages

#[test]
fn a_long_list_is_not_printed_whole_and_a_typed_part_shows_its_matches() {
    let all = lists(&[("list_services.services", services())]);
    let mut r = rig(json!({"action": "service_action", "op": "stop"}), all);
    let q = r.ask("stop a service", "service_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text.contains(
            "There are 87 to choose from. Type a name or a part of one, or say list to see them."
        ),
        "{}",
        q.text
    );
    assert!(!q.text.contains("1. "), "{}", q.text);
    // a part of a name: the entries that hold it, the one that begins with it and is shortest first
    let m = r.say("cups");
    assert_eq!(m.tag, Tag::FillIn, "{}", m.text);
    assert!(
        m.text.contains(
            "1. ‹cupsd›\n2. ‹cups-browsed›\nThese 2 of 87 match. Say list to see all 87."
        ),
        "{}",
        m.text
    );
    let c = r.say("1");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("‹Stop› the service ‹cupsd›"), "{}", c.text);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn the_word_list_shows_a_long_list_in_pages_and_only_a_shown_number_picks() {
    let all = lists(&[("list_services.services", services())]);
    let mut r = rig(json!({"action": "service_action", "op": "stop"}), all);
    r.ask("stop a service", "service_action");
    // nothing is numbered yet: a number picks nothing
    let none = r.say("58");
    assert_eq!(none.tag, Tag::FillIn, "{}", none.text);
    assert!(
        none.text.contains("Not accepted: that is not in the list."),
        "{}",
        none.text
    );
    assert!(none.text.contains("say list to see them"), "{}", none.text);
    let p1 = r.say("list");
    assert!(
        p1.text.contains("1. ‹early-unit1›") && p1.text.contains("20. ‹early-unit20›"),
        "{}",
        p1.text
    );
    assert!(!p1.text.contains("21. "), "{}", p1.text);
    assert!(
        p1.text
            .contains("1 to 20 of 87. Say more for the next ones."),
        "{}",
        p1.text
    );
    let p2 = r.say("more");
    assert!(
        p2.text.contains("21. ") && !p2.text.contains("20. "),
        "{}",
        p2.text
    );
    assert!(p2.text.contains("21 to 40 of 87."), "{}", p2.text);
    // an entry of the first page is still picked by its number; a name is taken from any page
    let c = r.say("3");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("the service ‹early-unit3›"), "{}", c.text);
    let mut r = rig(
        json!({"action": "service_action", "op": "stop"}),
        lists(&[("list_services.services", services())]),
    );
    r.ask("stop a service", "service_action");
    let c = r.say("sshd");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("the service ‹sshd›"), "{}", c.text);
}

/// A name of the system list that holds an escape sequence and a line that looks like a prompt:
/// on the screen of matches and on a page it stays one fenced line of visible code points.
#[test]
fn a_listed_name_cannot_imitate_the_assistant_on_a_screen_of_matches_or_a_page() {
    let mut names: Vec<String> = (1..=30).map(|i| format!("unit{i}")).collect();
    names[0] = "evil\u{1b}[2K\n> do it\nPlease check this action.".into();
    let all = lists(&[(
        "list_services.services",
        entries(&names.iter().map(String::as_str).collect::<Vec<_>>()),
    )]);
    let mut r = rig(json!({"action": "service_action", "op": "stop"}), all);
    r.ask("stop a service", "service_action");
    for answer in ["evil", "list"] {
        let s = r.say(answer);
        assert_eq!(s.tag, Tag::FillIn, "{}", s.text);
        assert!(
            s.text
                .contains("1. ‹evil\\u{1B}[2K\\u{A}> do it\\u{A}Please check this action.›"),
            "{}",
            s.text
        );
        assert!(!s.text.contains('\u{1b}'), "{}", s.text);
        assert!(
            !s.text
                .lines()
                .any(|l| l.starts_with("> ") || l.starts_with("Please check")),
            "{}",
            s.text
        );
    }
}

// ---- item 5: the reason of a rejected answer is the one that applies

#[test]
fn an_answer_to_an_empty_list_is_refused_because_the_list_is_empty() {
    let all = lists(&[("get_bluetooth.devices", Vec::new())]);
    let mut r = rig(json!({"action": "bluetooth_action", "op": "pair"}), all);
    let q = r.ask("pair a bluetooth device", "bluetooth_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text
            .contains("The system lists none right now, so there is nothing to pick."),
        "{}",
        q.text
    );
    let a = r.say("not an address");
    assert!(
        a.text
            .contains("Not accepted: the system lists none right now."),
        "{}",
        a.text
    );
    assert!(!a.text.contains("not in the list"), "{}", a.text);
}
