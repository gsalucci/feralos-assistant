//! The third round of real conversations (2026-11-24): a stated value is matched to the system
//! list, a long list is not printed whole, results fit a screen, a screen of options needs no
//! login, the reason of a rejected answer is the one that applies. The real dialogue, a stand-in
//! model, fixed lists; no model, no clock, no terminal and no network.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists, SystemLists};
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
struct Socket(Rc<RefCell<Vec<Call>>>, String);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok(self.1.clone())
    }
}

/// Lists that count how often each one is asked for.
#[derive(Clone)]
struct Counted(StaticLists, Rc<RefCell<Vec<String>>>);
impl SystemLists for Counted {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        self.1.borrow_mut().push(key.to_string());
        self.0.entries(key)
    }
    fn fresh(&self) {
        self.1.borrow_mut().push(FRESH.to_string());
    }
}

/// What `Counted` writes down when the dialogue asks for the lists as the system has them now.
const FRESH: &str = "fresh";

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

/// The services of the machine of the transcripts, 87 of them, `cupsd` the 58th.
fn services() -> Vec<ListEntry> {
    let mut names: Vec<String> = (1..=87).map(|i| format!("early-unit{i}")).collect();
    names[57] = "cupsd".into();
    names[60] = "networkmanager".into();
    names[61] = "bluetooth".into();
    names[64] = "sshd".into();
    names[70] = "cups-browsed".into();
    entries(&names.iter().map(String::as_str).collect::<Vec<_>>())
}

struct Rig {
    d: Dialogue<'static>,
    calls: Rc<RefCell<Vec<Call>>>,
    /// The keys of the system lists that were asked for, in order.
    reads: Rc<RefCell<Vec<String>>>,
    t: u64,
}

fn rig_with(answer: Value, lists: StaticLists, result: &str) -> Rig {
    let action = answer["action"].as_str().unwrap_or_default().to_string();
    rig_ranked(answer, lists, result, &action)
}

/// As `rig_with`; the embedding reading puts `first` first, so that another action than the
/// model's makes the request a choice.
/// The code reading that names the action alone is off: it would make the request certain.
fn rig_ranked(answer: Value, lists: StaticLists, result: &str, first: &str) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let reads = Rc::new(RefCell::new(Vec::new()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(answer)),
        Box::new(Socket(calls.clone(), result.to_string())),
        Box::new(Counted(lists, reads.clone())),
        Params {
            mutant: Mutant::NoCodeReading,
            ..Params::default()
        },
    )
    .unwrap();
    d.set_ranker(Box::new(First(first.to_string())));
    d.set_login_user("skea999");
    Rig {
        d,
        calls,
        reads,
        t: 0,
    }
}

fn rig(answer: Value, lists: StaticLists) -> Rig {
    rig_with(answer, lists, "ok")
}

impl Rig {
    fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }

    /// As `ask`; a question for a value is then answered with its first option, up to three times.
    fn ask_first(&mut self, request: &str, action: &str) -> Reply {
        let mut a = self.ask(request, action);
        for _ in 0..3 {
            if a.tag == Tag::FillIn {
                a = self.say("1");
            }
        }
        a
    }

    /// As `ask`; a question for a value is then answered with `typed` (a value the redaction hid from the
    /// model, typed at its question: since the eleventh round a number is hidden as every number is).
    fn ask_typed(&mut self, request: &str, action: &str, typed: &str) -> Reply {
        let a = self.ask(request, action);
        if a.tag == Tag::FillIn {
            return self.say(typed);
        }
        a
    }

    /// The request, and the pick of the action when the request is a choice.
    fn ask(&mut self, request: &str, action: &str) -> Reply {
        let mut a = self.say(request);
        // a request that names a secret and gives none: the hidden prompt, then the request again
        if a.tag == Tag::Secret {
            a = self.say("Zq9typedPw");
        }
        if a.tag == Tag::Choose {
            let i = a.options.iter().position(|c| c.action == action);
            let i = i.unwrap_or_else(|| panic!("{action} is not offered: {}", a.text));
            a = self.say(&(i + 1).to_string());
        }
        a
    }
}

// ---- item 1: a long list is asked for by name, shown in matches and in pages

