//! Round 14 probes of the terminal state. A child that holds the terminal (as both front ends do
//! while they wait for the model) is killed by the interrupt key; what is the terminal left in?

use std::io::{Read, Write};
use std::process::{Command, Stdio};

use assistant_service::tty;

const CHILD: &str = "PROBE14_CHILD";

#[test]
fn child_holds_then_waits() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let _held = tty::hold().expect("the input is a terminal");
    println!("READY");
    std::io::stdout().flush().unwrap();
    // the program waits for the model: it reads nothing and never returns by itself
    std::thread::park();
}

/// Probe: Ctrl-C while the program waits for the model kills it with the terminal's echo off (the
/// restore is a `Drop` that a signal never runs). A shell that does not restore the terminal
/// (ash, the one of Alpine) then shows nothing of what the person types.
#[test]
fn probe_interrupt_while_waiting_leaves_the_echo_off() {
    use rustix::pty::{grantpt, openpt, ptsname, unlockpt, OpenptFlags};
    use std::os::fd::AsRawFd;
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a pseudo-terminal");
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = std::fs::OpenOptions::new().read(true).write(true).open(name.to_str().unwrap()).unwrap();
    let before = termios::Termios::from_fd(slave.as_raw_fd()).unwrap().c_lflag;
    assert!(before & termios::ECHO != 0);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_holds_then_waits", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave.try_clone().unwrap()))
        .spawn()
        .unwrap();
    let mut file = std::fs::File::from(master);
    let (mut seen, mut buf) = (Vec::new(), [0u8; 256]);
    while !String::from_utf8_lossy(&seen).contains("READY") {
        let n = file.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    // the interrupt key as the person presses it: the terminal turns it into a signal for the
    // child's foreground group, which here is the child itself through the signal call below
    // (no controlling terminal in a test: the signal the key would send)
    unsafe_free_kill(child.id());
    let _ = child.wait();
    let after = termios::Termios::from_fd(slave.as_raw_fd()).unwrap().c_lflag;
    assert!(after & termios::ECHO != 0, "the terminal is left with the echo off: {after:#x}");
}

fn unsafe_free_kill(pid: u32) {
    // `kill -INT <the child's number>`: only a process this test started
    let _ = Command::new("kill").args(["-INT", &pid.to_string()]).status();
}

const LINES: &str = "PROBE14_LINES";

/// The child of the escape probe: hold, read one ordinary line, say it, read a hidden line, say its length.
#[test]
fn child_reads_a_line_then_a_hidden_line() {
    if std::env::var_os(LINES).is_none() {
        return;
    }
    let _held = tty::hold().expect("the input is a terminal");
    println!("READY");
    std::io::stdout().flush().unwrap();
    let request = tty::read_line(false).unwrap_or_default();
    println!("REQUEST {request}");
    let hidden = tty::read_line(true).unwrap_or_default();
    println!("HIDDEN {}", hidden.len());
    std::io::stdout().flush().unwrap();
}

fn run_lines(paste: &[u8]) -> String {
    use rustix::pty::{grantpt, openpt, ptsname, unlockpt, OpenptFlags};
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a pseudo-terminal");
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = std::fs::OpenOptions::new().read(true).write(true).open(name.to_str().unwrap()).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_reads_a_line_then_a_hidden_line", "--nocapture", "--test-threads=1"])
        .env(LINES, "1")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave))
        .spawn()
        .unwrap();
    let mut file = std::fs::File::from(master);
    let (mut seen, mut buf) = (Vec::new(), [0u8; 4096]);
    let mut until = |file: &mut std::fs::File, seen: &mut Vec<u8>, mark: &str| {
        while !String::from_utf8_lossy(seen).contains(mark) {
            match file.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => seen.extend_from_slice(&buf[..n]),
            }
        }
    };
    until(&mut file, &mut seen, "READY");
    file.write_all(paste).unwrap();
    until(&mut file, &mut seen, "REQUEST ");
    until(&mut file, &mut seen, "\r\n");
    // give the child its second line if it still waits for one
    file.write_all(b"\n").unwrap();
    until(&mut file, &mut seen, "HIDDEN ");
    let _ = child.kill();
    let _ = child.wait();
    String::from_utf8_lossy(&seen).into_owned()
}

/// Probe: an escape byte right before a line end swallows the line end (`tty.rs` `edit_line`, the
/// `(1, _)` arm), so the next pasted line joins the request and is shown on the screen.
#[test]
fn probe_escape_before_the_line_end_pulls_the_next_line_onto_the_screen() {
    let screen = run_lines(b"set the password of bob to\x1b\nKq9pastedSecretZz\n");
    assert!(!screen.contains("Kq9pastedSecretZz"), "the pasted password is on the screen: {screen:?}");
}

/// Probe: the same through the start of an escape sequence (`ESC [`): the line end is no final byte.
#[test]
fn probe_unfinished_escape_sequence_pulls_the_next_line_onto_the_screen() {
    let screen = run_lines(b"set the password of bob to\x1b[\nKq9pastedSecretZz\n");
    assert!(!screen.contains("pastedSecretZz"), "the pasted password is on the screen: {screen:?}");
}
