//! The line protocol between the assistant's session service (`assistant serve`) and its front
//! ends (the terminal, the window), version 1. The document is
//! `docs/designs/launcher-and-windows.md` ("The protocol"); the contract test both sides pass is
//! `tests/contract.rs` with the lines of `tests/contract.jsonl`.
//!
//! One message is one JSON object on one line, ended by a line feed. A front end sends
//! [`Request`]s, the service sends [`Event`]s. A field this version does not know is ignored; a
//! message of an unknown `type` is answered with the error `unknown_message` and the connection
//! stays open.

use std::io::{BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub mod settings;
pub mod view;

/// The version both sides state in `hello` and `welcome`. Another number is refused.
pub const PROTOCOL: u32 = 1;
/// Longest line either side reads; a longer one ends the connection.
pub const MAX_LINE_BYTES: u64 = 1024 * 1024;
/// The conversation a front end opens when the person named none.
pub const MAIN: &str = "main";
/// What stands in a screen for a value typed at a hidden prompt.
pub const HIDDEN_SHOWN: &str = "[hidden]";

/// What a person typed. It may be a password, so its text never shows in a debug print, and so
/// never in a log line made of one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Typed(pub String);

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[typed]")
    }
}

/// Which front end speaks; the service only counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Terminal,
    Window,
    /// The balloon of the floating button.
    Balloon,
    /// `assistant start`, `stop`, `status`: no conversation.
    Control,
}

/// Front end to service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// First message of every connection.
    Hello {
        protocol: u32,
        client: ClientKind,
    },
    /// Attach to a conversation (made when it does not exist). Answered with one `screen` that
    /// holds what the conversation showed so far and the input it waits for.
    Open {
        conversation: String,
    },
    /// A line of the person: a message, an answer, a number of a choice, the typed word of a
    /// confirmation, or the value of a hidden prompt. `reply_to` is the `seq` of the screen it
    /// answers; any other number is refused as `stale` and nothing is done.
    Say {
        conversation: String,
        reply_to: u64,
        text: Typed,
    },
    /// Give no value at a hidden prompt, or drop what the conversation was asking.
    Cancel {
        conversation: String,
        reply_to: u64,
    },
    /// The space the front end has for one page of a result.
    Size {
        conversation: String,
        lines: u32,
        columns: u32,
    },
    Status,
    /// Stop the service and the model servers.
    Stop,
}

/// One part of a screen. The kinds are the security boundary of a window: only `assistant` holds
/// the assistant's own words; `untrusted` and `table` hold text of the system daemon, already
/// escaped by the service, and a front end shows them as plain text in a block of their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// What the person typed, as the service shows it (redacted; `[hidden]` for a hidden value).
    Person {
        text: String,
    },
    Assistant {
        text: String,
    },
    Untrusted {
        lines: Vec<String>,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

/// What the conversation waits for after a screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Input {
    /// A line of text.
    Line,
    /// A value that is not shown while typed and never comes back in a screen.
    Hidden,
    /// One of the options, by its number from 1, or a line of text.
    Choice { options: Vec<String> },
    /// A destructive action: the person types `word`. No front end offers it as a button.
    TypedWord { word: String },
    /// Nothing: the service is working (a model, the daemon, the model servers starting).
    Busy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub conversation: String,
    /// Grows by one with every screen of the conversation.
    pub seq: u64,
    /// The blocks this screen adds below what the conversation showed before.
    pub blocks: Vec<Block>,
    pub input: Input,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    Starting,
    Ready,
    /// It ended by itself and is started again (once).
    Restarting,
    /// It ended by itself a second time, or could not be started.
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    /// `chat` or `embedding`.
    pub name: String,
    pub state: ServerState,
    /// The file name of the model.
    pub model: String,
    #[serde(default)]
    pub pid: Option<u32>,
    /// Resident memory in KiB, when the process runs.
    #[serde(default)]
    pub memory_kib: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub servers: Vec<Server>,
    /// Front ends connected, the asking one included.
    pub clients: u32,
    pub conversations: u32,
    /// The service stops after this many seconds without a message; 0 is never.
    pub idle_stop_seconds: u64,
    /// The debug record: the file of this run, `off`, or `not written (why)`.
    #[serde(default)]
    pub debug: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// `hello` missing or of another protocol version: the connection is closed.
    Protocol,
    /// A line that is no message of this version.
    UnknownMessage,
    /// `reply_to` is not the last screen of the conversation.
    Stale,
    /// The conversation was not opened on this connection.
    NotOpen,
    /// The conversation waits for nothing (`busy`).
    Busy,
    /// A model server ended and could not be started again.
    ServerDown,
    /// The conversation could not be started (the reason is in `message`).
    Engine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByeReason {
    Stopped,
    Idle,
}

/// Service to front end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// The answer to `hello`.
    Welcome {
        protocol: u32,
        ready: bool,
    },
    /// The model servers on their way up; `ready` once both answered their health check.
    Progress {
        text: String,
        ready: bool,
    },
    Screen(Screen),
    /// The one waiting line of a conversation ("Thinking…"); `None` removes it.
    Notice {
        conversation: String,
        text: Option<String>,
    },
    Status(Status),
    Error {
        code: ErrorCode,
        message: String,
        #[serde(default)]
        reply_to: Option<u64>,
    },
    /// The service ends; the connection is closed after it.
    Bye {
        reason: ByeReason,
    },
}

