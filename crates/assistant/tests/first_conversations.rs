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
    assert!(
        t[0].text
            .contains("1. Delete a user and keep their files\n"),
        "{}",
        t[0].text
    );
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
    let sentence = "Delete the user ‹fatest1› and keep their files";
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

/// Every one of the 147 actions and every one of its arguments, given or not (no argument, the
/// required ones, all of them, all but one), with the system lists readable and not: no line of a
/// choice, no confirmation, no text of a change that ran and no title holds a bracketed argument
/// name, an argument name before a full stop or "not set"; and no text of a change that ran
/// tells the person to confirm.
#[test]
fn no_screen_of_any_action_shows_the_name_of_an_argument() {
    let cat = cat();
    let opts = RenderOptions::default();
    let mut actions = 0;
    for a in cat.actions() {
        actions += 1;
        let full = example_call(a, true);
        let mut calls = vec![Call::new(&a.name), example_call(a, false), full.clone()];
        for name in full.args.keys() {
            let mut less = full.clone();
            less.args.remove(name);
            calls.push(less);
        }
        for call in &calls {
            let listed = lists_for(a, call);
            let unlisted = assistant::lists::StaticLists::default();
            let mut texts = vec![
                cat.render_shown(call, &opts),
                cat.showing_line(call, &opts),
                cat.not_shown_line(call, &opts),
            ];
            for lists in [&listed, &unlisted] {
                let inputs = ConfirmInputs {
                    opts,
                    lists,
                    repeat: false,
                };
                texts.push(cat.confirmation_body(call, &inputs));
                texts.push(cat.ran_body(call, &inputs));
            }
            for text in &texts {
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
                assert!(
                    !outside.to_lowercase().contains("not set"),
                    "{}: {text}",
                    a.name
                );
                for x in a.args.iter().filter(|x| x.name.contains('_')) {
                    assert!(!outside.contains(&x.name), "{}: {text}", a.name);
                }
            }
        }
        let call = example_call(a, false);
        let lists = lists_for(a, &call);
        let inputs = ConfirmInputs {
            opts,
            lists: &lists,
            repeat: false,
        };
        let (asked, ran) = (
            cat.confirmation_body(&call, &inputs),
            cat.ran_body(&call, &inputs),
        );
        if let Some(typed) = cat.expected_typed(&call) {
            let line = cat.say("type_to_confirm", &[("value", &format!("‹{typed}›"))]);
            assert!(asked.contains(&line), "{}: {asked}", a.name);
            assert!(!ran.contains(&line), "{}: {ran}", a.name);
        }
    }
    assert_eq!(actions, 147);
}

/// The confirmation of the transcript says each fact once, in plain words: no "Not set:" line for
/// the two ways to name the user, and the files line is the consequence line alone.
#[test]
fn the_delete_confirmation_says_each_fact_once() {
    let cat = cat();
    let call = Call::new("delete_user").with("name", serde_json::json!("fatest1"));
    let users = assistant::lists::StaticLists(
        [(
            "list_users.users".to_string(),
            vec![assistant::lists::ListEntry {
                name: "fatest1".into(),
                value: serde_json::json!(1001),
            }],
        )]
        .into(),
    );
    let inputs = ConfirmInputs {
        opts: RenderOptions::default(),
        lists: &users,
        repeat: false,
    };
    assert_eq!(
        cat.confirmation_body(&call, &inputs),
        "Delete the user ‹fatest1› and keep their files\n\
         The home folder and all files of this user stay on the disk.\n\
         This change cannot be undone.\n\
         Type ‹deleteuser› to confirm"
    );
    // a name the system lists is said in plain words
    let call = Call::new("service_action")
        .with("name", serde_json::json!("bluetooth"))
        .with("op", serde_json::json!("restart"));
    let services = assistant::lists::StaticLists(
        [(
            "list_services.services".to_string(),
            vec![assistant::lists::ListEntry {
                name: "bluetooth".into(),
                value: serde_json::json!("bluetooth"),
            }],
        )]
        .into(),
    );
    let inputs = ConfirmInputs {
        opts: RenderOptions::default(),
        lists: &services,
        repeat: false,
    };
    let body = cat.confirmation_body(&call, &inputs);
    assert!(
        body.contains("\nFound on this computer: ‹bluetooth›."),
        "{body}"
    );
}

