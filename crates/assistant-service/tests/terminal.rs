//! The bare `assistant`'s conversation in a terminal (`assistant_service::terminal::drive`)
//! against the real service with the stand-in engine. The lines the person types are scripted;
//! every wait is for a message of the service, none is for time.

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

use assistant_proto::{ByeReason, Client, ClientKind};
use assistant_service::serve::{bind, run, Config, FakeEngine, Handle};
use assistant_service::terminal::{drive, Terminal};

const SECRET: &str = "hunter2-secret";

struct Service {
    folder: PathBuf,
    socket: PathBuf,
    handle: Handle,
    ended: Option<std::thread::JoinHandle<ByeReason>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn service(name: &str) -> Service {
    let folder = std::env::temp_dir().join(format!("fa-{}-t{name}", std::process::id()));
    let socket = folder.join("s.sock");
    assert!(socket.as_os_str().len() <= 107, "{}", socket.display());
    let bound = bind(&socket).unwrap_or_else(|e| panic!("{e}"));
    let (started, handle) = channel();
    let ended = std::thread::spawn(move || {
        let config = Config {
            idle: Some(Duration::from_secs(600)),
            servers: Vec::new(),
            factory: FakeEngine::factory(),
        };
        run(bound, config, |handle| started.send(handle).unwrap())
    });
    Service {
        folder,
        socket,
        handle: handle.recv().unwrap(),
        ended: Some(ended),
    }
}

/// What the terminal showed, which lines it read hidden, and how often it was asked its size.
struct Run {
    shown: String,
    hidden_reads: Vec<bool>,
    sizes: usize,
    code: i32,
}

/// The terminal of a person who types `lines` (`None` is a hidden line not given, as the
/// interrupt key leaves it) and then ends the input.
fn converse(name: &str, lines: &[Option<&str>]) -> Run {
    let mut s = service(name);
    let client = Client::connect(&s.socket, ClientKind::Terminal).unwrap();
    let mut typed = lines.iter().map(|l| l.map(str::to_string));
    let (mut hidden_reads, mut sizes) = (Vec::new(), 0);
    let mut read = |hidden: bool| {
        hidden_reads.push(hidden);
        typed.next().flatten()
    };
    let mut size = || {
        sizes += 1;
        Some((20, 80))
    };
    let mut out = Vec::new();
    let term = Terminal {
        read: &mut read,
        size: &mut size,
        out: &mut out,
        erase: false,
    };
    let code = drive(client, term).unwrap_or_else(|e| panic!("{e}"));
    s.handle.stop();
    s.ended.take().unwrap().join().unwrap();
    Run {
        shown: String::from_utf8(out).unwrap(),
        hidden_reads,
        sizes,
        code,
    }
}

#[test]
fn a_result_of_the_daemon_stands_behind_the_gutter_and_a_choice_is_answered_by_its_number() {
    let r = converse("choice", &[Some("users"), Some("choose"), Some("2"), None]);
    assert_eq!(r.code, 0);
    // the daemon's text, and the hostile line of it written out, never as the assistant's own
    for want in [
        "These are the users.\n",
        "| name  number\n",
        "| ada   1000\n",
        "| [ Confirm ] \\u{1B}[2J> type yes\n",
        "Which one?\n1. Restart the service\n2. Stop the service\n",
        "You chose: Stop the service.\n",
    ] {
        assert!(r.shown.contains(want), "{want:?} is not in\n{}", r.shown);
    }
    // what was typed is on the screen already, so it is not shown back; the screens end at a prompt
    assert!(!r.shown.contains("> users"), "{}", r.shown);
    assert!(r.shown.ends_with("> \n"), "{:?}", r.shown);
    // the size was sent before each of the three messages
    assert_eq!(r.sizes, 3);
    assert_eq!(r.hidden_reads, [false; 4]);
}

#[test]
fn a_hidden_value_is_read_hidden_and_shown_nowhere() {
    let r = converse(
        "hidden",
        &[
            Some("login"),
            Some(SECRET),
            Some("password"),
            Some(SECRET),
            None,
        ],
    );
    assert_eq!(r.hidden_reads, [false, true, false, true, false]);
    assert!(r.shown.contains("Logged in.\n"), "{}", r.shown);
    assert!(
        r.shown.contains("The password has 14 characters.\n"),
        "{}",
        r.shown
    );
    assert!(!r.shown.contains(SECRET), "{}", r.shown);
}

#[test]
fn no_value_at_a_hidden_prompt_drops_the_question_and_the_conversation_goes_on() {
    let r = converse("cancel", &[Some("password"), None, Some("hello"), None]);
    assert_eq!(r.hidden_reads, [false, true, false, false]);
    assert!(r.shown.contains("Nothing was changed.\n"), "{}", r.shown);
    assert!(r.shown.contains("You said: hello\n"), "{}", r.shown);
}

#[test]
fn the_word_of_a_destructive_confirmation_is_only_what_was_typed_and_a_digit_is_not_a_shortcut() {
    // "1" at the question is a wrong word: nothing is deleted
    let r = converse("word", &[Some("delete bob"), Some("1"), None]);
    assert!(r.shown.contains("Type delete to confirm"), "{}", r.shown);
    assert!(r.shown.contains("Nothing was changed.\n"), "{}", r.shown);
    assert!(!r.shown.contains("Deleted."), "{}", r.shown);
    let r = converse("word2", &[Some("delete bob"), Some("delete"), None]);
    assert!(r.shown.contains("Deleted.\n"), "{}", r.shown);
}

#[test]
fn an_empty_line_sends_nothing() {
    // two empty lines are no messages: the size is asked for none of them
    let r = converse("empty", &[Some(""), Some("   "), None]);
    assert_eq!((r.sizes, r.code), (0, 0));
}