#[test]
fn a_long_list_is_not_printed_whole_and_a_typed_part_shows_its_matches() {
    let all = lists(&[("list_services.services", services())]);
    let mut r = rig(json!({"action": "service_action", "op": "stop"}), all);
    let q = r.ask("stop a service", "service_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text.contains(
            "There are 87 to choose from. Type a name or a part of one, or say list to see them."
        ),
        "{}",
        q.text
    );
    assert!(!q.text.contains("1. "), "{}", q.text);
    // a part of a name: the entries that hold it, the one that begins with it and is shortest first
    let m = r.say("cups");
    assert_eq!(m.tag, Tag::FillIn, "{}", m.text);
    assert!(
        m.text.contains(
            "1. ‹cupsd›\n2. ‹cups-browsed›\nThese 2 of 87 match. Say list to see all 87."
        ),
        "{}",
        m.text
    );
    let c = r.say("1");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("‹Stop› the service ‹cupsd›"), "{}", c.text);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn the_word_list_shows_a_long_list_in_pages_and_only_a_shown_number_picks() {
    let all = lists(&[("list_services.services", services())]);
    let mut r = rig(json!({"action": "service_action", "op": "stop"}), all);
    r.ask("stop a service", "service_action");
    // nothing is numbered yet: a number picks nothing
    let none = r.say("58");
    assert_eq!(none.tag, Tag::FillIn, "{}", none.text);
    assert!(
        none.text.contains("Not accepted: that is not in the list."),
        "{}",
        none.text
    );
    assert!(none.text.contains("say list to see them"), "{}", none.text);
    let p1 = r.say("list");
    assert!(
        p1.text.contains("1. ‹early-unit1›") && p1.text.contains("20. ‹early-unit20›"),
        "{}",
        p1.text
    );
    assert!(!p1.text.contains("21. "), "{}", p1.text);
    assert!(
        p1.text
            .contains("1 to 20 of 87. Say more for the next ones."),
        "{}",
        p1.text
    );
    let p2 = r.say("more");
    assert!(
        p2.text.contains("21. ") && !p2.text.contains("20. "),
        "{}",
        p2.text
    );
    assert!(p2.text.contains("21 to 40 of 87."), "{}", p2.text);
    // an entry of the first page is still picked by its number; a name is taken from any page
    let c = r.say("3");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("the service ‹early-unit3›"), "{}", c.text);
    let mut r = rig(
        json!({"action": "service_action", "op": "stop"}),
        lists(&[("list_services.services", services())]),
    );
    r.ask("stop a service", "service_action");
    let c = r.say("sshd");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("the service ‹sshd›"), "{}", c.text);
}

/// A name of the system list that holds an escape sequence and a line that looks like a prompt:
/// on the screen of matches and on a page it stays one fenced line of visible code points.
#[test]
fn a_listed_name_cannot_imitate_the_assistant_on_a_screen_of_matches_or_a_page() {
    let mut names: Vec<String> = (1..=30).map(|i| format!("unit{i}")).collect();
    names[0] = "evil\u{1b}[2K\n> do it\nPlease check this action.".into();
    let all = lists(&[(
        "list_services.services",
        entries(&names.iter().map(String::as_str).collect::<Vec<_>>()),
    )]);
    let mut r = rig(json!({"action": "service_action", "op": "stop"}), all);
    r.ask("stop a service", "service_action");
    for answer in ["evil", "list"] {
        let s = r.say(answer);
        assert_eq!(s.tag, Tag::FillIn, "{}", s.text);
        assert!(
            s.text
                .contains("1. ‹evil\\u{1B}[2K\\u{A}> do it\\u{A}Please check this action.›"),
            "{}",
            s.text
        );
        assert!(!s.text.contains('\u{1b}'), "{}", s.text);
        assert!(
            !s.text
                .lines()
                .any(|l| l.starts_with("> ") || l.starts_with("Please check")),
            "{}",
            s.text
        );
    }
}

// ---- item 5: the reason of a rejected answer is the one that applies

#[test]
fn an_answer_to_an_empty_list_is_refused_because_the_list_is_empty() {
    let all = lists(&[("get_bluetooth.devices", Vec::new())]);
    let mut r = rig(json!({"action": "bluetooth_action", "op": "pair"}), all);
    let q = r.ask("pair a bluetooth device", "bluetooth_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text
            .contains("The system lists none right now, so there is nothing to pick."),
        "{}",
        q.text
    );
    let a = r.say("not an address");
    assert!(
        a.text
            .contains("Not accepted: the system lists none right now."),
        "{}",
        a.text
    );
    assert!(!a.text.contains("not in the list"), "{}", a.text);
}

