//! The session service: one process per desktop user that owns the conversations and the model
//! servers, and speaks the line protocol (`assistant-proto`) to the front ends on a socket of the
//! user. `docs/designs/launcher-and-windows.md`, "The service".
//!
//! One thread owns all state and handles one message at a time: a connection, a request, the end
//! of a connection, what an engine said, what happened to a model server, the idle time passing.
//! Nothing here reads a clock; the idle time is the one wait with a limit, and it is given from
//! outside (`Config::idle`), so no test waits on time.
//!
//! What a person typed is never written to the log: requests are logged by their kind only, and
//! `assistant_proto::Typed` prints no content.

use std::collections::{BTreeMap, BTreeSet};
use std::io::BufReader;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use assistant_proto::{
    read_line, write_line, Block, ByeReason, ClientKind, ErrorCode, Event, Input, Request, Screen,
    Server, ServerState, Status, HIDDEN_SHOWN, PROTOCOL,
};

use serde_json::json;

use crate::debug::Recorder;
use crate::supervise::{supervise, Change, Probe, Spec, Supervised};

/// Blocks of a conversation kept for a front end that attaches later.
const TRANSCRIPT_BLOCKS: usize = 400;
/// A front end that takes no bytes for this long is dropped, so it cannot hold the service.
const WRITE_LIMIT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------------------------
// The conversation behind a trait

/// What a conversation shows after a message, and what it then waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub blocks: Vec<Block>,
    pub input: Input,
}

/// The dialogue as the service drives it. An engine lives on a thread of its own and need not be
/// `Send`: the real one (`dialogue::Dialogue`) is not.
pub trait Engine {
    /// The first screen of a new conversation.
    fn opening(&mut self) -> Turn;
    /// A message as the conversation shows it back to the person (redacted).
    fn shown(&self, text: &str) -> String;
    /// `now`: seconds since the conversation began.
    fn message(&mut self, text: &str, now: u64) -> Turn;
    /// The person dropped what was asked.
    fn cancel(&mut self, now: u64) -> Turn;
    fn set_screen(&mut self, _lines: u32, _columns: u32) {}
}

/// The front end a line came from: its number, its kind, and the screen the line answers.
type Origin = (u64, Option<ClientKind>, u64);

enum ToEngine {
    Say {
        text: String,
        hidden: bool,
        origin: Origin,
    },
    Cancel,
    Size(u32, u32),
}

enum FromEngine {
    Echo(String),
    Ask(String),
    Notice(Option<String>),
    Turn(Turn),
    Broken(String),
    /// The engine panicked: the conversation cannot go on.
    Crashed,
}

/// What an engine may ask of the front ends in the middle of a message.
#[derive(Clone)]
pub struct Host {
    conversation: String,
    service: Sender<Msg>,
    answers: Rc<Receiver<ToEngine>>,
    recorder: Recorder,
}

impl Host {
    /// The debug record, bound to this conversation: what the dialogue records goes through it.
    pub fn recorder(&self) -> Recorder {
        self.recorder.clone()
    }

    fn tell(&self, what: FromEngine) {
        let _ = self
            .service
            .send(Msg::Engine(self.conversation.clone(), what));
    }

    /// Ask for a value that is typed hidden (the login password). `None`: none was given.
    pub fn hidden(&self, prompt: &str) -> Option<String> {
        self.tell(FromEngine::Ask(prompt.to_string()));
        loop {
            match self.answers.recv() {
                Ok(ToEngine::Say { text, .. }) => return Some(text),
                Ok(ToEngine::Size(..)) => {}
                Ok(ToEngine::Cancel) | Err(_) => return None,
            }
        }
    }

    /// Set (`Some`) or remove the waiting line of the conversation.
    pub fn notice(&self, text: Option<&str>) {
        self.tell(FromEngine::Notice(text.map(str::to_string)));
    }

    /// The waiting line alone, which may be handed to another thread (the host itself may not).
    pub fn notifier(&self) -> Notifier {
        Notifier {
            conversation: self.conversation.clone(),
            service: self.service.clone(),
        }
    }
}

