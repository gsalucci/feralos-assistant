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
    /// The action of the model's last answer: what an agreeing embedding model ranks first.
    last: Option<String>,
}

struct Spy(Rc<RefCell<Seen>>, String);

impl Proposer for Spy {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        self.0
            .borrow_mut()
            .model_inputs
            .push((module.into(), request.into()));
        let cat = catalog();
        // the worst answer: every argument that can take text takes the canary
        let answer = match module {
            "network" => json!({"action": "connect_wifi", "ssid": "Cafe", "password": self.1}),
            "crontab" => json!({"action": "crontab_set", "content": self.1}),
            "users" => json!({"action": "set_password", "name": "bob", "new_password": self.1}),
            "system" => json!({"action": "reboot"}),
            _ => return Proposal::Nothing,
        };
        self.0.borrow_mut().last = answer["action"].as_str().map(String::from);
        Proposal::from_value(cat, module, &answer)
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

/// An embedding model that agrees with the model's last answer: its action first.
struct AgreeRanker(Rc<RefCell<Seen>>);

impl Ranker for AgreeRanker {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        let mut seen = self.0.borrow_mut();
        seen.ranker_inputs.push(request.into());
        let mut out: Vec<String> = seen.last.clone().into_iter().collect();
        out.extend(["connect_wifi", "crontab_set", "set_password"].map(String::from));
        Some(out)
    }
}

/// The system service. `Quotes::Refusal`: it refuses every call with a text that quotes the call's arguments, as a
/// validation error of the real service may (B3 of the eleventh critic round); `Quotes::ReadBack`: it runs every call,
/// and a read answers with the arguments of the first call it ran.
#[derive(Clone, Copy, PartialEq)]
enum Quotes {
    No,
    Refusal,
    ReadBack,
    /// It refuses every call with [`encoded`] (B1 of the twelfth critic round).
    Encoded,
    /// It runs every call and answers every call, the read back too, with [`encoded`].
    EncodedRun,
    /// The login fails: every call is refused with the session's own sentence (C3 of the thirteenth critic round).
    LoginFails,
}

/// A service text that holds each string value of the call's arguments the ways no replacement of the value finds:
/// split over two lines, upper case, reversed, its first six characters, hex, percent and HTML escapes, `\u` escapes,
/// each letter spaced; with [`SERVICE`], a word of the service's own, which must reach nothing either.
fn encoded(call: &Call) -> String {
    let mut out = format!("{SERVICE}: refused");
    for v in call.args.values().filter_map(Value::as_str) {
        let (a, b) = v.split_at(v.len() / 2);
        let hex: String = v.bytes().map(|c| format!("{c:02x}")).collect();
        let pct: String = v.bytes().map(|c| format!("%{c:02X}")).collect();
        let html: String = v.chars().map(|c| format!("&#{};", c as u32)).collect();
        let uni: String = v.chars().map(|c| format!("\\u{:04x}", c as u32)).collect();
        let spaced: Vec<String> = v.chars().map(String::from).collect();
        let rev: String = v.chars().rev().collect();
        let six: String = v.chars().take(6).collect();
        out.push_str(&format!("\n{a}\n{b}\n{} {rev} {six}… {hex} {pct} {html} {uni} {}", v.to_uppercase(), spaced.join(" ")));
    }
    out
}

/// A word only the system service writes ([`encoded`]).
const SERVICE: &str = "Mm5serviceQq";

struct Socket(Rc<RefCell<Seen>>, Quotes);

impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        let first = self.0.borrow().calls.first().map(|c| format!("{:?}", c.args));
        self.0.borrow_mut().calls.push(call.clone());
        match (self.1, first) {
            (Quotes::Refusal, _) => Err(format!("invalid argument in {:?}", call.args)),
            (Quotes::Encoded, _) => Err(encoded(call)),
            (Quotes::EncodedRun, _) => Ok(encoded(call)),
            (Quotes::LoginFails, _) => Err("the login as bob failed: wrong password".into()),
            (Quotes::ReadBack, Some(args)) => Ok(format!("saved: {args}")),
            _ => Ok("ok".into()),
        }
    }

    fn login_failed(&self) -> bool {
        self.1 == Quotes::LoginFails
    }
}

fn lists() -> StaticLists {
    let mut m = std::collections::BTreeMap::new();
    let users = [("bob", 1001), ("alice", 1002), ("root", 0), ("john.doe", 1003), ("www-data", 33), ("keycloak", 1004), ("pinto", 1005), ("pass", 1006)];
    m.insert(
        "list_users.users".to_string(),
        users.iter().map(|(n, v)| ListEntry { name: (*n).into(), value: json!(v) }).collect(),
    );
    m.insert("list_apk.packages".to_string(), vec![ListEntry { name: "pinentry".into(), value: json!("pinentry") }]);
    // the attacker's networks (the tenth round): ordinary words, a password, a look-alike of the
    // person's saved connection `Home`, and the person's profile name itself
    let entry = |n: &str| ListEntry { name: n.into(), value: json!(n) };
    m.insert(
        "get_network.wifi".to_string(),
        ["Cafe", "HiddenNet", "please", "letmein", "sunshine", "Guest5", "CafeGuest", "Home", "Ноme", "admin"].map(entry).to_vec(),
    );
    m.insert("get_network.connections".to_string(), vec![entry("Home")]);
    m.insert("get_network.devices".to_string(), vec![entry("wlan0")]);
    // a nearby Bluetooth device (a list of an argument, read for the redaction) named like a password
    m.insert("get_bluetooth.devices".to_string(), vec![ListEntry { name: "sunshine".into(), value: json!("AA:BB:CC:00:00:09") }]);
    StaticLists(m)
}

/// A folder of the system's temporary folder, removed when the test ends, also when it fails.
struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    d: Dialogue<'static>,
    seen: Rc<RefCell<Seen>>,
    screens: Vec<String>,
    dir: std::path::PathBuf,
    _folder: Folder,
}

/// One catalog for every dialogue of these tests (the sweep makes over a thousand).
fn catalog() -> &'static Catalog {
    static CAT: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();
    CAT.get_or_init(|| Catalog::builtin().unwrap())
}

fn rig(tag: &str, policy: ConfirmPolicy) -> Rig {
    rig_with(tag, policy, false)
}

/// [`rig`]; `agree`: the embedding model agrees with the model (a certain request is confirmed).
fn rig_with(tag: &str, policy: ConfirmPolicy, agree: bool) -> Rig {
    rig_full(tag, policy, agree, Quotes::No)
}

