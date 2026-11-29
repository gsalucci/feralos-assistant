//! The real dialogue behind the service (`docs/designs/launcher-and-windows.md`, section 7, step
//! 6): the service of `assistant-service` with `DialogueEngine` as its engine, against a stand-in
//! for ursine's daemon and a stand-in for the two model servers (`tests/standin`). The model's
//! answers are the recorded ones the stand-in gives for each module, as `assistant ask` has them
//! from `--proposals` and `--rankings`. Every wait is for a message of the service; none is for
//! time. `DialogueEngine::with` is given no notice, so no waiting line depends on a clock.
//!
//! `contract_dialogue.jsonl` is the contract conversation recorded again against the real
//! dialogue (the stand-in engine's is `crates/assistant-proto/tests/contract.jsonl`): the front
//! end's lines and the lines the service answered. To record it again after the dialogue changed
//! on purpose: `FA_RECORD=1 cargo test --release -p assistant --test service_dialogue`.

mod standin;

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

use assistant::catalog::{builtin_tools, Catalog};
use assistant::dialogue::{Proposer, Ranker};
use assistant::engine::DialogueEngine;
use assistant::model::{HttpProposer, HttpRanker};
use assistant_proto::{
    write_line, Block, ByeReason, Client, ClientKind, Event, Input, Request, Screen, Typed, MAIN,
};
use assistant_service::serve::{bind, run, Config, Engine, Factory, Handle};
use serde_json::{json, Value};
use standin::{machine, Daemon, Models, PASSWORD};

const READ: &str = "list the disks and partitions";
// (`drop` left the family of forgetting a connection in the fifth critic round: it may mean disconnect)
const FORGET: &str = "please delete the saved network connection cafe-wifi";
const CONNECT: &str = "connect to the wifi network Cafe";
/// A value typed at a hidden prompt of the request itself, not the login.
const WIFI_SECRET: &str = "cafe-passphrase-canary-7";
const RECORDED: &str = include_str!("contract_dialogue.jsonl");

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    _folder: Folder,
    socket: PathBuf,
    handle: Handle,
    ended: std::thread::JoinHandle<ByeReason>,
    daemon: Daemon,
    models: Models,
}

fn factory(daemon: PathBuf, models: String) -> Factory {
    // one catalog for the proposer and the ranker of a conversation, which live as long as the test
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    Arc::new(move |host| {
        let proposer: Box<dyn Proposer> = Box::new(HttpProposer::new(
            cat,
            builtin_tools(),
            &models,
            "model",
            60,
        ));
        let ranker: Box<dyn Ranker> = Box::new(HttpRanker::new(&models, cat, 60));
        let engine = DialogueEngine::with(host, &daemon, "tester", proposer, ranker, None)?;
        Ok(Box::new(engine) as Box<dyn Engine>)
    })
}

/// A service whose conversations are real dialogues, on a socket of its own. A socket path is at
/// most 107 bytes, so the folder is short and in the system's temporary folder.
fn rig(name: &str, answers: &[(&str, Value)]) -> Rig {
    let folder = std::env::temp_dir().join(format!("fa-{}-d{name}", std::process::id()));
    let socket = folder.join("s.sock");
    assert!(socket.as_os_str().len() <= 107, "{}", socket.display());
    let (daemon, models) = (Daemon::start(Box::new(machine)), Models::start(answers));
    let bound = bind(&socket).unwrap_or_else(|e| panic!("{e}"));
    let (started, handle) = channel();
    let factory = factory(daemon.path.clone(), models.url.clone());
    let ended = std::thread::spawn(move || {
        let config = Config {
            idle: Some(Duration::from_secs(600)),
            servers: Vec::new(),
            factory,
            debug: assistant_service::debug::Recorder::off(),
        };
        run(bound, config, |handle| started.send(handle).unwrap())
    });
    Rig {
        _folder: Folder(folder),
        socket,
        handle: handle.recv().unwrap(),
        ended,
        daemon,
        models,
    }
}

fn connect(r: &Rig, kind: ClientKind) -> Client {
    Client::connect(&r.socket, kind).unwrap_or_else(|e| panic!("{e}"))
}

fn open(c: &mut Client) {
    let conversation = MAIN.to_string();
    c.send(&Request::Open { conversation }).unwrap();
}

