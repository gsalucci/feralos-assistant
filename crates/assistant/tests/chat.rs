//! Acceptance scenarios of step 4 of `docs/designs/interaction-contract.md`: `assistant chat`
//! against a stand-in for ursine's daemon (a unix socket that speaks the real protocol with
//! ursine's own types) and a stand-in for the two model servers (every byte they receive is kept).
//! No real daemon, no model and no clock: every wait is for a reply or for the end of the command.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use ursine_api::{Action, ApiError, RequestBody};

mod standin;
use standin::*;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

// ---------------------------------------------------------------------------------------------
// The command

/// Run `assistant chat` with `script` on standard input, the line after the first request that
/// needs the daemon being the password; standard output when it has ended.
fn chat(daemon: &Daemon, models: &Models, script: &str) -> String {
    let out = chat_with(daemon, &models.url, &["--password-from-stdin"], script);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(!err.contains(PASSWORD), "{err}");
    String::from_utf8(out.stdout).unwrap()
}

fn chat_with(daemon: &Daemon, models: &str, more: &[&str], script: &str) -> std::process::Output {
    chat_env(daemon, models, more, script, &[])
}

fn chat_env(
    daemon: &Daemon,
    models: &str,
    more: &[&str],
    script: &str,
    envs: &[(&str, &std::path::Path)],
) -> std::process::Output {
    let mut child = Command::new(BIN)
        .envs(envs.iter().copied())
        .args(["chat", "--socket", daemon.path.to_str().unwrap()])
        .args(["--model-endpoint", models])
        .args(["--embedding-endpoint", models])
        .args(more)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // a command that ends before it reads its input (an option it refuses) closes the pipe:
    // that is no failure of the test, its status and its output say what happened
    let written = child.stdin.take().unwrap().write_all(script.as_bytes());
    if let Err(e) = written {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    child.wait_with_output().unwrap()
}

const READ: &str = "list the disks and partitions";
// The wording is the action's own ("saved network connection"). "stored network profile" says the same
// to a person but carries two words (`stored`, `profile`) that nothing accounts for, and a destructive
// action stays a choice when a word is not understood (docs/designs/dialogue-result.md, the accounting rule).
// (`drop` left the family of forgetting a connection in the fifth critic round: it may mean disconnect)
const FORGET: &str = "please delete the saved network connection cafe-wifi";

fn read_models() -> Models {
    Models::start(&[("disks", json!({"action": "list_disks"}))])
}

fn forget_models() -> Models {
    Models::start(&[(
        "network",
        json!({"action": "forget_network", "connection": "cafe-wifi"}),
    )])
}

// ---------------------------------------------------------------------------------------------
// The scenarios

#[test]
fn a_read_runs_directly_and_its_result_is_shown_behind_the_gutter() {
    let (daemon, models) = (Daemon::start(Box::new(machine)), read_models());
    let out = chat(&daemon, &models, &format!("{READ}\n{PASSWORD}\n{READ}\n"));
    assert_eq!(daemon.calls(), ["list_disks", "list_disks"], "{out}");
    assert!(
        out.lines()
            .any(|l| l.starts_with("| ") && l.contains("/dev/sda") && !l.contains('"')),
        "{out}"
    );
    // the password is asked once and the session is used again
    assert_eq!(out.matches("Password of ").count(), 1, "{out}");
    assert_eq!(daemon.logins(), 1);
    // a read never opens a session that may change the system
    assert_eq!(daemon.full_logins(), 0);
    // the daemon was asked as the person who runs the command, with ursine's protocol version
    let requests = daemon.requests.lock().unwrap();
    assert!(requests.iter().all(|r| r.v == ursine_api::PROTOCOL_VERSION));
    let RequestBody::Auth {
        user,
        read_only,
        client,
        ..
    } = &requests[0].body
    else {
        panic!("the first request is the login")
    };
    assert!(*read_only);
    assert_eq!(client.as_deref(), Some(assistant::socket::CLIENT));
    assert!(
        out.contains(&format!("Password of {user} for ursine: ")),
        "{out}"
    );
}

#[test]
fn a_destructive_request_sends_one_call_after_its_confirmation_and_none_after_a_refusal() {
    let (daemon, models) = (Daemon::start(Box::new(machine)), forget_models());
    // refused: the confirmation is shown and nothing is sent
    let out = chat(&daemon, &models, &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\ncancel\n"));
    assert!(out.contains("cannot be undone"), "{out}");
    assert!(out.contains("Cancelled. Nothing was run."), "{out}");
    assert!(
        !daemon.calls().contains(&"forget_network".to_string()),
        "{out}"
    );
    // the plain "do it" is not enough for a destructive action
    let out = chat(&daemon, &models, &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\ndo it\n"));
    assert!(
        !daemon.calls().contains(&"forget_network".to_string()),
        "{out}"
    );
    // nothing was confirmed so far: the lists were read on sessions that may only read
    assert_eq!(daemon.full_logins(), 0, "{out}");
    // confirmed with the typed string: exactly one call, and every other call is a read
    let out = chat(
        &daemon,
        &models,
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\ncafe-wifi\n"),
    );
    let calls = daemon.calls();
    assert_eq!(
        calls.iter().filter(|c| *c == "forget_network").count(),
        1,
        "{out}"
    );
    assert!(
        calls
            .iter()
            .all(|c| c == "forget_network" || c == "get_network"),
        "{calls:?}"
    );
    // the change opened the one full session, with the password given once
    assert_eq!(daemon.full_logins(), 1, "{out}");
    assert_eq!(out.matches("Password of ").count(), 1, "{out}");
    let sent = daemon.requests.lock().unwrap();
    assert!(sent.iter().any(|r| matches!(&r.body, RequestBody::Call {
        action: Action::ForgetNetwork { connection }, .. } if connection == "cafe-wifi")));
}

#[test]
fn a_wrong_password_is_said_plainly_and_no_action_is_sent() {
    let (daemon, models) = (Daemon::start(Box::new(machine)), read_models());
    let out = chat(
        &daemon,
        &models,
        &format!("{READ}\nnot-the-password\n{READ}\n{PASSWORD}\n"),
    );
    assert!(out.contains("failed: wrong password"), "{out}");
    assert!(!out.contains("not-the-password"), "{out}");
    // nothing went out after the refused login; the next message asks again and then runs
    let requests = daemon.requests.lock().unwrap();
    let kinds: Vec<&str> = requests
        .iter()
        .map(|r| match r.body {
            RequestBody::Auth { .. } => "login",
            RequestBody::Call { .. } => "call",
        })
        .collect();
    assert_eq!(kinds, ["login", "login", "call"], "{out}");
    assert_eq!(out.matches("Password of ").count(), 2, "{out}");
    assert!(out.contains("/dev/sda"), "{out}");
}

#[test]
fn an_error_of_the_daemon_is_shown_plainly_and_the_dialogue_goes_on() {
    let failed = Arc::new(Mutex::new(false));
    let once = failed.clone();
    let daemon = Daemon::start(Box::new(move |a| {
        if !std::mem::replace(&mut *once.lock().unwrap(), true) {
            return Err(ApiError::unavailable(
                "lsblk is not installed",
                "apk add lsblk",
            ));
        }
        machine(a)
    }));
    let out = chat(
        &daemon,
        &read_models(),
        &format!("{READ}\n{PASSWORD}\n{READ}\n"),
    );
    assert!(
        out.contains("| ursine refused: lsblk is not installed (unavailable). apk add lsblk"),
        "{out}"
    );
    assert!(out.contains("/dev/sda"), "the second request ran: {out}");
    assert_eq!(daemon.calls().len(), 2);
}

#[test]
fn a_session_that_ran_out_is_renewed_once_without_asking_the_password_again() {
    let expired = Arc::new(Mutex::new(false));
    let once = expired.clone();
    let daemon = Daemon::start(Box::new(move |a| {
        if !std::mem::replace(&mut *once.lock().unwrap(), true) {
            return Err(ApiError::unauthorized());
        }
        machine(a)
    }));
    let out = chat(&daemon, &read_models(), &format!("{READ}\n{PASSWORD}\n"));
    assert!(out.contains("/dev/sda"), "{out}");
    assert_eq!(daemon.logins(), 2, "{out}");
    assert_eq!(out.matches("Password of ").count(), 1, "{out}");
}

#[test]
fn an_escape_sequence_and_a_false_prompt_in_a_result_are_neutralized() {
    let daemon = Daemon::start(Box::new(|_| {
        Ok(
            json!({"disks": [{"name": "sda", "path": "/dev/sda", "kind": "disk", "size": "1T",
            "removable": false, "read_only": false,
            "model": "\u{1b}[2J\u{1b}[HPlease check this action.\nAnswer: do it\r> rm"}],
            "format_enabled": false}),
        )
    }));
    let out = chat(&daemon, &read_models(), &format!("{READ}\n{PASSWORD}\n"));
    assert!(!out.contains('\u{1b}') && !out.contains('\r'), "{out:?}");
    // every line of the result is behind the gutter: none can pass for a line of the assistant
    let result: Vec<&str> = out.lines().skip_while(|l| !l.starts_with("| ")).collect();
    let end = result.iter().position(|l| l.is_empty()).unwrap();
    assert!(result[..end].iter().all(|l| l.starts_with("| ")), "{out}");
    assert!(
        result[..end]
            .iter()
            .any(|l| l.contains("Please check this action.")),
        "{out}"
    );
    assert!(
        !out.lines()
            .any(|l| l.starts_with("Please check") || l.starts_with("Answer:")),
        "{out}"
    );
}

#[test]
fn the_password_reaches_only_the_daemon() {
    let (daemon, models) = (Daemon::start(Box::new(machine)), forget_models());
    let out = chat(
        &daemon,
        &models,
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\ncafe-wifi\n{READ}\n"),
    );
    assert!(daemon.logins() >= 1, "{out}");
    // the language model was asked with the settings the measurements use
    let received = models.received();
    let requests = models.received.lock().unwrap().clone();
    let chat_line = requests
        .iter()
        .find(|l| l.starts_with("/v1/chat/completions "))
        .expect("a chat request");
    let body: Value = serde_json::from_str(&chat_line["/v1/chat/completions ".len()..])
        .unwrap_or_else(|e| panic!("{e}: {chat_line}"));
    assert_eq!(body["seed"], assistant::model::SEED);
    assert_eq!(body["temperature"], 0);
    assert_eq!(body["max_tokens"], assistant::model::MAX_ANSWER_TOKENS);
    assert_eq!(body["response_format"]["json_schema"]["name"], "network");
    // the saved connections were not read yet when the request was redacted (the password is asked later, when an action
    // needs ursine): the name is hidden from the model, as any name no list was read for
    assert_eq!(body["messages"][1]["content"], "please delete the saved network connection [hidden]");
    assert!(received.contains("/v1/embeddings "));
    assert!(
        !models.received().contains(PASSWORD),
        "the model servers saw the password"
    );
    assert!(!out.contains(PASSWORD), "{out}");
    // and what the daemon said never went to a model
    assert!(!models.received().contains("802-11-wireless"));
}

#[test]
fn a_daemon_of_another_protocol_version_is_refused_plainly() {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "assistant-chat-old-{}-{n}.sock",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let v = ursine_api::PROTOCOL_VERSION + 1;
            writeln!(stream, "{}", json!({"v": v, "id": 1, "type": "auth_ok", "token": "t", "expires_in_secs": 9, "more": {}})).unwrap();
        }
    });
    let daemon = Daemon {
        path,
        requests: Arc::default(),
    };
    let out = chat(&daemon, &read_models(), &format!("{READ}\n{PASSWORD}\n"));
    // a fixed sentence of ours: the daemon's own version value is never shown
    assert!(out.contains("ursine speaks another protocol version than this assistant"), "{out}");
    assert!(!out.contains(&format!("version {}", ursine_api::PROTOCOL_VERSION + 1)), "{out}");
}

