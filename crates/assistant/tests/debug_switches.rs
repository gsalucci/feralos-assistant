//! The debug record through the built program, as a person runs it (`docs/designs/debug-record.md`,
//! sections 2, 3, 6 and 7): `assistant start`, `status`, `stop` and the bare command, with the
//! service's stand-in conversation (`--no-model-servers`). The conversation with the real
//! dialogue, the models and ursine is `debug_record.rs`. Every wait is for a message.

mod debug_support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use assistant_proto::{Client, ClientKind, Event, Input, Request, Screen, Typed, MAIN};
use debug_support::*;
use serde_json::Value;

const SECRET: &str = "Zebra-9-canary-debugrec";
const SOCKET: &str = "run/s.sock";

fn home_of(test: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("fa-{}-dbg-{test}", std::process::id()));
    assert!(
        home.join(SOCKET).as_os_str().len() <= 107,
        "{}",
        home.display()
    );
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("run")).unwrap();
    home
}

fn state(home: &Path) -> PathBuf {
    home.join("state/feralos-assistant")
}

fn debug_dir(home: &Path) -> PathBuf {
    state(home).join("debug")
}

fn settings(home: &Path, text: &str) {
    let file = home.join("config/feralos-assistant/settings.conf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn command(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_assistant"));
    c.current_dir(home)
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CONFIG_DIRS", home.join("xdg"));
    c
}