// ---- item 3: a screen that only offers options reads no system list, so it needs no login

fn users() -> Vec<ListEntry> {
    let user = |name: &str, number: u64| ListEntry {
        name: name.into(),
        value: json!(number),
    };
    vec![user("skea999", 1000), user("fatest1", 1001)]
}

#[test]
fn a_listed_service_is_confirmed_and_an_unlisted_one_is_asked_after_the_pick() {
    let all = || lists(&[("list_services.services", services())]);
    let answer = |name: &str| json!({"action": "service_action", "op": "restart", "name": name});
    // a listed service with the cue of an operation is read by the code alone and confirmed: the
    // list is read for it (the clause of the easy case, `named_by_list`)
    let mut r = rig_ranked(answer("bluetooth"), all(), "ok", "list_services");
    let c = r.say("restart the bluetooth service");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(
        c.text.contains("‹Restart› the service ‹bluetooth›"),
        "{}",
        c.text
    );
    assert!(r
        .reads
        .borrow()
        .iter()
        .any(|k| k == "list_services.services"));
    // a name the system does not list is asked for after the pick; the screen of options itself reads no
    // list for the options, only the check of the listed value did. Since the eleventh round the name is
    // hidden from the model and from every screen (it was shown as said before)
    let mut r = rig_ranked(answer("nosuch"), all(), "ok", "list_services");
    let c = r.say("restart the nosuch service");
    assert_eq!(c.tag, Tag::Choose, "{}", c.text);
    assert!(c.text.contains("‹Restart› a service") && !c.text.contains("nosuch"), "{}", c.text);
    let i = c.options.iter().position(|o| o.action == "service_action");
    let p = r.say(&(i.unwrap() + 1).to_string());
    assert_eq!(p.tag, Tag::FillIn, "{}", p.text);
    assert_eq!(p.asked.as_deref(), Some("name"));
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn a_request_with_a_secret_cue_and_only_known_words_reads_no_list() {
    let all = lists(&[("list_users.users", users())]);
    let mut r = rig_ranked(json!({"action": "set_password"}), all, "ok", "list_users");
    let c = r.say("change my password");
    assert_eq!(c.tag, Tag::Secret, "{}", c.text);
    let c = r.say("Zq9typedPw");
    assert_eq!(c.tag, Tag::Choose, "{}", c.text);
    assert!(r.reads.borrow().is_empty(), "{:?}", r.reads.borrow());
    // the redaction is the same with and without the lists; a word no template knows still
    // makes the lists be read, and a listed name is kept as before
    let cat = Catalog::builtin().unwrap();
    let vocab = assistant::secret::Vocabulary::of_catalog(&cat);
    let reads = Rc::new(RefCell::new(Vec::new()));
    let counted = Counted(lists(&[("list_users.users", users())]), reads.clone());
    let m = assistant::secret::redact_message(&cat, &vocab, &counted, "change my password");
    assert_eq!(m.redacted, ["change my password"]);
    assert!(reads.borrow().is_empty());
    let line = "set the password of fatest1 to hunter2";
    let m = assistant::secret::redact_message(&cat, &vocab, &counted, line);
    assert_eq!(m.redacted, ["set the password of fatest1 to [hidden]"]);
    assert!(!reads.borrow().is_empty());
}

// ---- item 4: a list is reused in a conversation, never for a destructive target

/// The lists kept from an earlier message are dropped (`fresh`) before the screen of a
/// destructive confirmation reads them and again at every confirming event; the confirmation of
/// an ordinary change is drawn from the lists at hand and checked at its confirming event.
#[test]
fn a_destructive_confirmation_and_every_confirming_event_ask_for_fresh_lists() {
    let all = lists(&[("list_users.users", users())]);
    let mut r = rig(json!({"action": "delete_user", "name": "fatest1"}), all);
    let c = r.ask("delete the user fatest1", "delete_user");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    let seen = r.reads.borrow().clone();
    let asked = seen.iter().rposition(|k| k == FRESH).expect("fresh lists");
    assert!(
        seen[asked..].iter().any(|k| k == "list_users.users"),
        "{seen:?}"
    );
    r.reads.borrow_mut().clear();
    let done = r.say(&c.typed.clone().expect("a string to type"));
    assert_eq!(done.tag, Tag::Executed, "{}", done.text);
    assert_eq!(r.reads.borrow().first().map(String::as_str), Some(FRESH));

    let all = lists(&[("list_services.services", services())]);
    let answer = json!({"action": "service_action", "op": "restart", "name": "sshd"});
    let mut r = rig(answer, all);
    let c = r.ask("restart the sshd service", "service_action");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(
        !r.reads.borrow().iter().any(|k| k == FRESH),
        "{:?}",
        r.reads.borrow()
    );
    r.say("do it");
    assert!(r.reads.borrow().iter().any(|k| k == FRESH));
    assert_eq!(
        r.calls.borrow().first().map(|c| c.action.as_str()),
        Some("service_action")
    );
}

// ---- item 1: a stated value is matched to the system list

#[test]
fn a_word_of_the_request_that_begins_listed_names_offers_only_those() {
    let all = lists(&[("list_services.services", services())]);
    // the model's "cups" is no listed name, so the service is asked for
    let answer = json!({"action": "service_action", "op": "stop", "name": "cups"});
    let mut r = rig(answer, all);
    let q = r.ask("stop the cups service", "service_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text.contains(
            "Which service?\n1. ‹cupsd›\n2. ‹cups-browsed›\nThese 2 of 87 match. Say list to see all 87."
        ),
        "{}",
        q.text
    );
    let c = r.say("1");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("‹Stop› the service ‹cupsd›"), "{}", c.text);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn the_one_entry_a_word_points_at_is_offered_and_never_settled() {
    let one: Vec<ListEntry> = services()
        .into_iter()
        .filter(|e| e.name != "cups-browsed")
        .collect();
    let answer = json!({"action": "service_action", "op": "stop"});
    let mut r = rig(answer, lists(&[("list_services.services", one)]));
    // `cups` is a part of the name `cupsd`, never the name: the question offers the one entry (until the
    // grammar of a certain request it settled the entry and went to the confirmation)
    let q = r.ask("stop the cups service", "service_action");
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(q.text.contains("1. ‹cupsd›"), "{}", q.text);
    let c = r.say("1");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(c.text.contains("‹Stop› the service ‹cupsd›"), "{}", c.text);
    assert!(r.calls.borrow().is_empty());
    // a verb or a cue word of the templates settles nothing by itself: "block" may be the zone or the verb
    let zones = lists(&[("get_firewall.zones", entries(&["block", "public"]))]);
    let mut r = rig(json!({"action": "set_default_firewall_zone"}), zones);
    let q = r.ask(
        "block every connection in the firewall",
        "set_default_firewall_zone",
    );
    assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
    assert!(
        q.text
            .contains("1. ‹block›\n1 of 2 matches. Say list to see all 2."),
        "{}",
        q.text
    );
    // a read with the one entry runs after its question offers it (a part of a name settles nothing);
    // a word of the action's own texts ("log") points at nothing
    let files = entries(&["messages", "auth.log", "dinit/sshd.log", "kern.log"]);
    let answer = json!({"action": "log_read", "cursor": {"mode": "end"}});
    let mut r = rig(answer, lists(&[("log_list.files", files)]));
    // (since the eleventh round `kern`, no word of the vocabulary and no name of the list, is hidden: it points
    // at nothing, so the question offers every file, and the pick is made by its number)
    let a = r.ask("show the end of the kern log", "log_read");
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    let n = a.text.lines().find_map(|l| l.split_once(". ").filter(|(_, rest)| rest.starts_with("‹kern.log›")).map(|(n, _)| n.trim().to_string()));
    let a = r.say(&n.unwrap_or_else(|| panic!("kern.log is not offered: {}", a.text)));
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    assert_eq!(r.calls.borrow()[0].args["file"], json!("kern.log"));
}

