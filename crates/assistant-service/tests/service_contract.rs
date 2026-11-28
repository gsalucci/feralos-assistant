//! The session service against its acceptance scenarios (`docs/designs/launcher-and-windows.md`),
//! with the stand-in engine. The first test is the service's half of the protocol's contract:
//! sent the front end's lines of `crates/assistant-proto/tests/contract.jsonl`, the real service
//! answers with the service's lines. Every wait here is a wait for a message; none is for time.

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

use assistant_proto::{
    write_line, Block, ByeReason, Client, ClientKind, ErrorCode, Event, Input, Request, Screen,
    ServerState, Typed, MAIN,
};
use assistant_service::serve::{
    bind, panic_line, run, Config, Engine, FakeEngine, Factory, Handle, Turn,
};
use assistant_service::supervise::{Probe, Spec};
use serde_json::Value;

const CONTRACT: &str = include_str!("../../assistant-proto/tests/contract.jsonl");
const SECRET: &str = "hunter2-secret";

/// The folder of one test's socket, removed with the test.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Service {
    _folder: Folder,
    socket: PathBuf,
    handle: Handle,
    ended: std::thread::JoinHandle<ByeReason>,
}

/// A service on a socket of its own. The idle time given is ten minutes: no test lasts that long,
/// and the one that needs the idle stop reports the idle time itself (`Handle::idle_elapsed`).
fn service(name: &str, servers: Vec<(Spec, Probe)>) -> Service {
    service_with(name, servers, FakeEngine::factory())
}

fn service_with(name: &str, servers: Vec<(Spec, Probe)>, factory: Factory) -> Service {
    // A socket path is at most 107 bytes, so not under the build folder, which can be deep: a
    // short folder of this test in the system's temporary folder.
    let folder = std::env::temp_dir().join(format!("fa-{}-{name}", std::process::id()));
    let socket = folder.join("s.sock");
    assert!(socket.as_os_str().len() <= 107, "{}", socket.display());
    let bound = bind(&socket).unwrap_or_else(|e| panic!("{e}"));
    let (started, handle) = channel();
    let ended = std::thread::spawn(move || {
        let config = Config {
            idle: Some(Duration::from_secs(600)),
            servers,
            factory,
            debug: assistant_service::debug::Recorder::off(),
        };
        run(bound, config, |handle| started.send(handle).unwrap())
    });
    Service {
        _folder: Folder(folder),
        socket,
        handle: handle.recv().unwrap(),
        ended,
    }
}

fn connect(s: &Service, kind: ClientKind) -> Client {
    Client::connect(&s.socket, kind).unwrap_or_else(|e| panic!("{e}"))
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

/// The next screen of the conversation that waits for something; what came before it is returned too.
fn settled(c: &mut Client, seen: &mut Vec<Event>) -> Screen {
    loop {
        let event = c
            .event()
            .unwrap()
            .expect("the service closed the connection");
        seen.push(event.clone());
        match event {
            Event::Screen(s) if s.input != Input::Busy => return s,
            _ => {}
        }
    }
}

fn until(c: &mut Client, mut wanted: impl FnMut(&Event) -> bool) -> Event {
    loop {
        let event = c
            .event()
            .unwrap()
            .expect("the service closed the connection");
        if wanted(&event) {
            return event;
        }
    }
}

#[test]
fn the_service_sent_the_front_ends_lines_answers_with_the_services_lines() {
    let s = service("contract", Vec::new());
    let mut stream = std::os::unix::net::UnixStream::connect(&s.socket).unwrap();
    let mut answers = std::io::BufReader::new(stream.try_clone().unwrap());
    for line in CONTRACT.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        if let Some(front) = v.get("front") {
            write_line(&mut stream, front).unwrap();
            continue;
        }
        let got: Event = assistant_proto::read_line(&mut answers)
            .unwrap()
            .unwrap_or_else(|| panic!("the service closed before: {line}"))
            .unwrap();
        assert_eq!(serde_json::to_value(&got).unwrap(), v["service"], "{line}");
    }
    assert_eq!(s.ended.join().unwrap(), ByeReason::Stopped);
}

