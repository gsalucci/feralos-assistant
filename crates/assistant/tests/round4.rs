//! The fourth round of real conversations (2026-11-24): a page fits the terminal, a table keeps
//! its names, "more" goes on, a list answers the question asked, numbers read as dates and sizes,
//! and the wordings a person could not follow. The real dialogue, a stand-in model, fixed lists
//! and results; no model, no clock, no terminal and no network.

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
struct Socket(Rc<RefCell<Vec<Call>>>, Result<String, String>);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        self.1.clone()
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

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
    t: u64,
}

fn rig_result(answer: Value, lists: StaticLists, result: Result<String, String>) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let action = answer["action"].as_str().unwrap_or_default().to_string();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(answer)),
        Box::new(Socket(calls.clone(), result)),
        Box::new(lists),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First(action)));
    d.set_login_user("skea999");
    Rig { d, calls, t: 0 }
}

fn rig_with(answer: Value, lists: StaticLists, result: &str) -> Rig {
    rig_result(answer, lists, Ok(result.to_string()))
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

fn users() -> StaticLists {
    let user = |name: &str, number: u64| ListEntry {
        name: name.to_string(),
        value: json!(number),
    };
    lists(&[(
        "list_users.users",
        vec![user("skea999", 1000), user("fatest1", 1001)],
    )])
}

// ---- item 6: the hidden prompt for a password says whose password it is

#[test]
fn the_password_prompt_names_the_user_by_login_name_also_when_said_by_number() {
    let by_name = json!({"action": "set_password", "name": "skea999"});
    let mut r = rig(by_name, users());
    let q = r.ask("set the password of skea999", "set_password");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert_eq!(q.asked.as_deref(), Some("new_password"), "{}", q.text);
    let asks = "The new password for ‹skea999› (it is not shown)";
    assert!(q.text.contains(asks), "{}", q.text);
    // the number of an account reads as the login name the system lists for it
    let mut r = rig(json!({"action": "set_password", "uid": 1001}), users());
    r.ask("set the password of a user", "set_password");
    let q = r.say("1001");
    assert_eq!(q.asked.as_deref(), Some("new_password"), "{}", q.text);
    let asks = "The new password for ‹fatest1› (it is not shown)";
    assert!(q.text.contains(asks), "{}", q.text);
    assert!(r.calls.borrow().is_empty());
}