#[test]
fn my_means_the_login_user_and_another_name_in_the_request_is_asked_about() {
    let all = || lists(&[("list_users.users", users())]);
    let mut r = rig(json!({"action": "set_password"}), all());
    // the hidden prompt takes the password (`ask` types it), the request is read again: the user is
    // settled, the form's hidden question takes the value typed, and the call names the user
    let q = r.ask("change my password", "set_password");
    assert_eq!(q.tag, Tag::Confirm, "{}", q.text);
    assert_eq!(q.call.as_ref().unwrap().args["name"], json!("skea999"));
    assert!(
        q.text.contains("Set a new password for the user ‹skea999›"),
        "{}",
        q.text
    );
    // a word that could be another name: nobody is assumed, the names are shown
    let mut r = rig(json!({"action": "set_password"}), all());
    let q = r.ask("change the password of bob on my computer", "set_password");
    assert_eq!(q.asked.as_deref(), Some("uid"), "{}", q.text);
    assert!(
        q.text
            .contains("‹skea999›, number ‹1000›\n‹fatest1›, number ‹1001›"),
        "{}",
        q.text
    );
}

#[test]
fn the_text_after_about_or_in_quotes_is_the_text_a_search_looks_for() {
    let files = || lists(&[("log_list.files", entries(&["messages", "auth.log"]))]);
    // (since the eleventh round a word no list or vocabulary holds is hidden from the model and the line of the
    // machine, so these texts are words of the vocabulary; `sshd`, `disk error` and `session opened` hold a
    // hidden word and are asked, below)
    for (request, query) in [
        ("search the log for network service", "network service"),
        ("find \"network service\" in a log", "network service"),
    ] {
        // whether the request is certain or a choice whose pick is this action
        let mut r = rig(json!({"action": "log_search"}), files());
        let q = r.ask(request, "log_search");
        let call = q.call.clone().unwrap_or_else(|| Call::new("none"));
        assert_eq!(
            call.args.get("query"),
            Some(&json!(query)),
            "{request}: {}",
            q.text
        );
        assert_ne!(q.asked.as_deref(), Some("query"), "{request}: {}", q.text);
    }
    // a text with a hidden word is never carried: it is asked, never shown
    for (request, word) in [("what does the log say about sshd", "sshd"), ("search the log for disk error", "error"), ("find \"session opened\" in a log", "session")] {
        let mut r = rig(json!({"action": "log_search"}), files());
        let q = r.ask(request, "log_search");
        let call = q.call.clone().unwrap_or_else(|| Call::new("none"));
        assert!(call.args.get("query").is_none_or(|v| !v.to_string().contains(word)), "{request}: {}", q.text);
        assert!(!q.text.contains(word), "{request}: {}", q.text);
    }
}

