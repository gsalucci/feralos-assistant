//! The secret path of step 3, through the real dialogue: a canary secret is put in requests in every
//! position the plan's rules discuss, then every byte the system emits or stores is searched: what
//! the model and the embedding model were given, every screen, the audit entries and file, the
//! state directory. The canary must be found nowhere. The model stand-in is hostile: it answers
//! with the canary itself wherever an argument could take it.

use std::cell::RefCell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists};
use serde_json::{json, Value};

pub const CANARY: &str = "Zq7canaryKv4";
pub const TYPED: &str = "Tt9typedHj2";

#[derive(Default)]
struct Seen {
    model_inputs: Vec<(String, String)>,
    ranker_inputs: Vec<String>,
    calls: Vec<Call>,
}

struct Spy(Rc<RefCell<Seen>>, String);

impl Proposer for Spy {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        self.0
            .borrow_mut()
            .model_inputs
            .push((module.into(), request.into()));
        let cat = Catalog::builtin().unwrap();
        // the worst answer: every argument that can take text takes the canary
        let answer = match module {
            "network" => json!({"action": "connect_wifi", "ssid": "Cafe", "password": self.1}),
            "crontab" => json!({"action": "crontab_set", "content": self.1}),
            "users" => json!({"action": "set_password", "name": "bob", "new_password": self.1}),
            _ => return Proposal::Nothing,
        };
        Proposal::from_value(&cat, module, &answer)
    }
}

struct SpyRanker(Rc<RefCell<Seen>>);

impl Ranker for SpyRanker {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0.borrow_mut().ranker_inputs.push(request.into());
        Some(vec![
            "connect_wifi".into(),
            "crontab_set".into(),
            "set_password".into(),
        ])
    }
}

struct Socket(Rc<RefCell<Seen>>);

impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().calls.push(call.clone());
        Ok("ok".into())
    }
}

fn lists() -> StaticLists {
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        "list_users.users".to_string(),
        vec![
            ListEntry { name: "bob".into(), value: json!(1001) },
            ListEntry { name: "alice".into(), value: json!(1002) },
            ListEntry { name: "root".into(), value: json!(0) },
        ],
    );
    StaticLists(m)
}

struct Rig {
    d: Dialogue<'static>,
    seen: Rc<RefCell<Seen>>,
    screens: Vec<String>,
    dir: std::path::PathBuf,
}

fn rig(tag: &str, policy: ConfirmPolicy) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let seen = Rc::new(RefCell::new(Seen::default()));
    let dir = std::env::temp_dir().join(format!("assistant-secret-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Spy(seen.clone(), CANARY.into())),
        Box::new(Socket(seen.clone())),
        Box::new(lists()),
        Params {
            confirm: policy,
            ..Params::default()
        },
    )
    .expect("start");
    d.set_ranker(Box::new(SpyRanker(seen.clone())));
    d.set_state_dir(&dir);
    d.set_audit_file(&dir.join("audit.jsonl"));
    Rig {
        d,
        seen,
        screens: Vec::new(),
        dir,
    }
}

impl Rig {
    fn say(&mut self, m: &str, now: u64) -> Reply {
        let shown = self.d.shown_request(m);
        let r = self.d.message(m, now);
        self.screens.push(shown);
        self.screens.push(r.text.clone());
        self.screens
            .push(format!("{:?}", r.call.as_ref().map(|c| (c, 0))));
        self.screens.push(format!("{:?} {:?}", r.options, r.asked));
        r
    }

    /// Every byte emitted or stored except what is sent to ursine's socket on purpose.
    fn everything(&self) -> String {
        let seen = self.seen.borrow();
        let mut all = self.screens.join("\n");
        all.push_str(&format!("{:?}", seen.model_inputs));
        all.push_str(&format!("{:?}", seen.ranker_inputs));
        all.push_str(&format!("{:?}", self.d.audit()));
        for e in std::fs::read_dir(&self.dir).unwrap().flatten() {
            all.push_str(&std::fs::read_to_string(e.path()).unwrap_or_default());
        }
        all
    }
}

