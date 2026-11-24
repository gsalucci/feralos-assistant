//! "Picking is not confirming" (gaps 1, 2 and 8 of "Known gaps of the build"): a pick is bound to
//! the list as shown, an entry gone when the action is about to run is a "Fill in" question, the
//! screen says what it left out, a cut name is marked and never runs unseen, and a name above the
//! cap is refused. The real dialogue, a stand-in model, a list the test swaps between messages.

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

struct Socket(Rc<RefCell<Vec<Call>>>);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

fn list(key: &str, names: &[&str]) -> StaticLists {
    let mut m = BTreeMap::new();
    m.insert(
        key.to_string(),
        names
            .iter()
            .map(|n| ListEntry {
                name: n.to_string(),
                value: json!(n),
            })
            .collect::<Vec<_>>(),
    );
    StaticLists(m)
}

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
    cat: &'static Catalog,
    t: u64,
}

fn rig(answer: Value, lists: StaticLists) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let action = answer["action"].as_str().unwrap().to_string();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(answer)),
        Box::new(Socket(calls.clone())),
        Box::new(lists),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First(action)));
    Rig {
        d,
        calls,
        cat,
        t: 0,
    }
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }
    fn n_calls(&self) -> usize {
        self.calls.borrow().len()
    }
}

const READ_REQUEST: &str = "show the end of a log file";
fn log_read() -> Value {
    json!({"action": "log_read", "cursor": {"mode": "end"}})
}
const SERVICE_REQUEST: &str = "restart a service";
fn restart() -> Value {
    json!({"action": "service_action", "op": "restart"})
}

/// Send the request and follow "choose" to the question for the list argument.
fn to_question(r: &mut Rig, req: &str, arg: &str) -> Reply {
    let mut a = r.say(req);
    for _ in 0..3 {
        if a.tag == Tag::Choose {
            a = r.say("1");
        }
    }
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    assert_eq!(a.asked.as_deref(), Some(arg), "{}", a.text);
    a
}

// ---- gap 1: an entry gone when the action is about to run

#[test]
fn a_picked_entry_gone_before_a_direct_read_is_a_fill_in_question_and_no_call() {
    let mut r = rig(
        log_read(),
        list("log_list.files", &["messages", "auth.log"]),
    );
    let q = to_question(&mut r, READ_REQUEST, "file");
    assert!(q.text.contains("messages"), "{}", q.text);
    // the list loses `messages` between the screen and the answer
    r.d.set_lists(Box::new(list("log_list.files", &["auth.log"])));
    let a = r.say("1");
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    assert_eq!(a.asked.as_deref(), Some("file"));
    assert_eq!(r.n_calls(), 0, "{}", a.text);
    assert!(a.text.contains("is gone"), "{}", a.text);
    // the list as it is now is offered, and a new pick works
    assert!(a.text.contains("1. ‹auth.log›") && !a.text.contains("‹messages›\n"));
    let b = r.say("1");
    assert_eq!(b.tag, Tag::RunRead, "{}", b.text);
    assert_eq!(r.calls.borrow()[0].args["file"], json!("auth.log"));
}

#[test]
fn a_picked_entry_gone_before_the_do_it_of_a_confirmation_is_a_fill_in_question_and_no_call() {
    let mut r = rig(
        restart(),
        list("list_services.services", &["sshd", "crond"]),
    );
    to_question(&mut r, SERVICE_REQUEST, "name");
    let c = r.say("1");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    r.d.set_lists(Box::new(list("list_services.services", &["crond"])));
    let a = r.say("do it");
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    assert_eq!(a.asked.as_deref(), Some("name"));
    assert!(a.text.contains("is gone"), "{}", a.text);
    assert_eq!(r.n_calls(), 0);
}

#[test]
fn a_list_reordered_before_the_answer_still_picks_the_entry_that_was_shown() {
    let mut r = rig(
        log_read(),
        list("log_list.files", &["messages", "auth.log"]),
    );
    to_question(&mut r, READ_REQUEST, "file");
    r.d.set_lists(Box::new(list("log_list.files", &["auth.log", "messages"])));
    let a = r.say("1");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    assert_eq!(r.calls.borrow()[0].args["file"], json!("messages"));
}