#[test]
fn the_idle_time_stops_the_service_and_tells_the_front_ends() {
    let s = service("idle", Vec::new());
    let mut c = connect(&s, ClientKind::Terminal);
    open(&mut c);
    settled(&mut c, &mut Vec::new());
    s.handle.idle_elapsed();
    let reason = ByeReason::Idle;
    assert_eq!(c.event().unwrap(), Some(Event::Bye { reason }));
    assert_eq!(
        c.event().unwrap(),
        None,
        "the connection is closed after the goodbye"
    );
    assert_eq!(s.ended.join().unwrap(), ByeReason::Idle);
}

#[test]
fn two_front_ends_share_the_conversation_and_only_the_first_answer_to_a_screen_counts() {
    let s = service("two", Vec::new());
    let mut terminal = connect(&s, ClientKind::Terminal);
    open(&mut terminal);
    let first = settled(&mut terminal, &mut Vec::new());
    say(&mut terminal, first.seq, "choose");
    let asked = settled(&mut terminal, &mut Vec::new());
    // the window attaches later: one screen holds what was shown so far and what is waited for
    let mut window = connect(&s, ClientKind::Window);
    open(&mut window);
    let replay = settled(&mut window, &mut Vec::new());
    assert_eq!((replay.seq, &replay.input), (asked.seq, &asked.input));
    assert_eq!(replay.blocks.len(), 3, "{:?}", replay.blocks);
    // the window answers; both see the answer; the terminal's answer to the same screen is stale
    say(&mut window, replay.seq, "1");
    let echo = window.event().unwrap().expect("the echo of the answer");
    assert!(
        matches!(&echo, Event::Screen(s) if s.seq == asked.seq + 1),
        "{echo:?}"
    );
    say(&mut terminal, asked.seq, "2");
    let in_window = settled(&mut window, &mut Vec::new());
    let mut seen = Vec::new();
    let in_terminal = settled(&mut terminal, &mut seen);
    assert_eq!(in_window, in_terminal);
    let text = "You chose: Restart the service.".to_string();
    assert_eq!(in_window.blocks, vec![Block::Assistant { text }]);
    // the refusal and the answer come in either order: it was read above, or it comes next
    let refused = |e: &Event| matches!(e, Event::Error { .. });
    let stale = match seen.iter().find(|e| refused(e)) {
        Some(e) => e.clone(),
        None => until(&mut terminal, refused),
    };
    assert!(
        matches!(stale, Event::Error { code: ErrorCode::Stale, reply_to, .. } if reply_to == Some(asked.seq)),
        "{stale:?}"
    );
    s.handle.stop();
    assert_eq!(s.ended.join().unwrap(), ByeReason::Stopped);
}

#[test]
fn a_hidden_value_is_in_no_message_to_any_front_end_now_or_later() {
    let s = service("hidden", Vec::new());
    let (mut typing, mut watching) = (
        connect(&s, ClientKind::Window),
        connect(&s, ClientKind::Terminal),
    );
    open(&mut typing);
    let mut seen = Vec::new();
    let first = settled(&mut typing, &mut seen);
    open(&mut watching);
    settled(&mut watching, &mut seen);
    // once at a prompt the engine raises in the middle of a message, once at one a reply ends with
    for (message, answer) in [
        ("login", "Logged in."),
        ("password", "The password has 14 characters."),
    ] {
        let at = seen.iter().rev().find_map(|e| match e {
            Event::Screen(s) => Some(s.seq),
            _ => None,
        });
        say(&mut typing, at.unwrap_or(first.seq), message);
        let prompt = settled(&mut typing, &mut seen);
        assert_eq!(prompt.input, Input::Hidden);
        assert_eq!(settled(&mut watching, &mut seen).input, Input::Hidden);
        say(&mut typing, prompt.seq, SECRET);
        let done = settled(&mut typing, &mut seen);
        assert_eq!(
            done.blocks,
            vec![Block::Assistant {
                text: answer.into()
            }]
        );
        settled(&mut watching, &mut seen);
    }
    // a front end that attaches afterwards gets the whole conversation
    let mut late = connect(&s, ClientKind::Balloon);
    open(&mut late);
    settled(&mut late, &mut seen);
    let all = serde_json::to_string(&seen).unwrap();
    assert!(!all.contains(SECRET), "{all}");
    assert_eq!(all.matches("[hidden]").count(), 2 * 3, "{all}");
    s.handle.stop();
    s.ended.join().unwrap();
}

