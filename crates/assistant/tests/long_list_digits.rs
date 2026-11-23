use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
struct Model(Value);
impl Proposer for Model {
    fn propose(&mut self, module: &str, _r: &str) -> Proposal {
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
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
    fn execute(&mut self, c: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(c.clone());
        Ok("ok".into())
    }
}
// account 1001 is `bob`; the login name `1001` belongs to account 1005; `cap` fillers sit between them
fn users(cap: usize) -> StaticLists {
    let mut v = vec![ListEntry {
        name: "bob".into(),
        value: json!(1001),
    }];
    for i in 0..cap {
        v.push(ListEntry {
            name: format!("user{i}"),
            value: json!(2000 + i as u64),
        });
    }
    v.push(ListEntry {
        name: "1001".into(),
        value: json!(1005),
    });
    StaticLists(BTreeMap::from([("list_users.users".to_string(), v)]))
}
fn run(action: &str, request: &str, filler: usize) {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(json!({"action": action}))),
        Box::new(Socket(calls.clone())),
        Box::new(users(filler)),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First(action.into())));
    let mut a = d.message(request, 1);
    for t in 2..5 {
        if a.tag == Tag::Choose {
            a = d.message("1", t);
        }
    }
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    let q = d.message("1001", 9);
    assert!(
        q.text.contains("login name ‹1001›"),
        "NOT ASKED WHICH, digits taken as one of the two: {}",
        q.text
    );
}
#[test]
fn control_short_list_asks() {
    run("delete_user", "delete the user account for good", 5);
}
#[test]
fn long_list_does_not_ask() {
    run("delete_user", "delete the user account for good", 250);
}