// ---- gaps 2 and 8: what the screen leaves out, cut names, the cap

fn long(prefix: char, n: usize, tail: &str) -> String {
    let mut s: String = std::iter::repeat_n(prefix, n - tail.chars().count()).collect();
    s.push_str(tail);
    s
}

#[test]
fn the_screen_counts_the_entries_and_the_characters_it_cut_and_marks_a_cut_name() {
    let names: Vec<String> = (0..250).map(|i| format!("log{i:03}")).collect();
    let mut all: Vec<String> = names.clone();
    all[0] = long('a', 150, "x");
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut r = rig(log_read(), list("log_list.files", &refs));
    let q = to_question(&mut r, READ_REQUEST, "file");
    // 250 entries are not printed whole: the question says how many there are and how to see them
    assert!(
        q.text.contains("There are 250 to choose from."),
        "{}",
        q.text
    );
    assert!(!q.text.contains("1. "), "{}", q.text);
    // the first page of the list: 20 entries; the first name is 150 long, 50 characters cut
    let q = r.say("list");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(q.text.contains("1 to 20 of 250."), "{}", q.text);
    assert!(
        q.text.contains("20. ‹log019›") && !q.text.contains("21. "),
        "{}",
        q.text
    );
    assert!(q.text.contains("50 characters"), "{}", q.text);
    assert!(
        q.text.contains("(cut, 150 characters in all)"),
        "{}",
        q.text
    );
    assert_eq!(q.text.matches("(cut,").count(), 1);
}

#[test]
fn the_pick_of_a_cut_name_goes_to_confirm_with_its_whole_name_and_runs_only_then() {
    let a = long('a', 150, "x");
    let b = long('a', 150, "y");
    let mut r = rig(log_read(), list("log_list.files", &[&a, &b]));
    let q = to_question(&mut r, READ_REQUEST, "file");
    // two names sharing 100 characters never look the same
    assert_eq!(q.text.matches("(cut, 150 characters in all)").count(), 2);
    for (pick, whole) in [("1", &a), ("2", &b)] {
        let mut r = rig(log_read(), list("log_list.files", &[&a, &b]));
        to_question(&mut r, READ_REQUEST, "file");
        let c = r.say(pick);
        assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
        assert!(c.text.contains(whole.as_str()), "{}", c.text);
        assert_eq!(r.n_calls(), 0);
        let d = r.say("do it");
        assert_eq!(d.tag, Tag::Executed, "{}", d.text);
        assert_eq!(r.calls.borrow()[0].args["file"], json!(whole));
    }
}

#[test]
fn a_cut_name_above_the_cap_is_refused_with_a_bounded_screen_and_no_call() {
    let huge = long('a', 1_000_000, "z");
    let mut names: Vec<String> = (0..50_000).map(|i| format!("log{i}")).collect();
    names.insert(0, huge);
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut r = rig(log_read(), list("log_list.files", &refs));
    to_question(&mut r, READ_REQUEST, "file");
    let q = r.say("list");
    assert!(
        q.text.chars().count() < 20_000,
        "{}",
        q.text.chars().count()
    );
    let a = r.say("1");
    assert_eq!(
        a.tag,
        Tag::FillIn,
        "{}",
        a.text.chars().take(300).collect::<String>()
    );
    assert!(a.text.chars().count() < 20_000);
    assert!(
        a.text.contains("too long to show"),
        "{}",
        &a.text[..300.min(a.text.len())]
    );
    assert_eq!(r.n_calls(), 0);
    // the cap itself: 1,000 characters are shown whole, 1,001 are refused
    let ok = long('b', 1000, "q");
    let over = long('b', 1001, "q");
    let mut r = rig(log_read(), list("log_list.files", &[&ok, &over]));
    to_question(&mut r, READ_REQUEST, "file");
    assert_eq!(r.say("1").tag, Tag::Confirm);
    let mut r = rig(log_read(), list("log_list.files", &[&ok, &over]));
    to_question(&mut r, READ_REQUEST, "file");
    let a = r.say("2");
    assert_eq!(a.tag, Tag::FillIn);
    assert!(a.text.contains("too long to show"));
    assert_eq!(r.n_calls(), 0);
    let _ = r.cat;
}