/// Where the service listens: `$XDG_RUNTIME_DIR/feralos-assistant/service.sock`. `None` without
/// that folder: the service has no safe place for its socket.
pub fn socket_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    Some(
        PathBuf::from(dir)
            .join("feralos-assistant")
            .join("service.sock"),
    )
}

pub fn write_line(out: &mut impl Write, message: &impl Serialize) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    out.write_all(&line)?;
    out.flush()
}

/// The next message: `None` at the end of the stream, `Some(Err)` for a line that is no message
/// (the reason names no content of the line, which may hold a typed value).
pub fn read_line<T: for<'de> Deserialize<'de>>(
    input: &mut impl BufRead,
) -> std::io::Result<Option<Result<T, String>>> {
    let mut line = Vec::new();
    let read = input
        .by_ref()
        .take(MAX_LINE_BYTES + 1)
        .read_until(b'\n', &mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if read as u64 > MAX_LINE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "a line longer than the protocol allows",
        ));
    }
    Ok(Some(serde_json::from_slice(&line).map_err(|e| {
        format!("not a message of protocol {PROTOCOL} ({:?})", e.classify())
    })))
}

/// A front end's connection: `hello` sent, `welcome` read.
pub struct Client {
    input: std::io::BufReader<UnixStream>,
    output: UnixStream,
    /// Whether the model servers were ready at `welcome`.
    pub ready: bool,
}

impl Client {
    pub fn connect(path: &Path, client: ClientKind) -> Result<Client, String> {
        let output = UnixStream::connect(path).map_err(|e| e.to_string())?;
        let input = std::io::BufReader::new(output.try_clone().map_err(|e| e.to_string())?);
        let mut c = Client {
            input,
            output,
            ready: false,
        };
        c.send(&Request::Hello {
            protocol: PROTOCOL,
            client,
        })?;
        match c.event()? {
            Some(Event::Welcome { protocol, ready }) if protocol == PROTOCOL => {
                c.ready = ready;
                Ok(c)
            }
            Some(Event::Error { message, .. }) => Err(message),
            _ => Err("the service did not answer the greeting".into()),
        }
    }

    pub fn send(&mut self, request: &Request) -> Result<(), String> {
        write_line(&mut self.output, request).map_err(|e| e.to_string())
    }

    /// The next event; `None` when the service closed the connection.
    pub fn event(&mut self) -> Result<Option<Event>, String> {
        match read_line(&mut self.input).map_err(|e| e.to_string())? {
            None => Ok(None),
            Some(event) => event.map(Some),
        }
    }

    /// A second handle for a thread that only sends.
    pub fn sender(&self) -> Result<UnixStream, String> {
        self.output.try_clone().map_err(|e| e.to_string())
    }
}

/// The key and the button reach a window that already runs through a socket of its own beside
/// the service's: one for the overlay (the floating button), one for the ordinary window. The
/// one message is the line "toggle"; a connection that says nothing only asks whether a window
/// listens. The folder is the user's alone (mode 0700).
pub mod toggle {
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    use crate::settings::Form;

    /// The toggle socket of `form`, beside the service's socket `service`.
    pub fn socket(service: &Path, form: Form) -> PathBuf {
        service.with_file_name(match form {
            Form::Overlay => "overlay.sock",
            Form::Window => "window.sock",
        })
    }

    /// The line that is a press of the key.
    pub const PRESS: &str = "toggle";

    /// Tells the window that listens on `path` to toggle. False: none listens.
    pub fn pass(path: &Path) -> bool {
        use std::io::Write;
        UnixStream::connect(path).is_ok_and(|mut window| writeln!(window, "{PRESS}").is_ok())
    }

    /// Whether what arrived on a toggle socket is a press of the key.
    pub fn is_press(connection: UnixStream) -> bool {
        use std::io::BufRead;
        let mut line = String::new();
        let read = std::io::BufReader::new(connection).read_line(&mut line);
        read.is_ok() && line.trim_end() == PRESS
    }

    /// Becomes the window that listens on `path`. `None`: another one already does. A socket
    /// file nobody answers on is one left behind, and is replaced.
    pub fn listen(path: &Path) -> std::io::Result<Option<UnixListener>> {
        if UnixStream::connect(path).is_ok() {
            return Ok(None);
        }
        if let Some(dir) = path.parent().filter(|d| !d.exists()) {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
        let _ = std::fs::remove_file(path);
        UnixListener::bind(path).map(Some)
    }
}
