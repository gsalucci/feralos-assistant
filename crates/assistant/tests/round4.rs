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
        if a.tag == Tag::Secret && !request.contains("skea999") {
            // the hidden prompt for a secret the request names and does not give (Rule S): a value, then
            // the request is read again; a value no question of the request takes is dropped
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
    // the message names the password and gives none: the hidden prompt names the user (Rule S)
    let q = r.ask("set the password of skea999", "set_password");
    assert_eq!(q.tag, Tag::Secret, "{}", q.text);
    let asks = "Type the password for ‹skea999›; it will not be shown.";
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
        "ursine has no action for that. Say help to see what it can do, or guided form to pick an action yourself."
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
            .ends_with("\nThe theme is not ready yet: no wallpaper has been set. ursine cannot set a wallpaper yet; the desktop's own settings can.\nSay more to see what ursine answered."),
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
            "\nSay back to answer the question before again.\nTo give a word like stop or back as the text, type it in quotes.\nSay cancel to stop"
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

// ---- item 9: a name the request says whole is offered before the entries a part of it points at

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
        // the redacted line says `ssh keygen`, which is not the name as typed: the name is offered as the
        // one entry, never settled (until the grammar of a certain request it went to the confirmation)
        let q = r.ask("make ssh-keygen start at boot", "service_action");
        // since the ninth round the line is no longer redacted (`keygen` is inside a listed name said in
        // full), so the listed name is grounded as typed after the pick of the action, the model's or carried from the request
        let c = if proposed != "ssh" {
            q
        } else {
            assert_eq!(q.tag, Tag::FillIn, "{proposed:?}: {}", q.text);
            assert!(q.text.contains("1. ‹ssh-keygen›\n1 of 3"), "{proposed:?}: {}", q.text);
            r.say("1")
        };
        // since the ninth round a secret word inside a name of the system's own lists said in full
        // (`keygen` in the service `ssh-keygen`) is no secret word: `start at boot` is read, and says
        // the operation (in the seventh and eighth rounds it was hidden and asked)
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
    // (since the eleventh round the number is hidden as every number is: the port is asked first, with no
    // option taken from the request, and the port typed there is checked against the open ports)
    let a = r.ask("block port 23", "remove_firewall_port");
    assert_eq!(a.asked.as_deref(), Some("port"), "{}", a.text);
    let a = r.say("23/tcp");
    assert_eq!(a.tag, Tag::Info, "{}", a.text);
    assert_eq!(
        a.text,
        "Close the port ‹23/tcp› in the firewall zone ‹public›\nThat port is not open in that zone, so there is nothing to close. Nothing was run."
    );
    // open with one protocol: the protocol is asked, tcp first, and the confirmation shows the
    // zone that was taken
    let mut r = rig(
        json!({"action": "remove_firewall_port"}),
        firewall(&["public 22/tcp"]),
    );
    let q = r.ask("block port 22", "remove_firewall_port");
    assert_eq!(q.asked.as_deref(), Some("port"), "{}", q.text);
    assert!(!q.text.contains("‹22/tcp›"), "an option would show the hidden word: {}", q.text);
    let c = r.say("22/tcp");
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
    let c = r.say("22/tcp");
    assert!(c.text.contains("in the firewall zone ‹home›"), "{}", c.text);
    // no default listed: the zone is asked as before
    let zones = lists(&[("get_firewall.zones", entries(&["block", "home", "public"]))]);
    let mut r = rig(json!({"action": "remove_firewall_port"}), zones);
    let q = r.ask("block port 23", "remove_firewall_port");
    let q = if q.asked.as_deref() == Some("port") { r.say("23/tcp") } else { q };
    assert_eq!(q.asked.as_deref(), Some("zone"), "{}", q.text);
    assert!(r.calls.borrow().is_empty());
}

// ---- items 1 to 3: a page fits the terminal, a table keeps its names, "more" goes on

/// The answer of the fourth round to "is apparmor running": eight fields and 89 profiles.
fn apparmor() -> String {
    let mut profiles: Vec<Value> = [
        "/usr/bin/lxc-copy",
        "/usr/bin/lxc-start",
        "/usr/lib/apache2/mpm-prefork/apache2",
        "/usr/lib/apache2/mpm-prefork/apache2//DEFAULT_URI",
        "/usr/lib/apache2/mpm-prefork/apache2//HANDLING_UNTRUSTED_INPUT",
    ]
    .iter()
    .map(|n| json!({"name": n, "mode": "enforce"}))
    .collect();
    profiles.extend((6..=89).map(|i| json!({"name": format!("profile{i}"), "mode": "enforce"})));
    json!({"enabled": true, "mounted": true, "processes_defined": 16, "processes_enforce": 0,
        "processes_complain": 0, "notifications_configured": true,
        "notifications_autostart": false, "aa_notify_present": true, "profiles": profiles})
    .to_string()
}

