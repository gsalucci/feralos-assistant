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
        vec![ListEntry {
            name: "bob".into(),
            value: json!(1001),
        }],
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
