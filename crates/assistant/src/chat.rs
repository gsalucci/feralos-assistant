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
use crate::dialogue::{Dialogue, Params};
use crate::model::{HttpProposer, HttpRanker};
use crate::socket::{LiveLists, Session, SocketUrsine, DEFAULT_SOCKET};

pub const USAGE: &str = "assistant chat [--socket PATH] [--model-endpoint URL] [--embedding-endpoint URL] [--model NAME] [--password-from-stdin]\n\nchat: talk to ursine at its socket (default /run/ursine.sock) as the person who runs the command;\nthe language model is a llama-server at --model-endpoint (default http://127.0.0.1:8080), the\nembedding model a llama-server started with --embedding at --embedding-endpoint (default\nhttp://127.0.0.1:8081). The password is asked once, when ursine is first needed, at the terminal;\nwhen the input is not a terminal no password is read, unless --password-from-stdin says that the\nline after the first request that needs ursine is the password.";

/// Seconds a model server may take for one answer.
const MODEL_TIMEOUT_SECS: u64 = 120;

/// The interrupt key (Ctrl-C) as a byte of the line read.
const INTERRUPT: u8 = 3;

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
    let mut d = Dialogue::new(
        cat,
        tools.clone(),
        crate::router::STEP1,
        Box::new(HttpProposer::new(
            cat,
            tools,
            &model_endpoint,
            &model,
            MODEL_TIMEOUT_SECS,
        )),
        Box::new(SocketUrsine {
            cat,
            session: session.clone(),
        }),
        Box::new(LiveLists(session.clone())),
        Params::default(),
    )?;
    d.set_ranker(Box::new(HttpRanker::new(
        embedding_endpoint.trim_end_matches('/'),
        cat,
        MODEL_TIMEOUT_SECS,
    )));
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
        session.borrow_mut().new_turn();
        let r = d.message(&line, started.elapsed().as_secs());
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

    #[test]
    fn the_real_user_number_is_the_first_of_the_line_of_the_kernel() {
        let status = "Name:\tassistant\nUid:\t1000\t0\t0\t0\nGid:\t100\t100\t100\t100\n";
        assert_eq!(real_uid(status), Some(1000));
        assert_eq!(real_uid("Name:\tx\n"), None);
    }
}