/// The rows of a terminal `columns` wide that a reply takes, with the empty line and the prompt
/// that follow it.
fn rows_on_screen(text: &str, columns: usize) -> usize {
    let rows = |l: &str| l.chars().count().max(1).div_ceil(columns);
    text.lines().map(rows).sum::<usize>() + 2
}

/// The dialogue as `assistant chat` sets it for a terminal of this size.
fn on_screen(result: &str, rows: usize, columns: usize) -> Rig {
    let mut r = rig_with(json!({"action": "apparmor_status"}), lists(&[]), result);
    r.d.set_screen(rows - 4, columns);
    r
}

#[test]
fn a_page_fits_the_terminal_with_its_title_and_first_fields_and_the_hint_is_short() {
    for (rows, columns) in [(24, 80), (15, 60), (10, 40), (50, 132)] {
        let mut r = on_screen(&apparmor(), rows, columns);
        let a = r.ask("is apparmor running", "apparmor_status");
        assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
        let used = rows_on_screen(&a.text, columns);
        assert!(used <= rows, "{rows} by {columns}: {used} rows\n{}", a.text);
        // the title and the answer are the first lines of the page
        let lines: Vec<&str> = a.text.lines().collect();
        assert!(
            lines[0].starts_with("Showing: The AppArmor state"),
            "{}",
            a.text
        );
        assert_eq!(
            lines[1..3],
            ["| enabled: true", "| mounted: true"],
            "{}",
            a.text
        );
        // every later page fits too
        for _ in 0..100 {
            let more = r.say("more");
            let used = rows_on_screen(&more.text, columns);
            assert!(
                used <= rows,
                "{rows} by {columns}: {used} rows\n{}",
                more.text
            );
            if more.text == "There is nothing more to show." {
                break;
            }
        }
    }
    // 24 by 80 uses the screen: the eight fields, the list with its count and its first rows
    let mut r = on_screen(&apparmor(), 24, 80);
    let a = r.ask("is apparmor running", "apparmor_status");
    assert_eq!(rows_on_screen(&a.text, 80), 24, "{}", a.text);
    assert!(
        a.text.contains("| 89 profiles, the first 10:"),
        "{}",
        a.text
    );
    let hint = "Say more for the rest, or type a part of a name to see its lines.";
    assert_eq!(a.text.lines().last(), Some(hint));
    // every line the assistant puts under a result is shorter than 80 characters
    let cat = Catalog::builtin().unwrap();
    for key in ["more_lists", "more_hint", "more_raw", "result_lines_leave"] {
        assert!(cat.say(key, &[]).chars().count() < 80, "{key}");
    }
}

#[test]
fn a_narrow_terminal_keeps_the_column_of_names() {
    let mut r = on_screen(&apparmor(), 15, 60);
    let a = r.ask("is apparmor running", "apparmor_status");
    let mut text = a.text.clone();
    for _ in 0..3 {
        text.push_str(&format!("\n{}", r.say("more").text));
    }
    assert!(text.contains("|   name\n"), "{text}");
    assert!(
        text.contains("|   /usr/bin/lxc-copy\n|     mode: enforce"),
        "{text}"
    );
    assert!(!text.contains("|   mode\n"), "{text}");
}

#[test]
fn more_goes_on_after_the_last_line_shown_and_counts_entries() {
    let mut r = on_screen(&apparmor(), 24, 80);
    let a = r.ask("is apparmor running", "apparmor_status");
    // nine rows of the list fit under the eight fields: 80 entries are left
    assert!(a.text.contains("\n| ... (80 more entries)\n"), "{}", a.text);
    let more = r.say("more");
    let lines: Vec<&str> = more.text.lines().collect();
    assert_eq!(lines[0], "| profiles:", "{}", more.text);
    assert!(lines[1].starts_with("|   name"), "{}", more.text);
    assert!(lines[2].starts_with("|   profile10 "), "{}", more.text);
    assert!(!more.text.contains("enabled: true"), "{}", more.text);
    assert_eq!(
        lines[lines.len() - 2],
        "| ... (62 more entries)",
        "{}",
        more.text
    );
    // to the end: every profile is shown once
    let mut all = format!("{}\n{}", a.text, more.text);
    for _ in 0..10 {
        all.push_str(&format!("\n{}", r.say("more").text));
    }
    for i in 6..=89 {
        let row = format!("|   profile{i} ");
        assert_eq!(all.matches(&row).count(), 1, "profile{i}");
    }
    assert!(all.ends_with("There is nothing more to show."), "{all}");
    assert_eq!(r.calls.borrow().len(), 1);
}