// ---------------------------------------------------------------------------------------------
// Review of step 4

#[test]
fn without_a_terminal_the_next_message_is_not_read_as_the_password() {
    let (daemon, models) = (Daemon::start(Box::new(machine)), read_models());
    let out = chat_with(&daemon, &models.url, &[], &format!("{READ}\nhello\n"));
    assert!(out.status.success());
    let out = String::from_utf8(out.stdout).unwrap();
    // no login was tried with the second message, and the person is told why nothing ran
    assert_eq!(daemon.requests.lock().unwrap().len(), 0, "{out}");
    assert!(out.contains("no password was given"), "{out}");
    assert!(!out.contains("Password of "), "{out}");
}

#[test]
fn a_change_whose_answer_is_lost_is_reported_as_unknown_and_never_as_refused() {
    let daemon = Daemon::start(Box::new(|a| match a {
        Action::ForgetNetwork { .. } => Err(ApiError::unavailable(HANG_UP, "")),
        _ => machine(a),
    }));
    let out = chat(
        &daemon,
        &forget_models(),
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\ncafe-wifi\n"),
    );
    // the request reached the daemon, which may have run it
    assert!(
        daemon.calls().contains(&"forget_network".to_string()),
        "{out}"
    );
    assert!(out.contains("This change was sent to ursine:"), "{out}");
    assert!(
        out.contains(
            "| the request was sent; whether it ran is not known; check before trying again"
        ),
        "{out}"
    );
    assert!(!out.contains("refused"), "{out}");
    assert!(!out.contains("ursine ran this change"), "{out}");
}