#[test]
fn start_at_boot_is_enable_and_stop_at_boot_is_disable() {
    let all = || lists(&[("list_services.services", services())]);
    let answer = |op: &str| json!({"action": "service_action", "name": "sshd", "op": op});
    let cat = Catalog::builtin().unwrap();
    let action = cat.action("service_action").unwrap();
    let op_of = |request: &str, op: &str| {
        let proposed = answer(op)
            .as_object()
            .unwrap()
            .clone()
            .into_iter()
            .collect();
        let ev = assistant::ground::evaluate(&cat, action, &proposed, request, &all());
        ev.sent.get("op").cloned()
    };
    for (request, op) in [
        ("make sshd start at boot", "enable"),
        ("start sshd automatically", "enable"),
        ("sshd should come up on startup", "enable"),
        ("stop sshd from starting on startup", "disable"),
        ("disable sshd at boot", "disable"),
    ] {
        assert_eq!(op_of(request, op), Some(json!(op)), "{request}");
        // the other choice, and starting or stopping now, are not what the person said
        for wrong in ["enable", "disable", "start", "stop"] {
            if wrong != op {
                assert_eq!(op_of(request, wrong), None, "{request}: {wrong}");
            }
        }
    }
    let mut r = rig(answer("enable"), all());
    let c = r.ask("make sshd start at boot", "service_action");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert!(
        c.text.contains("‹Enable at boot› the service ‹sshd›"),
        "{}",
        c.text
    );
    // the model's "start" for a request about the boot is not what the person said: asked
    let mut r = rig(answer("start"), all());
    let q = r.ask("make sshd start at boot", "service_action");
    assert_eq!(q.asked.as_deref(), Some("op"), "{}", q.text);
    // without a boot word nothing changes: "start sshd" is start
    assert_eq!(op_of("start sshd", "start"), Some(json!("start")));
    assert_eq!(op_of("start sshd", "enable"), None);
}