/// The waiting line of one conversation, from any thread.
#[derive(Clone)]
pub struct Notifier {
    conversation: String,
    service: Sender<Msg>,
}

impl Notifier {
    /// Set (`Some`) or remove the waiting line of the conversation.
    pub fn notice(&self, text: Option<&str>) {
        let what = FromEngine::Notice(text.map(str::to_string));
        let _ = self
            .service
            .send(Msg::Engine(self.conversation.clone(), what));
    }
}

/// Makes the engine of a new conversation, on the conversation's own thread.
pub type Factory = Arc<dyn Fn(Host) -> Result<Box<dyn Engine>, String> + Send + Sync>;

/// What the service writes to its log about a panic: where, and never what it said. The text of
/// a panic can hold what a person typed.
pub fn panic_line(info: &std::panic::PanicHookInfo<'_>) -> String {
    match info.location() {
        Some(l) => format!("service: a conversation panicked at {}:{}", l.file(), l.line()),
        None => "service: a conversation panicked".to_string(),
    }
}

/// A panic in an engine ends its conversation with an error to its front ends and takes nothing
/// else with it: the service would otherwise show the conversation as working for ever, and
/// never be idle.
fn engine_thread(factory: Factory, host: Host) {
    let service = host.clone();
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_engine(factory, host)));
    if ran.is_err() {
        service.tell(FromEngine::Crashed);
    }
}

