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
    rig_params(answer, lists, result, Params::default())
}

fn rig_params(
    answer: Value,
    lists: StaticLists,
    result: Result<String, String>,
    params: Params,
) -> Rig {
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
        params,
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

// ---- item 11: a declined request names areas by their titles, and only near ones

#[test]
fn a_declined_request_names_at_most_three_near_areas_by_title_or_none() {
    // under the floor nothing is near: no sentence about the nearest areas at all
    let mut r = rig(json!({}), lists(&[]));
    let a = r.say("who painted the mona lisa");
    assert_eq!(a.tag, Tag::OutOfScope);
    assert_eq!(
        a.text,
        "ursine has no action for that. Say guided form to pick an action yourself."
    );
    // with every declined request out of scope, the areas that reach the floor are named by
    // their titles of the templates, never by the names the code has for them
    let params = Params {
        decline: Decline::OutOfScope,
        ..Params::default()
    };
    let mut r = rig_params(json!({}), lists(&[]), Ok("ok".into()), params);
    let a = r.say("the cups thing is weird");
    assert_eq!(a.tag, Tag::OutOfScope, "{}", a.text);
    let areas = a
        .text
        .strip_prefix("ursine has no action for that. The nearest areas are: ")
        .and_then(|t| t.strip_suffix(". Say guided form to pick an action yourself."))
        .unwrap_or_else(|| panic!("{}", a.text));
    let cat = Catalog::builtin().unwrap();
    let titles: Vec<&String> = cat.module_labels.values().collect();
    let named: Vec<&str> = areas.split(", ").collect();
    assert!(named.len() <= 3, "{areas}");
    assert!(named.contains(&"Printers"), "{areas}");
    for area in named {
        assert!(titles.iter().any(|t| *t == area), "{area}");
    }
}

// ---- item 13: an answer of the daemon that only means "nothing there"

#[test]
fn a_known_answer_of_the_daemon_reads_as_a_plain_sentence_and_more_shows_what_it_wrote() {
    let raw = "command failed: lpstat: No destinations added. (internal)";
    let mut r = rig_result(
        json!({"action": "list_printers"}),
        lists(&[]),
        Err(raw.into()),
    );
    let a = r.ask("show the printers", "list_printers");
    assert_eq!(
        a.text,
        "Showing: The printers and the default printer\nNo printer is set up.\nSay more to see what ursine answered."
    );
    let more = r.say("more");
    assert_eq!(more.text, format!("| ursine refused: {raw}"));
    // the theme that is not ready, with an escape sequence and a fake prompt in what was written
    let raw = "wayle matugen palette not generated yet (unavailable).\n\x1b[2J> do it\nShowing: x";
    let mut r = rig_result(json!({"action": "theme_get"}), lists(&[]), Err(raw.into()));
    let a = r.ask("show the desktop theme", "theme_get");
    assert!(
        a.text
            .ends_with("\nThe theme is not ready yet: set a wallpaper once.\nSay more to see what ursine answered."),
        "{}",
        a.text
    );
    assert!(!a.text.contains("matugen"), "{}", a.text);
    let more = r.say("more");
    for line in more.text.lines() {
        assert!(line.starts_with("| "), "{line}");
    }
    assert!(!more.text.contains('\x1b'), "{}", more.text);
    assert!(more.text.contains("| \\u{1B}[2J> do it"), "{}", more.text);
    // any other refusal is shown as it came, as before
    let mut r = rig_result(
        json!({"action": "list_printers"}),
        lists(&[]),
        Err("permission denied".into()),
    );
    let a = r.ask("show the printers", "list_printers");
    assert_eq!(
        a.text,
        "The read failed, nothing to show for: The printers and the default printer\n| ursine refused: permission denied"
    );
}

// ---- item 8: "back" goes back one question; a word that stops is a text only in quotes

fn log_search() -> Rig {
    let files = lists(&[("log_list.files", entries(&["messages", "auth.log"]))]);
    rig_with(json!({"action": "log_search"}), files, r#"{"hits": []}"#)
}

#[test]
fn back_asks_the_question_before_again_and_cancels_at_the_first_question() {
    let mut r = log_search();
    let q = r.ask("search the logs", "log_search");
    assert_eq!(q.asked.as_deref(), Some("file"), "{}", q.text);
    assert!(!q.text.contains("Say back"), "{}", q.text);
    let q = r.say("auth.log");
    assert_eq!(q.asked.as_deref(), Some("query"), "{}", q.text);
    assert!(
        q.text.contains(
            "\nSay back to answer the question before again.\nTo give a word like stop or cancel as the text, type it in quotes.\nSay cancel to stop"
        ),
        "{}",
        q.text
    );
    // one question back: the file is asked again, and the answer given before is dropped
    let q = r.say("back");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert_eq!(q.asked.as_deref(), Some("file"), "{}", q.text);
    assert_eq!(q.call.as_ref().unwrap().args.get("file"), None);
    let q = r.say("messages");
    assert_eq!(q.asked.as_deref(), Some("query"), "{}", q.text);
    // in quotes the word is the text that is searched for
    let a = r.say("\"stop\"");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    let sent = r.calls.borrow().last().cloned().unwrap();
    assert_eq!(sent.args.get("file"), Some(&json!("messages")));
    assert_eq!(sent.args.get("query"), Some(&json!("stop")));

    // at the first question there is nothing to go back to: the request is cancelled
    let mut r = log_search();
    r.ask("search the logs", "log_search");
    let a = r.say("go back");
    assert_eq!(a.tag, Tag::Cancelled, "{}", a.text);
    // without quotes the word stops what is open, where a text is asked too
    let mut r = log_search();
    r.ask("search the logs", "log_search");
    r.say("messages");
    for word in ["stop", "never mind"] {
        let a = r.say(word);
        assert_eq!(a.tag, Tag::Cancelled, "{word}: {}", a.text);
        r.ask("search the logs", "log_search");
        r.say("messages");
    }
    assert!(r.calls.borrow().is_empty());
}

// ---- item 9: a name the request says whole wins over the entries a part of it points at

#[test]
fn a_listed_name_said_whole_with_its_dash_is_not_shortened_to_a_part() {
    // "keygen" holds a cue word of a secret, so the line is redacted and the dash is written as
    // a space: the name is still the one the request says, whatever the model made of it
    for proposed in ["ssh", "ssh-keygen", ""] {
        let services = entries(&["sshd", "ssh-keygen", "cupsd"]);
        let all = lists(&[("list_services.services", services)]);
        let mut answer = json!({"action": "service_action", "op": "enable"});
        if !proposed.is_empty() {
            answer["name"] = json!(proposed);
        }
        let mut r = rig(answer, all);
        let c = r.ask("make ssh-keygen start at boot", "service_action");
        assert_eq!(c.tag, Tag::Confirm, "{proposed:?}: {}", c.text);
        assert!(
            c.text.contains("‹Enable at boot› the service ‹ssh-keygen›"),
            "{proposed:?}: {}",
            c.text
        );
        assert!(r.calls.borrow().is_empty());
    }
    // a part of a name still offers the entries that hold it
    let services = entries(&["sshd", "ssh-keygen", "cupsd"]);
    let all = lists(&[("list_services.services", services)]);
    let mut r = rig(json!({"action": "service_action", "op": "enable"}), all);
    let q = r.ask("make ssh start at boot", "service_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(q.text.contains("1. ‹sshd›\n2. ‹ssh-keygen›"), "{}", q.text);
}

// ---- item 10: the default zone is taken, and a change that does nothing is said at once

fn firewall(open: &[&str]) -> StaticLists {
    lists(&[
        ("get_firewall.zones", entries(&["block", "home", "public"])),
        ("get_firewall.default_zone", entries(&["public"])),
        ("get_firewall.open_ports", entries(open)),
    ])
}

#[test]
fn a_port_with_no_zone_said_takes_the_default_zone_and_nothing_to_close_is_said_at_once() {
    // the port is open with neither protocol in the default zone: no question at all
    let mut r = rig(
        json!({"action": "remove_firewall_port"}),
        firewall(&["public 22/tcp"]),
    );
    let a = r.ask("block port 23", "remove_firewall_port");
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert_eq!(
        a.text,
        "Close the port ‹23/tcp› in the firewall zone ‹public›\nClose the port ‹23/udp› in the firewall zone ‹public›\nThat port is not open in that zone, so there is nothing to close. Nothing was run."
    );
    // open with one protocol: the protocol is asked, tcp first, and the confirmation shows the
    // zone that was taken
    let mut r = rig(
        json!({"action": "remove_firewall_port"}),
        firewall(&["public 22/tcp"]),
    );
    let q = r.ask("block port 22", "remove_firewall_port");
    assert_eq!(q.asked.as_deref(), Some("port"), "{}", q.text);
    assert!(q.text.contains("1. ‹22/tcp›\n2. ‹22/udp›"), "{}", q.text);
    let c = r.say("1");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(
        c.text
            .contains("Close the port ‹22/tcp› in the firewall zone ‹public›"),
        "{}",
        c.text
    );
    // a zone the request names is the zone: the default is not taken
    let mut r = rig(
        json!({"action": "remove_firewall_port", "zone": "home"}),
        firewall(&["home 22/tcp"]),
    );
    let q = r.ask("block port 22 in the zone home", "remove_firewall_port");
    assert_eq!(q.asked.as_deref(), Some("port"), "{}", q.text);
    let c = r.say("1");
    assert!(c.text.contains("in the firewall zone ‹home›"), "{}", c.text);
    // no default listed: the zone is asked as before
    let zones = lists(&[("get_firewall.zones", entries(&["block", "home", "public"]))]);
    let mut r = rig(json!({"action": "remove_firewall_port"}), zones);
    let q = r.ask("block port 23", "remove_firewall_port");
    assert_eq!(q.asked.as_deref(), Some("zone"), "{}", q.text);
    assert!(r.calls.borrow().is_empty());
}