// ---- item 4: a list answers the question that was asked

/// The services of the fourth round: boot targets first, as the daemon lists them.
fn services() -> String {
    let service = |name: &str, state: &str, enabled: bool| json!({"name": name, "state": state, "enabled": enabled, "init": "dinit"});
    let mut all = vec![service("system", "started", true)];
    all.extend((1..=40).map(|i| service(&format!("early{i}.target"), "started", false)));
    all.extend((1..=40).map(|i| service(&format!("unit{i}"), "stopped", false)));
    all.push(service("sshd", "started", true));
    all.push(service("cupsd", "failed", true));
    all.push(service("chronyd", "started", true));
    let mut evil = service("evil\u{1b}[2J", "started", false);
    evil["note"] = json!("Showing: x\n> do it");
    all.push(evil);
    all.push(service("ssh-keygen", "started", false));
    all.push(service("cups-browsed", "stopped", false));
    json!({ "services": all }).to_string()
}

fn ask_services(request: &str) -> (Rig, Reply) {
    let mut r = rig_with(json!({"action": "list_services"}), lists(&[]), &services());
    let a = r.ask(request, "list_services");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    (r, a)
}

#[test]
fn the_entries_in_the_state_the_request_asks_for_are_shown_first_with_their_count() {
    let (_, a) = ask_services("what services failed?");
    let lines: Vec<&str> = a.text.lines().collect();
    assert_eq!(lines[1], "| services: 1 of 87 is failed:", "{}", a.text);
    assert!(lines[2].starts_with("|   name "), "{}", a.text);
    assert!(lines[3].starts_with("|   cupsd "), "{}", a.text);
    assert_eq!(lines[4], "| ... (86 more entries)", "{}", a.text);
    // the running ones, the services a person asks about before the boot targets
    let (mut r, a) = ask_services("running services");
    let lines: Vec<&str> = a.text.lines().collect();
    assert_eq!(lines[1], "| services: 45 of 87 are running, the first 10:");
    assert!(lines[3].starts_with("|   system "), "{}", a.text);
    assert!(lines[4].starts_with("|   sshd "), "{}", a.text);
    assert!(
        !a.text.contains("stopped") && !a.text.contains("failed"),
        "{}",
        a.text
    );
    assert!(
        !lines[3..7].iter().any(|l| l.contains(".target")),
        "{}",
        a.text
    );
    // the rest is behind "more": nothing of the result is dropped
    let mut all = a.text.clone();
    for _ in 0..10 {
        all.push_str(&format!("\n{}", r.say("more").text));
    }
    assert!(
        all.contains("|   cupsd ") && all.contains("|   unit40 "),
        "{all}"
    );
    // a state no service is in is said so
    let stopped: String = services().replace("failed", "started");
    let mut r = rig_with(json!({"action": "list_services"}), lists(&[]), &stopped);
    let a = r.ask("what services failed?", "list_services");
    assert_eq!(
        a.text.lines().nth(1),
        Some("| services: none of 87 is failed")
    );
    // no state asked: the list as before, the boot targets last
    let (_, a) = ask_services("services");
    let lines: Vec<&str> = a.text.lines().collect();
    assert_eq!(lines[1], "| 87 services, the first 10:", "{}", a.text);
    assert!(lines[3].starts_with("|   system "), "{}", a.text);
    assert!(lines[4].starts_with("|   unit1 "), "{}", a.text);
    assert!(!a.text.contains(".target"), "{}", a.text);
}

