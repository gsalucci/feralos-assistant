//! The engine behind the service writes the audit file of the person's state folder (`DialogueEngine::with`). This file
//! holds one test and so runs in a process of its own: it sets `XDG_STATE_HOME` before any thread of the test starts,
//! which no test sharing a process could do without racing. The rig is the part of `service_dialogue.rs` it needs.
#![allow(dead_code)]

mod standin;

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

use assistant::catalog::{builtin_tools, Catalog};
use assistant::dialogue::{Proposer, Ranker};
use assistant::engine::DialogueEngine;
use assistant::model::{HttpProposer, HttpRanker};
use assistant_proto::{Block, Client, ClientKind, Event, Input, Request, Screen, Typed, MAIN};
use assistant_service::serve::{bind, run, Config, Engine, Factory};
use serde_json::json;
use standin::{machine, Daemon, Models, PASSWORD};

const FORGET: &str = "please delete the saved network connection cafe-wifi";

fn factory(daemon: PathBuf, models: String) -> Factory {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    Arc::new(move |host| {
        let proposer: Box<dyn Proposer> = Box::new(HttpProposer::new(cat, builtin_tools(), &models, "model", 60));
        let ranker: Box<dyn Ranker> = Box::new(HttpRanker::new(&models, cat, 60));
        let engine = DialogueEngine::with(host, &daemon, "tester", proposer, ranker, None)?;
        Ok(Box::new(engine) as Box<dyn Engine>)
    })
}

fn say(c: &mut Client, reply_to: u64, text: &str) {
    c.send(&Request::Say { conversation: MAIN.into(), reply_to, text: Typed(text.into()) }).unwrap();
}

fn settled(c: &mut Client) -> Screen {
    loop {
        if let Event::Screen(s) = c.event().unwrap().expect("the service closed the connection") {
            if s.input != Input::Busy {
                return s;
            }
        }
    }
}

#[test]
fn the_engine_writes_the_audit_file_of_the_state_folder_with_one_line_and_no_password() {
    // a socket path is at most 107 bytes: a short folder in the system's temporary folder
    let folder = std::env::temp_dir().join(format!("fa-{}-ea", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let state = folder.join("state");
    std::fs::create_dir_all(&state).unwrap();
    // before the stand-ins and the service start any thread
    std::env::set_var("XDG_STATE_HOME", &state);

    let socket = folder.join("s.sock");
    let daemon = Daemon::start(Box::new(machine));
    let models = Models::start(&[("network", json!({"action": "forget_network", "connection": "cafe-wifi"}))]);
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
    let handle = handle.recv().unwrap();

    let mut c = Client::connect(&socket, ClientKind::Window).unwrap_or_else(|e| panic!("{e}"));
    c.send(&Request::Open { conversation: MAIN.to_string() }).unwrap();
    let first = settled(&mut c);
    say(&mut c, first.seq, FORGET);
    let login = settled(&mut c);
    assert_eq!(login.input, Input::Hidden);
    say(&mut c, login.seq, PASSWORD);
    let which = settled(&mut c);
    say(&mut c, which.seq, "cafe-wifi");
    // the confirmation is shown: the engine's dialogue has written the line of the question
    let confirm = settled(&mut c);
    assert!(matches!(confirm.input, Input::TypedWord { .. }), "{confirm:?}");
    assert!(confirm.blocks.iter().any(|b| matches!(b, Block::Assistant { .. })));
    handle.stop();
    ended.join().unwrap();

    let text = std::fs::read_to_string(state.join("feralos-assistant/audit.jsonl")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&folder);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text:?}");
    let line: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(line["how"], "proposed: confirmation shown", "{text}");
    assert!(!text.contains(PASSWORD), "{text}");
}