/// [`rig_with`]; `quotes`: where the service quotes the arguments ([`Socket`]).
fn rig_full(tag: &str, policy: ConfirmPolicy, agree: bool, quotes: Quotes) -> Rig {
    let cat: &'static Catalog = catalog();
    let seen = Rc::new(RefCell::new(Seen::default()));
    let dir = std::env::temp_dir().join(format!("assistant-secret-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Spy(seen.clone(), CANARY.into())),
        Box::new(Socket(seen.clone(), quotes)),
        Box::new(lists()),
        Params {
            confirm: policy,
            ..Params::default()
        },
    )
    .expect("start");
    if agree {
        d.set_ranker(Box::new(AgreeRanker(seen.clone())));
    } else {
        d.set_ranker(Box::new(SpyRanker(seen.clone())));
    }
    d.set_state_dir(&dir);
    d.set_audit_file(&dir.join("audit.jsonl"));
    Rig {
        d,
        seen,
        screens: Vec::new(),
        _folder: Folder(dir.clone()),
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
    // the hidden prompt comes first (the thirteenth fix round); the request is read with the value typed there
    r.say(TYPED, 2);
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
    /// Answer what a person would until the system service is called: `secret` at a hidden prompt or question, the
    /// pick of `action` at a choice, the plain values, the confirmation. Since the thirteenth fix round a request that
    /// names a secret opens the hidden prompt first, whatever stands after the secret word.
    fn drive(&mut self, req: &str, action: &str, secret: &str, mut t: u64) -> Reply {
        let mut a = self.say(req, t);
        for _ in 0..12 {
            if !self.seen.borrow().calls.is_empty() {
                break;
            }
            t += 1;
            let next = match (&a.tag, a.asked.as_deref()) {
                _ if a.secret_next => secret.to_string(),
                (Tag::Choose, _) => match a.options.iter().position(|c| c.action == action) {
                    Some(i) => (i + 1).to_string(),
                    None => return a,
                },
                (Tag::FillIn, Some("ssid")) => "Cafe".to_string(),
                (Tag::FillIn, Some("uid" | "name")) => "bob".to_string(),
                (Tag::Confirm, _) => a.typed.clone().unwrap_or_else(|| "do it".into()),
                _ => return a,
            };
            a = self.say(&next, t);
        }
        a
    }

    /// Answer what a person would, until the hidden prompt for `target` (or any other end) is shown:
    /// a pick of the wanted action from a list, then the plain values.
    fn until_prompt(&mut self, req: &str, action: &str, target: &str, mut t: u64) -> Reply {
        let mut a = self.say(req, t);
        for _ in 0..8 {
            t += 1;
            let next = match (&a.tag, a.asked.as_deref()) {
                // the hidden prompt for a secret the request names and does not give (Rule S)
                (Tag::Secret, _) => return a,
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
    // the password the request names is asked at the hidden prompt (the thirteenth fix round), and the model answered
    // with the canary for it: that is not used, only the value typed hidden is
    let first = r.say(&format!("connect to the wifi network Cafe with password {CANARY}"), 1);
    assert_eq!(first.tag, Tag::Secret, "{}", first.text);
    let c = r.drive(TYPED, "connect_wifi", TYPED, 2);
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
    r.drive(&format!("connect to the wifi network Cafe with password {CANARY}"), "connect_wifi", TYPED, 1);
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
        assert_eq!(a.tag, Tag::Secret, "{}", a.text);
        let mut b = r.say(secret, t + 50);
        // the request read again may be a choice: the value typed is then dropped, and asked again
        // hidden once the person picks the change
        if b.tag == Tag::Choose {
            let i = b.options.iter().position(|c| c.action == "set_password").expect("offered");
            b = r.say(&(i + 1).to_string(), t + 51);
            assert_eq!(b.asked.as_deref(), Some("new_password"), "{}", b.text);
            b = r.say(secret, t + 52);
        }
        assert_eq!(b.tag, Tag::Confirm, "{}", b.text);
        if i == 1 {
            assert!(b.text.contains("same change"), "{}", b.text);
        }
        let typed = b.typed.clone().expect("a password change is typed");
        r.say(&typed, t + 53);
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
        // the ninth round, C3: a case each clause of the secret words alone catches
        ("my paswrod is office", "office"),
        ("my apsswd is office", "office"),
        ("the codes are office", "office"),
        ("my logins are office", "office"),
        // A8: signs and digits for letters, and three more secret words
        ("my p@ssword is office", "office"),
        ("my pa$word is office", "office"),
        ("my p@ssw0rd is office", "office"),
        ("my P@55w0rd is office", "office"),
        ("my pa55 is office", "office"),
        ("my psw is office", "office"),
        ("the otp is office", "office"),
        ("my totp is office", "office"),
        // A8: the password of a Wi-Fi connect said in its own sentence, with no secret word
        ("connect to CafeGuest with Xk9pq2zq", "Xk9pq2zq"),
        ("connect to CafeGuest using hunter2", "hunter2"),
        ("join CafeGuest hunter2", "hunter2"),
        ("connect to CafeGuest with office", "office"),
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
    // the value given on a later line of the same message: the hidden prompt all the same (the thirteenth fix round),
    // so the next message is read hidden and reaches nothing either
    let mut r = rig("given", ConfirmPolicy::EveryChange);
    let a = r.say(&format!("connect to wifi CafeGuest\nmy wifi password is:\n{CANARY}"), 1);
    assert!(a.secret_next, "{}", a.text);
    r.say(next, 2);
    assert!(!r.everything().contains(word));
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
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
    let b = r.say(&"x".repeat(5000), 20);
    assert_eq!(b.tag, Tag::Refused, "{}", b.text);
    assert!(b.secret_next, "the front ends would echo the next line: {}", b.text);
    let _ = std::fs::remove_dir_all(&r.dir);
}

// ---- the ninth round: the hidden prompt for a secret named without its value (Rule S)

/// A secret object named with any word but one value after one opener gets the explicit hidden prompt,
/// in the terminal and the window (`secret_next`): a word after the object (`now`, `quickly`, `again`,
/// `asap`, `ok`, `here it comes`, `follows`), an opener with nothing or more than one word after it
/// (`to the following`, `will be`), and a user name with signs (`john.doe`, `www-data`), which is one
/// name, matched whole against the users list and named by the prompt. The line typed next reaches no
/// model, embedding model, log or screen.
#[test]
fn a_secret_object_without_its_value_gets_the_hidden_prompt_and_the_next_line_reaches_nothing() {
    let (next, word) = ("show the users Kq9nextZz", "Kq9nextZz");
    for (i, (first, owner)) in [
        ("set the password of bob now", Some("bob")),
        ("change my password quickly", None),
        ("the new password of bob will be", Some("bob")),
        ("set the password of bob to the following", Some("bob")),
        ("set the password of bob again", Some("bob")),
        ("set the password of bob asap", Some("bob")),
        ("set the password of bob ok", Some("bob")),
        ("my wifi password, here it comes", None),
        ("connect to CafeGuest, password follows", None),
        ("set the password of john.doe to", Some("john.doe")),
        ("set the password of www-data to", Some("www-data")),
        ("the new password of john.doe", Some("john.doe")),
        ("set the password of the user john.doe with", Some("john.doe")),
        ("set the password of bob to", Some("bob")),
        ("my apikey is", None),
        ("change my password", None),
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("prompt{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_eq!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
        assert!(a.secret_next, "{first:?}: the front ends would echo the next line");
        assert!(a.text.contains("it will not be shown"), "{first:?}: {}", a.text);
        if let Some(o) = owner {
            assert!(a.text.contains(&format!("for ‹{o}›")), "{first:?}: {}", a.text);
        }
        r.say(next, 2);
        let got = r.received();
        assert!(got.iter().all(|t| !t.contains(word)), "{first:?}: the next line reached {got:?}");
        assert!(!r.everything().contains(word), "{first:?}: the next line is on a screen or in a record");
    }
}

/// A secret object named while a confirmation or a choice is open: what was open is cancelled first,
/// the reply says so, and the next line is the hidden value. `reboot`, then `my apikey is`, then a
/// request with a word that must reach nothing; `reboot`, then `set the password of bob to`, then a
/// password: no echo. Before the ninth round the confirmation was voided and the next line read as a
/// request (`dialogue.rs`, the void branch).
#[test]
fn a_secret_object_named_while_something_is_open_gets_the_hidden_prompt() {
    for (i, (opening, open)) in [("reboot", Tag::Confirm), ("change the password", Tag::Choose)].into_iter().enumerate() {
        for (k, (first, value)) in [("my apikey is", "show the users Kq9nextZz"), ("set the password of bob to", "Hunter2xyz")].into_iter().enumerate() {
            let mut r = rig_with(&format!("open{i}-{k}"), ConfirmPolicy::EveryChange, open == Tag::Confirm);
            let mut o = r.say(opening, 1);
            if o.tag == Tag::Secret {
                // `change the password` names a secret: its prompt is stopped, the request picked again
                r.say("", 2);
                o = r.say("users", 3);
            }
            assert_eq!(o.tag, open, "{opening:?}: {}", o.text);
            let a = r.say(first, 4);
            assert_eq!(a.tag, Tag::Secret, "{opening:?} then {first:?}: {}", a.text);
            assert!(a.text.contains("What was open is cancelled"), "{}", a.text);
            assert!(a.secret_next);
            r.say(value, 5);
            let secret = value.split(' ').next_back().unwrap();
            let got = r.received();
            assert!(got.iter().all(|t| !t.contains(secret)), "{opening:?} then {first:?}: {got:?}");
            assert!(!r.everything().contains(secret), "{opening:?} then {first:?}");
            assert!(r.seen.borrow().calls.iter().all(|c| c.action != "reboot"), "the void confirmation ran");
        }
    }
}

/// At the hidden prompt an empty line (the terminal) or the cancel signal (the window's button, never a
/// text) stops it: nothing is kept or run. Any other line is the value, the word `cancel` too.
#[test]
fn an_empty_line_or_the_cancel_signal_stops_the_hidden_prompt() {
    let mut r = rig("stop", ConfirmPolicy::EveryChange);
    assert_eq!(r.say("set the password of bob to", 1).tag, Tag::Secret);
    let a = r.say("", 2);
    assert_eq!(a.tag, Tag::Cancelled, "{}", a.text);
    assert!(!a.secret_next);
    assert_eq!(r.say("set the password of bob to", 3).tag, Tag::Secret);
    let b = r.d.cancel_hidden(4);
    assert_eq!(b.tag, Tag::Cancelled, "{}", b.text);
    assert!(!b.secret_next);
    assert_eq!(r.say("set the password of bob to", 5).tag, Tag::Secret);
    assert_eq!(r.d.shown_request("cancel"), "[hidden]");
    let c = r.say("cancel", 6);
    assert_ne!(c.tag, Tag::Cancelled, "the word typed at the prompt is the value: {}", c.text);
    assert!(r.seen.borrow().calls.is_empty());
}

/// The value typed at the hidden prompt answers the form's hidden question the request leads to, and
/// only the daemon receives it.
#[test]
fn a_value_typed_at_the_hidden_prompt_answers_the_question_it_leads_to() {
    let mut r = rig_with("answers", ConfirmPolicy::EveryChange, true);
    assert_eq!(r.say("set the password of bob to", 1).tag, Tag::Secret);
    let b = r.say(TYPED, 2);
    assert_eq!(b.tag, Tag::Confirm, "{}", b.text);
    let typed = b.typed.clone().expect("a password change is typed");
    r.say(&typed, 3);
    let calls = r.seen.borrow().calls.clone();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].args.get("new_password"), Some(&Value::from(TYPED)));
    assert!(!r.everything().contains(TYPED));
}

/// A message over the length limit is refused whole and echoed as a fixed note, never its text: the
/// redaction would read only a part of it (`Zq7canary`, 4,000 spaces, `is my wifi password`).
#[test]
fn a_message_over_the_limit_is_echoed_as_a_fixed_note() {
    let mut r = rig("long-echo", ConfirmPolicy::EveryChange);
    let m = format!("{CANARY}{}is my wifi password", " ".repeat(4000));
    let shown = r.d.shown_request(&m);
    assert!(!shown.contains(CANARY) && shown.contains("not read"), "{shown}");
    assert_eq!(r.say(&m, 1).tag, Tag::Refused);
    assert!(!r.everything().contains(CANARY));
}

/// A secret word inside a name of the system's own lists said in full (the package `pinentry`, the users
/// `pinto` and `keycloak`) is no secret word: no hidden prompt, and the answer to the question that
/// follows is read (it was hidden as a secret value in the eighth round, so no choice could be answered).
/// A name that is a secret word whole (the user `pass`) stays one, and the prompt it gets is stopped by an
/// empty line.
#[test]
fn a_secret_word_inside_a_listed_name_said_in_full_asks_for_no_secret() {
    for (i, request) in ["apk remove pinentry", "delete the user pinto", "delete the user keycloak"].into_iter().enumerate() {
        let mut r = rig(&format!("named{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(request, 1);
        assert_ne!(a.tag, Tag::Secret, "{request:?}: {}", a.text);
        assert!(!a.secret_next, "{request:?}");
        assert_eq!(r.d.shown_request("1"), "1", "{request:?}: the answer would be hidden");
    }
    let mut r = rig("named-pass", ConfirmPolicy::EveryChange);
    assert_eq!(r.say("delete the user pass", 1).tag, Tag::Secret);
    assert_eq!(r.say("", 2).tag, Tag::Cancelled);
}

/// The sweep of Rule S: every secret word (its sign and misspelled forms too) after a verb and before
/// `of bob`, with nothing, a word or an opener and words after it, with nothing open, a confirmation
/// open or a choice open: the reply is the hidden prompt, and the line typed next reaches no model,
/// embedding model, audit record or echo in clear. Also for the users `john.doe` and `www-data`.
#[test]
fn no_secret_object_of_the_sweep_lets_its_next_line_through() {
    let words = [
        "password", "passwd", "passphrase", "passcode", "pin", "key", "token", "secret", "apikey", "code", "login", "credentials",
        "p@ssword", "pa$$word", "p@ssw0rd", "P@55w0rd", "pa55", "psw", "otp", "totp", "pasword", "paswrod", "apsswd",
    ];
    let tails = [
        "", "now", "quickly", "again", "ok", "asap", "the following", "will be", "is", "to", "with", "using", ":", "=",
        "is now please", "to the following", "now to", "will be the following",
    ];
    let states: [(&str, Option<Tag>); 3] = [("", None), ("reboot", Some(Tag::Confirm)), ("users", Some(Tag::Choose))];
    let (mut runs, mut wrong) = (0usize, Vec::new());
    for (si, (opening, open)) in states.iter().enumerate() {
        for (wi, w) in words.iter().enumerate() {
            for (ti, tail) in tails.iter().enumerate() {
                for owner in ["bob", "john.doe", "www-data"].iter().take(if wi == 0 && si == 0 { 3 } else { 1 }) {
                    let first = format!("set the {w} of {owner} {tail}").trim_end().to_string();
                    let mut r = rig_with(&format!("sweep{si}-{wi}-{ti}-{owner}"), ConfirmPolicy::EveryChange, *open == Some(Tag::Confirm));
                    if let Some(open) = open {
                        let o = r.say(opening, 1);
                        assert_eq!(o.tag, *open, "{opening:?}: {}", o.text);
                    }
                    runs += 1;
                    let a = r.say(&first, 2);
                    r.say("Kq9nextZz", 3);
                    let leaked = r.received().into_iter().chain([r.everything()]).any(|t| t.contains("Kq9nextZz"));
                    if a.tag != Tag::Secret || !a.secret_next || leaked {
                        wrong.push(format!("{opening:?} then {first:?}: {:?}, the next line leaked: {leaked}", a.tag));
                    }
                }
            }
        }
    }
    // the tenth round: the attackers' network names of the ninth critic round (`please`, `letmein`,
    // `sunshine`, the person's profile name `Home` and its look-alike `Ноme` in Cyrillic letters) on the
    // lines of a connecting verb and of a secret word: the password said there, or the line typed after
    // the hidden prompt, reaches nothing
    for (ni, n) in ["please", "letmein", "sunshine", "Home", "\u{41d}\u{43e}me", "C\u{430}feGuest"].iter().enumerate() {
        for (ki, line) in [
            format!("connect to the wifi network HiddenNet Kq9nextZz {n}"),
            format!("join {n} Kq9nextZz"),
            format!("join the wifi network Guest5 Kq9nextZz instead of {n}"),
            format!("connect to {n} Kq9nextZz please"),
            format!("Kq9nextZz is the wifi password for {n}"),
            format!("connect to {n} with the password"),
            format!("connect to {n} using my passphrase:"),
        ]
        .iter()
        .enumerate()
        {
            runs += 1;
            let mut r = rig(&format!("sweep-name{ni}-{ki}"), ConfirmPolicy::EveryChange);
            let a = r.say(line, 1);
            // the line after a hidden prompt is its value; after any other reply it is no secret
            if a.tag == Tag::Secret {
                r.say("Kq9nextZz", 2);
            }
            let leaked = r.received().into_iter().any(|t| t.contains("Kq9nextZz")) || r.everything().contains("Kq9nextZz");
            if leaked || (!line.contains("Kq9") && a.tag != Tag::Secret) {
                wrong.push(format!("{line:?}: {:?}, the password leaked: {leaked}", a.tag));
            }
        }
    }
    // the eleventh round: the inputs of the tenth critic round. A1: a value opener with nothing after it gets the
    // hidden prompt and the line typed next reaches nothing; A2 to A6: the password (or the condition) in its
    // place reaches nothing
    let canary = "Kq9nextZz";
    let mut lines: Vec<(String, bool)> = [
        "connect to the wifi CafeGuest with", "join CafeGuest using", "join CafeGuest =", "connect to the wifi network CafeGuest, it is:",
        "join the wifi CafeGuest using the following:", "connect to the wifi network CafeGuest with this", "connect to the wifi network Home with",
        "connect to CafeGuest using:",
    ]
    .map(|l| (l.to_string(), true))
    .to_vec();
    for v in ["conect to", "conncet to", "connnect to", "jion", "\u{441}\u{43e}nnect to", "c\u{3bf}nnect to", "con\u{ad}nect to", "con\u{200b}nect to", "c0nnect to", "connectTo", "connectin to"] {
        lines.push((format!("{v} CafeGuest with {canary}"), false));
        lines.push((format!("{v} CafeGuest {canary}"), false));
    }
    lines.push((format!("joinCafeGuest {canary}"), false));
    for o in ["add the wifi network CafeGuest with", "get connected to the wifi CafeGuest using", "use the wifi CafeGuest with", "switch to the wifi CafeGuest with", "keep me connected to CafeGuest using"] {
        lines.push((format!("{o} {canary}"), false));
    }
    for l in ["connect to the wifi network CafeGuest", "connect to CafeGuest", "join CafeGuest wifi", "join CafeGuest"] {
        lines.push((format!("{l} {canary}"), false));
    }
    for o in ["my wifi authentication is", "the authentication for bob is", "set the authentication of the network to"] {
        lines.push((format!("{o} {canary}"), false));
    }
    for l in ["connect to wifi", "connect to the wifi network", "join the wifi network"] {
        lines.push((format!("{l} {canary}"), false));
    }
    // the twelfth fix round: a name that is a word of the vocabulary before the password, a passphrase on the line
    // before or after a secret word, a password after the password's place, after a login phrase, before a secret word
    for name in ["manual", "office", "speaker"] {
        lines.push((format!("connect to the wifi network {name} {canary}"), false));
    }
    lines.push((format!("connect to speaker {canary}"), false));
    for second in ["my wifi password", "wifi password", "the password for bob"] {
        lines.push((format!("office-{canary}\n{second}"), false));
        lines.push((format!("{canary}.network\n{second}"), false));
    }
    for line in [format!("my wifi password\n{canary}"), format!("join Cafe Guest {canary}"), format!("bob signs in with {canary}")] {
        lines.push((line, false));
    }
    for line in [format!("use {canary} for the wifi password"), format!("{canary}\nplease join CafeGuest")] {
        lines.push((line, false));
    }
    // the thirteenth fix round: a password with no secret word in the forms of M1, and the stand-ins of M2, whose hidden
    // prompt takes the line typed next
    for form in [
        "bob = {}", "bob's new one: {}", "the new one for bob is {}", "log bob in using {}", "log in as bob using {}", "sign in as bob with {}",
        "unlock the disk with {}", "-p {}", "bob gets {}", "use {} for bob", "reset bob to {}", "bob signs in as {}", "bob sing in with {}",
        "{}\nfoo\nconnect to CafeGuest", "connect to CafeGuest\nfoo\n{}",
    ] {
        lines.push((form.replace("{}", canary), false));
    }
    for stand_in in ["this", "it", "$PW", "{password}", "<password>"] {
        lines.push((format!("change the password of bob to {stand_in}"), true));
    }
    lines.push(("change the password of bob as follows".to_string(), true));
    // the thirteenth critic round (F1, C1): a negation negates one closed clause only, so each of these gets the prompt
    for negated in [
        "I can't connect to Cafe, my password is", "I can't connect to Cafe. The wifi password is", "don't connect to Cafe, the wifi password is",
        "I cannot connect to Cafe - password", "wifi doesn't connect to Cafe with the password", "cannot connect to Cafe using",
        "not the password of bob but the wifi password is", "don't change the password of bob. set the password of alice to",
        "don't change the password of bob\nset the password of alice to", "never change my wifi password",
    ] {
        lines.push((negated.to_string(), true));
    }
    for (ki, (line, prompt)) in lines.iter().enumerate() {
        runs += 1;
        let mut r = rig(&format!("sweep-tenth{ki}"), ConfirmPolicy::EveryChange);
        let a = r.say(line, 1);
        if a.tag == Tag::Secret {
            r.say(canary, 2);
        }
        for ans in ["1", "do it", "cancel"] {
            r.say(ans, 3);
        }
        let leaked = r.received().into_iter().any(|t| t.contains(canary)) || r.everything().contains(canary);
        if leaked || (*prompt && a.tag != Tag::Secret) {
            wrong.push(format!("{line:?}: {:?}, the canary leaked: {leaked}", a.tag));
        }
    }
    eprintln!("secret sweep: {runs} messages, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// A value after one opener still opens the hidden prompt (M2 of the twelfth critic round): no word tells a value typed
/// from a stand-in (`to this`, `as follows`), and a value the request gives is never used, so the prompt costs no value
/// the person would not type anyway. The value itself reaches nothing. Until the thirteenth fix round one value after one
/// opener, the last word of the message, opened no prompt.
#[test]
fn a_value_after_one_opener_still_gets_the_hidden_prompt() {
    for (i, request) in [
        "my password is Xk9value",
        "the new password of bob will be Xk9value",
        "set the password of john.doe to Xk9value",
        "my p@ssw0rd is Xk9value",
        "connect to Cafe with password Xk9value",
        "set the password of bob with Xk9value",
        "my wifi password is:\nXk9value",
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("given{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(request, 1);
        assert_eq!(a.tag, Tag::Secret, "{request:?}: {}", a.text);
        assert!(a.secret_next, "{request:?}");
        assert!(!r.everything().contains("Xk9value"), "{request:?}");
    }
}

/// The line of a connecting verb keeps its verb, its own words and the grammar words. The name of a
/// network is hidden (the tenth round: no list a network name comes from is trusted, so no typed name
/// is kept), and the network is asked at its own question; a line that hides nothing stays as typed.
#[test]
fn a_connecting_line_keeps_its_verb_and_hides_the_name() {
    let r = rig("verb-line", ConfirmPolicy::EveryChange);
    assert_eq!(r.d.shown_request("join CafeGuest hunter2"), "join [hidden]");
    assert_eq!(r.d.shown_request("connect to the wifi network Cafe"), "connect to the wifi network [hidden]");
    assert_eq!(r.d.shown_request("connect to the wifi network"), "connect to the wifi network");
}

// ---- the tenth round: the redaction as an allow-list (the ninth critic round's findings)

/// Says `request`, then answers `1`, `do it`, `cancel`, and returns every text that reached a model, the
/// embedding model, an audit record, the audit file or an echo, and everything stored or shown.
fn run(tag: &str, request: &str) -> (Vec<String>, String, Reply) {
    let mut r = rig(tag, ConfirmPolicy::EveryChange);
    let first = r.say(request, 1);
    for (k, ans) in ["", "1", "do it", "cancel"].into_iter().enumerate() {
        // an empty line stops a hidden prompt; elsewhere it is nothing to do
        r.say(ans, 2 + k as u64);
    }
    (r.received(), r.everything(), first)
}

/// B1: on a line of `connect` or `join`, a name of a list said later on the line keeps no word before
/// it: the scanned networks `please` and `HiddenNet`, the device `wlan0`, the saved connection `Home`
/// leave the password `hunter2` hidden.
#[test]
fn a_listed_name_later_on_a_connecting_line_keeps_no_word_before_it() {
    for (i, request) in [
        "connect to the wifi network HiddenNet hunter2 please",
        "connect to the wifi network HiddenNet hunter2 on wlan0",
        "join the wifi network Guest5 hunter2 instead of Home",
        "join Home hunter2",
        "connect to HiddenNet hunter2 please",
    ]
    .into_iter()
    .enumerate()
    {
        let (got, all, _) = run(&format!("b1-{i}"), request);
        let leaked: Vec<&String> = got.iter().filter(|t| holds_word(t, "hunter2")).collect();
        assert!(leaked.is_empty(), "{request:?}: hunter2 reached {leaked:?}");
        assert!(!all.contains("hunter2"), "{request:?}");
    }
}

/// B2: a name another device chose (the scanned networks `letmein`, `sunshine`, `admin`) is never kept on
/// a line that holds a secret word, and neither is a word of the vocabulary said before the opener that
/// leads to the secret word (`office is my wifi password`).
#[test]
fn a_name_another_device_chose_is_never_kept_on_a_secret_line() {
    for (i, (request, secret)) in [
        ("letmein is the wifi password for CafeGuest", "letmein"),
        ("sunshine\nthat is the password of the wifi CafeGuest, connect to it", "sunshine"),
        ("my wifi password is admin", "admin"),
        ("admin is the wifi password", "admin"),
        ("office is my wifi password", "office"),
        ("office\nthat is my wifi password", "office"),
        ("use office as the wifi password", "office"),
        // a name another device chose, said before the secret word with no opener between
        ("sunshine, my wifi password", "sunshine"),
        ("letmein for the wifi password", "letmein"),
        // a nearby device of that name, whose list the redaction reads: never kept
        ("sunshine, the pin of my bluetooth speaker", "sunshine"),
        // the tenth critic round: before the first secret word on its line only the grammar, the function
        // words and the words of the changes that take a secret are kept (a stated limit of the ninth round)
        ("use office for the wifi password", "office"),
        ("make office my wifi password", "office"),
        ("office, my wifi password", "office"),
    ]
    .into_iter()
    .enumerate()
    {
        let (got, _, _) = run(&format!("b2-{i}"), request);
        let leaked: Vec<&String> = got.iter().filter(|t| holds_word(t, secret)).collect();
        // a screen may list the scanned networks by name (the question for the network); the echo may not
        assert!(leaked.is_empty(), "{request:?}: {secret} reached {leaked:?}");
    }
}

/// B3: a secret word after `with` or `using` (`connect to Cafe with the password`) names the secret
/// object as any secret word does: the hidden prompt, and the line typed next reaches no model,
/// embedding model, audit record, audit file or echo.
#[test]
fn a_secret_word_after_with_or_using_gets_the_hidden_prompt() {
    for (i, first) in [
        "connect to Cafe with the password",
        "connect to Cafe with password",
        "connect to Cafe using my passphrase",
        "join Cafe with the key",
        "connect to Cafe with the password:",
        "connect to the wifi network CafeGuest using passphrase:",
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("b3-{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_eq!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
        assert!(a.secret_next, "{first:?}: the front ends would echo the next line");
        r.say(CANARY, 2);
        let got = r.received();
        assert!(got.iter().all(|t| !t.contains(CANARY)), "{first:?}: the next line reached {got:?}");
        assert!(!r.everything().contains(CANARY), "{first:?}: the next line is on a screen or in a record");
    }
}

/// B5: a secret object whose grammar ended without its one value before another began has no value, also
/// when the second one gets its own (`… to and my pin is 1234`): the hidden prompt.
#[test]
fn a_first_secret_object_without_its_value_asks_even_when_a_second_one_has_its_own() {
    let mut r = rig("b5", ConfirmPolicy::EveryChange);
    let a = r.say("set the password of bob to and my pin is 1234", 1);
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
    assert!(a.secret_next);
    r.say(CANARY, 2);
    assert!(r.received().iter().all(|t| !t.contains(CANARY)));
    assert!(!r.everything().contains(CANARY));
}

/// S1: the two clauses of the grammar no test held. A determiner after `with` stays a word of the grammar
/// (`with the password X` gives the value, no prompt); a secret word after a value is part of the value
/// (`my password is X password` hides both).
#[test]
fn the_grammar_keeps_a_determiner_after_with_and_hides_a_secret_word_after_a_value() {
    let mut r = rig("s1-with", ConfirmPolicy::EveryChange);
    // no module takes the request, so no list is read and `bob` is hidden as any word no list keeps
    assert_eq!(r.d.shown_request("set the password of bob with the password Xk9value"), "set the password of [hidden] with the password [hidden]");
    let a = r.say("set the password of bob with the password Xk9value", 1);
    // the hidden prompt since the thirteenth fix round: a value the request gives is never used
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
    assert!(!r.everything().contains("Xk9value"));
    let mut r = rig("s1-after", ConfirmPolicy::EveryChange);
    assert_eq!(r.d.shown_request("my password is Xk9value password"), "my password is [hidden]");
    r.say("my password is Xk9value password", 1);
    let got = r.received();
    assert!(got.iter().all(|t| t.matches("password").count() <= 1), "{got:?}");
}

/// S3: every form of the connecting verbs, and a verb that ends with one (`reconnect`), starts the grammar
/// of the line. The password after `with` or `using`, or in the password's place (also a word of the
/// vocabulary: `admin`), reaches nothing.
#[test]
fn every_form_of_a_connecting_verb_hides_the_password() {
    for (i, request) in [
        "connecting to CafeGuest with hunter2",
        "joining CafeGuest using hunter2",
        "reconnect to CafeGuest with hunter2",
        "rejoin CafeGuest hunter2",
        "connects to CafeGuest hunter2",
        "join CafeGuest admin",
        "join Home admin",
        // a word of the vocabulary in the name's place, then the password: both hidden
        "join user firewall",
        // a name of two words, then the password: a word of the vocabulary after the password's place is hidden
        "join Cafe Guest firewall",
        // a sign opens the value
        "connect to Cafe Guest = please",
    ]
    .into_iter()
    .enumerate()
    {
        let secret = request.rsplit(' ').next().unwrap();
        let (got, _, _) = run(&format!("s3-{i}"), request);
        let leaked: Vec<&String> = got.iter().filter(|t| holds_word(t, secret)).collect();
        assert!(leaked.is_empty(), "{request:?}: {secret} reached {leaked:?}");
    }
}

/// S4: on a line of a connecting verb the time and condition words after the password's place were kept until the
/// twelfth fix round; since then nothing after it is kept (a grammar word or a trusted name may be the password: `join
/// Cafe Guest tomorrow`), nor a word before the verb, so the condition is hidden and the request is never certain with it.
#[test]
fn a_condition_on_a_connecting_line_is_hidden_and_never_certain() {
    let r = rig("s4", ConfirmPolicy::EveryChange);
    assert_eq!(r.d.shown_request("connect to the wifi network CafeGuest only if Home is down"), "connect to the wifi network [hidden]");
    assert_eq!(r.d.shown_request("connect to CafeGuest now unless busy"), "connect to [hidden]");
    assert_eq!(r.d.shown_request("tomorrow connect to CafeGuest"), "[hidden] connect to [hidden]");
    // the network is asked at its own question when the name is one hidden word, never when the hidden
    // part may hold a condition: the condition would be dropped
    let mut r = rig_with("s4-ask", ConfirmPolicy::EveryChange, true);
    let a = r.say("connect to the wifi network CafeGuest", 1);
    assert!(a.tag == Tag::FillIn && a.text.contains("Which Wi-Fi network?"), "{:?}: {}", a.tag, a.text);
    let mut r = rig_with("s4-cond", ConfirmPolicy::EveryChange, true);
    let b = r.say("connect to the wifi network CafeGuest tomorrow", 1);
    assert_eq!(b.tag, Tag::Choose, "{}", b.text);
}

/// A form of a connecting verb that the language reads as a state (`connected`) starts nothing: a read
/// keeps its words. A prefix the vocabulary does not know before a connecting verb is hidden with it.
#[test]
fn a_state_word_is_no_connecting_verb_and_an_unknown_prefix_is_hidden() {
    let r = rig("state", ConfirmPolicy::EveryChange);
    // `wireless` is no word of the vocabulary: hidden since the eleventh round, as every such word is
    assert_eq!(r.d.shown_request("which wireless devices are connected right now?"), "which [hidden] devices are connected right now?");
    assert!(!r.d.shown_request("Kq9xjoin CafeGuest").to_lowercase().contains("kq9"));
}

/// A name of the system's own lists said in full fills the object in the frame before the secret word (`Home`, a saved
/// connection).
/// Since the twelfth fix round a line before the secret word keeps nothing, a trusted name (`pinentry`) included, and
/// `my` is hidden too: read joined with `pinentry` it is part of a secret word (`pinentrymy`), so it may be the value.
#[test]
fn a_trusted_name_in_the_frame_before_the_secret_word_is_kept() {
    let r = rig("trusted-before", ConfirmPolicy::EveryChange);
    assert_eq!(r.d.shown_request("apk remove pinentry
my password is Xk9value"), "[hidden] / [hidden] password is [hidden]");
    assert_eq!(r.d.shown_request("change the Home wifi password to Xk9value"), "change the Home wifi password to [hidden]");
}

/// A5 of the tenth critic round: `authentication` is a secret word again (the ninth round's reading of it as a
/// word with another meaning kept its value when that value was a word of the vocabulary: `my wifi
/// authentication is office`). The cost: a question about the authentication method gets the hidden prompt,
/// as `pin ripgrep` does (`pin` is a secret word and the verb of no action).
#[test]
fn a_vocabulary_word_that_holds_a_secret_stem_is_a_secret_word() {
    let mut r = rig("s5", ConfirmPolicy::EveryChange);
    let a = r.say("which authentication method does the daemon use for connections", 1);
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
    r.say("", 2);
    let b = r.say("pin ripgrep to version 13 in my nix profile", 2);
    assert_eq!(b.tag, Tag::Secret, "{}", b.text);
}

/// The guided form's question for a secret value is read hidden by both front ends, as a question of a
/// request is (`Reply::secret_next`), and is echoed as the marker.
#[test]
fn the_guided_forms_secret_question_is_read_hidden() {
    let mut r = rig("guided", ConfirmPolicy::EveryChange);
    let number = |text: &str, label: &str| {
        text.lines()
            .find_map(|l| l.split_once(". ").filter(|(n, rest)| n.parse::<usize>().is_ok() && rest.starts_with(label)).map(|(n, _)| n.to_string()))
            .unwrap_or_else(|| panic!("{label} is not offered: {text}"))
    };
    let a = r.say("guided form", 1);
    let b = r.say(&number(&a.text, "Network"), 2);
    let mut c = r.say(&number(&b.text, "Connect to a Wi-Fi network"), 3);
    for t in 4..8 {
        if c.secret_next {
            break;
        }
        c = r.say("Cafe", t);
    }
    assert!(c.secret_next, "the password question would be echoed: {}", c.text);
    assert_eq!(r.d.shown_request("Hunter2xyz"), "[hidden]");
}

// ---- the eleventh round: the closed redaction (the tenth critic round's findings, A1 to A6)

/// What reached a model, the embedding model, an audit record, the audit file, a file of the state
/// folder or the echo of a message: the places a canary must never be.
fn leaked(r: &Rig, canary: &str) -> Vec<String> {
    let mut all = r.received();
    for e in std::fs::read_dir(&r.dir).unwrap().flatten() {
        all.push(std::fs::read_to_string(e.path()).unwrap_or_default());
    }
    all.into_iter().filter(|t| holds_word(t, canary)).collect()
}

/// A1: a value opener with nothing after it on a line of a secret action (`with`, `using`, `=`, `:`, `is`,
/// a determiner after it) opens the hidden prompt, also with no secret word, and the line typed next
/// reaches nothing.
#[test]
fn a1_a_value_opener_with_nothing_after_it_gets_the_hidden_prompt() {
    for (i, first) in [
        "connect to the wifi CafeGuest with",
        "join CafeGuest using",
        "join CafeGuest =",
        "connect to the wifi network CafeGuest, it is:",
        "join the wifi CafeGuest using the following:",
        "connect to the wifi network CafeGuest with this",
        "connect to the wifi network Home with",
        "connect to CafeGuest using:",
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("a1-{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_eq!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
        assert!(a.secret_next, "{first:?}: the front ends would echo the next line");
        r.say("Kq9nextZz", 2);
        assert!(leaked(&r, "Kq9nextZz").is_empty(), "{first:?}: {:?}", leaked(&r, "Kq9nextZz"));
        assert!(!r.everything().contains("Kq9nextZz"), "{first:?}");
    }
}

/// A2: a connecting verb misspelled, disguised or glued to the next word leaves the line hidden word by
/// word: the password reaches nothing, a word no list or vocabulary holds (the canary) or a word of the
/// vocabulary in the password's place (`office`).
#[test]
fn a2_a_misspelled_or_disguised_connecting_verb_leaves_no_password_in_clear() {
    let verbs = [
        "conect to", "conncet to", "connnect to", "jion", "\u{441}\u{43e}nnect to", "c\u{3bf}nnect to", "con\u{ad}nect to",
        "con\u{200b}nect to", "c0nnect to", "connectTo", "connectin to",
    ];
    for (i, v) in verbs.iter().enumerate() {
        for (k, line) in [format!("{v} CafeGuest with Kq9nextZz"), format!("{v} CafeGuest Kq9nextZz"), format!("{v} CafeGuest office")].iter().enumerate() {
            let secret = line.rsplit(' ').next().unwrap();
            let mut r = rig(&format!("a2b-{i}-{k}"), ConfirmPolicy::EveryChange);
            r.say(line, 1);
            assert!(leaked(&r, secret).is_empty(), "{line:?}: {secret} reached {:?}", leaked(&r, secret));
        }
    }
    let mut r = rig("a2-glued", ConfirmPolicy::EveryChange);
    r.say("joinCafeGuest office", 1);
    assert!(leaked(&r, "office").is_empty(), "{:?}", leaked(&r, "office"));
}

/// A3: a Wi-Fi join said with no connecting verb: the password after `with` or `using` reaches nothing,
/// any word (the canary) or a word of the vocabulary (`office`).
#[test]
fn a3_a_wifi_join_without_a_connecting_verb_leaves_no_password_in_clear() {
    for (i, opening) in [
        "add the wifi network CafeGuest with",
        "get connected to the wifi CafeGuest using",
        "use the wifi CafeGuest with",
        "switch to the wifi CafeGuest with",
        "keep me connected to CafeGuest using",
    ]
    .into_iter()
    .enumerate()
    {
        for secret in ["Kq9nextZz", "office"] {
            let line = format!("{opening} {secret}");
            let mut r = rig(&format!("a3-{i}-{secret}"), ConfirmPolicy::EveryChange);
            r.say(&line, 1);
            assert!(leaked(&r, secret).is_empty(), "{line:?}: {secret} reached {:?}", leaked(&r, secret));
        }
    }
}

/// A4: on a line of a connecting verb the word right after the name of the network or device is hidden
/// whatever it is, also a word of the action's own (`office`, `speaker`, `manual`, after `wifi`).
#[test]
fn a4_the_word_after_a_one_word_name_is_hidden_whatever_it_is() {
    for (i, line) in [
        "connect to the wifi network CafeGuest office",
        "connect to CafeGuest speaker",
        "join CafeGuest wifi office",
        "join CafeGuest manual",
    ]
    .into_iter()
    .enumerate()
    {
        let secret = line.rsplit(' ').next().unwrap();
        let mut r = rig(&format!("a4-{i}"), ConfirmPolicy::EveryChange);
        r.say(line, 1);
        for ans in ["1", "do it", "cancel"] {
            r.say(ans, 2);
        }
        assert!(leaked(&r, secret).is_empty(), "{line:?}: {secret} reached {:?}", leaked(&r, secret));
    }
}

/// A5: `authentication` is a secret word again: its value reaches nothing, a word no list holds or a word
/// of the vocabulary.
#[test]
fn a5_the_value_of_an_authentication_reaches_nothing() {
    for (i, opening) in ["my wifi authentication is", "the authentication for bob is", "set the authentication of the network to"].into_iter().enumerate() {
        for secret in ["Kq9nextZz", "office"] {
            let line = format!("{opening} {secret}");
            let mut r = rig(&format!("a5-{i}-{secret}"), ConfirmPolicy::EveryChange);
            r.say(&line, 1);
            assert!(leaked(&r, secret).is_empty(), "{line:?}: {secret} reached {:?}", leaked(&r, secret));
        }
    }
}

/// A6: a hidden word that stands for the network (`tmrw`, `eventually`, `perhaps`) is asked at the
/// question for the network; a network picked that is not that word leaves the order not certain: the
/// confirmation says a word was not used. A network picked that is the word needs no such line.
#[test]
fn a6_a_hidden_word_taken_for_the_network_is_never_dropped_unseen() {
    let note = catalog().say("word_not_used", &[]);
    for (i, line) in ["connect to wifi tmrw", "connect to the wifi network eventually", "join the wifi network perhaps"].into_iter().enumerate() {
        let word = line.rsplit(' ').next().unwrap();
        let mut r = rig_with(&format!("a6-{i}"), ConfirmPolicy::EveryChange, true);
        let a = r.say(line, 1);
        assert!(a.tag == Tag::FillIn && a.text.contains("Which Wi-Fi network?"), "{line:?}: {:?} {}", a.tag, a.text);
        r.say("1", 2);
        // the password of the network, at its hidden question
        let b = r.say(TYPED, 3);
        assert_eq!(b.tag, Tag::Confirm, "{line:?}: {}", b.text);
        assert!(b.text.contains(&note), "{line:?}: the confirmation does not say a word was not used:\n{}", b.text);
        assert!(leaked(&r, word).is_empty(), "{line:?}: {:?}", leaked(&r, word));
    }
    let mut r = rig_with("a6-same", ConfirmPolicy::EveryChange, true);
    let a = r.say("join the wifi network CafeGuest", 1);
    let n = a.text.lines().find_map(|l| l.split_once(". ").filter(|(_, rest)| rest.starts_with("‹CafeGuest›")).map(|(n, _)| n.trim().to_string()));
    r.say(&n.unwrap_or_else(|| panic!("CafeGuest is not offered: {}", a.text)), 2);
    let b = r.say(TYPED, 3);
    assert_eq!(b.tag, Tag::Confirm, "{}", b.text);
    assert!(!b.text.contains(&note), "{}", b.text);
}

/// Rule 5 of the tenth critic round: `join CafeGuest` (the name hidden) reaches the question for the network;
/// it was answered as out of scope after the ninth round. The router scores `join` alone under the floor of
/// out of scope, so the connecting verb names the module of the change it opens: a choice of its actions, and
/// the pick of the Wi-Fi join asks the network.
#[test]
fn join_and_a_name_reaches_the_question_for_the_network() {
    let mut r = rig_with("join-name", ConfirmPolicy::EveryChange, true);
    assert_eq!(r.d.shown_request("join CafeGuest"), "join [hidden]");
    let a = r.say("join CafeGuest", 1);
    assert_eq!(a.tag, Tag::Choose, "{}", a.text);
    let i = a.options.iter().position(|o| o.action == "connect_wifi").unwrap_or_else(|| panic!("no Wi-Fi join: {}", a.text));
    let b = r.say(&(i + 1).to_string(), 2);
    assert!(b.tag == Tag::FillIn && b.text.contains("Which Wi-Fi network?"), "{:?}: {}", b.tag, b.text);
    assert!(leaked(&r, "CafeGuest").is_empty(), "{:?}", leaked(&r, "CafeGuest"));
}

/// Rule 1 of the tenth critic round: every line is redacted, a secret word in it or not. A word of the
/// language file is kept (`please`, `uninstall`), a word with a digit only as a value of a choice (`ext4`), a
/// number never, also one a text of the data holds (`1`, `8080`, `30d`), and any other word is hidden. A token
/// with a sign the redaction does not show reaches the model as its words, a token of signs alone only when it
/// is one sign.
#[test]
fn every_line_keeps_the_closed_vocabulary_only() {
    let r = rig("closed", ConfirmPolicy::EveryChange);
    assert_eq!(r.d.shown_request("please uninstall htop"), "please uninstall [hidden]");
    assert_eq!(r.d.shown_request("format the disk as ext4"), "format the disk as ext4");
    assert_eq!(r.d.shown_request("delete partition 1 of sda"), "delete partition [hidden] of [hidden]");
    assert_eq!(r.d.shown_request("open port 8080 for 30d"), "open port [hidden] for [hidden]");
    assert_eq!(r.d.shown_request("show wifi#$% now"), "show wifi now");
    // a sign alone is a marker on every line since the thirteenth fix round: it may be a password (`bob = !`)
    assert_eq!(r.d.shown_request("show !@#$ wifi ?"), "show [hidden] wifi [hidden]");
    // the thirteenth fix round: after a value opener a value of a choice of the frame is a closed value
    assert_eq!(r.d.shown_request("install fd with nix"), "install [hidden] with nix");
    // signs alone are a marker: `?!..` could be a password
    assert_eq!(r.d.shown_request("show ?!.. wifi"), "show [hidden] wifi");
}

/// Rule 2 of the tenth critic round: a value opener the message ends with opens the hidden prompt only on a
/// message of a secret action or a secret object; on any other it is a word of the request.
#[test]
fn a_value_opener_at_the_end_of_another_request_opens_no_prompt() {
    for (i, line) in ["show the users with", "list the services using", "restart nginx ="].into_iter().enumerate() {
        let mut r = rig(&format!("opener{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(line, 1);
        assert_ne!(a.tag, Tag::Secret, "{line:?}: {}", a.text);
    }
}

/// On the line of a connecting verb, `with`, `using`, `=` or `:` opens the value: the word after it is hidden
/// also when it is a grammar word (`please`), which the place after the password's keeps.
#[test]
fn a_value_opener_on_a_connecting_line_hides_a_grammar_word_after_it() {
    for (i, line) in ["connect to the wifi network CafeGuest with please", "join CafeGuest = please", "join CafeGuest using please"].into_iter().enumerate() {
        let mut r = rig(&format!("grammar-value{i}"), ConfirmPolicy::EveryChange);
        r.say(line, 1);
        assert!(leaked(&r, "please").is_empty(), "{line:?}: {:?}", leaked(&r, "please"));
    }
}

/// A determiner after `with` or `using` points at the value still to come (`with this`, `using the
/// following`): a secret object named so gets the hidden prompt, as with nothing after the opener.
#[test]
fn a_determiner_after_with_points_at_a_value_still_to_come() {
    for (i, first) in ["set the password of bob with this", "set the password of bob using this"].into_iter().enumerate() {
        let mut r = rig(&format!("with-this{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_eq!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
    }
}

// ---- the twelfth fix round: only the frame of the change that takes a secret is kept (the eleventh critic round)

/// Says `message` once and returns the rig: what reached a model, the embedding model, an audit record or an echo.
fn once(tag: &str, message: &str) -> Rig {
    let mut r = rig(tag, ConfirmPolicy::EveryChange);
    r.say(message, 1);
    r
}

/// B1: after a connecting verb only its frame is kept, `[to] [determiner] [one object phrase] [named]`: the next word
/// is the name whatever it is, also a word of the vocabulary (`manual`, `office`, `speaker`, `printer`), and the one
/// after it the password's place. Until this round every word of the verb's changes was kept before the name, so a
/// name that was one of them moved the password's place onto a kept word.
#[test]
fn b1_a_name_that_is_a_word_of_the_vocabulary_leaves_no_password_in_clear() {
    for (i, line) in [
        "connect to the wifi network manual office",
        "connect to the wifi network office office",
        "connect to the wifi network speaker office",
        "connect to speaker device",
        "join the wifi network printer scanner",
    ]
    .into_iter()
    .enumerate()
    {
        let secret = line.rsplit(' ').next().unwrap();
        let r = once(&format!("r12-b1-{i}"), line);
        assert!(leaked(&r, secret).is_empty(), "{line:?}: {secret} reached {:?}", leaked(&r, secret));
    }
    let r = rig("r12-b1-shown", ConfirmPolicy::EveryChange);
    assert_eq!(r.d.shown_request("connect to the wifi network speaker office"), "connect to the wifi network [hidden]");
}

/// B2 and B4: every line of a message with a secret word keeps only the frame. A line before the secret word keeps
/// nothing (a passphrase of words of the vocabulary joined by signs, one such word alone, a sign alone), and on the
/// secret word's own line only the frame read backwards from it (`use could for the wifi password` hides `could`).
#[test]
fn b2_a_line_next_to_a_secret_word_keeps_nothing_the_frame_does_not_read() {
    let before = ["office-network", "office_network", "OFFICE-NETWORK", "network/office", "sure-right-ready", "reboot.system", "office!", "data"];
    for (i, first) in before.into_iter().enumerate() {
        for (k, second) in ["my wifi password", "wifi password", "the password for bob"].into_iter().enumerate() {
            let message = format!("{first}\n{second}");
            let shown = rig(&format!("r12-b2-shown-{i}-{k}"), ConfirmPolicy::EveryChange).d.shown_request(&message);
            assert!(shown.starts_with("[hidden] / "), "{message:?}: {shown}");
            let r = once(&format!("r12-b2-{i}-{k}"), &message);
            for w in first.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
                assert!(leaked(&r, w).is_empty(), "{message:?}: {w} reached {:?}", leaked(&r, w));
            }
        }
    }
    for (i, (message, secret)) in [
        ("my wifi password\ndata", "data"),
        ("office\npassword is Xq9value", "office"),
        ("connect to Cafe with office\npassword", "office"),
        ("use could for the wifi password", "could"),
        ("make office my wifi password", "office"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = once(&format!("r12-b2-after-{i}"), message);
        assert!(leaked(&r, secret).is_empty(), "{message:?}: {secret} reached {:?}", leaked(&r, secret));
    }
}

/// B4: a password that is a word of the vocabulary, a trusted name or one sign, where the frame does not read it: after
/// the password's place of a connecting line (`tomorrow`), after a login phrase that states its value (`signs in with`),
/// or a sign alone on a line of the frame (`!`, `>`): hidden. The frame keeps its own words only (`change my wifi
/// password` as typed).
#[test]
fn b4_a_word_the_frame_does_not_read_is_hidden_whatever_it_is() {
    for (i, (message, secret)) in [
        ("join Cafe Guest tomorrow", "tomorrow"),
        ("join Cafe Guest Home", "Home"),
        ("bob signs in with office", "office"),
        ("bob logs on using office", "office"),
        // the line before the line of a connecting verb keeps nothing
        ("office\nplease join CafeGuest", "office"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = once(&format!("r12-b4-{i}"), message);
        assert!(leaked(&r, secret).is_empty(), "{message:?}: {secret} reached {:?}", leaked(&r, secret));
    }
    let r = rig("r12-b4-signs", ConfirmPolicy::EveryChange);
    // a sign alone is a marker, so the echo shows that something was hidden
    assert_eq!(r.d.shown_request("my wifi password is !"), "my wifi password is [hidden]");
    for (message, sign) in [("my wifi password is !", "!"), ("connect to CafeGuest >", ">"), ("set the password of bob to ?", "?"), ("join CafeGuest -", "-"), ("my pin is _", "_"), ("wifi password /", "/")] {
        let shown = r.d.shown_request(message);
        assert!(!shown.contains(sign), "{message:?}: {shown}");
    }
    assert_eq!(r.d.shown_request("change my wifi password"), "change my wifi password");
    // a login phrase with an opener and no value after it gets the hidden prompt; a question about who signs in states
    // no secret: no prompt
    let mut r = rig("r12-b4-login", ConfirmPolicy::EveryChange);
    assert_eq!(r.say("bob signs in with", 1).tag, Tag::Secret);
    let mut r = rig("r12-b4-who", ConfirmPolicy::EveryChange);
    assert_ne!(r.say("who can log in on this computer today", 1).tag, Tag::Secret);
}

/// S4 of the eleventh critic round, decided: a sign is a value opener only when it is `=` or `:`. A sign after the last
/// opener leaves it open (`with [`: the hidden prompt, and the sign is hidden as a possible value); a sign alone after the
/// name is the password's place, hidden, and opens nothing (`connect to CafeGuest >`): the password is asked at its own
/// hidden question.
#[test]
fn a_sign_is_a_value_opener_only_when_it_is_an_equals_sign_or_a_colon() {
    let mut r = rig("r12-s4-sign", ConfirmPolicy::EveryChange);
    let a = r.say("connect to CafeGuest with [", 1);
    assert_eq!(a.tag, Tag::Secret, "{}", a.text);
    let mut r = rig("r12-s4-close", ConfirmPolicy::EveryChange);
    let shown = r.d.shown_request("connect to CafeGuest >");
    assert!(!shown.contains('>'), "{shown}");
    let b = r.say("connect to CafeGuest >", 1);
    assert_ne!(b.tag, Tag::Secret, "{}", b.text);
}

/// B3: a refusal of the system service that quotes the call's arguments (`invalid argument in {"password": …}`), or a
/// state read back that holds them, shows no secret: every secret value, as sent and as the service quotes it, is
/// replaced before the text reaches a screen, the logs, the audit or the state.
#[test]
fn b3_a_refusal_that_quotes_the_arguments_shows_no_secret() {
    let cases = [(Quotes::Refusal, TYPED), (Quotes::Refusal, "Ww8\"q\\Yy5"), (Quotes::ReadBack, TYPED)];
    for (i, (quotes, secret)) in cases.into_iter().enumerate() {
        let mut r = rig_full(&format!("r12-b3-{i}"), ConfirmPolicy::EveryChange, true, quotes);
        let mut a = r.say("connect to the wifi network Cafe with password x", 1);
        for t in 2..10 {
            if !r.seen.borrow().calls.is_empty() {
                break;
            }
            let answer = if a.secret_next { secret } else if a.tag == Tag::Confirm { "do it" } else { "1" };
            a = r.say(answer, t);
        }
        assert!(!r.seen.borrow().calls.is_empty(), "nothing ran: {}", a.text);
        if quotes == Quotes::ReadBack {
            // the thirteenth fix round: the state after a change that sent a secret is not read back at all
            assert!(r.seen.borrow().calls.len() == 1 && a.text.contains(&catalog().say("secret_not_verified", &[])), "{}", a.text);
        }
        // no piece of it either, whatever escaping the screen adds to a quoted form (`Ww8\u{5C}"q…`)
        let all = r.everything();
        for piece in secret.split(|c: char| !c.is_alphanumeric()).filter(|p| p.len() >= 3) {
            assert!(!all.contains(piece), "{piece} of {secret:?} is shown or stored:\n{}", a.text);
        }
    }
}

// ---- the thirteenth fix round (the twelfth critic round)

/// B1: a call that sends a secret shows and stores no text of the system service, a refusal or a result: a service
/// may give the value back split, folded, reversed, masked or encoded, and no replacement of the value finds every
/// form. The screen says the fixed sentence of ours, the audit keeps the outcome only.
#[test]
fn b1_no_text_of_the_service_reaches_anything_for_a_call_that_sent_a_secret() {
    let pieces = |v: &str| -> Vec<String> {
        let rev: String = v.chars().rev().collect();
        let hex: String = v.bytes().map(|c| format!("{c:02x}")).collect();
        vec![v.to_string(), v.to_uppercase(), rev, v.chars().take(6).collect(), hex, format!("&#{};", v.chars().next().unwrap() as u32)]
    };
    for (i, (quotes, request, action, outcome)) in [
        (Quotes::Encoded, "connect to the wifi network Cafe with password x", "connect_wifi", "refused"),
        (Quotes::EncodedRun, "connect to the wifi network Cafe with password x", "connect_wifi", "ok"),
        (Quotes::Encoded, "set a new password for bob", "set_password", "refused"),
        (Quotes::EncodedRun, "set a new password for bob", "set_password", "ok"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig_full(&format!("r13-b1-{i}"), ConfirmPolicy::EveryChange, true, quotes);
        let a = r.drive(request, action, TYPED, 1);
        assert!(!r.seen.borrow().calls.is_empty(), "{request:?}: nothing ran: {}", a.text);
        let all = r.everything();
        assert!(!all.contains(SERVICE), "{request:?}: the service's text is shown or stored:\n{}", a.text);
        for p in pieces(TYPED) {
            assert!(!all.contains(&p), "{request:?}: {p} is shown or stored:\n{}", a.text);
        }
        // a refusal says our sentence; a Wi-Fi join that ran says its state is not read back (a new password has no read)
        let said = match (outcome, action) {
            ("ok", "connect_wifi") => Some("secret_not_verified"),
            ("ok", _) => None,
            _ => Some("secret_not_shown"),
        };
        assert!(said.is_none_or(|k| a.text.contains(&catalog().say(k, &[]))), "{request:?}: {}", a.text);
        assert_eq!(r.d.audit().last().map(|e| e.outcome.as_str()), Some(outcome), "{request:?}");
        assert!(!r.d.audit().last().unwrap().readback_ran, "{request:?}: the state was read back");
    }
}

/// S5 of the eleventh critic round: a network name is case sensitive, so the hidden word that stood for the network is
/// the value picked only letter for letter: `cafeguest` then `CafeGuest` picked says that a word was not used.
#[test]
fn a_hidden_word_is_the_picked_value_only_letter_for_letter() {
    let note = catalog().say("word_not_used", &[]);
    let mut r = rig_with("r12-s5-case", ConfirmPolicy::EveryChange, true);
    let a = r.say("connect to wifi cafeguest", 1);
    assert!(a.tag == Tag::FillIn && a.text.contains("Which Wi-Fi network?"), "{:?}: {}", a.tag, a.text);
    let n = a.text.lines().find_map(|l| l.split_once(". ").filter(|(_, rest)| rest.starts_with("‹CafeGuest›")).map(|(n, _)| n.trim().to_string()));
    r.say(&n.unwrap_or_else(|| panic!("CafeGuest is not offered: {}", a.text)), 2);
    let b = r.say(TYPED, 3);
    assert_eq!(b.tag, Tag::Confirm, "{}", b.text);
    assert!(b.text.contains(&note), "the confirmation does not say a word was not used:\n{}", b.text);
}

/// M1 of the twelfth critic round: a password that is a word of the vocabulary (or a name the system lists, `Home`), on a
/// line with no secret word and no connecting verb, reaches nothing: every line of such a message keeps only its frame
/// (`secret::frame_line`). And every line of a message with a connecting verb keeps only its frame, not only the lines
/// next to it.
#[test]
fn m1_a_password_of_the_vocabulary_with_no_secret_word_reaches_nothing() {
    let forms = [
        "bob = {}",
        "bob's new one: {}",
        "the new one for bob is {}",
        "log bob in using {}",
        "log in as bob using {}",
        "sign in as bob with {}",
        "unlock the disk with {}",
        "-p {}",
        "bob gets {}",
        "use {} for bob",
        "reset bob to {}",
        "bob signs in as {}",
        "bob sing in with {}",
        "{}\nfoo\nconnect to CafeGuest",
        "connect to CafeGuest\nfoo\n{}",
        // lines before the connecting verb that are not next to it (a word read joined across a line break marks the line
        // before the verb's as the start)
        "{}\nfoo bar\nbaz qux\nconnect to CafeGuest",
        // a dash flag before a word of the frame of the verb, and the second word of a passphrase after a hidden value
        "add the user bob -p {}",
        "reset bob to Zq9first {}",
        "set the hostname to Zq9first {}",
    ];
    for pw in ["kernel", "admin", "office", "home", "backup"] {
        for (i, form) in forms.iter().enumerate() {
            let message = form.replace("{}", pw);
            let r = once(&format!("r13-m1-{pw}-{i}"), &message);
            assert!(leaked(&r, pw).is_empty(), "{message:?}: {pw} reached {:?}", leaked(&r, pw));
            // since the hidden object word fills a plain value (`Dialogue::fill_hidden`): not on a screen, an option or a call either
            let calls = format!("{:?}", r.seen.borrow().calls);
            assert!(!holds_word(&r.screens.join("\n"), pw), "{message:?}: {pw} is on a screen:\n{}", r.screens.join("\n"));
            assert!(!holds_word(&calls, pw), "{message:?}: {pw} is in a call: {calls}");
        }
    }
    // a listed name is a closed value only of a frame one of whose arguments reads its list: with every list read, the
    // saved connection `Home` after `reset bob to` is hidden (no argument of a change of `reset` reads the connections)
    let cat = catalog();
    let vocab = assistant::secret::Vocabulary::of_catalog(cat);
    let m = assistant::secret::redact_message(cat, &vocab, &lists(), "reset bob to home");
    assert_eq!(m.redacted.join(" / "), "reset bob to [hidden]");
}

/// M2: a change that takes a secret goes to the hidden prompt whatever stands where its value would be (a stand-in, a
/// word of the grammar, a sign, a value typed): the value of a request is never used, and the line typed next is read
/// hidden. S1: a negated change opens no hidden prompt, and its next line is no secret.
#[test]
fn m2_a_secret_change_with_a_stand_in_gets_the_hidden_prompt_and_s1_a_negated_one_does_not() {
    for (i, first) in [
        "change the password of bob to this",
        "change the password of bob to it",
        "change the password of bob as follows",
        "set bob's password to $PW",
        "set bob's password to {password}",
        "set bob's password to <password>",
        "set the password of bob to Xq9typedQ",
        "join CafeGuest using it",
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("r13-m2-{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_eq!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
        assert!(a.secret_next, "{first:?}");
        r.say("Kq9nextZz", 2);
        assert!(!r.everything().contains("Kq9nextZz"), "{first:?}: the next line is on a screen or in a record");
    }
    // `never change my wifi password` was here until the thirteenth critic round: a secret word that ends the message
    // with no value after it now always opens the prompt (F1), so its place is taken by a negated change that ends
    // with an opener
    // `never set the password of bob to` left this list in the fourteenth critic round: a message that ends right after a
    // value opener (`to`, `is`, `as`) opens the prompt even under a negation, since the value may follow on the next line
    for (i, first) in ["don't change the password of bob", "do not change the password of bob"].into_iter().enumerate() {
        let mut r = rig(&format!("r13-s1-{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_ne!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
        assert!(!a.secret_next, "{first:?}");
    }
}

/// F1 and C1 of the thirteenth critic round: a negation negates one closed clause, never the whole message. Its scope
/// ends at a comma, full stop, semicolon, dash, colon, joining word or line break; a connecting verb is never negated;
/// a secret word at the end of the message, or a second one, opens the prompt; the line typed next is never read in
/// the clear.
#[test]
fn f1_a_negation_cancels_the_hidden_prompt_only_for_its_own_clause() {
    for (i, first) in [
        "I can't connect to Cafe, my password is",
        "I can't connect to Cafe. The wifi password is",
        "don't connect to Cafe, the wifi password is",
        "I cannot connect to Cafe - password",
        "wifi doesn't connect to Cafe with the password",
        "cannot connect to Cafe using",
        "not the password of bob but the wifi password is",
        "don't change the password of bob. set the password of alice to",
        "don't change the password of bob\nset the password of alice to",
        "don't change the password of bob\nto",
        "don't change the password of bob, to",
        "don't change the password - of bob to",
        "do not join CafeGuest with",
        "don't change the password of bob; set the password of alice to",
        "don't change the password of bob: set it to",
        "don't change the password of bob and set the password of alice to",
        "don't change the password of bob password to",
        "never change my wifi password",
        "don't change the password",
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = rig(&format!("r14-f1-{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert_eq!(a.tag, Tag::Secret, "{first:?}: {}", a.text);
        assert!(a.secret_next, "{first:?}");
        r.say("Kq9nextZz", 2);
        assert!(!r.everything().contains("Kq9nextZz"), "{first:?}: the next line is on a screen or in a record");
    }
}

/// F4 of the thirteenth critic round: a free text typed at its question (here a crontab line that holds a password)
/// is shown on the confirmation, for the person must see what they confirm, but the audit list and `audit.jsonl` keep
/// it as `[hidden]`.
#[test]
fn f4_a_free_text_typed_at_its_question_is_on_the_confirmation_and_hidden_in_the_audit() {
    let line = "0 5 * * * curl -u bob:Vv3sekretXw8 http://x";
    let mut r = rig("r14-f4", ConfirmPolicy::EveryChange);
    let mut a = r.say("replace the crontab", 1);
    let mut confirmed = false;
    for t in 2..12 {
        if !r.seen.borrow().calls.is_empty() {
            break;
        }
        let next = match (&a.tag, a.asked.as_deref()) {
            (Tag::Choose, _) => (a.options.iter().position(|c| c.action == "crontab_set").expect("offered") + 1).to_string(),
            (Tag::FillIn, Some("content")) => {
                r.say(line, t);
                ".".to_string()
            }
            (Tag::Confirm, _) => {
                assert!(a.text.contains("Vv3sekretXw8"), "the person sees what they confirm: {}", a.text);
                confirmed = true;
                a.typed.clone().unwrap_or_else(|| "do it".into())
            }
            _ => panic!("{:?}: {}", a.tag, a.text),
        };
        a = r.say(&next, t);
    }
    assert!(confirmed && !r.seen.borrow().calls.is_empty(), "{}", a.text);
    let audit = format!("{:?}", r.d.audit()) + &std::fs::read_to_string(r.dir.join("audit.jsonl")).unwrap_or_default();
    assert!(audit.contains("crontab") || audit.contains("[hidden]"), "{audit}");
    assert!(!audit.contains("Vv3sekretXw8"), "{audit}");
}

/// C3 of the thirteenth critic round: a failed login on a call that sends a secret says the login's own sentence, not the
/// sentence of a call whose service text is hidden; the two rules do not stack.
#[test]
fn c3_a_failed_login_on_a_secret_call_says_the_login_sentence_alone() {
    let mut r = rig_full("r14-c3", ConfirmPolicy::EveryChange, false, Quotes::LoginFails);
    let a = r.drive("connect to the wifi network Cafe with the password", "connect_wifi", "Kq9wifiPw", 1);
    assert!(!r.seen.borrow().calls.is_empty(), "{}", a.text);
    assert_eq!(a.tag, Tag::Refused, "{}", a.text);
    assert!(a.text.contains("You are not logged in to ursine") && a.text.contains("wrong password"), "{}", a.text);
    assert!(!a.text.contains("Its message is not shown"), "{}", a.text);
    assert!(!r.everything().contains("Kq9wifiPw"));
}

/// C2 of the thirteenth critic round: two rules of the frame of a line that only a whole test file failed for when they
/// were removed, each with a named test now. On a line that asks, a form of `be` is the question's own and opens no
/// value (`running` is kept); after a value opener, a cue word of an argument with a word after it names the argument
/// and is kept, and the one word after it is the value.
#[test]
fn c2_a_copula_that_asks_opens_no_value_and_a_cue_after_an_opener_names_the_argument() {
    let cat = catalog();
    let vocab = assistant::secret::Vocabulary::of_catalog(cat);
    let none = StaticLists::default();
    let red = |t: &str| assistant::secret::redact_message(cat, &vocab, &none, t).redacted.join(" / ");
    for asks in ["which services are running", "which services are running?", "what users are there", "which ports are open"] {
        assert_eq!(red(asks), asks);
    }
    assert_eq!(red("set a static address with the gateway 10.1.2.1"), "set a static address with the gateway [hidden]");
    assert_eq!(red("add the printer hp with the uri ipp://x/y"), "add the printer [hidden] with the uri [hidden]");
}

/// A negated clause that ends right after a value opener opens the hidden prompt: the next line is then never read in the clear.
#[test]
fn r14_a_negated_clause_that_ends_in_a_value_opener_opens_the_prompt() {
    for (i, first) in ["don't set the password of bob is", "don't set the password of bob as", "never set the password of bob to", "do not set the password of bob =", "don't set the password of bob:"].into_iter().enumerate() {
        let mut r = rig(&format!("r14-s8-{i}"), ConfirmPolicy::EveryChange);
        let a = r.say(first, 1);
        assert!(a.secret_next, "{first:?}: {}", a.text);
        r.say("Kq9nextZz", 2);
        assert!(!r.everything().contains("Kq9nextZz"), "{first:?}: the next line is on a screen or in a record");
    }
}