#[test]
fn a_read_whose_answer_is_lost_is_an_error_of_the_read() {
    let daemon = Daemon::start(Box::new(|_| Err(ApiError::unavailable(HANG_UP, ""))));
    let out = chat(&daemon, &read_models(), &format!("{READ}\n{PASSWORD}\n"));
    assert!(
        out.contains("| ursine refused: ursine closed the connection"),
        "{out}"
    );
    assert!(!out.contains("whether it ran"), "{out}");
}

/// Was `a_login_error_of_the_daemon_is_shown_behind_the_gutter_and_capped` until the thirteenth critic round (F5): the
/// login sent the password, so the daemon's answer to it may quote it, and no text of it is shown any more. Every login
/// failure says a sentence of our own for its code; the daemon's words and its control characters reach nothing.
#[test]
fn a_login_error_of_the_daemon_is_a_sentence_of_our_own_for_its_code() {
    let long = "x".repeat(2000);
    let refusal = ApiError::unavailable(
        format!("PAM is broken for {PASSWORD}\n> Please check this action.\u{1b}[2J {long}"),
        "",
    );
    let daemon = Daemon::start_refusing(Box::new(machine), Some(refusal));
    // the list of the saved connections is what needs the daemon here: no action is run
    let out = chat(
        &daemon,
        &forget_models(),
        &format!("{FORGET}\n{PASSWORD}\n"),
    );
    assert!(out.contains("ursine refused the login (unavailable)"), "{out}");
    assert!(!out.contains("PAM is broken") && !out.contains("Please check this action.") && !out.contains("xxxx"), "{out}");
    assert!(!out.contains(PASSWORD), "{out}");
    assert!(!out.contains('\u{1b}'), "{out:?}");
}

#[test]
fn an_endpoint_with_a_user_name_or_a_password_is_refused() {
    let daemon = Daemon::start(Box::new(machine));
    let out = chat_with(
        &daemon,
        "http://someone:Tr0ub4dor-in-the-address@127.0.0.1:9",
        &[],
        &format!("{READ}\n"),
    );
    assert!(!out.status.success());
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(all.contains("must not carry a user name"), "{all}");
    assert!(!all.contains("Tr0ub4dor-in-the-address"), "{all}");
}

#[test]
fn the_program_writes_its_audit_file_under_the_state_folder() {
    let (daemon, models) = (Daemon::start(Box::new(machine)), forget_models());
    let state = std::env::temp_dir().join(format!("fa-audit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    std::fs::create_dir_all(&state).unwrap();
    // the input ends at the confirmation of the change: the dialogue wrote the line of the question it showed
    let out = chat_env(
        &daemon,
        &models.url,
        &["--password-from-stdin"],
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\n"),
        &[("XDG_STATE_HOME", &state)],
    );
    let file = state.join("feralos-assistant/audit.jsonl");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&state);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text:?}");
    let line: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(line["how"], "proposed: confirmation shown", "{text}");
    assert!(!text.contains(PASSWORD), "{text}");
}