/// The positions of the plan: before and after the cue word, on the next line, over several
/// words, in a pasted block, as an argument the model might echo.
fn requests() -> Vec<String> {
    let c = CANARY;
    vec![
        format!("set passwd for bob to {c}"),
        format!("my password is {c}"),
        format!("{c} is my wifi password"),
        format!("{c}\nthat is my wifi password"),
        format!("my wifi password is:\n{c}"),
        format!("my passphrase is:\ncorrect {c}\nbattery staple"),
        format!("my passwords are {c} and swordfish"),
        format!("wifiPassword={c}"),
        format!("apikey {c}"),
        format!("connect to the wifi network Cafe with password {c}"),
        format!("replace my crontab with this text {c} and my password is {c}"),
        format!("Jan 5 10:01 network down\npassword: {c}\ndisable wifi"),
        format!("[error] wifi failed, psk={c}, connect again"),
        format!("p\u{200B}assword is {c}"),
        format!("PASSWORD IS {c}"),
        format!("replace my crontab with this text {c}\nmy secret is x"),
        format!("{c} {c} {c}\nthe passcode"),
    ]
}

#[test]
fn the_canary_is_found_nowhere_in_any_position_under_both_policies() {
    for (pi, policy) in [ConfirmPolicy::DestructiveOnly, ConfirmPolicy::EveryChange]
        .into_iter()
        .enumerate()
    {
        for (i, req) in requests().iter().enumerate() {
            let mut r = rig(&format!("p{pi}-{i}"), policy);
            let a = r.say(req, 1);
            // whatever the state, go on: answer, confirm, pick, so every screen gets drawn
            for (k, ans) in ["1", "do it", "cancel"].into_iter().enumerate() {
                r.say(ans, 2 + k as u64);
            }
            let all = r.everything();
            assert!(
                !all.contains(CANARY),
                "policy {policy:?}, request {req:?} (first state {:?}) leaked the canary:\n{all}",
                a.tag
            );
            let _ = std::fs::remove_dir_all(&r.dir);
        }
    }
}

#[test]
fn the_model_and_the_embedding_model_are_given_the_redacted_request_and_it_is_not_empty_of_intent()
{
    let mut r = rig("redacted", ConfirmPolicy::DestructiveOnly);
    r.say(
        &format!("connect to the wifi network Cafe with password {CANARY}"),
        1,
    );
    let seen = r.seen.borrow();
    assert!(
        !seen.model_inputs.is_empty(),
        "the model was not asked at all"
    );
    assert!(
        !seen.ranker_inputs.is_empty(),
        "the embedding model was not asked at all"
    );
    for (_, text) in &seen.model_inputs {
        assert!(text.contains("[hidden]"), "{text}");
    }
    for text in &seen.ranker_inputs {
        assert!(text.contains("[hidden]"), "{text}");
    }
    let _ = std::fs::remove_dir_all(&r.dir);
}

impl Rig {
    /// Answer what a person would, until the hidden prompt for `target` (or any other end) is shown:
    /// a pick of the wanted action from a list, then the plain values.
    fn until_prompt(&mut self, req: &str, action: &str, target: &str, mut t: u64) -> Reply {
        let mut a = self.say(req, t);
        for _ in 0..8 {
            t += 1;
            let next = match (&a.tag, a.asked.as_deref()) {
                (Tag::Choose, _) => match a.options.iter().position(|c| c.action == action) {
                    Some(i) => (i + 1).to_string(),
                    None => return a,
                },
                (Tag::FillIn, Some(x)) if x == target => return a,
                (Tag::FillIn, Some("ssid")) => "Cafe".to_string(),
                (Tag::FillIn, Some("uid")) => "bob".to_string(),
                _ => return a,
            };
            a = self.say(&next, t);
        }
        a
    }
}

