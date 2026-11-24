//! `assistant chat`: the dialogue in a terminal, against the real parts: ursine's daemon on its
//! socket as the person who runs the command, a local llama-server for the language model and one
//! for the embedding reading. A line typed is a message, the reply is printed, until the input
//! ends. The login password and the answer to a hidden prompt are read with the terminal's echo
//! off and are never printed.

use std::cell::RefCell;
use std::io::{BufRead, IsTerminal, Write};
use std::rc::Rc;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::dialogue::{Dialogue, Params, Proposal, Proposer, Ranker};
use crate::model::{HttpProposer, HttpRanker};
use crate::socket::{LiveLists, Session, SocketUrsine, DEFAULT_SOCKET};

pub const USAGE: &str = "assistant chat [--socket PATH] [--model-endpoint URL] [--embedding-endpoint URL] [--model NAME] [--password-from-stdin]\n\nchat: talk to ursine at its socket (default /run/ursine.sock) as the person who runs the command;\nthe language model is a llama-server at --model-endpoint (default http://127.0.0.1:8080), the\nembedding model a llama-server started with --embedding at --embedding-endpoint (default\nhttp://127.0.0.1:8081). The password is asked once, when ursine is first needed, at the terminal;\nwhen the input is not a terminal no password is read, unless --password-from-stdin says that the\nline after the first request that needs ursine is the password.";

/// Seconds a model server may take for one answer.
const MODEL_TIMEOUT_SECS: u64 = 120;

/// The interrupt key (Ctrl-C) as a byte of the line read.
const INTERRUPT: u8 = 3;

/// Seconds a call may take before the terminal says that it is awaited.
const NOTICE_AFTER_SECS: u64 = 1;

/// Removes the line the cursor is on.
const ERASE_LINE: &str = "\r\x1b[2K";

/// Waits for the delay or for the end of the call (a message on the channel); true when the delay
/// passed first.
type Late = Box<dyn Fn(&std::sync::mpsc::Receiver<()>) -> bool + Send + Sync>;

/// One short line on the terminal while a call of a model or of ursine is awaited. What is
/// written is a function of two events, the delay passing and the call ending, whichever comes
/// first: the line is written when the delay passes first, and removed when the call ends. The
/// delay is given from outside (`late`), so no test waits on a clock.
struct Notice {
    late: Late,
    out: std::sync::Mutex<Box<dyn Write + Send>>,
}

impl Notice {
    fn on_terminal() -> Notice {
        Notice {
            late: Box::new(|ended| {
                let delay = std::time::Duration::from_secs(NOTICE_AFTER_SECS);
                ended.recv_timeout(delay).is_err()
            }),
            out: std::sync::Mutex::new(Box::new(std::io::stdout())),
        }
    }

    fn write(&self, text: &str) {
        if let Ok(mut out) = self.out.lock() {
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        }
    }

    /// Run `call`; while it runs past the delay, `text` stands on the terminal.
    fn during<T>(&self, text: &str, call: impl FnOnce() -> T) -> T {
        let (end, ended) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let shown = s.spawn(move || {
                let late = (self.late)(&ended);
                if late {
                    self.write(text);
                }
                late
            });
            let result = call();
            let _ = end.send(());
            if shown.join().unwrap_or(false) {
                self.write(ERASE_LINE);
            }
            result
        })
    }
}

/// A model client whose calls are awaited under a notice.
struct Awaited<T>(T, Rc<Notice>, String);

impl<P: Proposer> Proposer for Awaited<P> {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let Awaited(inner, notice, text) = self;
        notice.during(text, || inner.propose(module, request))
    }
}

impl<R: Ranker> Ranker for Awaited<R> {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        let Awaited(inner, notice, text) = self;
        notice.during(text, || inner.rank(request))
    }
}

/// One line of `input` without its line end; `None` at the end of the input. With `interrupt` the
/// byte 0x03 ends the line too, and the line then counts as not given (`Err`): the terminal hands
/// over what was typed at that key without a line end, and no further byte is waited for.
fn take_line(input: &mut impl BufRead, interrupt: bool) -> Result<Option<String>, ()> {
    let mut line = Vec::new();
    while let Ok(buf) = input.fill_buf() {
        if buf.is_empty() {
            break;
        }
        let end = buf
            .iter()
            .position(|b| *b == b'\n' || (interrupt && *b == INTERRUPT));
        let n = end.map_or(buf.len(), |i| i + 1);
        line.extend_from_slice(&buf[..n]);
        input.consume(n);
        if end.is_some() {
            break;
        }
    }
    if interrupt && line.last() == Some(&INTERRUPT) {
        return Err(());
    }
    if line.is_empty() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&line);
    Ok(Some(text.trim_end_matches(['\n', '\r']).to_string()))
}

