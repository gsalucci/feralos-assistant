//! Rough edges of the first real conversations with the daemon (2026-11-24): a name the request
//! states asked for again after a pick, a bracketed argument name on a confirmation, the
//! instruction to confirm repeated after the change ran, a failed login shown as a refusal of the
//! action. No test needs a model, a clock or a network.

mod support;

use assistant::catalog::{Call, Catalog};
use assistant::dialogue::{Dialogue, Params, Proposal, Proposer, Ranker, Tag, Ursine};
use assistant::render::{ConfirmInputs, RenderOptions};
use support::{ask, cat, example_call, lists_for};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const USERS: &str = r#"{"list_users.users": [
 {"name": "fatest1", "value": 1001}, {"name": "skea999", "value": 1000}]}"#;

/// "delete the user fatest1" is a choice (the router declines it); the pick of the delete action
/// takes the one listed user the request names, and the name is not asked for again.
#[test]
fn a_listed_name_the_request_states_is_carried_into_the_picked_action() {
    let t = ask(BIN, "", USERS, "delete the user fatest1\n1\ndeleteuser\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].text.contains("1. Delete the user"), "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(
        t[1].text.contains("Delete the user ‹fatest1›"),
        "{}",
        t[1].text
    );
    assert!(t[0].calls.is_empty() && t[1].calls.is_empty());
    assert_eq!(
        t[2].calls,
        vec![r#"{"action":"delete_user","name":"fatest1"}"#]
    );
}

/// Two listed names in the request, or a name the system does not list: the question is asked.
#[test]
fn a_name_is_not_carried_when_the_request_does_not_settle_it() {
    for request in [
        "delete the user fatest1 not skea999",
        "delete the user nobody7",
    ] {
        let t = ask(BIN, "", USERS, &format!("{request}\n1\n"));
        assert_eq!(t[0].state, "Choose", "{}", t[0].text);
        assert_eq!(t[1].state, "FillIn", "{request}: {}", t[1].text);
    }
}

/// The confirmation of the transcript: the optional argument that was not given reads as what its
/// default does; after the change ran, the text no longer tells the person to confirm.
#[test]
fn the_delete_confirmation_names_the_default_and_the_recap_asks_for_nothing() {
    let t = ask(BIN, "", USERS, "delete the user fatest1\n1\ndeleteuser\n");
    let sentence = "Delete the user ‹fatest1› (the files of the user stay on the disk)";
    assert!(t[1].text.contains(sentence), "{}", t[1].text);
    assert!(
        t[1].text.contains("Type ‹deleteuser› to confirm"),
        "{}",
        t[1].text
    );
    assert_eq!(t[2].state, "Executed", "{}", t[2].text);
    assert!(t[2].text.contains(sentence), "{}", t[2].text);
    assert!(!t[2].text.contains("to confirm"), "{}", t[2].text);
    assert!(!t[2].text.contains('['), "{}", t[2].text);
}

/// Every action, with its required arguments only: no confirmation text and no line of a result
/// holds a bracketed argument name, and no text of a change that ran tells the person to confirm.
#[test]
fn no_confirmation_of_any_action_shows_an_unfilled_placeholder() {
    let cat = cat();
    let opts = RenderOptions::default();
    for a in cat.actions() {
        let call = example_call(a, false);
        let lists = lists_for(a, &call);
        let inputs = ConfirmInputs {
            opts,
            lists: &lists,
            repeat: false,
        };
        let asked = cat.confirmation_body(&call, &inputs);
        let ran = cat.ran_body(&call, &inputs);
        let shown = cat.showing_line(&call, &opts);
        for text in [&asked, &ran, &shown] {
            // outside the fenced values, the only bracket is the mark of a hidden secret
            let outside: String = text
                .split('‹')
                .map(|p| p.rsplit('›').next().unwrap())
                .collect();
            assert!(
                !outside.replace("[hidden]", "").contains('['),
                "{}: {text}",
                a.name
            );
        }
        if let Some(typed) = cat.expected_typed(&call) {
            let line = cat.say("type_to_confirm", &[("value", &format!("‹{typed}›"))]);
            assert!(asked.contains(&line), "{}: {asked}", a.name);
            assert!(!ran.contains(&line), "{}: {ran}", a.name);
        }
    }
}

struct Network;
impl Proposer for Network {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        Proposal::from_value(&cat, module, &serde_json::json!({"action": "get_network"}))
    }
}
impl Ranker for Network {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(vec!["get_network".into()])
    }
}