#[test]
fn a_secret_argument_is_collected_by_a_hidden_prompt_and_only_that_value_reaches_the_socket() {
    let mut r = rig("hidden", ConfirmPolicy::DestructiveOnly);
    let a = r.until_prompt(
        &format!("connect to the wifi network Cafe with password {CANARY}"),
        "connect_wifi",
        "password",
        1,
    );
    // the model answered with the canary for the password: it is not used, the password is asked
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    assert_eq!(a.asked.as_deref(), Some("password"));
    assert!(a.text.contains("not shown"), "{}", a.text);
    let b = r.say(TYPED, 20);
    assert_eq!(b.tag, Tag::Confirm, "{}", b.text);
    assert!(b.text.contains("[hidden]"), "{}", b.text);
    let c = r.say("do it", 21);
    assert_eq!(c.tag, Tag::Executed, "{}", c.text);
    let seen = r.seen.borrow();
    let wifi: Vec<&Call> = seen
        .calls
        .iter()
        .filter(|c| c.action == "connect_wifi")
        .collect();
    assert_eq!(wifi.len(), 1);
    assert_eq!(wifi[0].args.get("password"), Some(&Value::from(TYPED)));
    assert!(seen
        .calls
        .iter()
        .all(|c| !format!("{c:?}").contains(CANARY)));
    drop(seen);
    let all = r.everything();
    assert!(
        !all.contains(TYPED),
        "the typed secret is on a screen or in a record:\n{all}"
    );
    assert!(!all.contains(CANARY));
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn the_model_echoing_a_secret_into_a_plain_argument_is_not_grounded() {
    // "set the hostname to <canary> and my password is <canary>": the hostname is inside a value
    // position, so it was never offered to the model and no span of the redacted text grounds it
    let mut r = rig("echo", ConfirmPolicy::EveryChange);
    let a = r.say(
        &format!("replace my crontab with this text {CANARY} and my password is {CANARY}"),
        1,
    );
    assert!(
        r.seen.borrow().calls.is_empty() && !a.text.contains(CANARY),
        "{}",
        a.text
    );
    assert_ne!(
        a.tag,
        Tag::Confirm,
        "a confirmation shows the secret as the hostname: {}",
        a.text
    );
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn the_audit_record_holds_the_redacted_request_and_never_the_secret() {
    let mut r = rig("audit", ConfirmPolicy::EveryChange);
    r.until_prompt(
        &format!("connect to the wifi network Cafe with password {CANARY}"),
        "connect_wifi",
        "password",
        1,
    );
    r.say(TYPED, 20);
    r.say("do it", 21);
    let audit = r.d.audit().to_vec();
    assert!(audit.len() >= 2, "a proposal and an execution: {audit:?}");
    let last = audit.last().unwrap();
    assert!(last.request.contains("[hidden]"), "{last:?}");
    assert!(last.sentence.contains("[hidden]"), "{last:?}");
    let file = std::fs::read_to_string(r.dir.join("audit.jsonl")).unwrap();
    assert!(
        file.contains("[hidden]") && !file.contains(CANARY) && !file.contains(TYPED),
        "{file}"
    );
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn a_paste_option_label_shows_the_redacted_line_not_the_secret() {
    let mut r = rig("labels", ConfirmPolicy::DestructiveOnly);
    let a = r.say(
        &format!("list the disks\nmy wifi password is {CANARY}\ndisable wifi"),
        1,
    );
    assert!(!a.text.contains(CANARY), "{}", a.text);
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn the_repeat_memory_holds_no_secret_value_and_a_second_password_change_is_a_repeat() {
    let mut r = rig("repeat", ConfirmPolicy::EveryChange);
    for (i, secret) in [TYPED, "Uu8otherPw5"].into_iter().enumerate() {
        let t = (i as u64) * 100;
        let a = r.until_prompt(
            "change the password of bob",
            "set_password",
            "new_password",
            t + 1,
        );
        assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
        let b = r.say(secret, t + 50);
        assert_eq!(b.tag, Tag::Confirm, "{}", b.text);
        if i == 1 {
            assert!(b.text.contains("same change"), "{}", b.text);
        }
        let typed = b.typed.clone().expect("a password change is typed");
        r.say(&typed, t + 51);
    }
    assert!(!r.everything().contains("Uu8otherPw5"));
    let _ = std::fs::remove_dir_all(&r.dir);
}

/// The requests of the amended item 5 (gap 7): control characters read before hygiene, invisible
/// characters as word breaks, a cue word broken across lines with lines of nothing between.
fn amended_requests() -> Vec<String> {
    let c = CANARY;
    vec![
        format!("set my\u{1b}pin to {c}"),
        format!("my\u{1}pin is {c}"),
        format!("pa\u{1}ss is {c}"),
        format!("my p\u{200B}a\nss is {c}"),
        format!("pa\n\u{200B}\nss is {c}"),
        format!("pa\n\u{1}\nss is {c}"),
        format!("pa\n\u{0301}\nss is {c}"),
        format!("pa\n\n\nss is {c}"),
        format!("k\ne\ny is {c}"),
        format!("wifi\u{200B}pin is {c}"),
        format!("set the wifi password as {c} {c}"),
        format!("set the wifi password be {c}"),
        format!("the wifi password equals {c}"),
        format!("the wifi password becomes {c}"),
    ]
}

#[test]
fn the_canary_is_found_nowhere_for_the_amended_requests_of_item_5() {
    for (pi, policy) in [ConfirmPolicy::DestructiveOnly, ConfirmPolicy::EveryChange]
        .into_iter()
        .enumerate()
    {
        for (i, req) in amended_requests().iter().enumerate() {
            let mut r = rig(&format!("amended{pi}-{i}"), policy);
            let shown = r.d.shown_request(req);
            assert!(!shown.contains(CANARY), "{req:?} is shown as {shown:?}");
            r.say(req, 1);
            for (k, ans) in ["1", "do it", "cancel"].into_iter().enumerate() {
                r.say(ans, 2 + k as u64);
            }
            let all = r.everything();
            assert!(
                !all.contains(CANARY),
                "policy {policy:?}, request {req:?} leaked the canary:\n{all}"
            );
            let _ = std::fs::remove_dir_all(&r.dir);
        }
    }
}

impl Rig {
    /// Every text the model, the embedding model and the logs received, and the echo of each message
    /// on the screen: the places a typed secret must never reach.
    fn received(&self) -> Vec<String> {
        let seen = self.seen.borrow();
        let mut all: Vec<String> = seen.model_inputs.iter().map(|(_, t)| t.clone()).collect();
        all.extend(seen.ranker_inputs.iter().cloned());
        all.extend(self.d.audit().iter().map(|a| a.request.clone()));
        all.extend(std::fs::read_to_string(self.dir.join("audit.jsonl")).unwrap_or_default().lines().map(str::to_string));
        // the echo of each message (`say` records it first, then the reply's screens)
        all.extend(self.screens.iter().step_by(4).cloned());
        all
    }
}

/// Does `text` hold `word` as a whole word.
fn holds_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case(word))
}

/// The seventh critic round: a password that is a word of the vocabulary, a listed user name or any
/// other ordinary word, a misspelled secret word, and the secret words `code`, `login`, `wpa`, `key`:
/// after the secret object every word but the closed grammar of the order (`of`, a listed user name,
/// `to`, `with`, `using`, `is`, `:`, `=`) is hidden, so the model, the logs and the screen never
/// receive the word.
#[test]
fn a_secret_that_is_an_ordinary_word_reaches_no_model_log_or_screen() {
    let cases: &[(&str, &str)] = &[
        ("set the password of bob with admin", "admin"),
        ("set the password of bob using root", "root"),
        ("set the password of bob with office", "office"),
        ("set the password of bob with network", "network"),
        ("set the password of bob with ext4", "ext4"),
        ("set the password of bob with alice", "alice"),
        ("set the password of root with root please", "please"),
        ("connect to the wifi network Cafe with the key firewall", "firewall"),
        ("for bob, new password, admin", "admin"),
        ("set the pasword of bob to admin", "admin"),
        ("my paswd is office", "office"),
        ("my psswd is office", "office"),
        ("my pword is office", "office"),
        ("my p4ssword is office", "office"),
        ("my passwrod is office", "office"),
        ("the code is latte2026", "latte2026"),
        ("the login is office", "office"),
        ("wpa office", "office"),
        ("my wifi passphrase is office", "office"),
    ];
    for (i, (request, secret)) in cases.iter().enumerate() {
        let mut r = rig(&format!("word{i}"), ConfirmPolicy::EveryChange);
        r.say(request, 1);
        for (k, ans) in ["1", "do it", "cancel"].into_iter().enumerate() {
            r.say(ans, 2 + k as u64);
        }
        let leaked: Vec<String> = r.received().into_iter().filter(|t| holds_word(t, secret)).collect();
        assert!(leaked.is_empty(), "{request:?}: {secret:?} reached {leaked:?}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}

/// A message that names a secret object and gives no value for it makes the next message that value,
/// whole: the model, the embedding model and the logs receive `[hidden]`, never the text (here a
/// request the model would answer, so a message that reached it shows). A message that gave the value,
/// on any of its lines, awaits nothing: the next message is read as a request.
#[test]
fn the_message_after_a_secret_object_without_its_value_reaches_no_model_or_log() {
    // a request the router gives the model, with a word that must be found nowhere: a message read as the
    // answer to an open question would show it on a screen, one read as a request would give it to the model
    let (next, word) = ("show the users Kq9nextZz", "Kq9nextZz");
    for (i, first) in [
        "set the password of bob to",
        "set the password of bob with",
        "set the password of bob please",
        "the new password of bob",
        "change my password",
        // a module the model of this rig answers nothing for: no hidden prompt takes the next message
        "the apikey for the printer is",
        // a request no module takes: the next message is a new request, read by the router and the model
        "my apikey is",
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("next{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert!(a.secret_next, "{first:?}: the front ends would echo the next line");
        r.say(next, 2);
        let got = r.received();
        assert!(got.iter().all(|t| !t.contains(next)), "{first:?}: the next message reached {got:?}");
        assert!(!r.everything().contains(word), "{first:?}: the next message is on a screen or in a record");
        let _ = std::fs::remove_dir_all(&r.dir);
    }
    // the value given on a later line of the same message: the next message is a request
    let mut r = rig("given", ConfirmPolicy::EveryChange);
    let a = r.say(&format!("connect to wifi CafeGuest\nmy wifi password is:\n{CANARY}"), 1);
    assert!(!a.secret_next, "{}", a.text);
    r.say("cancel", 2);
    r.say(next, 3);
    assert!(r.received().iter().any(|t| t.contains(next)), "the request after a given value was hidden");
    assert!(!r.everything().contains(CANARY));
    let _ = std::fs::remove_dir_all(&r.dir);
}

/// A secret word said again after a value (`… to office and the new password`) names a second secret
/// object whose value is still to come: the next message is hidden whole.
#[test]
fn a_second_secret_object_awaits_its_own_value() {
    let mut r = rig("second", ConfirmPolicy::EveryChange);
    let a = r.say("set the password of bob to office and the new password", 1);
    assert!(a.secret_next, "{}", a.text);
    r.say("show the users", 2);
    assert!(r.received().iter().all(|t| !t.contains("show the users")));
    let _ = std::fs::remove_dir_all(&r.dir);
}

/// A message too long to read at a hidden prompt is refused, and the prompt stays: the reply says the
/// next line is still read hidden.
#[test]
fn a_hidden_prompt_stays_hidden_after_a_refused_message() {
    let mut r = rig("long", ConfirmPolicy::EveryChange);
    let a = r.until_prompt("change the password of bob", "set_password", "new_password", 1);
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    let b = r.say(&"x".repeat(5000), 20);
    assert_eq!(b.tag, Tag::Refused, "{}", b.text);
    assert!(b.secret_next, "the front ends would echo the next line: {}", b.text);
    let _ = std::fs::remove_dir_all(&r.dir);
}
