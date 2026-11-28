//! The debug record of one real conversation (`docs/designs/debug-record.md`, sections 4, 6 and 8):
//! the service of `assistant-service` with `DialogueEngine` as its engine, the stand-in of ursine's
//! daemon and the stand-in model servers (`tests/standin`), and a record folder given to the
//! service. The test then reads the folder and rebuilds the conversation from it alone. Every
//! wait is for a message of the service; none is for time.

mod debug_support;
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
    Block, ByeReason, Client, ClientKind, Event, Input, Request, Screen, Typed, MAIN,
};
use assistant_service::debug::Recorder;
use assistant_service::serve::{bind, run, Config, Engine, Factory, Handle};
use debug_support::*;
use serde_json::{json, Value};
use standin::{machine, Answer, Daemon, Models, PASSWORD};
use ursine_api::Action;

const FORGET: &str = "please drop the saved network connection cafe-wifi";
const INSTALL: &str = "install hello with nix";
const JOB: &str = "9e1d44c07fa2b3a8";
const JOB_LINE: &str = "show the progress log of the background job 9e1d44c07fa2b3a8";
const CONNECT: &str = "connect to the wifi network Cafe";
/// A value typed at a hidden prompt of the request itself, not the login.
const WIFI_SECRET: &str = "cafe-passphrase-canary-7";

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    _folder: Folder,
    socket: PathBuf,
    /// Where the service was given its record.
    debug: PathBuf,
    handle: Handle,
    ended: Option<std::thread::JoinHandle<ByeReason>>,
    daemon: Daemon,
    models: Models,
}

fn factory(daemon: PathBuf, models: String) -> Factory {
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

/// What ursine's daemon answers: an install is accepted as a background job, and the job, read
/// later, ended with exit code 1 (the vscode that Nix refuses as unfree software).
fn ursine(action: &Action) -> Result<Value, ursine_api::ApiError> {
    match action {
        Action::Install { .. } => Ok(json!({"job_id": JOB})),
        Action::JobOutput { .. } => Ok(json!({
            "lines": "error: Refusing to evaluate package 'vscode-1.119.0' because it has an unfree license\njob 9e1d44c07fa2b3a8 exited 1\n",
            "offset": 131,
            "status": "done",
            "exit_code": 1,
            "truncated": false,
        })),
        other => machine(other),
    }
}

fn rig(name: &str, answers: &[(&str, Value)]) -> Rig {
    let folder = std::env::temp_dir().join(format!("fa-{}-rec{name}", std::process::id()));
    let socket = folder.join("s.sock");
    assert!(socket.as_os_str().len() <= 107, "{}", socket.display());
    let debug = folder.join("debug");
    let daemon = Daemon::start(Box::new(ursine) as Box<Answer>);
    let models = Models::start(answers);
    let bound = bind(&socket).unwrap_or_else(|e| panic!("{e}"));
    let recorder = Recorder::open(&debug).unwrap_or_else(|e| panic!("{e}"));
    let (started, handle) = channel();
    let factory = factory(daemon.path.clone(), models.url.clone());
    let ended = std::thread::spawn(move || {
        let config = Config {
            idle: Some(Duration::from_secs(600)),
            servers: Vec::new(),
            factory,
            debug: recorder,
        };
        run(bound, config, |handle| started.send(handle).unwrap())
    });
    Rig {
        _folder: Folder(folder),
        socket,
        debug,
        handle: handle.recv().unwrap(),
        ended: Some(ended),
        daemon,
        models,
    }
}

/// The person at a front end: the lines sent (hidden ones marked) and every event received.
struct Person {
    client: Client,
    seen: Vec<Event>,
    sent: Vec<(bool, String)>,
}

impl Person {
    fn at(r: &Rig) -> (Person, Screen) {
        let mut client = Client::connect(&r.socket, ClientKind::Window).unwrap();
        client
            .send(&Request::Open {
                conversation: MAIN.into(),
            })
            .unwrap();
        let mut p = Person {
            client,
            seen: Vec::new(),
            sent: Vec::new(),
        };
        let first = p.settled();
        (p, first)
    }

    fn settled(&mut self) -> Screen {
        loop {
            let event = self
                .client
                .event()
                .unwrap()
                .expect("the service closed the connection");
            self.seen.push(event.clone());
            if let Event::Screen(s) = event {
                if s.input != Input::Busy {
                    return s;
                }
            }
        }
    }

    fn say(&mut self, reply_to: u64, text: &str, hidden: bool) -> Screen {
        self.sent.push((hidden, text.to_string()));
        self.client
            .send(&Request::Say {
                conversation: MAIN.into(),
                reply_to,
                text: Typed(text.into()),
            })
            .unwrap();
        self.settled()
    }

    /// Sends `line`, then answers every question the dialogue asks until it waits for a plain
    /// line again: the login password and the passphrase at their hidden prompts, the option of
    /// the choice that has `pick` in it, the typed word, "do it".
    fn line(&mut self, screen: &Screen, line: &str, pick: &str) -> Screen {
        let mut screen = self.say(screen.seq, line, false);
        loop {
            let said = texts(&screen);
            let (answer, hidden) = match &screen.input {
                Input::Hidden if said.starts_with("Password of tester") => {
                    (PASSWORD.to_string(), true)
                }
                Input::Hidden => (WIFI_SECRET.to_string(), true),
                Input::Choice { options } => {
                    let n = options
                        .iter()
                        .position(|o| o.contains(pick))
                        .unwrap_or_else(|| panic!("no option with {pick:?} in {options:?}"));
                    ((n + 1).to_string(), false)
                }
                Input::TypedWord { word } => (word.clone(), false),
                Input::Line if said.contains("Which package do you want to install?") => {
                    ("hello".to_string(), false)
                }
                Input::Line if said.contains("Which background job?") => (JOB.to_string(), false),
                Input::Line if said.contains("do it") => ("do it".to_string(), false),
                // a question for a value, with the system's own entries listed: the person gives the first
                Input::Line if said.contains("\n1. ‹") => (first_entry(&said), false),
                _ => return screen,
            };
            screen = self.say(screen.seq, &answer, hidden);
        }
    }

    fn screens(&self) -> Vec<Value> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                Event::Screen(s) => Some(serde_json::to_value(s).unwrap()),
                _ => None,
            })
            .collect()
    }
}

