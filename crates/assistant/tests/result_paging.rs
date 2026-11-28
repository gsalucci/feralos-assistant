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
    let b = r.say("assistant");
    assert_eq!(b.tag, Tag::OutOfScope, "{}", b.text);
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