#[test]
fn loop_devices_of_no_size_go_after_the_disks_a_person_asks_about() {
    let disk = |kind: &str, name: &str, size: &str, mountpoint: Value| {
        json!({"name": name, "path": format!("/dev/{name}"), "kind": kind, "size": size,
            "mountpoint": mountpoint})
    };
    let mut disks: Vec<Value> = (0..20)
        .map(|i| disk("loop", &format!("loop{i}"), "0B", Value::Null))
        .collect();
    disks.insert(1, disk("disk", "sda", "31G", json!("/")));
    disks.push(disk("part", "sda1", "512M", json!("/boot")));
    disks.push(disk("loop", "loop20", "4G", Value::Null));
    let result = json!({"format_enabled": false, "disks": disks}).to_string();
    let mut r = rig_with(json!({"action": "list_disks"}), lists(&[]), &result);
    let a = r.ask("show disks", "list_disks");
    let lines: Vec<&str> = a.text.lines().collect();
    assert_eq!(lines[2], "| 23 disks, the first 10:", "{}", a.text);
    // the column of names comes first; a loop device that holds something is no noise
    assert!(lines[3].starts_with("|   name "), "{}", a.text);
    assert!(lines[4].starts_with("|   sda "), "{}", a.text);
    assert!(lines[5].starts_with("|   sda1 "), "{}", a.text);
    assert!(lines[6].starts_with("|   loop20 "), "{}", a.text);
    let mut r = rig_with(json!({"action": "list_disks"}), lists(&[]), &result);
    let a = r.ask("which disks are mounted", "list_disks");
    assert_eq!(
        a.text.lines().nth(2),
        Some("| disks: 2 of 23 are mounted:"),
        "{}",
        a.text
    );
}

/// What the daemon wrote stays behind the gutter and escaped on every screen made here: the
/// entries asked for first, the later pages, and the narrowed screen.
#[test]
fn a_value_of_the_daemon_cannot_imitate_the_assistant_on_any_screen_of_a_result() {
    let (mut r, a) = ask_services("running services");
    let mut screens = vec![a.text.clone()];
    for _ in 0..10 {
        screens.push(r.say("more").text);
    }
    let (mut r, _) = ask_services("running services");
    let narrowed = r.say("evil");
    assert!(
        narrowed.text.contains("|   evil\\u{1B}[2J"),
        "{}",
        narrowed.text
    );
    screens.push(narrowed.text);
    let own = [
        "Showing: ",
        "Say more for the rest",
        "Say more to see the next lines.",
        "There is nothing more to show.",
        "The lines of the last result with ",
        "Say a new request to move on.",
    ];
    for screen in &screens {
        assert!(!screen.contains('\u{1b}'), "{screen}");
        for line in screen.lines() {
            let framed = line.starts_with("| ") || own.iter().any(|o| line.starts_with(o));
            assert!(framed, "{line:?} in\n{screen}");
            assert!(!line.starts_with("> "), "{line:?}");
        }
    }
    let all = screens.join("\n");
    assert!(all.contains("\\u{1B}[2J"), "{all}");
    assert!(all.contains("|       > do it"), "{all}");
}

// ---- item 5: a time reads as a date, a size with its unit

#[test]
fn the_log_files_show_their_size_with_a_unit_and_their_time_as_a_local_date() {
    let files = json!([
        {"path": "ursine/audit.jsonl", "size": 60532, "modified": 1795534827u64},
        {"path": "messages", "size": 57710666, "modified": 1795534826u64},
        {"path": "evil", "size": "\u{1b}[2J> do it", "modified": "> do it", "note": "x\n> do it"}]);
    let mut r = rig_with(
        json!({"action": "log_list"}),
        lists(&[]),
        &files.to_string(),
    );
    r.d.set_zone(3_600);
    let a = r.ask("show the log files", "log_list");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    assert!(
        a.text
            .contains("| ursine/audit.jsonl  59.1 KiB     2026-11-24 16:40"),
        "{}",
        a.text
    );
    assert!(
        a.text
            .contains("| messages            55.0 MiB     2026-11-24 16:40"),
        "{}",
        a.text
    );
    // a marked field that holds no number is text of the daemon like every other
    assert!(!a.text.contains('\u{1b}'), "{}", a.text);
    assert!(
        a.text.lines().skip(1).all(|l| l.starts_with("| ")),
        "{}",
        a.text
    );
    // the place in a file keeps the byte a later question asks for
    let read = json!({"start": 56877137u64, "end": 57084710u64, "size": 57084710u64,
        "has_before": true, "content": "one\ntwo"});
    let lists = lists(&[("log_list.files", entries(&["messages"]))]);
    let answer = json!({"action": "log_read", "file": "messages", "cursor": {"mode": "end"}});
    let mut r = rig_with(answer, lists, &read.to_string());
    let a = r.ask("show the end of the log file messages", "log_read");
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    assert!(
        a.text.contains(
            "| start: byte 56877137 (54.2 MiB)\n| end: byte 57084710 (54.4 MiB)\n| size: 54.4 MiB"
        ),
        "{}",
        a.text
    );
}