/// The name of the first entry of a numbered list of the screen (`1. ‹name› ...`).
fn first_entry(said: &str) -> String {
    let rest = said.split("\n1. ‹").nth(1).unwrap();
    rest.split('›').next().unwrap().to_string()
}

fn texts(s: &Screen) -> String {
    s.blocks
        .iter()
        .map(|b| match b {
            Block::Assistant { text } => text.clone(),
            Block::Untrusted { lines } => lines.join("\n"),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Stops the service and returns the events of its one record.
fn finished(mut r: Rig) -> (Vec<Value>, Rig) {
    let ended = r.ended.take().unwrap();
    r.handle.stop();
    assert_eq!(ended.join().unwrap(), ByeReason::Stopped);
    let files = records(&r.debug);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_private(&r.debug);
    (events(&files[0]), r)
}

#[test]
fn one_conversation_can_be_rebuilt_from_the_record_alone() {
    let r = rig(
        "rebuild",
        &[
            (
                "packages_nix",
                json!({"action": "install_nix", "package": "hello"}),
            ),
            ("system", json!({"action": "job_output", "job_id": JOB})),
        ],
    );
    let (mut person, opening) = Person::at(&r);

    // a question with options, answered by its number, then the confirmation by its typed word
    let screen = person.line(&opening, FORGET, "Delete a saved network connection");
    // an install that ursine accepts as a job
    let screen = person.line(&screen, INSTALL, "");
    // the person asks how the job went: it ended with exit code 1
    let screen = person.line(&screen, JOB_LINE, "");
    let last = texts(&screen);
    assert!(
        last.contains("exited 1") || last.contains("unfree"),
        "the job's end was not shown: {last}"
    );

    let (events, r) = finished(r);

    // (1) every line the person sent, in order, hidden ones with no text
    let says: Vec<(bool, Option<String>)> = of_kind(&events, "say")
        .iter()
        .map(|e| {
            (
                e["hidden"].as_bool().unwrap(),
                e["text"].as_str().map(String::from),
            )
        })
        .collect();
    // the text is the line as the conversation showed it back: what was typed, where the dialogue's
    // own redaction did not replace a value of it by `[hidden]`
    let shown_back: Vec<String> = person
        .screens()
        .iter()
        .flat_map(|s| s["blocks"].as_array().unwrap().clone())
        .filter(|b| b["kind"] == "person")
        .map(|b| b["text"].as_str().unwrap().to_string())
        .collect();
    // a line is recorded once the dialogue has its shown text, which needs the lists of the machine
    // and so the login: the password's own record can come before the line that caused the question,
    // so the lines are compared apart from the hidden ones
    let typed: Vec<&String> = person.sent.iter().filter(|s| !s.0).map(|s| &s.1).collect();
    let shown: Vec<&String> = says.iter().filter_map(|s| s.1.as_ref()).collect();
    assert_eq!(says.iter().filter(|s| s.0).count(), person.sent.iter().filter(|s| s.0).count());
    assert!(says.iter().all(|s| s.0 != s.1.is_some()), "{says:?}");
    assert_eq!(shown.len(), typed.len(), "{says:?}");
    for (t, typed) in shown.iter().zip(&typed) {
        assert!(*t == *typed || t.contains("[hidden]"), "{t:?} for {typed:?}");
        assert!(shown_back.contains(*t), "{t:?} was not shown back");
    }
    let sent = &person.sent;
    assert!(
        sent.iter().any(|s| s.0),
        "the login password was never asked"
    );

    // (2) every screen the front end was sent, whole, equal; the options of the choice in them
    let recorded: Vec<Value> = of_kind(&events, "screen")
        .iter()
        .map(|e| json!({"conversation": e["conversation"], "seq": e["seq"], "blocks": e["blocks"], "input": e["input"]}))
        .collect();
    assert_eq!(recorded, person.screens());
    let choice = recorded
        .iter()
        .find(|s| s["input"]["kind"] == "choice")
        .expect("a choice screen");
    let options = choice["input"]["options"].as_array().unwrap();
    assert!(
        options.len() >= 2
            && options.iter().any(|o| o
                .as_str()
                .unwrap()
                .contains("Delete a saved network connection")),
        "{options:?}"
    );

    // (3) the routing of the install line
    let routes = of_kind(&events, "route");
    let route = routes
        .iter()
        .find(|e| e["line"].as_str().is_some_and(|l| l.contains("with nix")))
        .expect("a route event for the install line");
    let ranked = route["ranked"].as_array().unwrap();
    assert!(
        !ranked.is_empty() && ranked.iter().all(|p| p[0].is_string() && p[1].is_number()),
        "{route}"
    );
    assert!(route["route"]["kind"].is_string(), "{route}");

    // (4) every request to the language model equals the one the stand-in received, and has its
    // answer; the answer for the install names the action
    let received = |path: &str| -> Vec<Value> {
        r.models
            .received
            .lock()
            .unwrap()
            .iter()
            .filter_map(|l| l.strip_prefix(path)?.strip_prefix(' '))
            .map(|b| serde_json::from_str(b).unwrap())
            .collect()
    };
    let asked: Vec<Value> = of_kind(&events, "model_request")
        .iter()
        .map(|e| e["body"].clone())
        .collect();
    assert_eq!(asked, received("/v1/chat/completions"));
    assert!(!asked.is_empty());
    for request in of_kind(&events, "model_request") {
        let answers: Vec<&Value> = of_kind(&events, "model_answer")
            .into_iter()
            .filter(|a| a["call"] == request["call"])
            .collect();
        assert_eq!(answers.len(), 1, "no answer for {request}");
        assert_eq!(answers[0]["ok"], true, "{}", answers[0]);
    }
    let install = of_kind(&events, "model_request")
        .into_iter()
        .find(|e| e["body"]["response_format"]["json_schema"]["name"] == "packages_nix")
        .expect("the request of the packages_nix module");
    // the package name is a value of the line: the model is sent the line with it replaced
    let sent_to_model = install["body"]["messages"].to_string();
    assert!(sent_to_model.contains("install [hidden] with nix"), "{sent_to_model}");
    let answer = of_kind(&events, "model_answer")
        .into_iter()
        .find(|a| a["call"] == install["call"])
        .unwrap();
    assert!(
        answer["answer"]["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .contains("install_nix"),
        "{answer}"
    );

    // (5) every embedding request, with the texts it held
    let embedded: Vec<Value> = of_kind(&events, "embedding_request")
        .iter()
        .map(|e| e["inputs"].clone())
        .collect();
    let received_inputs: Vec<Value> = received("/v1/embeddings")
        .iter()
        .map(|b| b["input"].clone())
        .collect();
    assert_eq!(embedded, received_inputs);
    assert!(!embedded.is_empty());
    assert_eq!(of_kind(&events, "embedding_answer").len(), embedded.len());
    assert!(!of_kind(&events, "ranking").is_empty());

    // (6) every call to ursine, in order and number the daemon received, with arguments and answers
    let calls = of_kind(&events, "ursine_call");
    let actions: Vec<&str> = calls
        .iter()
        .map(|c| c["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, r.daemon.calls());
    assert!(!of_kind(&events, "ursine_login").is_empty());
    for call in &calls {
        let answers: Vec<&Value> = of_kind(&events, "ursine_answer")
            .into_iter()
            .filter(|a| a["call"] == call["call"])
            .collect();
        assert_eq!(answers.len(), 1, "no answer for {call}");
    }
    let by_action = |name: &str| {
        *calls
            .iter()
            .find(|c| c["action"] == name)
            .unwrap_or_else(|| panic!("no {name} in {actions:?}"))
    };
    let install_call = by_action("install_nix");
    assert_eq!(install_call["arguments"]["package"], "hello");
    let install_answer = of_kind(&events, "ursine_answer")
        .into_iter()
        .find(|a| a["call"] == install_call["call"])
        .unwrap();
    assert!(
        install_answer["answer"].to_string().contains(JOB),
        "{install_answer}"
    );
    let forget = by_action("forget_network");
    assert_eq!(forget["arguments"]["connection"], "cafe-wifi");
    assert_eq!(by_action("job_output")["arguments"]["job_id"], JOB);

    // (7) the jobs: accepted, then read as ended with exit code 1
    let jobs = of_kind(&events, "job");
    let started = jobs
        .iter()
        .find(|j| j["phase"] == "started")
        .expect("the job that was accepted");
    assert_eq!(
        (started["job_id"].as_str(), &started["call"]),
        (Some(JOB), &install_call["call"])
    );
    let read = jobs
        .iter()
        .find(|j| j["phase"] == "read")
        .expect("the job that was read");
    assert_eq!(read["job_id"], JOB);
    assert_eq!(read["status"], "done");
    assert_eq!(read["exit_code"], 1);

    // (8) the run ends, the daemon's password is nowhere, and each time is a UTC time in order
    let last = events.last().unwrap();
    assert_eq!(
        (last["event"].as_str(), last["reason"].as_str()),
        (Some("service_end"), Some("stopped"))
    );
    assert!(r.daemon.logins() >= 1);
    assert!(!contains(&all_bytes(&r.debug), PASSWORD));
    for e in &events {
        if e["event"] == "say"
            || e["event"] == "screen"
            || e["event"].as_str().is_some_and(|k| {
                k.starts_with("model_") || k.starts_with("ursine_") || k == "route"
            })
        {
            assert_eq!(e["conversation"], MAIN, "{e}");
        }
    }
}

#[test]
fn a_secret_value_is_in_no_byte_of_the_record_whatever_the_event() {
    let r = rig(
        "secret",
        &[("network", json!({"action": "connect_wifi", "ssid": "Cafe"}))],
    );
    let (mut person, opening) = Person::at(&r);
    let screen = person.line(&opening, CONNECT, "");
    assert_eq!(screen.input, Input::Line, "{screen:?}");
    assert!(
        person
            .sent
            .iter()
            .any(|(hidden, text)| *hidden && text == WIFI_SECRET),
        "the passphrase was never asked for hidden"
    );
    let (events, r) = finished(r);
    // the stand-in daemon did get both values: the test could have found them
    let sent = format!("{:?}", r.daemon.requests.lock().unwrap());
    assert!(
        sent.contains(WIFI_SECRET) && sent.contains(PASSWORD),
        "the daemon never got the values"
    );
    // the record has the call, with the secret argument hidden, and the hidden lines without text
    let wifi = of_kind(&events, "ursine_call")
        .into_iter()
        .find(|c| c["action"] == "connect_wifi")
        .expect("the connect_wifi call");
    assert!(wifi["arguments"].to_string().contains("[hidden]"), "{wifi}");
    let hidden_says = of_kind(&events, "say")
        .into_iter()
        .filter(|e| e["hidden"] == true)
        .count();
    assert_eq!(hidden_says, 2, "the password and the passphrase");
    // no byte of any file holds either value, in any event
    let bytes = all_bytes(&r.debug);
    assert!(contains(&bytes, "connect_wifi"), "the sweep read nothing");
    for value in [PASSWORD, WIFI_SECRET] {
        assert!(!contains(&bytes, value), "{value} is in the record");
        assert!(!r.models.received().contains(value));
    }
}