#[test]
fn a_front_end_that_disappears_at_a_question_leaves_the_question_for_the_next_one() {
    let s = service("gone", Vec::new());
    let mut first = connect(&s, ClientKind::Balloon);
    open(&mut first);
    let hello = settled(&mut first, &mut Vec::new());
    say(&mut first, hello.seq, "login");
    let asked = settled(&mut first, &mut Vec::new());
    assert_eq!(asked.input, Input::Hidden);
    drop(first);
    let mut second = connect(&s, ClientKind::Balloon);
    open(&mut second);
    let replay = settled(&mut second, &mut Vec::new());
    assert_eq!((replay.seq, &replay.input), (asked.seq, &Input::Hidden));
    say(&mut second, replay.seq, SECRET);
    let done = settled(&mut second, &mut Vec::new());
    assert_eq!(
        done.blocks,
        vec![Block::Assistant {
            text: "Logged in.".into()
        }]
    );
    s.handle.stop();
    s.ended.join().unwrap();
}

/// A model server for the test: it says that it listens and then stays, until it is killed.
fn stand_in_server(gate: std::sync::mpsc::Receiver<()>) -> (Spec, Probe) {
    let spec = Spec {
        name: "chat".into(),
        model: "chat.gguf".into(),
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            "echo 'srv listening on http://127.0.0.1:1'; exec tail -f /dev/null".into(),
        ],
        ready_marker: assistant_service::supervise::READY_MARKER.into(),
        socket: None,
    };
    // the health check answers when the test lets it: readiness is an event of the test
    let probe: Probe = Box::new(move || gate.recv().map_err(|e| e.to_string()));
    (spec, probe)
}

fn kill_server(c: &mut Client) {
    c.send(&Request::Status).unwrap();
    let Event::Status(status) = until(c, |e| matches!(e, Event::Status(_))) else {
        unreachable!()
    };
    assert_eq!(status.servers[0].state, ServerState::Ready);
    assert!(status.servers[0].memory_kib.is_some_and(|k| k > 0));
    let pid = status.servers[0]
        .pid
        .expect("a running server has a process");
    let killed = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
}

#[test]
fn a_model_server_that_ends_is_reported_started_again_once_and_then_reported_as_down() {
    let (healthy, gate) = channel();
    let s = service("crash", vec![stand_in_server(gate)]);
    let mut c = connect(&s, ClientKind::Window);
    assert!(!c.ready, "the health check has not answered yet");
    open(&mut c);
    healthy.send(()).unwrap();
    let ready = until(&mut c, |e| matches!(e, Event::Progress { ready: true, .. }));
    assert_eq!(
        ready,
        Event::Progress {
            text: "The language model is ready.".into(),
            ready: true
        }
    );
    // the conversation asked for while the servers started opens now
    assert_eq!(settled(&mut c, &mut Vec::new()).seq, 1);
    kill_server(&mut c);
    let again = until(&mut c, |e| matches!(e, Event::Progress { .. }));
    let text = "The language model stopped and is starting again…".to_string();
    assert_eq!(again, Event::Progress { text, ready: false });
    healthy.send(()).unwrap();
    until(&mut c, |e| matches!(e, Event::Progress { ready: true, .. }));
    // the second end is final
    kill_server(&mut c);
    let down = until(&mut c, |e| matches!(e, Event::Error { .. }));
    assert!(
        matches!(
            down,
            Event::Error {
                code: ErrorCode::ServerDown,
                ..
            }
        ),
        "{down:?}"
    );
    c.send(&Request::Status).unwrap();
    let Event::Status(status) = until(&mut c, |e| matches!(e, Event::Status(_))) else {
        unreachable!()
    };
    assert_eq!(
        (status.servers[0].state, status.servers[0].pid),
        (ServerState::Failed, None)
    );
    s.handle.stop();
    s.ended.join().unwrap();
}