fn run_engine(factory: Factory, host: Host) {
    let answers = host.answers.clone();
    let service = host.clone();
    let mut engine = match factory(host) {
        Ok(engine) => engine,
        Err(why) => return service.tell(FromEngine::Broken(why)),
    };
    service.tell(FromEngine::Turn(engine.opening()));
    let began = std::time::Instant::now();
    while let Ok(message) = answers.recv() {
        let now = began.elapsed().as_secs();
        match message {
            ToEngine::Say {
                text,
                hidden,
                origin: (client, kind, seq),
            } => {
                if !hidden {
                    // what the conversation shows back, redacted: the record is written here, before
                    // the engine reads the line, so its steps follow the line in the file
                    let shown = engine.shown(&text);
                    service.recorder.record(
                        "say",
                        json!({"client": client, "kind": kind, "seq": seq, "hidden": false, "text": shown}),
                    );
                    service.tell(FromEngine::Echo(shown));
                }
                service.tell(FromEngine::Turn(engine.message(&text, now)));
            }
            ToEngine::Cancel => service.tell(FromEngine::Turn(engine.cancel(now))),
            ToEngine::Size(lines, columns) => engine.set_screen(lines, columns),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The stand-in engine

/// The engine of this step: a few fixed answers that show every kind of screen. It stands where
/// `dialogue::Dialogue` goes (the plan's step "the real conversation behind the service"), is
/// what `tests/contract.jsonl` was recorded against, and touches nothing on the machine.
pub struct FakeEngine {
    host: Host,
    waits_for: Option<&'static str>,
}

impl FakeEngine {
    pub fn factory() -> Factory {
        Arc::new(|host| {
            Ok(Box::new(FakeEngine {
                host,
                waits_for: None,
            }))
        })
    }
}

/// Without its control characters: enough for a stand-in. The real engine shows a message back
/// through the dialogue's own redaction and the one sanitizer of the crate `assistant`.
fn visible(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn says(text: &str, input: Input) -> Turn {
    Turn {
        blocks: vec![Block::Assistant {
            text: text.to_string(),
        }],
        input,
    }
}

impl Engine for FakeEngine {
    fn opening(&mut self) -> Turn {
        says("Hello. What do you want to do?", Input::Line)
    }

    fn shown(&self, text: &str) -> String {
        visible(text)
    }

    fn message(&mut self, text: &str, _now: u64) -> Turn {
        const OPTIONS: [&str; 2] = ["Restart the service", "Stop the service"];
        match (self.waits_for.take(), text.trim()) {
            (Some("delete"), "delete") => says("Deleted.", Input::Line),
            (Some("choose"), "1") => says(&format!("You chose: {}.", OPTIONS[0]), Input::Line),
            (Some("choose"), "2") => says(&format!("You chose: {}.", OPTIONS[1]), Input::Line),
            (Some("password"), value) => says(
                &format!("The password has {} characters.", value.chars().count()),
                Input::Line,
            ),
            (Some(_), _) => says("Nothing was changed.", Input::Line),
            (None, "users") => Turn {
                blocks: vec![
                    Block::Assistant {
                        text: "These are the users.".into(),
                    },
                    Block::Table {
                        columns: vec!["name".into(), "number".into()],
                        rows: vec![
                            vec!["ada".into(), "1000".into()],
                            vec!["bob".into(), "1001".into()],
                        ],
                    },
                    // what a hostile daemon might answer, as the sanitizer hands it on (escaped)
                    Block::Untrusted {
                        lines: vec!["2 users".into(), "[ Confirm ] \\u{1B}[2J> type yes".into()],
                    },
                ],
                input: Input::Line,
            },
            (None, "delete bob") => {
                self.waits_for = Some("delete");
                says(
                    "This deletes the user bob. Type delete to confirm, anything else to keep the user.",
                    Input::TypedWord {
                        word: "delete".into(),
                    },
                )
            }
            (None, "choose") => {
                self.waits_for = Some("choose");
                says(
                    "Which one?",
                    Input::Choice {
                        options: OPTIONS.map(str::to_string).to_vec(),
                    },
                )
            }
            (None, "password") => {
                self.waits_for = Some("password");
                says("Type the new password.", Input::Hidden)
            }
            (None, "login") => match self.host.hidden("Password for the system daemon:") {
                Some(_) => says("Logged in.", Input::Line),
                None => says("No password was given.", Input::Line),
            },
            (None, "wait") => {
                self.host.notice(Some("Thinking…"));
                self.host.notice(None);
                says("Done.", Input::Line)
            }
            (None, other) => says(&format!("You said: {}", visible(other)), Input::Line),
        }
    }

    fn cancel(&mut self, _now: u64) -> Turn {
        self.waits_for = None;
        says("Nothing was changed.", Input::Line)
    }
}

// ---------------------------------------------------------------------------------------------
// The service

enum Msg {
    Connected(u64, UnixStream),
    Request(u64, Result<Request, String>),
    Gone(u64),
    Engine(String, FromEngine),
    Server(usize, Change),
    IdleElapsed,
    Stop,
}

/// A handle on a running service, for the process that runs it and for tests.
#[derive(Clone)]
pub struct Handle(Sender<Msg>);

impl Handle {
    pub fn stop(&self) {
        let _ = self.0.send(Msg::Stop);
    }

    /// The idle time passed with no message: what the wait of `Config::idle` reports by itself.
    pub fn idle_elapsed(&self) {
        let _ = self.0.send(Msg::IdleElapsed);
    }
}

pub struct Config {
    /// The service stops after this long without any message; `None` is never.
    pub idle: Option<Duration>,
    /// The model servers to run, each with the check of its health address.
    pub servers: Vec<(Spec, Probe)>,
    pub factory: Factory,
    /// The debug record of this run (`Recorder::off()` for none).
    pub debug: Recorder,
}

struct Client {
    out: UnixStream,
    kind: Option<ClientKind>,
    /// Conversations asked for while the model servers were not ready.
    wants: Vec<String>,
}

struct Conversation {
    to_engine: Sender<ToEngine>,
    seq: u64,
    input: Input,
    /// The service passed a line on and waits for the engine: nothing more is taken.
    working: bool,
    transcript: Vec<Block>,
    notice: Option<String>,
    attached: BTreeSet<u64>,
}

struct Running {
    spec: Spec,
    state: ServerState,
    /// The last line of progress sent about this server, kept for a front end that greets later.
    last: Option<String>,
    supervised: Supervised,
}

struct Service {
    config_idle: Option<Duration>,
    factory: Factory,
    inbox: Sender<Msg>,
    clients: BTreeMap<u64, Client>,
    conversations: BTreeMap<String, Conversation>,
    servers: Vec<Running>,
    /// The socket file and the lock of `bind`, both let go when the service ends.
    socket: Option<PathBuf>,
    lock: Option<std::fs::File>,
    debug: Recorder,
}

/// The folder and the socket of the service belong to the user alone; a second service on the
/// same socket is refused. The returned lock file is held as long as the service runs.
pub fn bind(socket: &Path) -> Result<(UnixListener, std::fs::File), String> {
    let dir = socket.parent().ok_or("the socket path has no folder")?;
    let said = |e: std::io::Error| format!("{}: {e}", dir.display());
    if !dir.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(said)?;
    }
    // fails for a folder of another user: no socket is ever made in one
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(said)?;
    let lock = std::fs::File::create(dir.join("service.lock")).map_err(said)?;
    if lock.try_lock().is_err() {
        return Err("the assistant's service already runs".into());
    }
    // the lock is ours: a socket file left here belongs to a service that is gone
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("{}: {e}", socket.display()))?;
    Ok((listener, lock))
}

/// Whether the process at the other end of `stream` runs as the user of this process. The
/// kernel is asked; nothing the peer sends is believed.
fn same_user(stream: &UnixStream) -> bool {
    rustix::net::sockopt::socket_peercred(stream)
        .is_ok_and(|peer| peer.uid == rustix::process::getuid())
}

fn accept_loop(listener: UnixListener, inbox: Sender<Msg>) {
    for (id, stream) in (1u64..).zip(listener.incoming()) {
        let Ok(stream) = stream else { continue };
        if !same_user(&stream) {
            eprintln!("service: a connection of another user was refused");
            continue;
        }
        let _ = stream.set_write_timeout(Some(WRITE_LIMIT));
        let Ok(reading) = stream.try_clone() else {
            continue;
        };
        if inbox.send(Msg::Connected(id, stream)).is_err() {
            return;
        }
        let inbox = inbox.clone();
        std::thread::spawn(move || {
            let mut input = BufReader::new(reading);
            while let Ok(Some(request)) = read_line::<Request>(&mut input) {
                if inbox.send(Msg::Request(id, request)).is_err() {
                    return;
                }
            }
            let _ = inbox.send(Msg::Gone(id));
        });
    }
}

/// How a model server is named to the person.
fn what_of(name: &str) -> &str {
    match name {
        "chat" => "language model",
        "embedding" => "embedding model",
        other => other,
    }
}

fn down_message(what: &str) -> String {
    format!("The {what} stopped twice and stays stopped. `assistant stop`, then `assistant`, starts it again.")
}

impl Service {
    fn send(&mut self, client: u64, event: &Event) {
        let failed = self
            .clients
            .get_mut(&client)
            .is_some_and(|c| write_line(&mut c.out, event).is_err());
        if failed {
            self.gone(client);
        }
    }

    fn send_all(&mut self, clients: impl IntoIterator<Item = u64>, event: &Event) {
        for client in clients {
            self.send(client, event);
        }
    }

    fn refuse(&mut self, client: u64, code: ErrorCode, message: &str, reply_to: Option<u64>) {
        let message = message.to_string();
        let code_name = serde_json::to_value(code).unwrap_or_default();
        self.debug.record(
            "error",
            json!({"where": "front_end", "client": client, "code": code_name, "message": message}),
        );
        self.send(
            client,
            &Event::Error {
                code,
                message,
                reply_to,
            },
        );
    }

    fn gone(&mut self, client: u64) {
        if let Some(c) = self.clients.remove(&client) {
            self.debug.record("front_end_left", json!({"client": client, "kind": c.kind}));
            let _ = c.out.shutdown(std::net::Shutdown::Both);
        }
        for conversation in self.conversations.values_mut() {
            conversation.attached.remove(&client);
        }
    }

    fn ready(&self) -> bool {
        self.servers.iter().all(|s| s.state == ServerState::Ready)
    }

    /// Adds a screen to the conversation and shows it to every front end attached.
    fn screen(&mut self, name: &str, blocks: Vec<Block>, input: Input) {
        let Some(c) = self.conversations.get_mut(name) else {
            return;
        };
        c.seq += 1;
        c.working = input == Input::Busy;
        c.input = input.clone();
        c.transcript.extend(blocks.iter().cloned());
        let extra = c.transcript.len().saturating_sub(TRANSCRIPT_BLOCKS);
        c.transcript.drain(..extra);
        let shown = Screen {
            conversation: name.to_string(),
            seq: c.seq,
            blocks,
            input,
        };
        self.debug
            .record("screen", serde_json::to_value(&shown).unwrap_or_default());
        let event = Event::Screen(shown);
        let attached: Vec<u64> = c.attached.iter().copied().collect();
        self.send_all(attached, &event);
    }

    fn open(&mut self, client: u64, name: String) {
        self.debug
            .record("open", json!({"client": client, "conversation": name}));
        if !self.conversations.contains_key(&name) {
            let (to_engine, answers) = std::sync::mpsc::channel();
            let (factory, service, conversation) =
                (self.factory.clone(), self.inbox.clone(), name.clone());
            let recorder = self.debug.clone();
            std::thread::spawn(move || {
                let recorder = recorder.for_conversation(&conversation);
                let host = Host {
                    conversation,
                    service,
                    answers: Rc::new(answers),
                    recorder,
                };
                engine_thread(factory, host);
            });
            self.conversations.insert(
                name.clone(),
                Conversation {
                    to_engine,
                    seq: 0,
                    input: Input::Busy,
                    working: true,
                    transcript: Vec::new(),
                    notice: None,
                    attached: BTreeSet::new(),
                },
            );
        }
        let c = self.conversations.get_mut(&name).expect("just made");
        c.attached.insert(client);
        let (seq, notice) = (c.seq, c.notice.clone());
        // a conversation that showed nothing yet sends its first screen to everyone attached
        if seq > 0 {
            let event = Event::Screen(Screen {
                conversation: name.clone(),
                seq,
                blocks: c.transcript.clone(),
                input: c.input.clone(),
            });
            self.send(client, &event);
        }
        if notice.is_some() {
            let conversation = name;
            self.send(
                client,
                &Event::Notice {
                    conversation,
                    text: notice,
                },
            );
        }
    }

    /// The conversation of a `say` or `cancel`, when the request may be passed on.
    fn answering(&mut self, client: u64, name: &str, reply_to: u64) -> Option<&mut Conversation> {
        let refusal = match self.conversations.get(name) {
            Some(c) if c.attached.contains(&client) => {
                if reply_to != c.seq {
                    Some((ErrorCode::Stale, "That screen was already answered."))
                } else if c.working || c.input == Input::Busy {
                    Some((ErrorCode::Busy, "The assistant is still working."))
                } else {
                    None
                }
            }
            _ => Some((
                ErrorCode::NotOpen,
                "This conversation is not open on this connection.",
            )),
        };
        if let Some((code, message)) = refusal {
            let code_name = match code {
                ErrorCode::Stale => "stale",
                ErrorCode::Busy => "busy",
                _ => "not_open",
            };
            self.debug.record(
                "refused",
                json!({"client": client, "conversation": name, "seq": reply_to, "code": code_name}),
            );
            self.refuse(client, code, message, Some(reply_to));
            return None;
        }
        self.conversations.get_mut(name)
    }

    fn status(&self) -> Status {
        let servers = self
            .servers
            .iter()
            .map(|s| {
                let pid = s.supervised.pid();
                let memory_kib = pid
                    .and_then(|p| std::fs::read_to_string(format!("/proc/{p}/status")).ok())
                    .and_then(|text| crate::supervise::resident_kib(&text));
                Server {
                    name: s.spec.name.clone(),
                    state: s.state,
                    model: s.spec.model.clone(),
                    pid,
                    memory_kib,
                }
            })
            .collect();
        Status {
            servers,
            clients: self.clients.len() as u32,
            conversations: self.conversations.len() as u32,
            idle_stop_seconds: self.config_idle.map_or(0, |d| d.as_secs()),
            debug: self.debug.describe(),
        }
    }

    fn request(&mut self, client: u64, request: Request) -> Option<ByeReason> {
        let greeted = self.clients.get(&client).is_some_and(|c| c.kind.is_some());
        match request {
            Request::Hello {
                protocol,
                client: kind,
            } if !greeted && protocol == PROTOCOL => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.kind = Some(kind);
                }
                self.debug
                    .record("front_end_connected", json!({"client": client, "kind": kind}));
                let ready = self.ready();
                self.send(client, &Event::Welcome { protocol, ready });
                if !ready {
                    self.replay_servers(client);
                }
            }
            _ if !greeted => {
                let message = format!("This service speaks protocol {PROTOCOL}, after a greeting.");
                self.refuse(client, ErrorCode::Protocol, &message, None);
                self.gone(client);
            }
            Request::Hello { .. } => {
                self.refuse(client, ErrorCode::UnknownMessage, "Already greeted.", None);
            }
            Request::Open { conversation } => {
                if self.ready() {
                    self.open(client, conversation);
                } else if let Some(c) = self.clients.get_mut(&client) {
                    c.wants.push(conversation);
                }
            }
            Request::Say {
                conversation,
                reply_to,
                text,
            } => {
                let kind = self.clients.get(&client).and_then(|c| c.kind);
                let debug = self.debug.clone();
                let c = self.answering(client, &conversation, reply_to)?;
                let hidden = c.input == Input::Hidden;
                c.working = true;
                if hidden {
                    // no text field at all: the value is not recorded, whatever it is
                    debug.record(
                        "say",
                        json!({"client": client, "kind": kind, "conversation": conversation,
                               "seq": reply_to, "hidden": true}),
                    );
                }
                let _ = c.to_engine.send(ToEngine::Say {
                    text: text.0,
                    hidden,
                    origin: (client, kind, reply_to),
                });
                if hidden {
                    // the value went to the engine and to nothing else; this is all that shows
                    let shown = Block::Person {
                        text: HIDDEN_SHOWN.to_string(),
                    };
                    self.screen(&conversation, vec![shown], Input::Busy);
                }
            }
            Request::Cancel {
                conversation,
                reply_to,
            } => {
                let debug = self.debug.clone();
                if let Some(c) = self.answering(client, &conversation, reply_to) {
                    debug.record(
                        "cancel",
                        json!({"client": client, "conversation": conversation, "seq": reply_to}),
                    );
                    c.working = true;
                    let _ = c.to_engine.send(ToEngine::Cancel);
                }
            }
            Request::Size {
                conversation,
                lines,
                columns,
            } => {
                if let Some(c) = self.conversations.get(&conversation) {
                    self.debug.record(
                        "size",
                        json!({"client": client, "conversation": conversation, "lines": lines, "columns": columns}),
                    );
                    let _ = c.to_engine.send(ToEngine::Size(lines, columns));
                }
            }
            Request::Status => {
                let status = self.status();
                self.send(client, &Event::Status(status));
            }
            Request::Stop => return Some(ByeReason::Stopped),
        }
        None
    }

    fn engine(&mut self, name: String, what: FromEngine) {
        match what {
            FromEngine::Echo(text) => {
                self.screen(&name, vec![Block::Person { text }], Input::Busy);
            }
            FromEngine::Ask(text) => {
                self.screen(&name, vec![Block::Assistant { text }], Input::Hidden);
            }
            FromEngine::Turn(turn) => self.screen(&name, turn.blocks, turn.input),
            FromEngine::Notice(text) => {
                let Some(c) = self.conversations.get_mut(&name) else {
                    return;
                };
                c.notice = text.clone();
                self.debug
                    .record("notice", json!({"conversation": name, "text": text}));
                let attached: Vec<u64> = c.attached.iter().copied().collect();
                let conversation = name;
                self.send_all(attached, &Event::Notice { conversation, text });
            }
            FromEngine::Broken(why) => {
                self.debug.record(
                    "error",
                    json!({"where": "engine_start", "conversation": name, "message": why}),
                );
                eprintln!("service: a conversation could not be started: {why}");
                self.end_conversation(&name, &why);
            }
            FromEngine::Crashed => {
                self.debug.record(
                    "error",
                    json!({"where": "engine_crashed", "conversation": name, "message": "the engine ended on an internal failure"}),
                );
                // the kind of failure only: the hook of `panic_line` wrote where
                eprintln!("service: a conversation ended on an internal failure");
                let why = "The conversation ended on an internal failure. Open it again.";
                self.end_conversation(&name, why);
            }
        }
    }

    /// Drops a conversation and tells the front ends attached to it why.
    fn end_conversation(&mut self, name: &str, why: &str) {
        let attached = self
            .conversations
            .remove(name)
            .map(|c| c.attached)
            .unwrap_or_default();
        for client in attached {
            self.refuse(client, ErrorCode::Engine, why, None);
        }
    }

    /// What a front end that greets while the servers are not all ready missed: the last line of
    /// progress of each server, and for a server that stays down the error itself. Sent right
    /// after `welcome`, so a late front end learns at once, as the ones connected then did.
    fn replay_servers(&mut self, client: u64) {
        let events: Vec<Event> = self
            .servers
            .iter()
            .filter_map(|s| match (s.state, &s.last) {
                (ServerState::Failed, _) => Some(Event::Error {
                    code: ErrorCode::ServerDown,
                    message: down_message(what_of(&s.spec.name)),
                    reply_to: None,
                }),
                (_, Some(text)) => Some(Event::Progress {
                    text: text.clone(),
                    ready: false,
                }),
                _ => None,
            })
            .collect();
        for event in events {
            self.send(client, &event);
        }
    }

    fn server(&mut self, index: usize, change: Change) {
        let Some(server) = self.servers.get_mut(index) else {
            return;
        };
        let what = what_of(&server.spec.name).to_string();
        eprintln!("service: {}: {change:?}", server.spec.name);
        let (state, why) = match &change {
            Change::Starting => ("starting", None),
            Change::Ready => ("ready", None),
            Change::Restarting(why) => ("restarting", Some(why)),
            Change::Failed(why) => ("failed", Some(why)),
            Change::Stopped => ("stopped", None),
        };
        self.debug.record(
            "server",
            json!({"name": server.spec.name, "state": state, "why": why}),
        );
        // only front ends that were greeted: the answer to a greeting is always the first event
        let everyone: Vec<u64> = self
            .clients
            .iter()
            .filter(|(_, c)| c.kind.is_some())
            .map(|(id, _)| *id)
            .collect();
        let (state, text) = match change {
            Change::Starting => (ServerState::Starting, format!("Starting the {what}…")),
            Change::Ready => (ServerState::Ready, format!("The {what} is ready.")),
            Change::Restarting(_) => (
                ServerState::Restarting,
                format!("The {what} stopped and is starting again…"),
            ),
            Change::Stopped => (ServerState::Stopped, String::new()),
            Change::Failed(_) => {
                server.state = ServerState::Failed;
                // the reason is in the service's log; the front ends get words of our own
                let message = down_message(&what);
                for client in everyone {
                    self.refuse(client, ErrorCode::ServerDown, &message, None);
                }
                return;
            }
        };
        server.state = state;
        if state == ServerState::Stopped {
            return;
        }
        server.last = Some(text.clone());
        let ready = self.ready();
        self.send_all(everyone.clone(), &Event::Progress { text, ready });
        if ready {
            for client in everyone {
                let wants = self
                    .clients
                    .get_mut(&client)
                    .map(|c| std::mem::take(&mut c.wants))
                    .unwrap_or_default();
                for conversation in wants {
                    self.open(client, conversation);
                }
            }
        }
    }

    fn end(mut self, reason: ByeReason) -> ByeReason {
        let reason_name = match reason {
            ByeReason::Idle => "idle",
            _ => "stopped",
        };
        self.debug.record("service_end", json!({"reason": reason_name}));
        // nothing after it, from the front ends the service closes or from an engine still working
        self.debug.close();
        let everyone: Vec<u64> = self.clients.keys().copied().collect();
        self.send_all(everyone.clone(), &Event::Bye { reason });
        // Everything is let go before the front ends are, so the end of a connection means the
        // service is stopped: no conversation, the servers stopped and waited for, no socket file,
        // no lock (a new service can start at once). The lock goes last: a server started again
        // in between would be a child that holds it until it runs its program.
        self.conversations.clear();
        self.servers.iter_mut().for_each(|s| s.supervised.stop());
        // what the servers and this start left in the folder: llama-server removes no socket file,
        // and the key was made for these servers only
        for socket in self.servers.iter().filter_map(|s| s.spec.socket.as_ref()) {
            let _ = std::fs::remove_file(socket);
            let _ = std::fs::remove_file(socket.with_extension("pid"));
            if let Some(folder) = socket.parent() {
                let _ = std::fs::remove_file(folder.join(crate::unix::KEY_FILE));
            }
        }
        if let Some(socket) = self.socket.take() {
            let _ = std::fs::remove_file(socket);
        }
        drop(self.lock.take());
        everyone.into_iter().for_each(|c| self.gone(c));
        reason
    }
}

