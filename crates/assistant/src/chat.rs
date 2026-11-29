//! `assistant chat`: the dialogue in a terminal, against the real parts: ursine's daemon on its
//! socket as the person who runs the command, a local llama-server for the language model and one
//! for the embedding reading. A line typed is a message, the reply is printed, until the input
//! ends. The login password and the answer to a hidden prompt are read with the terminal's echo
//! off and are never printed.

use std::cell::RefCell;
use std::io::{IsTerminal, Write};
use std::rc::Rc;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::composite::{Composite, CompositeLists};
use crate::dialogue::{Dialogue, Params, Proposal, Proposer, Ranker};
use crate::model::{HttpProposer, HttpRanker};
use crate::runner::RunEnv;
use crate::socket::{LiveLists, Session, SocketUrsine, DEFAULT_SOCKET};
use assistant_service::debug::Recorder;
use assistant_service::serve::Notifier;
use assistant_service::tty::{hold, read_line, terminal_screen};

pub const USAGE: &str = "assistant chat [--socket PATH] [--model-endpoint URL] [--embedding-endpoint URL] [--model NAME] [--password-from-stdin]\n\nchat: talk to ursine at its socket (default /run/ursine.sock) as the person who runs the command;\nthe language model is a llama-server at --model-endpoint (default http://127.0.0.1:8080), the\nembedding model a llama-server started with --embedding at --embedding-endpoint (default\nhttp://127.0.0.1:8081). The password is asked once, when ursine is first needed, at the terminal;\nwhen the input is not a terminal no password is read, unless --password-from-stdin says that the\nline after the first request that needs ursine is the password.";

/// Seconds a model server may take for one answer.
pub(crate) const MODEL_TIMEOUT_SECS: u64 = 120;

/// Seconds a call may take before the terminal says that it is awaited.
const NOTICE_AFTER_SECS: u64 = 1;

/// Removes the line the cursor is on.
const ERASE_LINE: &str = "\r\x1b[2K";

/// Waits for the delay or for the end of the call (a message on the channel); true when the delay
/// passed first.
type Late = Box<dyn Fn(&std::sync::mpsc::Receiver<()>) -> bool + Send + Sync>;

/// What is done with the waiting line: set (`Some`) or removed (`None`).
type Show = Box<dyn Fn(Option<&str>) + Send + Sync>;

/// One short line while a call of a model or of ursine is awaited: on the terminal of `assistant
/// chat`, or the waiting line of a conversation of the service. What is shown is a function of two
/// events, the delay passing and the call ending, whichever comes first: the line is shown when the
/// delay passes first, and removed when the call ends. The delay is given from outside (`late`), so
/// no test waits on a clock.
pub(crate) struct Notice {
    late: Late,
    show: Show,
}

impl Notice {
    fn after_a_second() -> Late {
        Box::new(|ended| {
            let delay = std::time::Duration::from_secs(NOTICE_AFTER_SECS);
            ended.recv_timeout(delay).is_err()
        })
    }

    /// The line is written to `out` and, when it is removed, the cursor's line is erased.
    fn written_to(out: impl Write + Send + 'static) -> Show {
        let out = std::sync::Mutex::new(out);
        Box::new(move |text| {
            if let Ok(mut out) = out.lock() {
                let _ = out.write_all(text.unwrap_or(ERASE_LINE).as_bytes());
                let _ = out.flush();
            }
        })
    }

    fn on_terminal() -> Notice {
        Notice {
            late: Notice::after_a_second(),
            show: Notice::written_to(std::io::stdout()),
        }
    }

    /// The waiting line of a conversation of the service.
    pub(crate) fn on_host(notifier: Notifier) -> Notice {
        Notice {
            late: Notice::after_a_second(),
            show: Box::new(move |text| notifier.notice(text)),
        }
    }

    /// Run `call`; while it runs past the delay, `text` stands.
    pub(crate) fn during<T>(&self, text: &str, call: impl FnOnce() -> T) -> T {
        let (end, ended) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let shown = s.spawn(move || {
                let late = (self.late)(&ended);
                if late {
                    (self.show)(Some(text));
                }
                late
            });
            let result = call();
            let _ = end.send(());
            if shown.join().unwrap_or(false) {
                (self.show)(None);
            }
            result
        })
    }
}

