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
            debug: assistant_service::debug::Recorder::off(),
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

// ---------------------------------------------------------------------------------------------
// A scripted service: the lines of the service are the test's, so a case the real one rarely
// produces (an error nobody asked for, a conversation that cannot be made) is exact.

use assistant_proto::{
    read_line, write_line, Block, ErrorCode, Event, Input, Request, Screen, Typed, MAIN, PROTOCOL,
};
use std::io::BufReader;
use std::os::unix::net::{UnixListener, UnixStream};

struct Scripted {
    folder: PathBuf,
    socket: PathBuf,
    listener: UnixListener,
}

impl Drop for Scripted {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn scripted(name: &str) -> Scripted {
    let folder = std::env::temp_dir().join(format!("fa-{}-s{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let socket = folder.join("s.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    Scripted {
        folder,
        socket,
        listener,
    }
}

/// The service side of one connection: it answers the greeting and hands the rest to `play`.
fn serve_one(
    listener: UnixListener,
    play: impl FnOnce(&mut UnixStream, &mut BufReader<UnixStream>) + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let (mut out, _) = listener.accept().unwrap();
        let mut input = BufReader::new(out.try_clone().unwrap());
        let hello: Request = read_line(&mut input).unwrap().unwrap().unwrap();
        assert!(matches!(hello, Request::Hello { .. }));
        let welcome = Event::Welcome {
            protocol: PROTOCOL,
            ready: true,
        };
        write_line(&mut out, &welcome).unwrap();
        play(&mut out, &mut input);
    })
}

fn request(input: &mut BufReader<UnixStream>) -> Request {
    read_line(input).unwrap().expect("the terminal ended").unwrap()
}

fn screen(seq: u64, blocks: Vec<Block>, input: Input) -> Event {
    Event::Screen(Screen {
        conversation: MAIN.into(),
        seq,
        blocks,
        input,
    })
}

fn assistant(text: &str) -> Block {
    Block::Assistant { text: text.into() }
}

/// The terminal of a person who types `lines`, then ends the input; `columns` is its width.
fn drive_scripted(
    s: &Scripted,
    lines: &[&str],
    columns: Option<usize>,
) -> (Result<i32, String>, String) {
    drive_scripted_with(s, lines, columns, false)
}

/// As [`drive_scripted`]; `erase` is a terminal that can erase its waiting line.
fn drive_scripted_with(
    s: &Scripted,
    lines: &[&str],
    columns: Option<usize>,
    erase: bool,
) -> (Result<i32, String>, String) {
    let client = Client::connect(&s.socket, ClientKind::Terminal).unwrap();
    let mut typed = lines.iter().map(|l| l.to_string());
    let mut read = |_hidden: bool| typed.next();
    let mut size = || columns.map(|c| (20, c));
    let mut out = Vec::new();
    let term = Terminal {
        read: &mut read,
        size: &mut size,
        out: &mut out,
        erase,
    };
    let done = drive(client, term);
    (done, String::from_utf8(out).unwrap())
}

#[test]
fn a_conversation_the_service_could_not_make_ends_the_command_with_the_message() {
    let s = scripted("engine");
    let service = serve_one(s.listener.try_clone().unwrap(), |out, input| {
        assert!(matches!(request(input), Request::Open { .. }));
        let error = Event::Error {
            code: ErrorCode::Engine,
            message: "no login name".into(),
            reply_to: None,
        };
        write_line(out, &error).unwrap();
        // the connection ends after the error: a terminal that goes on waiting would hang the
        // real service's, and here it reports the end instead of the message
    });
    let (done, shown) = drive_scripted(&s, &["hello"], Some(80));
    assert_eq!(done, Err("no login name".to_string()), "{shown}");
    drop(s);
    service.join().unwrap();
}

#[test]
fn an_error_nobody_asked_for_is_shown_and_is_not_the_answer_to_the_line_just_sent() {
    let s = scripted("unasked");
    let service = serve_one(s.listener.try_clone().unwrap(), |out, input| {
        assert!(matches!(request(input), Request::Open { .. }));
        write_line(out, &screen(1, vec![assistant("Hello.")], Input::Line)).unwrap();
        assert!(matches!(request(input), Request::Size { .. }));
        let Request::Say { reply_to, .. } = request(input) else {
            panic!("a line was expected");
        };
        assert_eq!(reply_to, 1);
        // a model server went down while the line was on its way; then the answer follows
        let down = Event::Error {
            code: ErrorCode::ServerDown,
            message: "The language model stopped twice.".into(),
            reply_to: None,
        };
        write_line(out, &down).unwrap();
        write_line(out, &screen(2, vec![assistant("Answer.")], Input::Line)).unwrap();
        // the terminal answers the screen it was shown last, not the one it was shown before
        assert!(matches!(request(input), Request::Size { .. }));
        let Request::Say { reply_to, text, .. } = request(input) else {
            panic!("a second line was expected");
        };
        assert_eq!((reply_to, text), (2, Typed("second".into())));
        let bye = Event::Bye {
            reason: ByeReason::Stopped,
        };
        write_line(out, &bye).unwrap();
    });
    let (done, shown) = drive_scripted(&s, &["first", "second"], Some(80));
    assert_eq!(done, Ok(0), "{shown}");
    let down = shown.find("The language model stopped twice.").expect(&shown);
    let answer = shown.find("Answer.").expect(&shown);
    assert!(down < answer, "{shown}");
    drop(s);
    service.join().unwrap();
}

#[test]
fn a_long_line_of_the_daemon_is_cut_to_the_width_with_the_gutter_on_every_piece() {
    let s = scripted("wrap");
    let long = "x".repeat(30);
    let sent = long.clone();
    let service = serve_one(s.listener.try_clone().unwrap(), move |out, input| {
        assert!(matches!(request(input), Request::Open { .. }));
        write_line(out, &screen(1, vec![assistant("Hello.")], Input::Line)).unwrap();
        assert!(matches!(request(input), Request::Size { .. }));
        assert!(matches!(request(input), Request::Say { .. }));
        let result = Block::Untrusted {
            lines: vec![sent, "short".into()],
        };
        write_line(out, &screen(2, vec![result], Input::Line)).unwrap();
        let _ = read_line::<Request>(input);
    });
    // 12 columns: a piece holds 10 characters after the gutter
    let (done, shown) = drive_scripted(&s, &["go"], Some(12));
    assert_eq!(done, Ok(0), "{shown}");
    let pieces = format!("| {}\n| {}\n| {}\n| short\n", "x".repeat(10), "x".repeat(10), "x".repeat(10));
    assert!(shown.contains(&pieces), "{shown}");
    // a terminal that tells no width (a pipe) gets the line whole
    let t = scripted("wrap-pipe");
    let service2 = serve_one(t.listener.try_clone().unwrap(), move |out, input| {
        assert!(matches!(request(input), Request::Open { .. }));
        write_line(out, &screen(1, vec![assistant("Hello.")], Input::Line)).unwrap();
        assert!(matches!(request(input), Request::Say { .. }));
        let result = Block::Untrusted {
            lines: vec![long],
        };
        write_line(out, &screen(2, vec![result], Input::Line)).unwrap();
        let _ = read_line::<Request>(input);
    });
    let (done, shown) = drive_scripted(&t, &["go"], None);
    assert_eq!(done, Ok(0), "{shown}");
    assert!(shown.contains(&format!("| {}\n", "x".repeat(30))), "{shown}");
    drop((s, t));
    service.join().unwrap();
    service2.join().unwrap();
}

#[test]
fn a_choice_screen_that_follows_a_waiting_notice_prints_its_numbered_options() {
    // the waiting notice comes before the choice, or the notice is taken away after it
    for (name, notice_after) in [("choice-before", false), ("choice-after", true)] {
        let s = scripted(name);
        let service = serve_one(s.listener.try_clone().unwrap(), move |out, input| {
            let notice = |text: Option<&str>| Event::Notice {
                conversation: MAIN.into(),
                text: text.map(String::from),
            };
            assert!(matches!(request(input), Request::Open { .. }));
            write_line(out, &screen(1, vec![assistant("Hello.")], Input::Line)).unwrap();
            assert!(matches!(request(input), Request::Size { .. }));
            assert!(matches!(request(input), Request::Say { .. }));
            let echo = Block::Person { text: "install vscode".into() };
            write_line(out, &screen(2, vec![echo], Input::Busy)).unwrap();
            write_line(out, &notice(Some("Thinking…"))).unwrap();
            let ask = assistant("Which one?");
            let choice = Input::Choice { options: vec!["a".into(), "b".into()] };
            if notice_after {
                write_line(out, &screen(3, vec![ask], choice)).unwrap();
                write_line(out, &notice(None)).unwrap();
            } else {
                write_line(out, &notice(None)).unwrap();
                write_line(out, &screen(3, vec![ask], choice)).unwrap();
            }
            let _ = read_line::<Request>(input);
        });
        let (done, shown) = drive_scripted_with(&s, &["install vscode"], Some(80), true);
        assert_eq!(done, Ok(0), "{shown}");
        let question = shown.find("Which one?").expect(&shown);
        let options = shown.find("1. a\n2. b\n").expect(&shown);
        assert!(question < options, "{shown}");
        drop(s);
        service.join().unwrap();
    }
}
