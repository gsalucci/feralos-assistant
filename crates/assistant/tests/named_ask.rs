//! The question that names its action (`docs/designs/dialogue-result.md`, "The question names its
//! action", 2026-11-24): `{"action": "<name>", "ask": "<parameter>"}` is judged by the certainty
//! conditions of an action answer. Certain, it goes to the fill-in question of that action;
//! uncertain, to the choice. Nothing reaches the daemon without the confirmation of the contract.

use std::cell::RefCell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

struct Says(Value);
impl Proposer for Says {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
    }
}

struct Ranks(Vec<&'static str>);
impl Ranker for Ranks {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(self.0.iter().map(|s| s.to_string()).collect())
    }
}

/// Records every call that reaches the daemon.
#[derive(Clone, Default)]
struct Daemon(Rc<RefCell<Vec<Call>>>);
impl Ursine for Daemon {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

fn dialogue(answer: Value, ranking: &[&'static str]) -> (Dialogue<'static>, Daemon) {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let daemon = Daemon::default();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(answer)),
        Box::new(daemon.clone()),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranks(ranking.to_vec())));
    (d, daemon)
}

fn offered(r: &Reply) -> Vec<&str> {
    r.options.iter().map(|c| c.action.as_str()).collect()
}

fn parse(module: &str, answer: Value) -> Proposal {
    Proposal::from_value(&Catalog::builtin().unwrap(), module, &answer)
}

#[test]
fn a_certain_question_goes_to_the_fill_in_of_its_action() {
    // (`restart a service` before the grammar of a certain request: `a` has no place in an order)
    let says = json!({"action": "service_action", "ask": "name", "op": "restart"});
    let (mut d, daemon) = dialogue(says, &["service_action"]);
    let r = d.message("restart the service", 1);
    assert_eq!(r.tag, Tag::FillIn, "{}", r.text);
    assert_eq!(r.asked.as_deref(), Some("name"));
    // the value the request states came along with the question
    let call = r.call.expect("the action so far");
    assert_eq!(call.action, "service_action");
    assert_eq!(call.args.get("op"), Some(&json!("restart")));
    // the value typed goes to the confirmation of the change, not to the daemon
    let r = d.message("sshd", 2);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert!(daemon.0.borrow().is_empty());
    let r = d.message("do it", 3);
    assert_eq!(r.tag, Tag::Executed, "{}", r.text);
    let ran = daemon.0.borrow();
    assert_eq!(ran[0].action, "service_action");
    assert_eq!(ran[0].args.get("name"), Some(&json!("sshd")));
}

#[test]
fn a_stated_value_is_carried_and_the_next_missing_one_is_asked_too() {
    let says = json!({"action": "create_user", "ask": "fullname", "name": "fatest1"});
    let (mut d, daemon) = dialogue(says, &["create_user"]);
    // since the eleventh round `fatest1`, a name no list holds, is hidden from the model and the grounding:
    // the name the model wrote is not carried, it is asked first, then the value the model asked for
    let r = d.message("create a user fatest1", 1);
    assert_eq!(r.tag, Tag::FillIn, "{}", r.text);
    assert_eq!(r.asked.as_deref(), Some("name"), "{}", r.text);
    let r = d.message("fatest1", 2);
    assert_eq!(r.asked.as_deref(), Some("fullname"), "{}", r.text);
    assert_eq!(r.call.expect("the action so far").args.get("name"), Some(&json!("fatest1")));
    let r = d.message("Fa Test", 3);
    assert_eq!(r.asked.as_deref(), Some("admin"), "{}", r.text);
    assert!(daemon.0.borrow().is_empty());
}

#[test]
fn a_value_given_for_the_parameter_asked_is_not_taken() {
    // the model says the name is missing and writes one all the same: the question wins
    let says = json!({"action": "service_action", "ask": "name", "op": "restart", "name": "sshd"});
    assert_eq!(
        parse("services", says.clone()),
        Proposal::Ask {
            action: "service_action".into(),
            args: [("op".to_string(), json!("restart"))].into_iter().collect(),
            param: "name".into(),
        }
    );
    let (mut d, _) = dialogue(says, &["service_action"]);
    let r = d.message("restart the service", 1);
    assert_eq!(r.asked.as_deref(), Some("name"), "{}", r.text);
}

