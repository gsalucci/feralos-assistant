//! `assistant start`, `status` and `stop` as a person runs them: the built program, a runtime
//! folder of its own, no model servers. The scenario with the real model servers runs in a
//! FeralOS container (`docs/designs/launcher-and-windows.md`, "Acceptance").

use std::path::{Path, PathBuf};
use std::process::Command;

use assistant_proto::{Client, ClientKind, Event, Input, Request, Typed, MAIN};

const SECRET: &str = "hunter2-secret";
const SOCKET: &str = "run/s.sock";

/// The folder of one test, short and under the system's temporary folder: a socket path is at
/// most 107 bytes, and the build folder of a deep checkout is longer than that.
fn home_of(test: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("fa-{}-{test}", std::process::id()));
    assert!(
        home.join(SOCKET).as_os_str().len() <= 107,
        "{}",
        home.display()
    );
    home
}

fn assistant(home: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_assistant"))
        .args(args)
        .args(["--socket", SOCKET])
        .current_dir(home)
        .env("XDG_STATE_HOME", home.join("state"))
        // the settings of the test, never the ones of the person who runs it
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CONFIG_DIRS", home.join("xdg"))
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

/// Stops the service of the test whatever the test does.
struct Stopped(PathBuf);

impl Drop for Stopped {
    fn drop(&mut self) {
        assistant(&self.0, &["stop"]);
    }
}

#[test]
fn start_status_and_stop_and_the_log_never_holds_what_was_typed() {
    let home = home_of("launch");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("run")).unwrap();
    let guard = Stopped(home.clone());
    assert_eq!(
        assistant(&home, &["status"]),
        (3, "The assistant is not running.\n".into())
    );
    assert_eq!(
        assistant(&home, &["stop"]),
        (0, "The assistant is not running.\n".into())
    );
    let started = assistant(
        &home,
        &["start", "--no-model-servers", "--idle-seconds", "0"],
    );
    assert_eq!(started, (0, "The assistant is running.\n".into()));
    let again = assistant(&home, &["start", "--no-model-servers"]);
    assert_eq!(again, (0, "The assistant was already running.\n".into()));

    // a conversation with a hidden value, as a window has it
    let socket = home.join(SOCKET);
    let mut window = Client::connect(&socket, ClientKind::Window).unwrap();
    let conversation = MAIN.to_string();
    window.send(&Request::Open { conversation }).unwrap();
    for line in [
        "login",
        SECRET,
        "password",
        SECRET,
        "a line that is no JSON at all",
    ] {
        let seq = loop {
            match window.event().unwrap().expect("open") {
                Event::Screen(s) if s.input != Input::Busy => break s.seq,
                _ => {}
            }
        };
        let text = Typed(line.to_string());
        window
            .send(&Request::Say {
                conversation: MAIN.into(),
                reply_to: seq,
                text,
            })
            .unwrap();
    }
    // a line that is no message, with the value in it: refused, and its content is not repeated
    use std::io::Write;
    let mut raw = window.sender().unwrap();
    writeln!(raw, "{{\"type\":\"say\",\"text\":\"{SECRET}\"").unwrap();
    let refused = loop {
        if let Event::Error { message, .. } = window.event().unwrap().expect("open") {
            break message;
        }
    };
    assert!(!refused.contains(SECRET), "{refused}");

    // The commands above have left; the service counts a front end out when it sees its
    // connection end, which can be after the next command asks. So the count is waited for.
    let status = loop {
        let (code, status) = assistant(&home, &["status"]);
        assert_eq!(code, 0, "{status}");
        if status.contains("front ends connected: 1, conversations: 1") {
            break status;
        }
    };
    assert!(
        status.contains("it runs until `assistant stop`"),
        "{status}"
    );

    assert_eq!(
        assistant(&home, &["stop"]),
        (0, "The assistant is stopped.\n".into())
    );
    // the window is told, and then its connection is closed
    let reason = assistant_proto::ByeReason::Stopped;
    let mut last = None;
    while let Some(event) = window.event().unwrap() {
        last = Some(event);
    }
    assert_eq!(last, Some(Event::Bye { reason }));
    assert!(!socket.exists(), "the socket is removed with the service");
    assert_eq!(assistant(&home, &["status"]).0, 3);
    let log = std::fs::read_to_string(home.join("state/feralos-assistant/service.log")).unwrap();
    assert!(
        log.contains("service: starts on") && log.contains("service: ends (Stopped)"),
        "{log}"
    );
    assert!(!log.contains(SECRET), "{log}");
    drop(guard);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_settings_file_sets_the_idle_time_a_flag_overrides_it_and_a_broken_file_stops_only_a_start() {
    let home = home_of("settings");
    let _ = std::fs::remove_dir_all(&home);
    let (system, user) = (
        home.join("xdg/feralos-assistant/settings.conf"),
        home.join("config/feralos-assistant/settings.conf"),
    );
    for file in [&system, &user] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    }
    std::fs::create_dir_all(home.join("run")).unwrap();
    let guard = Stopped(home.clone());
    let idle = |home: &Path| {
        let (code, status) = assistant(home, &["status"]);
        assert_eq!(code, 0, "{status}");
        status.lines().last().unwrap_or_default().trim().to_string()
    };
    // the system's file, then the user's over it, then the flag over both
    std::fs::write(&system, "idle_seconds = 120\n").unwrap();
    assert_eq!(assistant(&home, &["start", "--no-model-servers"]).0, 0);
    assert_eq!(
        idle(&home),
        "it stops by itself after 120 seconds without a message"
    );
    assistant(&home, &["stop"]);
    std::fs::write(&user, "idle_seconds = 0   # never\n").unwrap();
    assert_eq!(assistant(&home, &["start", "--no-model-servers"]).0, 0);
    assert_eq!(idle(&home), "it runs until `assistant stop`");
    assistant(&home, &["stop"]);
    let flag = ["start", "--no-model-servers", "--idle-seconds", "45"];
    assert_eq!(assistant(&home, &flag).0, 0);
    assert_eq!(
        idle(&home),
        "it stops by itself after 45 seconds without a message"
    );
    // a broken file: a start says where, and the running service can still be asked and stopped
    std::fs::write(&user, "idle_seconds = soon\n").unwrap();
    let (code, said) = assistant(&home, &["start", "--no-model-servers"]);
    assert_eq!(code, 2);
    assert!(
        said.contains("settings.conf, line 1: idle_seconds takes a whole number"),
        "{said}"
    );
    assert_eq!(assistant(&home, &["status"]).0, 0);
    assert_eq!(
        assistant(&home, &["stop"]),
        (0, "The assistant is stopped.\n".into())
    );
    drop(guard);
    let _ = std::fs::remove_dir_all(&home);
}