/// ursine's side when the person cannot be logged in: nothing goes out.
struct WrongPassword;
impl Ursine for WrongPassword {
    fn execute(&mut self, _call: &Call) -> Result<String, String> {
        Err("the login as skea999 failed: wrong password".into())
    }
    fn login_failed(&self) -> bool {
        true
    }
}

/// ursine's side when it refuses the read (no printer is set up).
struct Refuses;
impl Ursine for Refuses {
    fn execute(&mut self, _call: &Call) -> Result<String, String> {
        Err("command failed: lpstat: No destinations added. (internal)".into())
    }
}

/// A read that ursine refuses is not titled "Showing:": the title says that the read failed.
#[test]
fn a_read_that_ursine_refuses_is_titled_as_failed() {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        assistant::catalog::builtin_tools(),
        assistant::router::STEP1,
        Box::new(Network),
        Box::new(Refuses),
        Box::new(assistant::lists::StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Network));
    let r = d.message("which wifi networks are there", 1);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    assert!(!r.text.contains("Showing:"), "{}", r.text);
    assert_eq!(
        r.text,
        "The read failed, nothing to show for: The network devices, the saved and active connections and the visible Wi-Fi networks\n| ursine refused: command failed: lpstat: No destinations added. (internal)"
    );
}

/// A failed login on a read is not a refusal of the read: only the login failure is shown.
#[test]
fn a_failed_login_is_shown_alone_and_not_as_a_refusal_of_the_action() {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        assistant::catalog::builtin_tools(),
        assistant::router::STEP1,
        Box::new(Network),
        Box::new(WrongPassword),
        Box::new(assistant::lists::StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Network));
    let r = d.message("which wifi networks are there", 1);
    assert_eq!(r.tag, Tag::Refused, "{}", r.text);
    assert!(r.executed.is_empty());
    assert_eq!(
        r.text,
        "You are not logged in to ursine, so nothing was run.\n| the login as skea999 failed: wrong password"
    );
    assert_eq!(d.audit().last().unwrap().outcome, "login failed");
}

/// A typed answer is checked for its shape as a value of the model is: "not an address" typed for
/// the fixed addresses is asked again with the reason, and never reaches the confirmation.
#[test]
fn a_typed_answer_without_the_shape_of_its_parameter_is_asked_again() {
    let cat = cat();
    let mut form = support::new_form(&cat, Default::default());
    let call = Call {
        action: "set_network_ipv4".into(),
        args: [
            ("connection".to_string(), serde_json::json!("home")),
            ("method".to_string(), serde_json::json!("static")),
        ]
        .into(),
    };
    let s = form.begin(call, vec!["addresses".into()], None, false, 1);
    assert!(s.text.contains("192.168.1.20/24"), "{}", s.text);
    let s = form.answer("not an address", 2);
    assert!(
        s.text.starts_with(
            "Not accepted: that does not have the form the question asks for.\nFixed addresses"
        ),
        "{}",
        s.text
    );
    assert!(
        matches!(s.prompt, assistant::form::Prompt::Field { ref arg, .. } if arg == "addresses")
    );
    let s = form.answer("192.168.1.20/24, 10.0.0.2/8", 3);
    assert!(!s.text.contains("Not accepted"), "{}", s.text);
}

