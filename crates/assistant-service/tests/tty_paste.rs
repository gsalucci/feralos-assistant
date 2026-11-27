//! What a real terminal shows of a request and its password typed or pasted together (F2 of the
//! thirteenth critic round): the password is never on the screen, whether it came in one paste with the
//! request or was typed ahead while the program waited. The terminal is a pseudo-terminal; the program
//! is this test binary run again as the child, reading its lines as `assistant chat` and the bare
//! `assistant` do (`tty::hold`, then `tty::read_line`).

use std::io::{Read, Write};
use std::process::{Command, Stdio};

use assistant_service::tty;

const CHILD: &str = "TTY_PASTE_CHILD";
const SECRET: &str = "Kq9pastedSecretZz";
/// Set for a child that waits, before its hidden line, until the terminal has a line for it: the terminal
/// has then taken in (and, with the echo on, shown) what was typed while the program did not read.
const WAIT: &str = "TTY_PASTE_WAIT";

/// Waits until standard input has something to read.
fn wait_for_input() {
    use rustix::event::{poll, PollFd, PollFlags};
    let stdin = std::io::stdin();
    poll(&mut [PollFd::new(&stdin, PollFlags::IN)], None).unwrap();
}

/// The child: hold the terminal, say it is ready, read an ordinary line, say so (the program would now
/// wait for the model), then read a hidden line and say only its length.
#[test]
fn child_reads_a_request_then_a_hidden_line() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let _held = tty::hold().expect("the input is a terminal");
    println!("READY");
    std::io::stdout().flush().unwrap();
    // the first line is typed once the child said READY: the terminal has it all before it is read
    wait_for_input();
    let request = tty::read_line(false).unwrap_or_default();
    println!("REQUEST {request}");
    std::io::stdout().flush().unwrap();
    if std::env::var_os(WAIT).is_some() {
        wait_for_input();
    }
    let hidden = tty::read_line(true).unwrap_or_default();
    println!("HIDDEN {}", hidden.len());
    std::io::stdout().flush().unwrap();
}

/// Runs the child on a new pseudo-terminal; `type_in` writes to the terminal's other side once the
/// child said `READY`, with the output read so far. Returns everything the terminal showed.
fn on_terminal(wait: bool, type_in: impl FnOnce(&mut std::fs::File, &mut dyn FnMut(&str) -> String)) -> String {
    use rustix::pty::{grantpt, openpt, ptsname, unlockpt, OpenptFlags};
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a pseudo-terminal");
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = std::fs::OpenOptions::new().read(true).write(true).open(name.to_str().unwrap()).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_reads_a_request_then_a_hidden_line", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env(if wait { WAIT } else { "TTY_PASTE_NO_WAIT" }, "1")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave))
        .spawn()
        .unwrap();
    let mut master = std::fs::File::from(master);
    let mut seen = Vec::new();
    // read until `mark` is on the screen (the end of the child's output ends the wait too)
    let mut wait_for = {
        let mut reader = master.try_clone().unwrap();
        move |seen: &mut Vec<u8>, mark: &str| {
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(seen).contains(mark) {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
        }
    };
    wait_for(&mut seen, "READY");
    {
        let mut until = |mark: &str| {
            wait_for(&mut seen, mark);
            String::from_utf8_lossy(&seen).into_owned()
        };
        type_in(&mut master, &mut until);
    }
    wait_for(&mut seen, "HIDDEN ");
    wait_for(&mut seen, "\n__never__");
    assert!(child.wait().unwrap().success(), "{}", String::from_utf8_lossy(&seen));
    String::from_utf8_lossy(&seen).into_owned()
}

#[test]
fn a_password_pasted_with_its_request_is_never_shown() {
    // the child reads nothing before the whole paste is in the terminal
    let screen = on_terminal(false, |master, _| {
        // one paste: the request and the password on the next line, before the program read either
        master.write_all(format!("set the password of bob to\n{SECRET}\n").as_bytes()).unwrap();
    });
    assert!(screen.contains("REQUEST set the password of bob to"), "{screen}");
    assert!(screen.contains("READY\r\nset the password of bob to\r\n"), "the request is shown as it is read: {screen}");
    assert!(screen.contains(&format!("HIDDEN {}", SECRET.len())), "the pasted password answers the hidden prompt: {screen}");
    assert!(!screen.contains(SECRET), "the password is on the screen: {screen}");
}

#[test]
fn a_password_typed_ahead_while_the_program_waits_is_never_shown() {
    // the child takes the password typed ahead in only once the terminal has it
    let screen = on_terminal(true, |master, until| {
        master.write_all(b"set the password of bob to\n").unwrap();
        // the program has read the request: it now waits for the model, and the person types on
        until("REQUEST ");
        master.write_all(format!("{SECRET}\n").as_bytes()).unwrap();
    });
    assert!(screen.contains(&format!("HIDDEN {}", SECRET.len())), "{screen}");
    assert!(!screen.contains(SECRET), "the password is on the screen: {screen}");
}

#[test]
fn an_ordinary_line_is_shown_and_edited_as_typed() {
    let screen = on_terminal(false, |master, _| {
        // a typo erased, an arrow key, then the hidden line
        master.write_all(b"list the usx\x7fers\x1b[A\nx\n").unwrap();
    });
    // the line typed is shown once, by the program, before it is used (the terminal or the program erased
    // the typo, whichever had it first; `tty::edit_line` has its own unit test)
    assert!(screen.contains("READY\r\nlist the users\r\nREQUEST list the users\r\n"), "{screen}");
}