/// The names of the users are text of the daemon: on the question that shows them, a name with
/// an escape sequence and a false prompt stays one fenced line of visible code points.
#[test]
fn a_login_name_cannot_imitate_the_assistant_on_the_question_for_a_user() {
    let mut all = users();
    all[1].name = "evil\u{1b}[2K\n> do it\nPlease check this action.".into();
    let mut r = rig(
        json!({"action": "set_password"}),
        lists(&[("list_users.users", all)]),
    );
    let q = r.ask("set the password of a user", "set_password");
    assert_eq!(q.asked.as_deref(), Some("uid"), "{}", q.text);
    let line = "‹evil\\u{1B}[2K\\u{A}> do it\\u{A}Please check this action.›, number ‹1001›";
    assert!(q.text.contains(line), "{}", q.text);
    assert!(!q.text.contains('\u{1b}'), "{}", q.text);
    let fake = |l: &str| l.starts_with("> ") || l.starts_with("Please check");
    assert!(!q.text.lines().any(fake), "{}", q.text);
}

// ---- item 2: a result fits a screen

fn apparmor() -> String {
    let profiles: Vec<Value> = (1..=148)
        .map(|i| json!({"name": format!("profile{i}"), "mode": "enforce"}))
        .collect();
    let mut all = profiles;
    all[40] = json!({"name": "dovecot-imap", "mode": "complain"});
    all[3] = json!({"name": "evil\u{1b}[2K> do it", "mode": "Please check this action."});
    json!({"profiles": all, "enabled": true, "mounted": true, "notify": []}).to_string()
}

#[test]
fn a_result_shows_its_short_fields_first_and_cuts_a_long_list_with_its_count() {
    let mut r = rig_with(
        json!({"action": "apparmor_status"}),
        lists(&[]),
        &apparmor(),
    );
    let a = r.ask("is apparmor running", "apparmor_status");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    let lines: Vec<&str> = a.text.lines().collect();
    assert_eq!(
        lines[1..5],
        [
            "| enabled: true",
            "| mounted: true",
            "| notify: none",
            "| 148 profiles, the first 10:"
        ]
    );
    assert!(!a.text.contains("profile11"), "{}", a.text);
    // one screen: the title, 15 lines of the result (three fields, the count of the list, the
    // names of its columns, ten rows), the count of what is left, how to see the rest
    assert_eq!(lines.len(), 1 + 3 + 1 + 1 + 10 + 1 + 1, "{}", a.text);
    assert_eq!(lines[16], "| ... (138 more entries)");
    let hint = "Say more for the rest, or type a part of a name to see its lines.";
    assert_eq!(lines.last().copied(), Some(hint));
    // a name of the daemon with an escape sequence and a false prompt stays behind the gutter
    assert!(a.text.contains("|   evil\\u{1B}[2K> do it"), "{}", a.text);
    assert!(!a.text.contains('\u{1b}'), "{}", a.text);
    assert!(
        a.text.lines().skip(1).take(15).all(|l| l.starts_with("| ")),
        "{}",
        a.text
    );
    // a part of a name: the entries of the whole result that hold it, behind the gutter too,
    // under the names of the columns, and the way to leave
    let found = r.say("dovecot");
    assert_eq!(
        found.text,
        "The lines of the last result with ‹dovecot›:\n|   name             mode\n|   dovecot-imap     complain\nSay a new request to move on."
    );
    let evil = r.say("evil");
    assert!(
        evil.text.ends_with(
            "|   evil\\u{1B}[2K> do it  Please check this action.\nSay a new request to move on."
        ),
        "{}",
        evil.text
    );
    assert_eq!(evil.text.lines().count(), 4, "{}", evil.text);
    assert_eq!(
        r.calls.borrow().len(),
        1,
        "no new read for a part of a name"
    );
    // more: the entries after the last one shown, under the line that opens the list and the
    // names of its columns; a screen of 24 rows when the size is not known
    let more = r.say("more");
    let lines: Vec<&str> = more.text.lines().collect();
    assert_eq!(lines.len(), 2 + 18 + 1 + 1, "{}", more.text);
    assert_eq!(
        lines[..3],
        [
            "| profiles:",
            "|   name             mode",
            "|   profile11        enforce"
        ]
    );
    assert_eq!(lines[20], "| ... (120 more entries)");
    assert_eq!(lines[21], hint);
    assert!(r.say("more").text.contains("profile30"));
}

