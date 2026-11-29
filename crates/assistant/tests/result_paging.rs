//! The result shown last stays for "more" while a line that ran nothing comes in between (the
//! virtual machine session of 2026-11-28). The real dialogue, a stand-in model and fixed results.

use std::cell::RefCell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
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

struct Socket(Rc<RefCell<Vec<Call>>>, String);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok(self.1.clone())
    }
}

struct Rig {
    d: Dialogue<'static>,
    t: u64,
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }
}

/// The answer to "is apparmor running": eight fields and 60 profiles, a page of a small screen.
fn rig(answer: Value) -> Rig {
    let profiles: Vec<Value> = (1..=60)
        .map(|i| json!({"name": format!("profile{i}"), "mode": "enforce"}))
        .collect();
    let result = json!({"enabled": true, "mounted": true, "processes_defined": 16,
        "processes_enforce": 0, "processes_complain": 0, "notifications_configured": true,
        "notifications_autostart": false, "aa_notify_present": true, "profiles": profiles})
    .to_string();
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let action = answer["action"].as_str().unwrap_or_default().to_string();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(answer)),
        Box::new(Socket(Rc::new(RefCell::new(Vec::new())), result)),
        Box::new(StaticLists(Default::default())),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First(action)));
    d.set_login_user("skea999");
    d.set_screen(20, 80);
    Rig { d, t: 0 }
}

const NOTHING: &str = "There is nothing more to show.";

#[test]
fn an_unmatched_word_keeps_the_last_result_for_more() {
    let mut r = rig(json!({"action": "apparmor_status"}));
    let a = r.say("is apparmor running");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    // no entry holds this word and no action reads from it: the line runs nothing
    // (changed on purpose by the second dialogue repairs: with an embedding ranking the line offers the nearest
    // actions as a choice, which ran nothing either; the result stays the last one shown)
    let b = r.say("banana");
    assert_eq!(b.tag, Tag::Choose, "{}", b.text);
    assert_eq!(r.say("cancel").tag, Tag::Cancelled);
    // the help answer is no request either
    assert_eq!(r.say("help").tag, Tag::Info);
    let more = r.say("more");
    assert_ne!(more.text, NOTHING, "the list was dropped by a line that ran nothing");
    assert!(more.text.contains("profile"), "{}", more.text);
}

#[test]
fn a_request_that_runs_an_action_still_ends_the_paging() {
    let mut r = rig(json!({"action": "apparmor_status"}));
    r.say("is apparmor running");
    let b = r.say("is apparmor running");
    assert_eq!(b.tag, Tag::RunRead, "{}", b.text);
    // the second read replaced the first; paging it to the end, then "more" has nothing left
    for _ in 0..100 {
        if r.say("more").text == NOTHING {
            return;
        }
    }
    panic!("the paging never ended");
}

// ---- a bare reference after a list was narrowed to one entry (the same session)

struct LogSocket(Rc<RefCell<Vec<Call>>>);
impl Ursine for LogSocket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok(match call.action.as_str() {
            "log_list" => json!({"files": [
                {"path": "ursine/audit.jsonl", "size": 2048, "modified": 1_700_000_000},
                {"path": "ursine/jobs.log", "size": 100, "modified": 1_700_000_000},
                {"path": "syslog", "size": 5000, "modified": 1_700_000_000},
            ]})
            .to_string(),
            _ => json!({"lines": ["one line of the file"]}).to_string(),
        })
    }
}

/// Shows the log files, as a person asked for them; the calls sent to ursine are kept.
fn logs() -> (Rig, Rc<RefCell<Vec<Call>>>) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut files = std::collections::BTreeMap::new();
    let entry = |n: &str| assistant::lists::ListEntry { name: n.into(), value: json!(n) };
    files.insert(
        "log_list.files".to_string(),
        ["ursine/audit.jsonl", "ursine/jobs.log", "syslog"].map(entry).to_vec(),
    );
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(json!({"action": "log_list"}))),
        Box::new(LogSocket(calls.clone())),
        Box::new(StaticLists(files)),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First("log_list".into())));
    d.set_login_user("skea999");
    d.set_screen(20, 80);
    (Rig { d, t: 0 }, calls)
}

fn reads(calls: &Rc<RefCell<Vec<Call>>>) -> Vec<Call> {
    calls.borrow().iter().filter(|c| c.action == "log_read").cloned().collect()
}

#[test]
fn a_reference_after_a_narrowed_entry_reads_that_entry() {
    for line in ["show me the content", "open it", "read it", "Show me the content, please."] {
        let (mut r, calls) = logs();
        let a = r.say("list the log files");
        assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
        let b = r.say("ursine/audit.jsonl");
        assert_eq!(b.tag, Tag::Info, "{}", b.text);
        let c = r.say(line);
        assert_ne!(c.tag, Tag::Choose, "{line}: {}", c.text);
        let read = reads(&calls);
        assert_eq!(read.len(), 1, "{line}: {}", c.text);
        assert_eq!(read[0].args["file"], json!("ursine/audit.jsonl"), "{line}");
        assert_eq!(c.executed.last().map(|x| x.action.as_str()), Some("log_read"), "{line}");
    }
}

#[test]
fn a_reference_does_not_read_when_two_entries_matched_or_another_request_came_between() {
    // two entries hold the word: nothing is named
    let (mut r, calls) = logs();
    r.say("list the log files");
    let b = r.say("ursine/");
    assert_eq!(b.tag, Tag::Info, "{}", b.text);
    r.say("show me the content");
    assert!(reads(&calls).is_empty(), "two entries matched");
    // a request in between ends the naming
    let (mut r, calls) = logs();
    r.say("list the log files");
    r.say("ursine/audit.jsonl");
    r.say("list the log files");
    r.say("show me the content");
    assert!(reads(&calls).is_empty(), "a request came between");
    // nothing was narrowed: the line is an ordinary request
    let (mut r, calls) = logs();
    r.say("list the log files");
    r.say("open it");
    assert!(reads(&calls).is_empty(), "nothing named");
}