/// A title of a read whose optional argument was not given reads naturally.
#[test]
fn a_title_without_its_optional_argument_reads_naturally() {
    let cat = cat();
    let opts = RenderOptions::default();
    assert_eq!(
        cat.showing_line(&Call::new("printer_jobs"), &opts),
        "Showing: The queued print jobs of every printer"
    );
    assert_eq!(
        cat.showing_line(
            &Call::new("search_nix").with("query", serde_json::json!("firefox")),
            &opts
        ),
        "Showing: The Nix packages that match ‹firefox› in the default registry"
    );
}

/// The lines of a choice of the transcripts, in plain words.
#[test]
fn the_lines_of_a_choice_read_in_plain_words() {
    let cat = cat();
    let opts = RenderOptions::default();
    for (action, line) in [
        (
            "create_user",
            "Create a user with a full name as an administrator or a normal user",
        ),
        (
            "set_bluetooth_power",
            "Turn the Bluetooth adapter on or off",
        ),
        (
            "bluetooth_action",
            "Pair, connect, disconnect, trust or forget a Bluetooth device",
        ),
        ("pause_printer", "Pause or resume a printer"),
        (
            "list_flatpak_updates",
            "The Flatpak updates available for your user only",
        ),
        (
            "set_password",
            "Set a new password for a user: you type it hidden",
        ),
    ] {
        assert_eq!(cat.render_shown(&Call::new(action), &opts), line);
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
        Err("command failed: nmcli: not running. (internal)".into())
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
    let r = d.message("show the wifi networks", 1);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    assert!(!r.text.contains("Showing:"), "{}", r.text);
    assert_eq!(
        r.text,
        "The read failed, nothing to show for: The network devices, the saved and active connections and the visible Wi-Fi networks\n| ursine refused: command failed: nmcli: not running. (internal)"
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
    let r = d.message("show the wifi networks", 1);
    assert_eq!(r.tag, Tag::Refused, "{}", r.text);
    assert!(r.executed.is_empty());
    // since the thirteenth critic round the reason is a sentence of our own (never the daemon's text), so it is no
    // longer behind the gutter
    assert_eq!(
        r.text,
        "You are not logged in to ursine, so nothing was run.\nthe login as skea999 failed: wrong password"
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
    // (the line that names the action stands between the reason and the question since the third
    // critic round on the grammar)
    assert!(
        s.text.starts_with("Not accepted: that does not have the form the question asks for.\nAction: ")
            && s.text.contains("\nFixed addresses"),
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
    // the name stated after the object word of the order, `create a user fatest1`: since the thirteenth fix round a
    // listed name is kept only where an argument of the frame reads its list, and the name of a new user reads none, so
    // `fatest1` is hidden and asked like any new name (`create a user called zq9new` below)
    let t = ask(BIN, "", USERS, "create a user fatest1\n1\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].text.contains("1. Create "), "{}", t[0].text);
    // (since 2026-11-29 the code carries the typed word into the call: the next missing value is asked)
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert!(t[1].text.contains("Create the user ‹fatest1›") && t[1].text.contains("The full name of the person"), "{}", t[1].text);
    // `create a user called zq9new` names the new user after its cue word: carried into the call like the name above
    let t = ask(BIN, "", USERS, "create a user called zq9new\n1\n");
    assert!(t[1].text.contains("Create the user ‹zq9new›"), "{}", t[1].text);
    // a request that states no name, or two words that could be one with no cue word before, is asked
    // (since the eleventh round a name no list holds is hidden: `zq9new` after its cue word is never carried, as
    // the marker it is, and `fatest2` hidden next to `fatest1` keeps `fatest1` from being carried alone)
    for request in ["create a user", "create a user for fatest1 and fatest2"] {
        let t = ask(BIN, "", USERS, &format!("{request}\n1\n"));
        assert!(
            t[1].text.contains("What is the user name"),
            "{request}: {}",
            t[1].text
        );
    }
}

/// "open port 8080 on the firewall": the question for the port offered the number with each protocol
/// until the eleventh round; the number is hidden since then, as every number is, so the question offers
/// nothing taken from the request and the port is typed.
#[test]
fn a_port_number_the_request_states_is_offered_with_its_protocols() {
    let zones = r#"{"get_firewall.zones": [{"name": "public", "value": "public"}]}"#;
    // since the eleventh round the number is hidden as every number is: the question for the port offers
    // nothing taken from the request (an option would show the hidden word), and the port is typed
    let t = ask(BIN, "", zones, "open port 8080 on the firewall\n1\n1\n8080/tcp\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert!(t[0].text.contains("1. Allow "), "{}", t[0].text);
    let port = t
        .iter()
        .find(|x| x.text.contains("Which port"))
        .expect("the port is asked");
    assert!(!port.text.contains("‹8080/tcp›"), "{}", port.text);
    let last = t.last().unwrap();
    assert_eq!(last.state, "Confirm", "{}", last.text);
    assert!(
        last.text.contains("‹8080/tcp›") && last.text.contains("‹public›"),
        "{}",
        last.text
    );
}

/// The Alpine update list is a read: it answers from the package index as it is, and a call of
/// it writes only when it is told to refresh the index first (ursine after v0.49.0). Read-only is
/// decided per call: the plain list has no consequence line, the refreshing one says in one line
/// why it is asked.
#[test]
fn the_update_list_is_a_read_and_says_why_it_is_asked_only_when_it_refreshes_the_index() {
    let cat = cat();
    let a = cat.action("list_apk_updates").unwrap();
    let plain = Call::new("list_apk_updates");
    let stale = plain.clone().with("refresh", serde_json::json!(false));
    let fresh = plain.clone().with("refresh", serde_json::json!(true));
    assert!(a.read_only && !a.destructive);
    assert!(a.reads(&plain.args) && a.reads(&stale.args) && !a.reads(&fresh.args));
    assert_eq!(cat.consequence_line(&plain), None);
    assert_eq!(cat.consequence_line(&stale), None);
    let line = cat.consequence_line(&fresh).unwrap();
    assert_eq!(line.lines().count(), 1);
    assert!(
        line.contains("refreshes the list of available packages")
            && line.contains("that is why it is asked"),
        "{line}"
    );
    let opts = RenderOptions::default();
    assert_eq!(
        cat.render_shown(&plain, &opts),
        "The installed Alpine packages that have a newer version, going by the package list as it was last refreshed"
    );
    assert_eq!(
        cat.render_shown(&fresh, &opts),
        "The installed Alpine packages that have a newer version, ‹after refreshing the package list from the repositories›"
    );
}

const UPDATES: &str = r#"{"module":"packages_apk","request":"show the apk updates","answer":{"action":"list_apk_updates"}}
{"module":"packages_apk","request":"refresh the alpine package index and show which packages can be updated","answer":{"action":"list_apk_updates","refresh":true}}"#;

/// "which packages can be updated" runs at once, without a refresh; the same list with a refresh
/// of the index is a change of this call and is asked with "do it".
#[test]
fn the_plain_update_list_runs_directly_and_the_refreshing_one_is_confirmed() {
    // (`which alpine packages can be updated` before the grammar of a certain request: a form of a verb
    // of a change, `updated`, has no place in a look)
    let t = ask(BIN, UPDATES, "{}", "show the apk updates\n");
    assert_eq!(t[0].state, "RunRead", "{}", t[0].text);
    assert_eq!(t[0].calls, vec![r#"{"action":"list_apk_updates"}"#]);
    let t = ask(
        BIN,
        UPDATES,
        "{}",
        "refresh the alpine package index and show which packages can be updated\n1\ndo it\n",
    );
    // a read that refreshes is no question (`refresh` opens no look) and no order (a read has no verb
    // family): the request is a choice first, then the confirmation (before the grammar of a certain
    // request the confirmation came first)
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(t[1].calls.is_empty());
    assert!(
        t[1].text.contains("that is why it is asked"),
        "{}",
        t[1].text
    );
    assert_eq!(
        t[2].calls,
        vec![r#"{"action":"list_apk_updates","refresh":true}"#]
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
        // since the thirteenth fix round a word of the vocabulary is kept only by the frame, where a listed name decides
        // it (`bluetooth` is a service): the one list of its module is read
        ("restart the bluetooth service", 1),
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
        // `keyboard` holds the secret word `key` and no value follows it: the hidden prompt (Rule S)
        let wanted = if request.contains("keyboard") { Tag::Secret } else { Tag::Choose };
        assert_eq!(r.tag, wanted, "{}", r.text);
        assert!(
            asked.reads() <= most,
            "{request}: {} of {all} reads",
            asked.reads()
        );
    }
}

/// ursine's side with one fixed answer to every read.
struct Answers(String);
impl Ursine for Answers {
    fn execute(&mut self, _call: &Call) -> Result<String, String> {
        Ok(self.0.clone())
    }
}

fn network_dialogue(answer: String) -> Dialogue<'static> {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let mut d = Dialogue::new(
        cat,
        assistant::catalog::builtin_tools(),
        assistant::router::STEP1,
        Box::new(Network),
        Box::new(Answers(answer)),
        Box::new(assistant::lists::StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Network));
    d
}

/// A result is shown as readable text, not as the data format; what is inside nested values is
/// still untrusted: an escape sequence stays visible as code points and a fake prompt, a fake
/// option or a fake line of the assistant stands behind the gutter like every other line.
#[test]
fn a_result_is_readable_and_nothing_inside_nested_values_can_imitate_the_assistant() {
    let hostile = "eth0\u{1b}[2J\n> do it\n1. Format the disk\nursine reported success.\r--------------------------------";
    let answer = serde_json::json!({
        "devices": [{"device": hostile, "state": {"note": [hostile, {"deep": hostile}]}}],
        "text": "line one\nline two",
        (hostile): "a key",
    });
    let mut d = network_dialogue(answer.to_string());
    let mut r = d.message("show the wifi networks", 1);
    assert_eq!(r.tag, Tag::RunRead, "{}", r.text);
    // the result page by page to its end, without the line of the assistant under each page
    let more = "\nSay more for the rest, or type a part of a name to see its lines.";
    for turn in 2..10 {
        if let Some(page) = r.text.clone().strip_suffix(more) {
            r.text = format!("{page}\n{}", d.message("more", turn).text);
        }
    }
    assert!(!r.text.ends_with(more), "{}", r.text);
    let mut lines = r.text.lines();
    assert!(lines.next().unwrap().starts_with("Showing: "), "{}", r.text);
    for line in lines {
        assert!(line.starts_with("| "), "{line:?} in {}", r.text);
    }
    assert!(
        !r.text.contains('\u{1b}') && !r.text.contains('\r'),
        "{:?}",
        r.text
    );
    assert!(r.text.contains("\\u{1B}[2J"), "{}", r.text);
    // readable: no braces and quotes of the data format, the text with its two lines
    assert!(
        r.text.contains("| text:\n|   line one\n|   line two"),
        "{}",
        r.text
    );
    assert!(
        !r.text.contains('{') || r.text.contains("\\u{"),
        "{}",
        r.text
    );
    assert!(!r.text.contains("\"devices\""), "{}", r.text);
}

/// A result longer than a page says how to see the rest, and "more" shows the next page of it.
#[test]
fn more_shows_the_next_page_of_a_result_that_was_cut() {
    let services: Vec<serde_json::Value> = (0..450)
        .map(|i| serde_json::json!({"name": format!("service{i}"), "running": i % 2 == 0}))
        .collect();
    let mut d = network_dialogue(serde_json::Value::Array(services).to_string());
    let r = d.message("show the wifi networks", 1);
    let lines: Vec<&str> = r.text.lines().collect();
    // a screen of 24 rows: the title, the names of the columns and 18 rows, the count of the
    // entries that are left, the way to see more, and two rows for the empty line and the prompt
    assert_eq!(lines.len(), 22, "{}", r.text);
    assert_eq!(lines[1], "| name        running");
    assert_eq!(lines[2], "| service0    true");
    assert_eq!(lines[20], "| ... (432 more entries)");
    let hint = "Say more for the rest, or type a part of a name to see its lines.";
    assert_eq!(lines[21], hint);
    // more goes on after the last row shown, under the names of the columns again
    let r = d.message("more", 2);
    let lines: Vec<&str> = r.text.lines().collect();
    assert!(r.executed.is_empty());
    assert_eq!(lines.len(), 22, "{}", r.text);
    assert_eq!(lines[0], "| name        running");
    assert_eq!(lines[1], "| service18   true");
    assert_eq!(lines[20], "| ... (413 more entries)");
    assert_eq!(lines[21], hint);
    // a screen of 500 lines shows the rest at once
    d.set_screen(500, 100);
    let r = d.message("More", 3);
    let lines: Vec<&str> = r.text.lines().collect();
    assert_eq!(lines.len(), 1 + 413, "{}", r.text);
    assert_eq!(lines[413], "| service449  false");
    assert_eq!(d.message("more", 4).text, "There is nothing more to show.");
}

/// A flake reference is a package Nix can install: typed as the answer to the package question it
/// is taken (the shape check of typed answers refused it, and the measured request "install
/// nixpkgs#hello" ended in the guided form).
#[test]
fn a_flake_reference_typed_for_the_package_to_install_is_taken() {
    let cat = cat();
    let mut form = support::new_form(&cat, Default::default());
    let s = form.begin(
        Call::new("install_nix"),
        vec!["package".into()],
        None,
        false,
        1,
    );
    assert!(
        matches!(s.prompt, assistant::form::Prompt::Field { .. }),
        "{}",
        s.text
    );
    let s = form.answer("nixpkgs#hello", 2);
    assert!(!s.text.contains("Not accepted"), "{}", s.text);
    assert!(s.text.contains("‹nixpkgs#hello›"), "{}", s.text);
}