#[test]
fn the_end_of_the_connection_after_a_stop_means_the_service_is_stopped() {
    let (healthy, gate) = channel();
    let s = service("stopped", vec![stand_in_server(gate)]);
    let mut c = connect(&s, ClientKind::Control);
    healthy.send(()).unwrap();
    until(&mut c, |e| matches!(e, Event::Progress { ready: true, .. }));
    c.send(&Request::Status).unwrap();
    let Event::Status(status) = until(&mut c, |e| matches!(e, Event::Status(_))) else {
        unreachable!()
    };
    let pid = status.servers[0].pid.expect("a running server has a process");
    c.send(&Request::Stop).unwrap();
    while c.event().is_ok_and(|e| e.is_some()) {}
    // nothing is waited for past the end of the connection: each of these already holds
    assert!(!s.socket.exists(), "the socket file outlives the connection");
    assert!(
        !std::path::Path::new(&format!("/proc/{pid}")).exists(),
        "the model server outlives the connection"
    );
    // (the lock is let go then too; `assistant stop` then `start` in crates/assistant/tests/launch.rs
    // checks it, in a process of its own: here another test of this process may be starting a
    // child, which holds a copy of the lock until it runs its program)
    s.ended.join().unwrap();
}

#[test]
fn the_socket_and_its_folder_are_the_users_alone_and_a_second_service_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let s = service("alone", Vec::new());
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&s.socket), 0o600);
    assert_eq!(mode(s.socket.parent().unwrap()), 0o700);
    let second = bind(&s.socket).map(|_| ()).unwrap_err();
    assert_eq!(second, "the assistant's service already runs");
    // the refusal took nothing from the service that runs
    let mut c = connect(&s, ClientKind::Control);
    c.send(&Request::Stop).unwrap();
    let reason = ByeReason::Stopped;
    assert_eq!(c.event().unwrap(), Some(Event::Bye { reason }));
    s.ended.join().unwrap();
}

#[test]
fn a_connection_without_the_greeting_of_this_version_is_refused_and_closed() {
    let s = service("greet", Vec::new());
    for first in [
        r#"{"type":"hello","protocol":2,"client":"window"}"#,
        r#"{"type":"status"}"#,
    ] {
        let mut stream = std::os::unix::net::UnixStream::connect(&s.socket).unwrap();
        let mut answers = std::io::BufReader::new(stream.try_clone().unwrap());
        let line: Value = serde_json::from_str(first).unwrap();
        write_line(&mut stream, &line).unwrap();
        let refused: Event = assistant_proto::read_line(&mut answers)
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(
            matches!(
                refused,
                Event::Error {
                    code: ErrorCode::Protocol,
                    ..
                }
            ),
            "{refused:?}"
        );
        let closed = assistant_proto::read_line::<Event>(&mut answers).unwrap();
        assert!(closed.is_none(), "{closed:?}");
    }
    s.handle.stop();
    s.ended.join().unwrap();
}

/// What the service sends a front end between its `welcome` and the answer to a `status` it asks
/// for at once: the service handles one message at a time, so everything it holds for a late
/// front end is in between.
fn sent_before_status(c: &mut Client) -> Vec<Event> {
    c.send(&Request::Status).unwrap();
    let mut events = Vec::new();
    loop {
        match c.event().unwrap().expect("the service closed the connection") {
            Event::Status(_) => return events,
            other => events.push(other),
        }
    }
}