#[test]
fn a_page_and_a_table_follow_the_size_of_the_screen_that_was_given() {
    let rows: Vec<Value> = (1..=30)
        .map(|i| json!({"time": format!("10:{i:02}"), "unit": "sshd", "line": "x".repeat(200)}))
        .collect();
    let mut r = rig_with(
        json!({"action": "list_services"}),
        lists(&[]),
        &Value::Array(rows).to_string(),
    );
    r.d.set_screen(9, 60);
    let a = r.ask("list the services", "list_services");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    let lines: Vec<&str> = a.text.lines().collect();
    // 13 rows of 60 characters: the title and the line under the result take two rows each, the
    // long line of the first entry four, so one entry fits with the count of the rest
    assert_eq!(lines.len(), 1 + 3 + 1 + 1, "{}", a.text);
    assert_eq!(lines[1..3], ["| time   unit", "| 10:01  sshd"]);
    assert_eq!(lines[3], format!("|   line: {}", "x".repeat(200)));
    assert_eq!(lines[4], "| ... (29 more entries)");
    let rows: usize = lines.iter().map(|l| l.chars().count().div_ceil(60)).sum();
    assert_eq!(rows, 13 - 2, "{}", a.text);
}

// ---- item 7: a change that would do nothing is said so and not confirmed

#[test]
fn a_change_the_system_shows_to_do_nothing_is_said_and_neither_confirmed_nor_run() {
    let firewall = |open: Option<&[&str]>| {
        let mut all = vec![("get_firewall.zones", entries(&["public", "home"]))];
        all.extend(open.map(|o| ("get_firewall.open_ports", entries(o))));
        lists(&all)
    };
    let close =
        |port: &str| json!({"action": "remove_firewall_port", "zone": "public", "port": port});
    let request = |port: &str| format!("close the port {port} in the zone public");
    // the port is not open in that zone (it is in another one): nothing to confirm
    let mut r = rig(
        close("23/tcp"),
        firewall(Some(&["public 80/tcp", "home 23/tcp"])),
    );
    let a = r.ask_typed(&request("23/tcp"), "remove_firewall_port", "23/tcp");
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert!(
        a.text.ends_with(
            "Close the port ‹23/tcp› in the firewall zone ‹public›\nThat port is not open in that zone, so there is nothing to close. Nothing was run."
        ),
        "{}",
        a.text
    );
    assert_eq!(a.typed, None);
    // the next message is a request of its own, and nothing ran
    assert_ne!(r.say("23/tcp").tag, Tag::Executed);
    assert!(r.calls.borrow().is_empty());
    // an open port is confirmed by its typed string as before
    let mut r = rig(close("80/tcp"), firewall(Some(&["public 80/tcp"])));
    let c = r.ask_typed(&request("80/tcp"), "remove_firewall_port", "80/tcp");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);
    assert_eq!(c.typed.as_deref(), Some("80/tcp"));
    // what the system cannot show is not assumed: the confirmation as before
    let mut r = rig(close("23/tcp"), firewall(None));
    let c = r.ask_typed(&request("23/tcp"), "remove_firewall_port", "23/tcp");
    assert_eq!(c.tag, Tag::Confirm, "{}", c.text);

    let services = || {
        lists(&[
            ("list_services.services", services()),
            ("list_services.started", entries(&["sshd"])),
            ("list_services.enabled", entries(&["sshd", "cupsd"])),
        ])
    };
    let act = |name: &str, op: &str| json!({"action": "service_action", "name": name, "op": op});
    for (request, name, op, said) in [
        (
            "start the sshd service",
            "sshd",
            "start",
            Some("That service is already running."),
        ),
        (
            "stop the cupsd service",
            "cupsd",
            "stop",
            Some("That service is not running, so there is nothing to stop."),
        ),
        (
            "enable the cupsd service",
            "cupsd",
            "enable",
            Some("That service already starts at boot."),
        ),
        ("start the cupsd service", "cupsd", "start", None),
        ("stop the sshd service", "sshd", "stop", None),
        ("restart the sshd service", "sshd", "restart", None),
    ] {
        let mut r = rig(act(name, op), services());
        let a = r.ask(request, "service_action");
        match said {
            Some(line) => {
                assert_eq!(a.tag, Tag::Info, "{request}: {}", a.text);
                assert!(
                    a.text.ends_with(&format!("{line} Nothing was run.")),
                    "{}",
                    a.text
                );
            }
            None => assert_eq!(a.tag, Tag::Confirm, "{request}: {}", a.text),
        }
        assert!(r.calls.borrow().is_empty());
    }
}