/// The terminal's settings while a hidden line is read, put back when this is dropped.
struct Quiet(termios::Termios);

impl Drop for Quiet {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(0, termios::TCSANOW, &self.0);
    }
}

/// Stop the terminal showing what is typed, and check that it did. The interrupt key sends no
/// signal meanwhile: it ends the line as the byte 0x03, so the settings are always put back by the
/// code that changed them.
fn quiet_terminal() -> Result<Quiet, String> {
    let said = |e: std::io::Error| format!("the terminal cannot hide what is typed: {e}");
    let saved = termios::Termios::from_fd(0).map_err(said)?;
    let mut quiet = saved;
    quiet.c_lflag &= !(termios::ECHO | termios::ISIG);
    quiet.c_lflag |= termios::ECHONL | termios::ICANON;
    quiet.c_cc[termios::VEOL] = INTERRUPT;
    let restore = Quiet(saved);
    termios::tcsetattr(0, termios::TCSANOW, &quiet).map_err(said)?;
    // tcsetattr succeeds when any one change was made: read the settings back
    let now = termios::Termios::from_fd(0).map_err(said)?;
    if now.c_lflag & (termios::ECHO | termios::ISIG) != 0 {
        return Err("the terminal cannot hide what is typed".into());
    }
    Ok(restore)
}

/// One line of standard input without its line end; `None` at the end of the input. With `hidden`
/// on a terminal nothing typed is shown; when that cannot be had, or the interrupt key is pressed,
/// nothing is read (`None`). A pipe shows nothing anyway.
fn read_line(hidden: bool) -> Option<String> {
    let terminal = std::io::stdin().is_terminal();
    let _quiet = if hidden && terminal {
        match quiet_terminal() {
            Ok(q) => Some(q),
            Err(e) => {
                eprintln!("{e}");
                return None;
            }
        }
    } else {
        None
    };
    let read = take_line(&mut std::io::stdin().lock(), _quiet.is_some());
    if read.is_err() || (hidden && !terminal) {
        // the interrupt key, or not a terminal: nothing showed the line end of the answer
        println!();
    }
    read.unwrap_or(None)
}

fn prompt(text: &str) {
    print!("{text}");
    let _ = std::io::stdout().flush();
}

/// The real user number in the text of `/proc/self/status` (`Uid:` real, effective, saved, file
/// system).
fn real_uid(status: &str) -> Option<u32> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// The login name of the person who runs the command: the real user number of this process as the
/// kernel reports it in `/proc/self/status`, by the password file. The environment is not asked,
/// it can say anything; the owner of `/proc/self` is not asked either, it is the effective user
/// (another one for a program that runs with a changed identity).
fn login_name() -> Result<String, String> {
    let status = std::fs::read_to_string("/proc/self/status")
        .map_err(|e| format!("/proc/self/status: {e}"))?;
    let uid = real_uid(&status).ok_or("/proc/self/status has no real user number")?;
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| format!("/etc/passwd: {e}"))?;
    passwd
        .lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .find(|f| f.get(2).and_then(|u| u.parse::<u32>().ok()) == Some(uid))
        .map(|f| f[0].to_string())
        .ok_or_else(|| format!("no user with the number {uid} in /etc/passwd"))
}

/// Lines of the terminal that a page of a result leaves free: its title, the line that says how
/// to go on, the empty line and the prompt.
const SCREEN_MARGIN: usize = 4;

/// The size taken for a terminal that reports none.
const UNSIZED_ROWS: usize = 24;
const UNSIZED_COLUMNS: usize = 80;

/// The lines of a page and the characters of a line for a terminal whose size `stty size` wrote
/// ("rows columns"); `None` when that is no size.
fn screen_of(stty: &str) -> Option<(usize, usize)> {
    let mut numbers = stty.split_whitespace().map(|n| n.parse::<usize>().ok());
    let (rows, columns) = (numbers.next()??, numbers.next()??);
    // a terminal that reports no size (0 rows, 0 columns) is taken as the usual one
    let (rows, columns) = match (rows, columns) {
        (0, _) | (_, 0) => (UNSIZED_ROWS, UNSIZED_COLUMNS),
        sized => sized,
    };
    Some((rows.saturating_sub(SCREEN_MARGIN).max(5), columns))
}