// ---- item 7: a typed part of a name narrows the result that offers it

#[test]
fn a_word_that_matches_entries_narrows_the_last_result_and_another_is_a_new_request() {
    // "cups" is a word the templates know: under the list that offers it, it narrows all the same
    let (mut r, a) = ask_services("services");
    assert!(
        a.text
            .ends_with("or type a part of a name to see its lines."),
        "{}",
        a.text
    );
    let n = r.say("cups");
    assert_eq!(n.tag, Tag::Info, "{}", n.text);
    let lines: Vec<&str> = n.text.lines().collect();
    assert_eq!(lines[0], "The lines of the last result with ‹cups›:");
    assert!(lines[1].starts_with("|   name "), "{}", n.text);
    assert!(lines[2].starts_with("|   cupsd "), "{}", n.text);
    assert!(lines[3].starts_with("|   cups-browsed "), "{}", n.text);
    assert_eq!(lines[4], "Say a new request to move on.");
    assert_eq!(lines.len(), 5, "{}", n.text);
    // again, and after a page of "more": the result is still the last thing shown
    assert_eq!(r.say("ssh").text.lines().count(), 5);
    r.say("more");
    assert_eq!(r.say("sshd").text.lines().count(), 4);
    assert_eq!(r.calls.borrow().len(), 1, "no read for a part of a name");
    // a word that matches no entry is a request of its own, and ends the narrowing
    let other = r.say("printers");
    assert_ne!(other.tag, Tag::Info, "{}", other.text);
    assert!(
        !other.text.contains("The lines of the last result"),
        "{}",
        other.text
    );
    r.say("cancel");
    let later = r.say("cups");
    assert!(
        !later.text.contains("The lines of the last result"),
        "{}",
        later.text
    );
}

#[test]
fn a_page_of_the_list_of_a_question_fits_the_terminal_too() {
    let names: Vec<String> = (1..=50).map(|i| format!("dinit/unit{i}.log")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    for (rows, columns) in [(24, 80), (15, 60)] {
        let files = lists(&[("log_list.files", entries(&names))]);
        let mut r = rig_with(json!({"action": "log_search"}), files, "{}");
        r.d.set_screen(rows - 4, columns);
        r.ask("search the logs", "log_search");
        for answer in ["list", "more", "nothing like this", "more"] {
            let page = r.say(answer);
            assert_eq!(page.tag, Tag::FillIn, "{}", page.text);
            let used = rows_on_screen(&page.text, columns);
            assert!(
                used <= rows,
                "{rows} by {columns}: {used} rows\n{}",
                page.text
            );
        }
    }
}

/// The question for a value names its action on a line of its own (`Action: …`), and a long
/// sentence takes several rows on a narrow terminal: the page of the list still fits the screen
/// (the fifth critic round): a folder to restore into long enough to take three rows of forty columns.
#[test]
fn a_question_with_a_long_action_line_fits_a_narrow_terminal() {
    let names: Vec<String> = (1..=40).map(|i| format!("root.202611{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let target = "/mnt/restore/a/folder/with/a/long/name/for/a/narrow/terminal";
    for (rows, columns) in [(24, 60), (24, 40), (15, 60), (15, 40)] {
        let snapshots = lists(&[("list_snapshots.snapshots", entries(&names))]);
        let mut r = rig_with(json!({"action": "restore_snapshot", "target": target}), snapshots, "{}");
        r.d.set_screen(rows - 4, columns);
        let q = r.ask(&format!("restore a snapshot to {target}"), "restore_snapshot");
        assert_eq!(q.tag, Tag::FillIn, "{}", q.text);
        assert!(q.text.contains("Action: Restore a snapshot"), "{}", q.text);
        assert!(q.text.lines().any(|l| l.chars().count() > columns), "the action line wraps at {columns}: {}", q.text);
        for answer in ["list", "more"] {
            let page = r.say(answer);
            assert_eq!(page.tag, Tag::FillIn, "{}", page.text);
            let (used, page) = (rows_on_screen(&page.text, columns), page.text);
            assert!(used <= rows, "{rows} by {columns}: {used} rows\n{page}");
        }
    }
}