/// A model client whose calls are awaited under a notice.
pub(crate) struct Awaited<T>(pub(crate) T, pub(crate) Rc<Notice>, pub(crate) String);

impl<P: Proposer> Proposer for Awaited<P> {
    fn set_recorder(&mut self, recorder: Recorder) {
        self.0.set_recorder(recorder);
    }

    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let Awaited(inner, notice, text) = self;
        notice.during(text, || inner.propose(module, request))
    }
}

impl<R: Ranker> Ranker for Awaited<R> {
    fn set_recorder(&mut self, recorder: Recorder) {
        self.0.set_recorder(recorder);
    }

    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        let Awaited(inner, notice, text) = self;
        notice.during(text, || inner.rank(request))
    }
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
pub(crate) fn login_name() -> Result<String, String> {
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
/// The audit file of the product, `<state folder>/feralos-assistant/audit.jsonl`, the state folder being `XDG_STATE_HOME` or
/// `$HOME/.local/state`: the one durable record of what ran (a recipe leaves nothing in ursine's own file). The folder is
/// made with mode 0700 and the file with mode 0600, as it holds the redacted requests of the person. `None` when there is
/// no place for it: the entries then stay in memory, as they did before the product kept the file.
/// shortcut: no size cap and no rotation, add both with the undo record (workstream 6).
pub fn audit_file(state_home: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let base = state_home
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| home.filter(|v| !v.is_empty()).map(|h| std::path::PathBuf::from(h).join(".local/state")))
        .filter(|p| p.is_absolute())?;
    let dir = base.join("feralos-assistant");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).ok()?;
    let file = dir.join("audit.jsonl");
    std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&file).ok()?;
    Some(file)
}

/// `audit_file` of this process's environment.
pub fn audit_file_here() -> Option<std::path::PathBuf> {
    audit_file(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

pub(crate) fn local_zone() -> Option<i64> {
    let date = std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()?;
    zone_of(&String::from_utf8_lossy(&date.stdout))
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
        // recipes run as the person, through the runner, in the world this process inherited; ursine's actions go to ursine
        Box::new(Composite::new(
            cat,
            Box::new(SocketUrsine {
                cat,
                session: session.clone(),
            }),
            RunEnv::inherit(),
        )),
        Box::new(CompositeLists::new(Box::new(LiveLists(session.clone())), RunEnv::inherit())),
        Params::default(),
    )?;
    d.set_ranker(ranker);
    if let Some(file) = audit_file_here() {
        d.set_audit_file(&file);
    }
    d.set_login_user(&user);
    if let Some(zone) = local_zone() {
        d.set_zone(zone);
    }
    let started = Instant::now();
    let mut hidden = false;
    // nothing typed ahead is shown while the model or the daemon is waited for: it may be a password
    let _held = hold();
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
            // a sentence of our own (`socket::Session::login`), never the daemon's text
            if !r.text.contains(e) {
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
            show: Notice::written_to(slow.clone()),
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
            show: Notice::written_to(fast.clone()),
        };
        assert_eq!(notice.during("Asking ursine…", || "answer"), "answer");
        assert!(fast.0.lock().unwrap().is_empty());
    }

    #[test]
    fn the_waiting_line_of_a_conversation_is_set_when_late_and_removed_when_the_call_ends() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = |events: &std::sync::Arc<std::sync::Mutex<Vec<Option<String>>>>| {
            let events = events.clone();
            let show: Show = Box::new(move |text| {
                events.lock().unwrap().push(text.map(str::to_string));
            });
            show
        };
        let slow = Notice {
            late: Box::new(|_| true),
            show: recorded(&events),
        };
        assert_eq!(slow.during("Thinking…", || 7), 7);
        assert_eq!(
            *events.lock().unwrap(),
            [Some("Thinking…".to_string()), None]
        );
        // the call ends before the delay: no line was set, so none is removed
        events.lock().unwrap().clear();
        let fast = Notice {
            late: Box::new(|ended| ended.recv().is_err()),
            show: recorded(&events),
        };
        assert_eq!(fast.during("Thinking…", || 8), 8);
        assert!(events.lock().unwrap().is_empty());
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