/// A new name is in no system list: "create a user fatest1" then the pick of the create action
/// carries the name the request states by its shape, and asks for the next argument.
#[test]
fn a_new_name_the_request_states_is_carried_into_the_picked_action() {
    let t = ask(BIN, "", USERS, "create a user fatest1\n1\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].text.contains("1. Create "), "{}", t[0].text);
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert!(
        !t[1].text.contains("What is the user name"),
        "{}",
        t[1].text
    );
    assert!(t[1].text.contains("The full name"), "{}", t[1].text);
    // a request that states no name, or two words that could be one with no cue word before, is asked
    for request in ["create a user", "create a user for fatest1 and fatest2"] {
        let t = ask(BIN, "", USERS, &format!("{request}\n1\n"));
        assert!(
            t[1].text.contains("What is the user name"),
            "{request}: {}",
            t[1].text
        );
    }
}

/// "open port 8080 on the firewall": the question for the port offers the number with each
/// protocol, and the number of an offer answers it.
#[test]
fn a_port_number_the_request_states_is_offered_with_its_protocols() {
    let zones = r#"{"get_firewall.zones": [{"name": "public", "value": "public"}]}"#;
    let t = ask(BIN, "", zones, "open port 8080 on the firewall\n1\n1\n1\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].text.contains("1. Allow "), "{}", t[0].text);
    let port = t
        .iter()
        .find(|x| x.text.contains("Which port"))
        .expect("the port is asked");
    assert!(
        port.text.contains("1. ‹8080/tcp›\n2. ‹8080/udp›"),
        "{}",
        port.text
    );
    let last = t.last().unwrap();
    assert_eq!(last.state, "Confirm", "{}", last.text);
    assert!(
        last.text.contains("‹8080/tcp›") && last.text.contains("‹public›"),
        "{}",
        last.text
    );
}

/// The Alpine update list is asked before it runs although it shows a list: ursine marks it as a
/// change, because it refreshes the package index first. The confirmation says why in one line.
#[test]
fn the_update_list_that_refreshes_the_index_says_why_it_is_asked() {
    let cat = cat();
    let a = cat.action("list_apk_updates").unwrap();
    assert!(
        !a.read_only,
        "ursine marks it as a change (it runs apk update)"
    );
    let line = cat
        .consequence_line(&Call::new("list_apk_updates"))
        .unwrap();
    assert_eq!(line.lines().count(), 1);
    assert!(
        line.contains("only shows a list") && line.contains("that is why it is asked"),
        "{line}"
    );
}

/// The lists that are asked for, and for each the reads of the daemon that serve it.
#[derive(Clone, Default)]
struct Asked(std::rc::Rc<std::cell::RefCell<std::collections::BTreeSet<String>>>);
impl assistant::lists::SystemLists for Asked {
    fn entries(&self, key: &str) -> Option<Vec<assistant::lists::ListEntry>> {
        self.0.borrow_mut().insert(key.to_string());
        Some(vec![])
    }
}
impl Asked {
    /// The reads ursine makes for the lists asked: one per read action and scope.
    fn reads(&self) -> usize {
        let asked = self.0.borrow();
        let reads: std::collections::BTreeSet<(&str, &str)> = assistant::socket::SOURCES
            .iter()
            .filter(|s| asked.contains(s.0))
            .map(|s| (s.1, s.2))
            .collect();
        reads.len()
    }
}
struct Silent;
impl Proposer for Silent {
    fn propose(&mut self, _module: &str, _request: &str) -> Proposal {
        Proposal::Nothing
    }
}
impl Ranker for Silent {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(vec!["get_niri_config".into()])
    }
}

/// "keyboard" holds the secret cue word "key", so the request is redacted, and the redaction
/// keeps the names the system lists: it read every list of the system for that (21 reads of the
/// daemon in the transcript, and the login before a list of choices). Only the lists of the
/// modules the router names are read now.
#[test]
fn a_request_with_a_cue_word_reads_only_the_lists_of_its_modules() {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let all: usize = Asked(std::rc::Rc::new(std::cell::RefCell::new(cat.list_keys()))).reads();
    assert_eq!(
        all, 20,
        "the reads that serve every list, as in the transcript"
    );
    for (request, most) in [
        ("whats my keyboard layout in niri", 0),
        ("restart the bluetooth service", 0),
    ] {
        let asked = Asked::default();
        let mut d = Dialogue::new(
            cat,
            assistant::catalog::builtin_tools(),
            assistant::router::STEP1,
            Box::new(Silent),
            Box::new(Refuses),
            Box::new(asked.clone()),
            Params::default(),
        )
        .unwrap();
        d.set_ranker(Box::new(Silent));
        let r = d.message(request, 1);
        assert_eq!(r.tag, Tag::Choose, "{}", r.text);
        assert!(
            asked.reads() <= most,
            "{request}: {} of {all} reads",
            asked.reads()
        );
    }
}