/// The local time in seconds east of Greenwich, from what `date +%z` wrote (`+0100`).
fn zone_of(date: &str) -> Option<i64> {
    let t = date.trim();
    let sign = match t.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let digits = t.get(1..).filter(|d| d.len() == 4)?;
    let (hours, minutes): (i64, i64) = (digits[..2].parse().ok()?, digits[2..].parse().ok()?);
    Some(sign * (hours * 3_600 + minutes * 60))
}

/// The local time of this machine now, asked from `date` (no library of this build reads the
/// time zone); `None` when nothing says it, and a time of a result then reads as at Greenwich.
// shortcut: the offset of now is used for every date, so a time on the other side of a change to
// or from summer time reads one hour off; read the zone rules when a result shows old dates
fn local_zone() -> Option<i64> {
    let date = std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()?;
    zone_of(&String::from_utf8_lossy(&date.stdout))
}

/// The size of the terminal the replies are written to, asked from `stty` (no library of this
/// build reads it without unsafe code); `None` when the output is no terminal or nothing says
/// the size, and the dialogue then keeps its fixed page.
fn terminal_screen() -> Option<(usize, usize)> {
    if !std::io::stdout().is_terminal() {
        return None;
    }
    let size = std::process::Command::new("stty")
        .arg("size")
        .stdin(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    screen_of(&String::from_utf8_lossy(&size.stdout))
}

pub fn chat(cat: &Catalog, args: &[String]) -> Result<i32, String> {
    let mut socket = DEFAULT_SOCKET.to_string();
    let mut model_endpoint = "http://127.0.0.1:8080".to_string();
    let mut embedding_endpoint = "http://127.0.0.1:8081".to_string();
    let mut model = "model".to_string();
    let mut password_from_stdin = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let slot = match a.as_str() {
            "--password-from-stdin" => {
                password_from_stdin = true;
                continue;
            }
            "--socket" => &mut socket,
            "--model-endpoint" => &mut model_endpoint,
            "--embedding-endpoint" => &mut embedding_endpoint,
            "--model" => &mut model,
            other => return Err(format!("unknown option {other}\nusage: {USAGE}")),
        };
        *slot = it
            .next()
            .ok_or_else(|| format!("{a} needs a value"))?
            .clone();
    }
    crate::model::check_endpoint(&model_endpoint)?;
    crate::model::check_endpoint(&embedding_endpoint)?;
    let user = login_name()?;
    let session = Rc::new(RefCell::new(Session::new(
        std::path::Path::new(&socket),
        &user,
        Box::new(move |user| {
            // without a terminal the next line of the input is the next message, not a password
            if !password_from_stdin && !std::io::stdin().is_terminal() {
                return None;
            }
            prompt(&format!("Password of {user} for ursine: "));
            read_line(true)
        }),
    )));
    let tools = crate::catalog::builtin_tools();
    let proposer = HttpProposer::new(
        cat,
        tools.clone(),
        &model_endpoint,
        &model,
        MODEL_TIMEOUT_SECS,
    );
    let ranker = HttpRanker::new(
        embedding_endpoint.trim_end_matches('/'),
        cat,
        MODEL_TIMEOUT_SECS,
    );
    // the notice of a call that takes long is for a person at a terminal, never for a pipe
    let notice = std::io::stdout()
        .is_terminal()
        .then(|| Rc::new(Notice::on_terminal()));
    let (proposer, ranker): (Box<dyn Proposer>, Box<dyn Ranker>) = match &notice {
        Some(n) => {
            let thinking = cat.say("waiting_model", &[]);
            let (n, asking) = (n.clone(), cat.say("waiting_ursine", &[]));
            session
                .borrow_mut()
                .set_awaiting(Box::new(move |call| n.during(&asking, call)));
            (
                Box::new(Awaited(
                    proposer,
                    notice.clone().expect("checked"),
                    thinking.clone(),
                )),
                Box::new(Awaited(ranker, notice.clone().expect("checked"), thinking)),
            )
        }
        None => (Box::new(proposer), Box::new(ranker)),
    };
    let mut d = Dialogue::new(
        cat,
        tools,
        crate::router::STEP1,
        proposer,
        Box::new(SocketUrsine {
            cat,
            session: session.clone(),
        }),
        Box::new(LiveLists(session.clone())),
        Params::default(),
    )?;
    d.set_ranker(ranker);
    d.set_login_user(&user);
    if let Some(zone) = local_zone() {
        d.set_zone(zone);
    }
    let started = Instant::now();
    let mut hidden = false;
    loop {
        prompt("> ");
        let Some(line) = read_line(hidden) else {
            println!();
            return Ok(0);
        };
        if line.trim().is_empty() && !hidden {
            continue;
        }
        // asked for every message: the window may have been resized
        if let Some((lines, columns)) = terminal_screen() {
            d.set_screen(lines, columns);
        }
        let now = started.elapsed().as_secs();
        session.borrow_mut().new_turn(now);
        let r = d.message(&line, now);
        println!("{}", r.text);
        if let Some(e) = session.borrow().login_error() {
            // text of the daemon: behind the gutter and capped, as every result
            let e = crate::sanitize::frame(e);
            if !r
                .text
                .contains(e.trim_start_matches(crate::sanitize::GUTTER))
            {
                println!("{e}");
            }
        }
        println!();
        hidden = crate::cli::asks_secret(cat, &r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hands over one piece per read, as a terminal does, and fails the test when more is asked
    /// for than was typed.
    struct Typed(Vec<&'static [u8]>);

    impl std::io::Read for Typed {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            unreachable!("only read through the buffer")
        }
    }

    impl BufRead for Typed {
        fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
            Ok(self
                .0
                .first()
                .expect("waited for input that was never typed"))
        }
        fn consume(&mut self, n: usize) {
            let rest = &self.0[0][n..];
            if rest.is_empty() {
                self.0.remove(0);
            } else {
                self.0[0] = rest;
            }
        }
    }

    #[test]
    fn the_interrupt_key_ends_a_hidden_line_at_once_and_nothing_is_given() {
        // the terminal hands over "abc" and the key without a line end: no further read
        assert_eq!(take_line(&mut Typed(vec![b"abc\x03"]), true), Err(()));
        assert_eq!(take_line(&mut Typed(vec![b"\x03"]), true), Err(()));
        // a line typed in pieces, the end of the input, and the next line left for the next read
        let mut typed = Typed(vec![b"pass", b"word\r\nnext\n", b""]);
        assert_eq!(take_line(&mut typed, true), Ok(Some("password".into())));
        assert_eq!(take_line(&mut typed, true), Ok(Some("next".into())));
        assert_eq!(take_line(&mut typed, true), Ok(None));
        // outside a hidden prompt the byte is a character like another
        let mut shown = Typed(vec![b"a\x03b\n"]);
        assert_eq!(take_line(&mut shown, false), Ok(Some("a\u{3}b".into())));
    }

    /// What a notice wrote, shared with the test.
    #[derive(Clone, Default)]
    struct Written(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl Write for Written {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_notice_of_a_slow_call_is_written_once_and_removed_and_a_fast_call_writes_nothing() {
        // no clock: the delay is an event given from outside
        let slow = Written::default();
        let notice = Notice {
            late: Box::new(|_| true),
            out: std::sync::Mutex::new(Box::new(slow.clone())),
        };
        assert_eq!(notice.during("Thinking…", || 7), 7);
        assert_eq!(
            String::from_utf8(slow.0.lock().unwrap().clone()).unwrap(),
            "Thinking…\r\x1b[2K"
        );
        // the call ends before the delay: the wait sees the end, nothing is written
        let fast = Written::default();
        let notice = Notice {
            late: Box::new(|ended| ended.recv().is_err()),
            out: std::sync::Mutex::new(Box::new(fast.clone())),
        };
        assert_eq!(notice.during("Asking ursine…", || "answer"), "answer");
        assert!(fast.0.lock().unwrap().is_empty());
    }

    #[test]
    fn a_page_is_the_height_of_the_terminal_less_the_lines_around_it() {
        assert_eq!(screen_of("50 132\n"), Some((46, 132)));
        // a very low window still shows a few lines; what is no size is no size
        assert_eq!(screen_of("6 80"), Some((5, 80)));
        // a terminal that reports no size is one of 24 rows by 80 columns
        assert_eq!(screen_of("0 0"), Some((20, 80)));
        assert_eq!(screen_of("0 132"), Some((20, 80)));
        for none in ["", "stty: not a terminal", "24"] {
            assert_eq!(screen_of(none), None, "{none}");
        }
    }

    #[test]
    fn the_local_time_is_read_from_the_offset_date_writes() {
        assert_eq!(zone_of("+0100\n"), Some(3_600));
        assert_eq!(zone_of("-0930"), Some(-34_200));
        assert_eq!(zone_of("+0000"), Some(0));
        for none in ["", "UTC", "+01", "+01:00", "0100"] {
            assert_eq!(zone_of(none), None, "{none}");
        }
    }

    #[test]
    fn the_real_user_number_is_the_first_of_the_line_of_the_kernel() {
        let status = "Name:\tassistant\nUid:\t1000\t0\t0\t0\nGid:\t100\t100\t100\t100\n";
        assert_eq!(real_uid(status), Some(1000));
        assert_eq!(real_uid("Name:\tx\n"), None);
    }
}
