//! `assistant chat`: the dialogue in a terminal, against the real parts: ursine's daemon on its
//! socket as the person who runs the command, a local llama-server for the language model and one
//! for the embedding reading. A line typed is a message, the reply is printed, until the input
//! ends. The login password and the answer to a hidden prompt are read with the terminal's echo
//! off and are never printed.

use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::dialogue::{Dialogue, Params};
use crate::model::{HttpProposer, HttpRanker};
use crate::socket::{LiveLists, Session, SocketUrsine, DEFAULT_SOCKET};

pub const USAGE: &str = "assistant chat [--socket PATH] [--model-endpoint URL] [--embedding-endpoint URL] [--model NAME]\n\nchat: talk to ursine at its socket (default /run/ursine.sock) as the person who runs the command;\nthe language model is a llama-server at --model-endpoint (default http://127.0.0.1:8080), the\nembedding model a llama-server started with --embedding at --embedding-endpoint (default\nhttp://127.0.0.1:8081). The password is asked once, when ursine is first needed.";

/// Seconds a model server may take for one answer.
const MODEL_TIMEOUT_SECS: u64 = 120;

/// One line of standard input without its line end; `None` at the end of the input. With `hidden`
/// the terminal does not show what is typed (a pipe shows nothing anyway).
fn read_line(hidden: bool) -> Option<String> {
    // shortcut: an interrupt (Ctrl-C) during a hidden prompt leaves the echo off until `stty echo`
    // or `reset`; restore it from a signal handler when the front end owns the terminal.
    struct Restore(termios::Termios);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = termios::tcsetattr(0, termios::TCSANOW, &self.0);
        }
    }
    let _restore = hidden
        .then(|| termios::Termios::from_fd(0).ok())
        .flatten()
        .map(|saved| {
            let mut quiet = saved;
            quiet.c_lflag &= !termios::ECHO;
            quiet.c_lflag |= termios::ECHONL;
            let _ = termios::tcsetattr(0, termios::TCSANOW, &quiet);
            Restore(saved)
        });
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if hidden && _restore.is_none() {
        // not a terminal: nothing showed the line end of the answer
        println!();
    }
    match read {
        Ok(n) if n > 0 => Some(line.trim_end_matches(['\n', '\r']).to_string()),
        _ => None,
    }
}

fn prompt(text: &str) {
    print!("{text}");
    let _ = std::io::stdout().flush();
}

/// The login name of the person who runs the command: the owner of this process, by the password
/// file. The environment is not asked, it can say anything.
fn login_name() -> Result<String, String> {
    let uid = std::fs::metadata("/proc/self")
        .map_err(|e| format!("/proc/self: {e}"))?
        .uid();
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
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let slot = match a.as_str() {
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
    let user = login_name()?;
    let session = Rc::new(RefCell::new(Session::new(
        std::path::Path::new(&socket),
        &user,
        Box::new(|user| {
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
            let e = crate::sanitize::inline(e);
            if !r.text.contains(&e) {
                println!("{e}");
            }
        }
        println!();
        hidden = crate::cli::asks_secret(cat, &r);
    }
}
