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
fn files() -> StaticLists {
    let e = |n: &str| ListEntry {
        name: n.into(),
        value: json!(n),
    };
    StaticLists(BTreeMap::from([(
        "log_list.files".to_string(),
        vec![e("messages"), e("auth.log")],
    )]))
}
fn run(pick: &str) {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let ans = json!({"action": "log_read", "cursor": {"mode": "end"}});
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(ans)),
        Box::new(Socket(calls.clone())),
        Box::new(files()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First("log_read".into())));
    let mut a = d.message("show the end of a log file", 1);
    for t in 2..5 {
        if a.tag == Tag::Choose {
            a = d.message("1", t);
        }
    }
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    assert!(a.text.contains("messages"), "{}", a.text);
    // the list cannot be read any more when the person answers
    d.set_lists(Box::new(StaticLists(BTreeMap::new())));
    let b = d.message(pick, 9);
    assert!(
        calls.borrow().is_empty(),
        "RAN DIRECTLY on a list that could not be read: {:?} {}",
        b.tag,
        b.text
    );
}
#[test]
fn pick_by_number() {
    run("1");
}