#[test]
fn an_uncertain_question_goes_to_the_choice() {
    // the embedding reading names another action first and the code reading does not name the
    // action alone (one word of it): not certain, the person chooses, and the action the model
    // named is among the options
    let says = json!({"action": "service_action", "ask": "name", "op": "restart"});
    let (mut d, daemon) = dialogue(says.clone(), &["list_services", "service_action"]);
    let r = d.message("restart it", 1);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert!(offered(&r).contains(&"service_action"));
    assert!(daemon.0.borrow().is_empty());
    // where the router chose the module by its score and the request holds two words of the
    // action alone, the code reading stands in for the embedding reading: the question is asked
    let (mut d, daemon) = dialogue(says, &["list_services", "service_action"]);
    let r = d.message("restart the service", 1);
    assert_eq!(r.asked.as_deref(), Some("name"), "{}", r.text);
    assert!(daemon.0.borrow().is_empty());
}

#[test]
fn a_question_for_a_parameter_the_action_does_not_have_is_no_answer() {
    // `zone` is a parameter of the firewall, not of `service_action`
    let foreign = json!({"action": "service_action", "ask": "zone", "op": "restart"});
    assert_eq!(parse("services", foreign.clone()), Proposal::Nothing);
    // the form of before 2026-11-24, which names no action, and a question that is not a text
    assert_eq!(parse("services", json!({"ask": "name"})), Proposal::Nothing);
    assert_eq!(
        parse("services", json!({"action": "service_action", "ask": 1})),
        Proposal::Nothing
    );
    // an action of another module, as for an action answer
    assert_eq!(
        parse(
            "firewall",
            json!({"action": "service_action", "ask": "name"})
        ),
        Proposal::Nothing
    );
    // at the screen: the same choice as when the model declines
    let first = |answer: Value| {
        let (mut d, _) = dialogue(answer, &["service_action"]);
        d.message("restart the service", 1)
    };
    let (r, declined) = (first(foreign), first(json!({"action": "none"})));
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert_eq!(r.options, declined.options);
}

#[test]
fn a_destructive_action_reached_by_a_question_needs_its_typed_confirmation() {
    let says = json!({"action": "remove_printer", "ask": "name"});
    let (mut d, daemon) = dialogue(says.clone(), &["remove_printer"]);
    let r = d.message("remove the printer", 1);
    assert_eq!(r.tag, Tag::FillIn, "{}", r.text);
    assert_eq!(r.asked.as_deref(), Some("name"));
    let r = d.message("office", 2);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    assert_eq!(r.typed.as_deref(), Some("office"));
    // "do it" confirms a change that is not destructive; here nothing runs
    let r = d.message("do it", 3);
    assert_ne!(r.tag, Tag::Executed, "{}", r.text);
    assert!(daemon.0.borrow().is_empty());

    // the typed string runs it
    let (mut d, daemon) = dialogue(says.clone(), &["remove_printer"]);
    d.message("remove the printer", 1);
    d.message("office", 2);
    let r = d.message("office", 3);
    assert_eq!(r.tag, Tag::Executed, "{}", r.text);
    assert_eq!(daemon.0.borrow()[0].action, "remove_printer");

    // the verb condition holds for a question as for an action answer: without a word of the
    // verb family the destructive action is not certain
    let (mut d, daemon) = dialogue(says, &["remove_printer"]);
    let r = d.message("what about a printer", 1);
    assert_eq!(r.tag, Tag::Choose, "{}", r.text);
    assert!(daemon.0.borrow().is_empty());
}

#[test]
fn an_optional_value_the_model_asks_for_is_asked() {
    // without the question the action is complete and the confirmation opens at once
    let (mut d, _) = dialogue(json!({"action": "theme_apply"}), &["theme_apply"]);
    let r = d.message("apply the theme", 1);
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    let says = json!({"action": "theme_apply", "ask": "show_minimize"});
    let (mut d, daemon) = dialogue(says, &["theme_apply"]);
    let r = d.message("apply the theme", 1);
    assert_eq!(r.tag, Tag::FillIn, "{}", r.text);
    assert_eq!(r.asked.as_deref(), Some("show_minimize"));
    assert!(daemon.0.borrow().is_empty());
}