/// The bare `assistant`: the program with the lines of a person on its standard input.
fn converse(home: &Path, lines: &[&str]) -> (i32, String, String) {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_assistant"))
        .args([
            "--socket",
            SOCKET,
            "--no-model-servers",
            "--idle-seconds",
            "0",
        ])
        .current_dir(home)
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CONFIG_DIRS", home.join("xdg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(lines.join("\n").as_bytes()).unwrap();
    input.write_all(b"\n").unwrap();
    // the end of the input ends the conversation
    drop(input);
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_bare_command_starts_the_service_shows_the_opening_and_answers_the_first_line() {
    let home = home_of("bare");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("run")).unwrap();
    let guard = Stopped(home.clone());
    assert_eq!(assistant(&home, &["status"]).0, 3, "nothing runs yet");

    // no service runs: the command starts it, then the first screen and the answer to the first
    // line follow. Without model servers there is no progress line to print.
    let (code, out, err) = converse(&home, &["hello"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(
        out,
        "Hello. What do you want to do?\n> You said: hello\n> \n"
    );
    // the service stays up when the terminal leaves, and the second command finds it
    let (code, status) = assistant(&home, &["status"]);
    assert_eq!(code, 0, "{status}");

    // the same conversation, attached to by a later command, with a hidden value in it: the
    // value is read, shown nowhere, and is in no log
    let (code, out, err) = converse(&home, &["users", "login", SECRET, "password", SECRET]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    for want in [
        "| name  number\n",
        "Logged in.\n",
        "The password has 14 characters.\n",
    ] {
        assert!(out.contains(want), "{want:?} is not in\n{out}");
    }
    assert!(!out.contains(SECRET), "{out}");
    assert_eq!(
        assistant(&home, &["stop"]),
        (0, "The assistant is stopped.\n".into())
    );
    let log = std::fs::read_to_string(home.join("state/feralos-assistant/service.log")).unwrap();
    assert!(!log.contains(SECRET), "{log}");
    drop(guard);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_bare_command_says_why_the_service_could_not_start() {
    let home = home_of("bare-broken");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("run")).unwrap();
    std::fs::create_dir_all(home.join("config/feralos-assistant")).unwrap();
    std::fs::write(
        home.join("config/feralos-assistant/settings.conf"),
        "idle_seconds = soon\n",
    )
    .unwrap();
    let (code, out, err) = converse(&home, &["hello"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("idle_seconds takes a whole number"), "{err}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_bare_command_says_at_once_that_a_model_server_stays_down_even_when_it_failed_before_it_came()
{
    let home = home_of("bare-down");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("run")).unwrap();
    std::fs::create_dir_all(home.join("models")).unwrap();
    for model in ["chat.gguf", "embedding.gguf"] {
        std::fs::write(home.join("models").join(model), "").unwrap();
    }
    let guard = Stopped(home.clone());
    let run = |extra: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_assistant"))
            .args(extra)
            .args([
                "--socket",
                SOCKET,
                "--models",
                "models",
                "--llama-server",
                "/bin/false",
            ])
            .current_dir(&home)
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CONFIG_DIRS", home.join("xdg"))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.code().unwrap_or(-1), text)
    };
    // the first command starts the service and hears the servers fail
    let (code, text) = run(&["--idle-seconds", "30"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("stopped twice and stays stopped"), "{text}");
    // a command that comes after the failure is told at once, and so is `start`
    let (code, text) = run(&[]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("stopped twice and stays stopped"), "{text}");
    let (code, text) = run(&["start"]);
    assert_eq!(code, 2, "{text}");
    drop(guard);
    let _ = std::fs::remove_dir_all(&home);
}

/// Two model files and a manifest that names them, in a folder of their own.
fn models_folder(test: &str, chat: &[u8]) -> (PathBuf, PathBuf) {
    use sha2::{Digest, Sha256};
    let home = home_of(test);
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("models")).unwrap();
    let embedding: &[u8] = b"the embedding file";
    std::fs::write(home.join("models/chat.gguf"), chat).unwrap();
    std::fs::write(home.join("models/embedding.gguf"), embedding).unwrap();
    let right: &[u8] = b"the chat file";
    let entry = |name: &str, bytes: &[u8]| {
        format!(
            "[[model]]\nname = \"{name}\"\nfile = \"{name}\"\nsize_bytes = {}\nsha256 = \"{:x}\"\n",
            bytes.len(),
            Sha256::digest(bytes)
        )
    };
    let manifest = home.join("models.toml");
    std::fs::write(
        &manifest,
        entry("chat.gguf", right) + &entry("embedding.gguf", embedding),
    )
    .unwrap();
    (home, manifest)
}

#[test]
fn models_check_names_the_file_that_is_wrong_and_start_refuses_it() {
    let (home, manifest) = models_folder("models", b"the chat FILE");
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_assistant"))
            .args(args)
            .args(["--manifest", manifest.to_str().unwrap()])
            .args(["--models", home.join("models").to_str().unwrap()])
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CONFIG_DIRS", home.join("xdg"))
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr),
        )
    };
    let (code, text) = run(&["models", "check"]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("chat.gguf")
            && text.contains("SHA-256")
            && text.contains("assistant models fetch"),
        "{text}"
    );
    assert!(
        !text.contains("embedding.gguf"),
        "the right file is not named: {text}"
    );

    // the service does not start on it, and says what fixes it
    let socket = home.join("run/s.sock");
    let (code, text) = run(&[
        "start",
        "--llama-server",
        "/bin/true",
        "--socket",
        socket.to_str().unwrap(),
    ]);
    assert_eq!(code, 2, "{text}");
    assert!(
        text.contains("SHA-256") && text.contains("assistant models fetch"),
        "{text}"
    );
    assert!(!socket.exists(), "no service was left behind");

    // the right file: check passes
    std::fs::write(home.join("models/chat.gguf"), b"the chat file").unwrap();
    assert_eq!(run(&["models", "check"]).0, 0);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_model_servers_are_started_on_socket_files_with_a_key_that_only_the_user_can_read() {
    use std::os::unix::fs::PermissionsExt;
    let home = home_of("closed");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("run")).unwrap();
    std::fs::create_dir_all(home.join("models")).unwrap();
    for model in ["chat.gguf", "embedding.gguf"] {
        std::fs::write(home.join("models").join(model), "").unwrap();
    }
    // a model server that writes down how it was started and ends
    let program = home.join("llama-server");
    std::fs::write(&program, "#!/bin/sh\necho \"$@\" >> args.txt\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let guard = Stopped(home.clone());
    let (code, text) = assistant(
        &home,
        &[
            "start",
            "--models",
            "models",
            "--llama-server",
            program.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 2, "{text}");
    let args = std::fs::read_to_string(home.join("args.txt")).unwrap();
    let run = home.join("run");
    for name in ["chat", "embedding"] {
        let host = format!("--host {}/{name}.sock", run.display());
        assert!(args.contains(&host), "{args}");
    }
    assert!(
        args.contains(&format!("--api-key-file {}/model.key", run.display())),
        "{args}"
    );
    assert!(
        !args.contains("--port") && !args.contains("127.0.0.1"),
        "no port on the loopback: {args}"
    );
    let key = run.join("model.key");
    assert_eq!(
        std::fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(std::fs::read_to_string(&key).unwrap().trim().len(), 64);
    drop(guard);
    let _ = std::fs::remove_dir_all(&home);
}

/// A service process that is ended when it goes out of scope.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_second_start_during_the_check_of_the_model_files_hears_that_a_service_runs_and_hashes_nothing()
{
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    let home = home_of("bind");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("models")).unwrap();
    // a chat file of zeros that takes a while to hash: 256 MiB, a hole in the folder, no disk used
    let size: u64 = 256 << 20;
    std::fs::File::create(home.join("models/chat.gguf"))
        .unwrap()
        .set_len(size)
        .unwrap();
    let mut hash = Sha256::new();
    let zeros = vec![0u8; 1 << 20];
    (0..size >> 20).for_each(|_| hash.update(&zeros));
    std::fs::write(home.join("models/embedding.gguf"), b"the embedding file").unwrap();
    let entry = |name: &str, size: u64, sha: String| {
        format!("[[model]]\nname = \"{name}\"\nfile = \"{name}\"\nsize_bytes = {size}\nsha256 = \"{sha}\"\n")
    };
    let manifest = home.join("models.toml");
    std::fs::write(
        &manifest,
        entry("chat.gguf", size, format!("{:x}", hash.finalize()))
            + &entry(
                "embedding.gguf",
                18,
                format!("{:x}", Sha256::digest(b"the embedding file")),
            ),
    )
    .unwrap();
    let serve = |stderr: Stdio| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_assistant"));
        c.args([
            "serve",
            "--idle-seconds",
            "0",
            "--llama-server",
            "/bin/true",
        ])
        .args(["--socket", home.join("run/s.sock").to_str().unwrap()])
        .args(["--models", home.join("models").to_str().unwrap()])
        .args(["--manifest", manifest.to_str().unwrap()])
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CONFIG_DIRS", home.join("xdg"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
        c
    };
    let mut first = Running(serve(Stdio::piped()).spawn().unwrap());
    let mut lines = BufReader::new(first.0.stderr.take().unwrap()).lines();
    // the first service says it checks the files: it holds the lock by now, and is still hashing
    let said = lines
        .by_ref()
        .map_while(Result::ok)
        .find(|l| l.contains("checking model files"));
    assert!(
        said.is_some(),
        "the first service never said it checks the files"
    );

    // the second start says one of the two things, whichever it reaches first; it is ended after
    // (a start that checked the files and bound the socket would otherwise run for ever)
    let mut second = Running(serve(Stdio::piped()).spawn().unwrap());
    let stderr = second.0.stderr.take().unwrap();
    let (heard, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if heard.send(line).is_err() {
                return;
            }
        }
    });
    let first_word =
        std::iter::from_fn(|| lines.recv_timeout(std::time::Duration::from_secs(60)).ok())
            .find(|l| l.contains("already runs") || l.contains("checking model files"));
    let first_word = first_word.expect("the second start said nothing");
    assert!(
        first_word.contains("already runs"),
        "the second start hashed first: {first_word}"
    );
    std::io::stderr().flush().unwrap();
    drop(second);
    drop(first);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_service_that_cannot_write_the_key_does_not_start_and_leaves_no_socket_file() {
    let home = home_of("nokey");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("models")).unwrap();
    for model in ["chat.gguf", "embedding.gguf"] {
        std::fs::write(home.join("models").join(model), "").unwrap();
    }
    // a folder that is not empty where the key file goes: the file cannot be put in its place
    std::fs::create_dir_all(home.join("run/model.key/in-the-way")).unwrap();
    let guard = Stopped(home.clone());
    let (code, text) = assistant(
        &home,
        &["start", "--models", "models", "--llama-server", "/bin/true"],
    );
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("model.key"), "{text}");
    assert!(
        !home.join(SOCKET).exists(),
        "the socket file was left behind"
    );
    drop(guard);
    let _ = std::fs::remove_dir_all(&home);
}
