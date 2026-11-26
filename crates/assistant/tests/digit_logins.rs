//! Item 6 of the gap work: a login name made only of digits can exist. A value typed (or produced
//! by the model from the request) that is all digits and that the system user list holds as a
//! login name is ambiguous: the number of an account or that login. The engine asks which, takes
//! neither by itself; with no user list the confirmation says the value was taken as a number and
//! was not checked. Actions: `delete_user`, `set_password`, `set_groups`.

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

/// Account 1005 has the login name `1001`; account 1001 is `bob`.
fn users(with_digit_login: bool) -> StaticLists {
    let mut v = vec![ListEntry {
        name: "bob".into(),
        value: json!(1001),
    }];
    if with_digit_login {
        v.push(ListEntry {
            name: "1001".into(),
            value: json!(1005),
        });
    }
    StaticLists(BTreeMap::from([("list_users.users".to_string(), v)]))
}

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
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
    Rig { d, calls, t: 0 }
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }
}

const REQUEST: &str = "delete the user account for good";

/// The question for the user, asked because the model named none.
fn to_question(r: &mut Rig) -> Reply {
    let mut a = r.say(REQUEST);
    for _ in 0..3 {
        if a.tag == Tag::Choose {
            a = r.say("1");
        }
    }
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    a
}

#[test]
fn a_typed_number_that_is_also_a_login_name_asks_which_and_takes_neither() {
    let mut r = rig(json!({"action": "delete_user"}), users(true));
    to_question(&mut r);
    let q = r.say("1001");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text.contains("1. ") && q.text.contains("2. "),
        "{}",
        q.text
    );
    // the number reading shows the login name read from the system, the login reading its number
    assert!(
        q.text.contains("number ‹1001›") && q.text.contains("‹bob›"),
        "{}",
        q.text
    );
    assert!(
        q.text.contains("login name ‹1001›") && q.text.contains("‹1005›"),
        "{}",
        q.text
    );
    assert!(r.calls.borrow().is_empty());
    // an answer that is neither option is not taken
    let again = r.say("yes");
    assert_eq!(again.tag, Tag::FillIn);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn each_answer_to_the_question_gives_its_own_argument() {
    for (pick, key, want) in [("1", "uid", json!(1001)), ("2", "name", json!("1001"))] {
        let mut r = rig(json!({"action": "delete_user"}), users(true));
        to_question(&mut r);
        r.say("1001");
        let a = r.say(pick);
        assert_eq!(a.tag, Tag::Confirm, "{pick}: {}", a.text);
        let call = a.call.expect("call");
        assert_eq!(call.args.get(key), Some(&want), "{pick}: {}", a.text);
        assert_eq!(call.args.len(), 1, "exactly one of the pair: {call:?}");
        assert!(r.calls.borrow().is_empty());
    }
}

#[test]
fn a_number_that_no_login_name_equals_is_taken_as_a_number_without_a_question() {
    let mut r = rig(json!({"action": "delete_user"}), users(false));
    to_question(&mut r);
    let a = r.say("1001");
    assert_ne!(a.tag, Tag::Choose);
    assert!(!a.text.contains("login name ‹1001›"), "{}", a.text);
}

#[test]
fn with_no_user_list_the_confirmation_says_the_number_was_taken_as_a_number_and_not_checked() {
    let mut r = rig(json!({"action": "delete_user"}), StaticLists::default());
    to_question(&mut r);
    let a = r.say("1001");
    assert_eq!(a.tag, Tag::Confirm, "{}", a.text);
    assert!(a.text.contains("taken as an account number"), "{}", a.text);
    assert!(a.text.contains("not checked"), "{}", a.text);
}

#[test]
fn the_same_rule_holds_when_the_model_produces_the_argument_from_the_request() {
    for answer in [
        json!({"action": "delete_user", "uid": 1001}),
        json!({"action": "delete_user", "name": "1001"}),
    ] {
        let mut r = rig(answer.clone(), users(true));
        let mut a = r.say("delete the account with uid 1001");
        for _ in 0..2 {
            if a.tag == Tag::Choose {
                a = r.say("1");
            }
        }
        assert_eq!(a.tag, Tag::FillIn, "{answer}: {}", a.text);
        // a model name of digits fails the login-name shape and is asked for like any ungrounded
        // value; the typed answer then meets the same question
        if !a.text.contains("login name ‹1001›") {
            a = r.say("1001");
        }
        assert!(a.text.contains("login name ‹1001›"), "{answer}: {}", a.text);
        assert!(r.calls.borrow().is_empty(), "{answer}");
        // the model's uid was not sent on the person's behalf
        assert!(
            a.call.as_ref().is_none_or(|c| c.args.is_empty()),
            "{:?}",
            a.call
        );
    }
}

#[test]
fn set_password_and_set_groups_follow_the_same_rule() {
    for answer in [
        json!({"action": "set_password"}),
        json!({"action": "set_groups", "groups": ["wheel"]}),
    ] {
        let mut r = rig(answer.clone(), users(true));
        let mut a = r.say("change the password of the user account");
        for _ in 0..4 {
            if a.tag == Tag::Choose {
                a = r.say("1");
            } else if a.tag == Tag::Secret || (a.tag == Tag::FillIn && a.asked.as_deref() != Some("uid")) {
                a = r.say("Zx9-pw-Qq");
            }
        }
        assert_eq!(a.tag, Tag::FillIn, "{answer}: {}", a.text);
        let q = r.say("1001");
        assert!(q.text.contains("login name ‹1001›"), "{answer}: {}", q.text);
        assert!(r.calls.borrow().is_empty());
    }
}