#[test]
fn a_front_end_that_greets_late_gets_the_progress_it_missed() {
    let (healthy, gate) = channel();
    let s = service("late-progress", vec![stand_in_server(gate)]);
    let text = "Starting the language model…".to_string();
    let starting = Event::Progress {
        text: text.clone(),
        ready: false,
    };
    // the first front end saw it live (or in its own replay): the service has handled it now
    let mut first = connect(&s, ClientKind::Terminal);
    until(&mut first, |e| *e == starting);
    let mut late = connect(&s, ClientKind::Terminal);
    assert!(!late.ready);
    let missed = sent_before_status(&mut late);
    assert_eq!(missed, vec![starting]);
    // the health check answers, so the supervisor is not left inside it when the service stops
    healthy.send(()).unwrap();
    until(&mut late, |e| matches!(e, Event::Progress { ready: true, .. }));
    s.handle.stop();
    s.ended.join().unwrap();
}

#[test]
fn a_front_end_that_greets_after_a_server_failed_for_good_is_told_at_once() {
    let (_never, gate) = channel::<()>();
    let (mut spec, probe) = stand_in_server(gate);
    spec.program = "/bin/false".into();
    spec.args = Vec::new();
    let s = service("late-down", vec![(spec, probe)]);
    let mut first = connect(&s, ClientKind::Terminal);
    let down = |e: &Event| {
        matches!(
            e,
            Event::Error {
                code: ErrorCode::ServerDown,
                ..
            }
        )
    };
    until(&mut first, down);
    let mut late = connect(&s, ClientKind::Terminal);
    assert!(!late.ready);
    let missed = sent_before_status(&mut late);
    assert!(missed.iter().any(down), "{missed:?}");
    s.handle.stop();
    s.ended.join().unwrap();
}

/// An engine that opens fine and panics on the first line, with the line in the panic text.
struct Panics;

impl Engine for Panics {
    fn opening(&mut self) -> Turn {
        Turn {
            blocks: vec![Block::Assistant {
                text: "Hello.".into(),
            }],
            input: Input::Line,
        }
    }
    fn shown(&self, text: &str) -> String {
        text.to_string()
    }
    fn message(&mut self, text: &str, _now: u64) -> Turn {
        panic!("could not understand {text}");
    }
    fn cancel(&mut self, _now: u64) -> Turn {
        self.opening()
    }
}

#[test]
fn a_panic_in_an_engine_ends_its_conversation_with_an_error_and_the_log_never_holds_the_text() {
    // the hook of the service, with its lines sent to the test instead of the error stream
    let (lines, logged) = channel();
    let lines = std::sync::Mutex::new(lines);
    std::panic::set_hook(Box::new(move |info| {
        let _ = lines.lock().unwrap().send(panic_line(info));
    }));
    let factory: Factory = std::sync::Arc::new(|_host| Ok(Box::new(Panics) as Box<dyn Engine>));
    let s = service_with("panic", Vec::new(), factory);
    let mut c = connect(&s, ClientKind::Terminal);
    open(&mut c);
    let first = settled(&mut c, &mut Vec::new());
    say(&mut c, first.seq, SECRET);
    // not left working for ever: the front end is told, and the conversation is gone
    let failed = until(&mut c, |e| matches!(e, Event::Error { .. }));
    assert!(
        matches!(
            failed,
            Event::Error {
                code: ErrorCode::Engine,
                ..
            }
        ),
        "{failed:?}"
    );
    let line = logged.recv().unwrap();
    assert!(line.contains("panicked at"), "{line}");
    assert!(!line.contains(SECRET), "{line}");
    c.send(&Request::Status).unwrap();
    let Event::Status(status) = until(&mut c, |e| matches!(e, Event::Status(_))) else {
        unreachable!()
    };
    assert_eq!(status.conversations, 0);
    // the service goes on: the same name opens a new conversation
    open(&mut c);
    assert_eq!(settled(&mut c, &mut Vec::new()).seq, 1);
    s.handle.stop();
    s.ended.join().unwrap();
    let _ = std::panic::take_hook();
}