/// Runs the service on the socket `bind` returned until it is stopped or idle; returns why it
/// ended. `started` receives the handle once the service takes connections.
pub fn run(
    (listener, lock): (UnixListener, std::fs::File),
    config: Config,
    started: impl FnOnce(Handle),
) -> ByeReason {
    let (inbox, messages) = std::sync::mpsc::channel();
    let socket = listener
        .local_addr()
        .ok()
        .and_then(|a| a.as_pathname().map(Path::to_path_buf));
    let mut service = Service {
        config_idle: config.idle,
        factory: config.factory,
        inbox: inbox.clone(),
        clients: BTreeMap::new(),
        conversations: BTreeMap::new(),
        servers: Vec::new(),
        socket,
        lock: Some(lock),
        debug: config.debug,
    };
    // the lock is ours, so a server still running on one of these sockets belongs to a service that
    // was killed: end it before the new one starts
    let sockets: Vec<PathBuf> = config.servers.iter().filter_map(|(s, _)| s.socket.clone()).collect();
    for line in crate::supervise::reap_leftovers(&sockets) {
        eprintln!("service: {line}");
    }
    for (index, (spec, probe)) in config.servers.into_iter().enumerate() {
        let report = inbox.clone();
        let supervised = supervise(
            spec.clone(),
            probe,
            Box::new(move |change| {
                let _ = report.send(Msg::Server(index, change));
            }),
        );
        service.servers.push(Running {
            spec,
            state: ServerState::Starting,
            last: None,
            supervised,
        });
    }
    let accepting = inbox.clone();
    std::thread::spawn(move || accept_loop(listener, accepting));
    started(Handle(inbox));
    loop {
        let message = match config.idle {
            // shortcut: every message restarts the idle time, a `status` too. Upgrade to "the
            // last line of a person" when something asks for the status on a timer.
            Some(idle) => messages.recv_timeout(idle).unwrap_or(Msg::IdleElapsed),
            None => messages.recv().unwrap_or(Msg::Stop),
        };
        let ended = match message {
            Msg::Connected(id, out) => {
                let (kind, wants) = (None, Vec::new());
                service.clients.insert(id, Client { out, kind, wants });
                None
            }
            Msg::Request(id, Ok(request)) => service.request(id, request),
            Msg::Request(id, Err(why)) => {
                service.refuse(id, ErrorCode::UnknownMessage, &why, None);
                None
            }
            Msg::Gone(id) => {
                service.gone(id);
                None
            }
            Msg::Engine(conversation, what) => {
                service.engine(conversation, what);
                None
            }
            Msg::Server(index, change) => {
                service.server(index, change);
                None
            }
            // a conversation that is being answered is not idle, whatever the wait says
            Msg::IdleElapsed
                if service
                    .conversations
                    .values()
                    .any(|c| c.working && c.seq > 0) =>
            {
                None
            }
            Msg::IdleElapsed => Some(ByeReason::Idle),
            Msg::Stop => Some(ByeReason::Stopped),
        };
        if let Some(reason) = ended {
            eprintln!("service: ends ({reason:?})");
            return service.end(reason);
        }
    }
}

/// Where the service of this user listens, or why it cannot.
pub fn default_socket() -> Result<PathBuf, String> {
    assistant_proto::socket_path().ok_or_else(|| {
        "XDG_RUNTIME_DIR is not set: there is no folder of this user for the service's socket"
            .to_string()
    })
}