fn say(c: &mut Client, reply_to: u64, text: &str) {
    c.send(&Request::Say {
        conversation: MAIN.into(),
        reply_to,
        text: Typed(text.into()),
    })
    .unwrap();
}

/// The next screen of the conversation that waits for something; every event up to it is kept.
fn settled(c: &mut Client, seen: &mut Vec<Event>) -> Screen {
    loop {
        let event = c
            .event()
            .unwrap()
            .expect("the service closed the connection");
        seen.push(event.clone());
        if let Event::Screen(s) = event {
            if s.input != Input::Busy {
                return s;
            }
        }
    }
}

fn texts(s: &Screen) -> Vec<&str> {
    s.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Assistant { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The contract conversation

/// The front end's lines of the recorded conversation. `"reply_to": "last"` is the screen the
/// conversation waits at.
fn front_lines() -> Vec<Value> {
    let say = |text: &str| json!({"type": "say", "conversation": "main", "reply_to": "last", "text": text});
    vec![
        json!({"type": "hello", "protocol": 1, "client": "terminal"}),
        json!({"type": "open", "conversation": "main"}),
        json!({"type": "size", "conversation": "main", "lines": 20, "columns": 80}),
        say(READ),
        say(PASSWORD),
        say("what is the weather"),
        say(FORGET),
        json!({"type": "cancel", "conversation": "main", "reply_to": "last"}),
        say("2"),
        json!({"type": "cancel", "conversation": "main", "reply_to": "last"}),
        say("cancel"),
        json!({"type": "stop"}),
    ]
}

/// Plays the front end's lines on a real service, answering each as the service did: the lines
/// of the service up to the screen that waits again, the answer to a refused line, or the
/// goodbye. Returns the recorded form, one JSON object a line.
fn play(r: &Rig, front: &[Value]) -> Vec<String> {
    let mut stream = std::os::unix::net::UnixStream::connect(&r.socket).unwrap();
    let mut answers = std::io::BufReader::new(stream.try_clone().unwrap());
    let mut out = Vec::new();
    let mut waits_at = 0u64;
    for line in front {
        let mut line = line.clone();
        if line["reply_to"] == "last" {
            line["reply_to"] = json!(waits_at);
        }
        write_line(&mut stream, &line).unwrap();
        out.push(json!({"front": line}).to_string());
        let kind = line["type"].as_str().unwrap().to_string();
        // what answers: `size` nothing; `stop` the goodbye; the others up to a screen that waits
        loop {
            if kind == "size" {
                break;
            }
            let Some(event) = assistant_proto::read_line::<Event>(&mut answers)
                .unwrap()
                .map(|e| e.unwrap())
            else {
                break;
            };
            out.push(json!({"service": serde_json::to_value(&event).unwrap()}).to_string());
            let done = match &event {
                Event::Screen(s) if s.input != Input::Busy => {
                    waits_at = s.seq;
                    kind != "hello"
                }
                Event::Welcome { .. } => kind == "hello",
                Event::Bye { .. } | Event::Error { .. } => true,
                _ => false,
            };
            if done {
                break;
            }
        }
    }
    out
}

#[test]
fn the_contract_conversation_recorded_against_the_real_dialogue_is_what_the_service_says() {
    let r = rig("contract", &[("disks", json!({"action": "list_disks"}))]);
    let played = play(&r, &front_lines());
    assert_eq!(r.ended.join().unwrap(), ByeReason::Stopped);
    let text = played.join("\n") + "\n";
    // the password of the stand-in daemon is in the lines the front end sent, and in no line the
    // service sent
    for line in played.iter().filter(|l| l.starts_with("{\"service\"")) {
        assert!(!line.contains(PASSWORD), "{line}");
    }
    if std::env::var_os("FA_RECORD").is_some() {
        std::fs::write(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contract_dialogue.jsonl"),
            &text,
        )
        .unwrap();
        return;
    }
    assert_eq!(text, RECORDED);
}

#[test]
fn every_line_of_the_recorded_conversation_is_a_message_of_this_version() {
    for line in RECORDED.lines() {
        let v: Value = serde_json::from_str(line).expect(line);
        if let Some(front) = v.get("front") {
            let r: Request = serde_json::from_value(front.clone()).expect(line);
            assert_eq!(&serde_json::to_value(&r).unwrap(), front, "{line}");
        } else {
            let service = v.get("service").expect(line);
            let e: Event = serde_json::from_value(service.clone()).expect(line);
            assert_eq!(&serde_json::to_value(&e).unwrap(), service, "{line}");
        }
    }
    // the front end's model sends the front end's lines when it is fed the service's
    let mut view = assistant_proto::view::View::new(MAIN);
    for line in RECORDED.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        if let Some(front) = v.get("front") {
            let request: Request = serde_json::from_value(front.clone()).unwrap();
            if let Request::Say { text, .. } = &request {
                assert_eq!(view.say(&text.0), Some(request.clone()), "{line}");
            }
        } else {
            view.apply(serde_json::from_value(v["service"].clone()).unwrap());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The login, the hidden values, the cancel

#[test]
fn the_login_is_asked_at_a_hidden_prompt_and_the_value_is_in_no_screen_of_any_front_end() {
    let r = rig("login", &[("disks", json!({"action": "list_disks"}))]);
    let (mut typing, mut watching) = (
        connect(&r, ClientKind::Window),
        connect(&r, ClientKind::Terminal),
    );
    let mut seen = Vec::new();
    open(&mut typing);
    let first = settled(&mut typing, &mut seen);
    open(&mut watching);
    settled(&mut watching, &mut seen);
    // the opening says what can be asked; it holds nothing of the daemon
    assert!(matches!(first.blocks[..], [Block::Assistant { .. }]), "{first:?}");
    assert_eq!(first.input, Input::Line);

    say(&mut typing, first.seq, READ);
    let prompt = settled(&mut typing, &mut seen);
    // raised in the middle of the message: the dialogue is waiting for the password
    assert_eq!(prompt.input, Input::Hidden);
    assert_eq!(texts(&prompt), ["Password of tester for ursine:"]);
    assert_eq!(settled(&mut watching, &mut seen).input, Input::Hidden);
    assert_eq!(
        r.daemon.logins(),
        0,
        "nothing was sent before the value came"
    );

    say(&mut typing, prompt.seq, PASSWORD);
    let done = settled(&mut typing, &mut seen);
    assert_eq!(done.input, Input::Line);
    // the daemon's text is an untrusted block, the gutter taken off
    let result = done.blocks.iter().find_map(|b| match b {
        Block::Untrusted { lines } => Some(lines.join("\n")),
        _ => None,
    });
    assert!(result.is_some_and(|l| l.contains("/dev/sda")), "{done:?}");
    assert!(done.blocks.iter().all(|b| match b {
        Block::Assistant { text } => !text.contains("/dev/sda") && !text.starts_with("| "),
        _ => true,
    }));
    assert_eq!(r.daemon.calls(), ["list_disks"]);
    assert_eq!(r.daemon.logins(), 1);
    settled(&mut watching, &mut seen);

    // a front end that attaches afterwards gets the whole conversation
    let mut late = connect(&r, ClientKind::Balloon);
    open(&mut late);
    settled(&mut late, &mut seen);
    let all = serde_json::to_string(&seen).unwrap();
    assert!(!all.contains(PASSWORD), "{all}");
    assert!(all.contains("[hidden]"), "{all}");
    // and the language model and the embedding model never saw it
    assert!(!r.models.received().contains(PASSWORD));
    r.handle.stop();
    r.ended.join().unwrap();
}

#[test]
fn a_value_the_reply_asks_for_hidden_is_in_no_screen_and_reaches_only_the_daemon() {
    let r = rig(
        "secret",
        &[("network", json!({"action": "connect_wifi", "ssid": "Cafe"}))],
    );
    let (mut typing, mut watching) = (
        connect(&r, ClientKind::Window),
        connect(&r, ClientKind::Terminal),
    );
    let mut seen = Vec::new();
    open(&mut typing);
    let mut screen = settled(&mut typing, &mut seen);
    open(&mut watching);
    settled(&mut watching, &mut seen);
    say(&mut typing, screen.seq, CONNECT);
    // answer what is asked until the change ran: the login password at its prompt, the
    // passphrase at the one the reply ends with, "do it" at the confirmation
    let mut asked_for_the_value = false;
    for _ in 0..8 {
        screen = settled(&mut typing, &mut seen);
        settled(&mut watching, &mut seen);
        let said = texts(&screen).join("\n");
        let answer = match (&screen.input, said.as_str()) {
            (Input::Hidden, t) if t.starts_with("Password of tester") => PASSWORD,
            (Input::Hidden, _) => {
                asked_for_the_value = true;
                WIFI_SECRET
            }
            (_, t) if t.contains("do it") => "do it",
            // the scanned network is no saved connection: the request's words never make it certain, so
            // it is picked from the networks they point at (Rule N of the ninth round)
            (_, t) if t.contains("1. ‹Cafe› (a nearby network") => "1",
            _ => break,
        };
        say(&mut typing, screen.seq, answer);
    }
    assert!(
        asked_for_the_value,
        "the passphrase was never asked for hidden: {screen:?}"
    );
    let sent = r.daemon.requests.lock().unwrap().clone();
    let wifi = format!("{sent:?}");
    assert!(
        wifi.contains(WIFI_SECRET),
        "the daemon never got the passphrase"
    );
    let mut late = connect(&r, ClientKind::Balloon);
    open(&mut late);
    settled(&mut late, &mut seen);
    let all = serde_json::to_string(&seen).unwrap();
    for value in [PASSWORD, WIFI_SECRET] {
        assert!(!all.contains(value), "{all}");
        assert!(!r.models.received().contains(value));
    }
    r.handle.stop();
    r.ended.join().unwrap();
}

#[test]
fn cancel_at_a_hidden_prompt_gives_no_value_and_no_login_is_sent() {
    let r = rig("cancel", &[("disks", json!({"action": "list_disks"}))]);
    let mut c = connect(&r, ClientKind::Terminal);
    let mut seen = Vec::new();
    open(&mut c);
    let first = settled(&mut c, &mut seen);
    say(&mut c, first.seq, READ);
    let prompt = settled(&mut c, &mut seen);
    assert_eq!(prompt.input, Input::Hidden);
    c.send(&Request::Cancel {
        conversation: MAIN.into(),
        reply_to: prompt.seq,
    })
    .unwrap();
    let after = settled(&mut c, &mut seen);
    assert_eq!(after.input, Input::Line);
    // the reason is a sentence of our own since the thirteenth critic round (never the daemon's text): the
    // assistant's own block, no longer an untrusted one behind the gutter
    let why = after.blocks.iter().any(|b| {
        matches!(b, Block::Assistant { text } if text.contains("no password was given"))
    });
    assert!(why, "{after:?}");
    assert_eq!(r.daemon.requests.lock().unwrap().len(), 0);
    // the conversation goes on: the same request asks again, and the value now logs in
    say(&mut c, after.seq, READ);
    let again = settled(&mut c, &mut seen);
    assert_eq!(again.input, Input::Hidden);
    say(&mut c, again.seq, PASSWORD);
    let done = settled(&mut c, &mut seen);
    assert_eq!(done.input, Input::Line);
    assert_eq!(r.daemon.calls(), ["list_disks"]);
    r.handle.stop();
    r.ended.join().unwrap();
}

#[test]
fn a_destructive_confirmation_waits_for_its_word_and_a_cancel_there_drops_nothing() {
    let r = rig(
        "word",
        &[(
            "network",
            json!({"action": "forget_network", "connection": "cafe-wifi"}),
        )],
    );
    let mut c = connect(&r, ClientKind::Window);
    let mut seen = Vec::new();
    open(&mut c);
    let first = settled(&mut c, &mut seen);
    say(&mut c, first.seq, FORGET);
    let login = settled(&mut c, &mut seen);
    assert_eq!(login.input, Input::Hidden);
    say(&mut c, login.seq, PASSWORD);
    // the name was hidden from the model (no list was read when the request was redacted): the saved connection is asked
    let which = settled(&mut c, &mut seen);
    say(&mut c, which.seq, "cafe-wifi");
    let confirm = settled(&mut c, &mut seen);
    assert_eq!(
        confirm.input,
        Input::TypedWord {
            word: "cafe-wifi".into()
        },
        "{confirm:?}"
    );
    // a cancel at this question gives the same question back and sends nothing
    c.send(&Request::Cancel {
        conversation: MAIN.into(),
        reply_to: confirm.seq,
    })
    .unwrap();
    let kept = settled(&mut c, &mut seen);
    assert_eq!((&kept.blocks, &kept.input), (&Vec::new(), &confirm.input));
    // the word is what confirms: one call, no more
    say(&mut c, kept.seq, "cafe-wifi");
    settled(&mut c, &mut seen);
    let forgets = r
        .daemon
        .calls()
        .iter()
        .filter(|c| *c == "forget_network")
        .count();
    assert_eq!(forgets, 1);
    r.handle.stop();
    r.ended.join().unwrap();
}

#[test]
fn cancel_at_the_hidden_passphrase_drops_the_question_in_one_step_and_sends_no_value() {
    let r = rig(
        "wifi-cancel",
        &[("network", json!({"action": "connect_wifi", "ssid": "Cafe"}))],
    );
    let mut c = connect(&r, ClientKind::Terminal);
    let mut seen = Vec::new();
    open(&mut c);
    let first = settled(&mut c, &mut seen);
    say(&mut c, first.seq, CONNECT);
    // the login password is answered when it is asked, the scanned network is picked (Rule N: no
    // request's words make it certain); the hidden question of the request is not answered
    let passphrase = loop {
        let screen = settled(&mut c, &mut seen);
        let said = texts(&screen).join("\n");
        if said.contains("1. ‹Cafe› (a nearby network") {
            say(&mut c, screen.seq, "1");
            continue;
        }
        assert_eq!(screen.input, Input::Hidden, "{screen:?}");
        if said.starts_with("Password of tester") {
            say(&mut c, screen.seq, PASSWORD);
        } else {
            break screen;
        }
    };
    c.send(&Request::Cancel {
        conversation: MAIN.into(),
        reply_to: passphrase.seq,
    })
    .unwrap();
    // one cancel: the request is dropped, nothing was typed, so nothing was moved on with
    let after = settled(&mut c, &mut seen);
    assert_eq!(after.input, Input::Line, "{after:?}");
    assert_eq!(texts(&after), ["Cancelled. Nothing was run."], "{after:?}");
    assert!(!r.daemon.calls().iter().any(|c| c == "connect_wifi"));
    r.handle.stop();
    r.ended.join().unwrap();
}

#[test]
fn the_opening_screen_says_what_can_be_asked_and_how_to_cancel() {
    let r = rig("opening", &[]);
    let mut c = connect(&r, ClientKind::Terminal);
    open(&mut c);
    let first = settled(&mut c, &mut Vec::new());
    let said = texts(&first).join("\n");
    assert!(said.contains("in your own words"), "{first:?}");
    assert!(said.contains("cancel"), "{first:?}");
    assert_eq!(first.input, Input::Line);
    r.handle.stop();
    r.ended.join().unwrap();
}

#[test]
fn an_ambiguous_request_with_a_value_always_offers_its_options_as_input_choice() {
    // the language model names a different package action in each module: the request is ambiguous
    let r = rig(
        "ambiguous",
        &[
            ("packages_apk", json!({"action": "install_apk", "package": "vscode"})),
            ("packages_nix", json!({"action": "install_nix", "package": "vscode"})),
        ],
    );
    let mut c = connect(&r, ClientKind::Terminal);
    let mut seen = Vec::new();
    open(&mut c);
    let first = settled(&mut c, &mut seen);
    say(&mut c, first.seq, "install vscode");
    // the choice needs no list of ursine, so it comes before any login (the password is asked later, owner decision
    // of 2026-11-28)
    let asked = settled(&mut c, &mut seen);
    assert_ne!(asked.input, Input::Hidden, "the password was asked before the choice: {asked:?}");
    let Input::Choice { options } = &asked.input else {
        panic!("a choice was expected: {asked:?}");
    };
    assert!(options.len() >= 2 && options.iter().all(|o| !o.trim().is_empty()), "{options:?}");
    // the options travel in the input, not as numbered lines of the text
    for text in texts(&asked) {
        for line in text.lines() {
            let numbered = line.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            assert!(!numbered, "a numbered line in the text: {line}");
        }
    }
    r.handle.stop();
    r.ended.join().unwrap();
}