fn assistant(home: &Path, args: &[&str]) -> (i32, String) {
    let out = command(home)
        .args(args)
        .args(["--socket", SOCKET])
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

/// Stops the service of the test and removes its folder, whatever the test does.
struct Cleaned(PathBuf);

impl Drop for Cleaned {
    fn drop(&mut self) {
        assistant(&self.0, &["stop"]);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn start(home: &Path, flags: &[&str]) {
    let mut args = vec!["start", "--no-model-servers", "--idle-seconds", "0"];
    args.extend(flags);
    let (code, said) = assistant(home, &args);
    assert_eq!(code, 0, "{said}");
}

fn stop(home: &Path) {
    assert_eq!(
        assistant(home, &["stop"]),
        (0, "The assistant is stopped.\n".into())
    );
}

/// What `assistant status` says after "debug record: ".
fn debug_line(home: &Path) -> String {
    let (code, status) = assistant(home, &["status"]);
    assert_eq!(code, 0, "{status}");
    status
        .lines()
        .find_map(|l| l.trim().strip_prefix("debug record: "))
        .unwrap_or_else(|| panic!("no `debug record:` line in\n{status}"))
        .to_string()
}

/// A window on the main conversation that sends each of `lines` when the conversation waits for
/// one, and keeps every event it was sent. The lines are sent as typed, hidden ones included.
fn drive(home: &Path, lines: &[&str]) -> Vec<Event> {
    let mut window = Client::connect(&home.join(SOCKET), ClientKind::Window).unwrap();
    window
        .send(&Request::Open {
            conversation: MAIN.into(),
        })
        .unwrap();
    let (mut seen, mut rest) = (Vec::new(), lines.iter());
    loop {
        let event = window
            .event()
            .unwrap()
            .expect("the service closed the connection");
        seen.push(event.clone());
        if let Event::Screen(s) = event {
            if s.input != Input::Busy {
                let Some(text) = rest.next() else {
                    return seen;
                };
                window
                    .send(&Request::Say {
                        conversation: MAIN.into(),
                        reply_to: s.seq,
                        text: Typed((*text).to_string()),
                    })
                    .unwrap();
            }
        }
    }
}

fn screens(seen: &[Event]) -> Vec<&Screen> {
    seen.iter()
        .filter_map(|e| match e {
            Event::Screen(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn said_hello(seen: &[Event]) {
    let last = serde_json::to_string(screens(seen).last().unwrap()).unwrap();
    assert!(last.contains("You said: hello"), "{last}");
}

fn the_one_record(home: &Path) -> PathBuf {
    let files = records(&debug_dir(home));
    assert_eq!(files.len(), 1, "{files:?}");
    files[0].clone()
}

fn no_record(home: &Path) {
    let files = records(&debug_dir(home));
    assert!(files.is_empty(), "a record was written: {files:?}");
}

#[test]
fn by_default_the_record_rebuilds_the_conversation_and_has_no_secret() {
    let home = home_of("default");
    let _clean = Cleaned(home.clone());
    start(&home, &[]);
    let lines = [
        "users", "choose", "1", "login", SECRET, "password", SECRET, "hello",
    ];
    let seen = drive(&home, &lines);
    let file = the_one_record(&home);
    assert_eq!(debug_line(&home), file.display().to_string());
    // the service counts a front end out when it sees its connection end: wait for that, not for time
    while !assistant(&home, &["status"])
        .1
        .contains("front ends connected: 0")
    {}
    stop(&home);

    // where, how private, how named
    assert_private(&debug_dir(&home));
    assert!(
        is_record_name(file.file_name().unwrap().to_str().unwrap()),
        "{file:?}"
    );
    let events = events(&file);

    // the run: its start with the settings in force, its end
    let first = &events[0];
    assert_eq!(first["event"], "service_start", "{first}");
    assert_eq!(first["debug"]["on"], true, "{first}");
    assert_eq!(first["debug"]["from"], "default", "{first}");
    assert_eq!(first["idle_seconds"], 0, "{first}");
    assert_eq!(first["model_servers"], false, "{first}");
    assert_eq!(first["settings"]["debug"], true, "{first}");
    assert_eq!(first["settings"]["idle_seconds"], 0, "{first}");
    let last = events.last().unwrap();
    assert_eq!(
        (last["event"].as_str(), last["reason"].as_str()),
        (Some("service_end"), Some("stopped"))
    );

    // the front ends: this window, and the commands of the test
    let connected = of_kind(&events, "front_end_connected");
    assert_eq!(
        connected.iter().filter(|e| e["kind"] == "window").count(),
        1,
        "{connected:?}"
    );
    assert!(
        connected.iter().any(|e| e["kind"] == "control"),
        "{connected:?}"
    );
    assert!(!of_kind(&events, "front_end_left").is_empty());

    // every line the person sent, in order; a hidden one has no text
    let says: Vec<(bool, Option<&str>)> = of_kind(&events, "say")
        .iter()
        .map(|e| (e["hidden"].as_bool().unwrap(), e["text"].as_str()))
        .collect();
    let want: Vec<(bool, Option<&str>)> = lines
        .iter()
        .map(|l| {
            if *l == SECRET {
                (true, None)
            } else {
                (false, Some(*l))
            }
        })
        .collect();
    assert_eq!(says, want);
    for say in of_kind(&events, "say") {
        assert_eq!(say["conversation"], MAIN, "{say}");
        assert_eq!(say["kind"], "window", "{say}");
        assert!(say["seq"].as_u64().is_some_and(|s| s >= 1), "{say}");
        if say["hidden"] == true {
            assert!(say.get("text").is_none(), "{say}");
        }
    }

    // every screen the front end was sent, whole, the options of the choice among them
    let recorded: Vec<Value> = of_kind(&events, "screen")
        .iter()
        .map(|e| {
            serde_json::json!({
                "conversation": e["conversation"], "seq": e["seq"],
                "blocks": e["blocks"], "input": e["input"],
            })
        })
        .collect();
    let received: Vec<Value> = screens(&seen)
        .iter()
        .map(|s| serde_json::to_value(s).unwrap())
        .collect();
    assert_eq!(recorded, received);
    let choice = recorded
        .iter()
        .find(|s| s["input"]["kind"] == "choice")
        .expect("the choice screen");
    assert_eq!(
        choice["input"]["options"],
        serde_json::json!(["Restart the service", "Stop the service"])
    );

    // the typed value is in no byte the service kept: the record, the log, anything
    let bytes = all_bytes(&home.join("state"));
    assert!(!contains(&bytes, SECRET), "the typed value was kept");
    assert!(
        contains(&bytes, "You said: hello"),
        "the sweep read nothing"
    );
}

#[test]
fn no_debug_flag_and_the_setting_off_write_no_record_and_the_flag_wins_over_the_setting() {
    // (settings text, flags, whether a record is written)
    let cases: [(&str, &[&str], bool); 5] = [
        ("", &["--no-debug"], false),
        ("debug = off\n", &[], false),
        ("debug = off\n", &["--debug"], true),
        ("debug = on\n", &["--no-debug"], false),
        ("debug = on\n", &[], true),
    ];
    for (n, (text, flags, written)) in cases.into_iter().enumerate() {
        let home = home_of(&format!("switch{n}"));
        let _clean = Cleaned(home.clone());
        if !text.is_empty() {
            settings(&home, text);
        }
        start(&home, flags);
        // the conversation works whatever is recorded
        said_hello(&drive(&home, &["hello"]));
        let shown = debug_line(&home);
        stop(&home);
        let case = format!("settings {text:?}, flags {flags:?}");
        if written {
            let file = the_one_record(&home);
            assert_eq!(shown, file.display().to_string(), "{case}");
            assert_private(&debug_dir(&home));
            let events = events(&file);
            assert_eq!(events[0]["event"], "service_start", "{case}");
            let from = if flags.is_empty() { "settings" } else { "flag" };
            assert_eq!(events[0]["debug"]["from"], from, "{case}");
        } else {
            assert_eq!(shown, "off", "{case}");
            no_record(&home);
        }
    }
}

/// The bare command: the lines of a person on its standard input; it starts the service when
/// none runs, and the service stays when it leaves.
fn converse(home: &Path, flags: &[&str], lines: &[&str]) -> (i32, String, String) {
    let mut child = command(home)
        .args([
            "--socket",
            SOCKET,
            "--no-model-servers",
            "--idle-seconds",
            "0",
        ])
        .args(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(lines.join("\n").as_bytes()).unwrap();
    input.write_all(b"\n").unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_bare_command_passes_the_switch_to_the_service_it_starts() {
    let home = home_of("bare");
    let _clean = Cleaned(home.clone());
    settings(&home, "debug = off\n");
    assert_eq!(assistant(&home, &["status"]).0, 3, "nothing runs yet");
    let (code, out, err) = converse(&home, &["--debug"], &["hello"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("You said: hello"), "{out}");
    let file = the_one_record(&home);
    assert_eq!(debug_line(&home), file.display().to_string());
    stop(&home);
    let events = events(&file);
    assert_eq!(events[0]["debug"]["from"], "flag", "{}", events[0]);
    let says: Vec<(&str, &str)> = of_kind(&events, "say")
        .iter()
        .map(|e| (e["kind"].as_str().unwrap(), e["text"].as_str().unwrap()))
        .collect();
    assert_eq!(says, [("terminal", "hello")]);

    // and the other way: the flag off, the setting on, a service started by the bare command
    let home = home_of("bare-off");
    let _clean = Cleaned(home.clone());
    settings(&home, "debug = on\n");
    let (code, out, _) = converse(&home, &["--no-debug"], &["hello"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(debug_line(&home), "off");
    stop(&home);
    no_record(&home);
}

#[test]
fn a_wrong_setting_and_both_flags_are_refused_and_the_usage_lists_the_flags() {
    let home = home_of("refused");
    let _clean = Cleaned(home.clone());
    settings(&home, "debug = maybe\n");
    let (code, said) = assistant(&home, &["start", "--no-model-servers"]);
    assert_eq!(code, 2, "{said}");
    assert!(
        said.contains("settings.conf, line 1: debug is `on` or `off`"),
        "{said}"
    );
    settings(&home, "");
    let (code, said) = assistant(
        &home,
        &["start", "--no-model-servers", "--debug", "--no-debug"],
    );
    assert_eq!(code, 2, "{said}");
    assert!(
        said.contains("--debug and --no-debug cannot be given together"),
        "{said}"
    );
    no_record(&home);
    // the usage that every refusal prints lists both flags
    let (_, said) = assistant(&home, &["start", "--no-such-option"]);
    for flag in ["--debug", "--no-debug"] {
        assert!(said.contains(flag), "{said}");
    }
    // the shipped settings file shows the default
    let shipped = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/settings.conf"),
    )
    .unwrap();
    assert!(
        shipped.lines().any(|l| l.trim() == "#debug = on"),
        "{shipped}"
    );
    // and a settings file that sets it is read
    let mut s = assistant_proto::settings::Settings::default();
    s.apply("debug = off\n", "test").unwrap();
    s.apply("debug = on\n", "test").unwrap();
}

#[test]
fn a_record_that_cannot_be_written_leaves_the_conversation_working() {
    let home = home_of("unwritable");
    let _clean = Cleaned(home.clone());
    // a file stands where the folder of the records should be
    std::fs::create_dir_all(state(&home)).unwrap();
    std::fs::write(debug_dir(&home), "not a folder").unwrap();
    start(&home, &[]);
    for _ in 0..3 {
        said_hello(&drive(&home, &["hello"]));
    }
    let shown = debug_line(&home);
    assert!(shown.starts_with("not written ("), "{shown}");
    stop(&home);
    // noted once in the log, not once for each message
    let log = std::fs::read_to_string(state(&home).join("service.log")).unwrap();
    let notes = log.lines().filter(|l| l.contains("debug record")).count();
    assert_eq!(notes, 1, "{log}");
    assert_eq!(
        std::fs::read_to_string(debug_dir(&home)).unwrap(),
        "not a folder"
    );
}
