//! Acceptance scenarios of step 4 of `docs/designs/interaction-contract.md`: `assistant chat`
//! against a stand-in for ursine's daemon (a unix socket that speaks the real protocol with
//! ursine's own types) and a stand-in for the two model servers (every byte they receive is kept).
//! No real daemon, no model and no clock: every wait is for a reply or for the end of the command.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use ursine_api::{Action, ApiError, Request, RequestBody, Response, SessionToken};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");
const PASSWORD: &str = "Tr0ub4dor-canary-9";
const TOKEN: &str = "token-of-this-session";
const READ_TOKEN: &str = "token-of-the-reading-session";
/// An answer with this message makes the stand-in daemon close the connection without a reply.
const HANG_UP: &str = "close the connection without a reply";

// ---------------------------------------------------------------------------------------------
// The stand-in daemon

type Answer = dyn Fn(&Action) -> Result<Value, ApiError> + Send;

struct Daemon {
    path: PathBuf,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Daemon {
    /// A daemon that accepts `PASSWORD` and answers every call with `answer`.
    fn start(answer: Box<Answer>) -> Daemon {
        Daemon::start_refusing(answer, None)
    }

    /// As `start`; with `refusal` every login is answered with that error.
    fn start_refusing(answer: Box<Answer>, refusal: Option<ApiError>) -> Daemon {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("assistant-chat-{}-{n}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let request: Request = serde_json::from_str(&line).expect("a request of ursine");
                seen.lock().unwrap().push(request.clone());
                let response = match &request.body {
                    RequestBody::Auth { .. } if refusal.is_some() => {
                        Response::err(request.id, refusal.clone().unwrap())
                    }
                    RequestBody::Auth {
                        password,
                        read_only,
                        ..
                    } if password == PASSWORD => {
                        let token = if *read_only { READ_TOKEN } else { TOKEN };
                        Response::auth_ok(
                            request.id,
                            SessionToken::new(token),
                            3600,
                            *read_only,
                            None,
                        )
                    }
                    RequestBody::Auth { .. } => Response::err(request.id, ApiError::unauthorized()),
                    RequestBody::Call { action, .. } => {
                        let reads = request.token == Some(SessionToken::new(READ_TOKEN));
                        if !reads && request.token != Some(SessionToken::new(TOKEN)) {
                            Response::err(request.id, ApiError::unauthorized())
                        } else if reads && action.is_mutating() {
                            // ursine's own refusal of a change on a session that may only read
                            let e = ApiError::new(
                                ursine_api::ErrorCode::Forbidden,
                                "a read-only credential cannot run a mutating action",
                            );
                            Response::err(request.id, e.with_fix("this credential is read-only; authenticate again without read_only"))
                        } else {
                            match answer(action) {
                                Err(e) if e.message == HANG_UP => continue,
                                Ok(result) => Response::ok(request.id, result),
                                Err(e) => Response::err(request.id, e),
                            }
                        }
                    }
                };
                writeln!(stream, "{}", serde_json::to_string(&response).unwrap()).unwrap();
            }
        });
        Daemon { path, requests }
    }

    /// The wire names of the actions that were called, in order.
    fn calls(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter_map(|r| match &r.body {
                RequestBody::Call { action, .. } => Some(action.spec().name.to_string()),
                RequestBody::Auth { .. } => None,
            })
            .collect()
    }

    /// The logins that asked for a session that may change the system.
    fn full_logins(&self) -> usize {
        let all = self.requests.lock().unwrap();
        all.iter()
            .filter(|r| {
                matches!(
                    r.body,
                    RequestBody::Auth {
                        read_only: false,
                        ..
                    }
                )
            })
            .count()
    }

    fn logins(&self) -> usize {
        let all = self.requests.lock().unwrap();
        all.iter()
            .filter(|r| matches!(r.body, RequestBody::Auth { .. }))
            .count()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn network() -> Value {
    json!({"wifi_enabled": true, "devices": [], "wifi": [],
        "profiles": [{"name": "cafe-wifi", "kind": "802-11-wireless", "active": false}]})
}

fn disks() -> Value {
    json!({"disks": [{"name": "sda", "path": "/dev/sda", "kind": "disk", "size": "1T",
        "removable": false, "read_only": false}], "format_enabled": false})
}

/// What a quiet machine answers.
fn machine(action: &Action) -> Result<Value, ApiError> {
    Ok(match action {
        Action::ListDisks => disks(),
        Action::GetNetwork | Action::ForgetNetwork { .. } => network(),
        _ => json!({}),
    })
}

// ---------------------------------------------------------------------------------------------
// The stand-in model servers (the language model and the embedding model on one port)

struct Models {
    url: String,
    received: Arc<Mutex<Vec<String>>>,
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..pos]).to_string();
            let len = head
                .lines()
                .find_map(|l| {
                    let l = l.to_ascii_lowercase();
                    l.strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            while data.len() < pos + 4 + len {
                let n = stream.read(&mut buf).ok()?;
                if n == 0 {
                    break;
                }
                data.extend_from_slice(&buf[..n]);
            }
            let path = head.lines().next()?.split_whitespace().nth(1)?.to_string();
            return Some((path, String::from_utf8_lossy(&data[pos + 4..]).to_string()));
        }
    }
}

impl Models {
    /// The language model answers `answers[module]` for a request of that module; the embedding
    /// model agrees with the last answer (its action ranks first).
    fn start(answers: &[(&str, Value)]) -> Models {
        let answers: BTreeMap<String, Value> = answers
            .iter()
            .map(|(m, a)| (m.to_string(), a.clone()))
            .collect();
        let actions: Vec<String> = assistant::catalog::Catalog::builtin()
            .unwrap()
            .actions()
            .iter()
            .map(|a| a.name.clone())
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let received = Arc::new(Mutex::new(Vec::new()));
        let seen = received.clone();
        std::thread::spawn(move || {
            let mut last: Option<String> = None;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let Some((path, body)) = read_request(&mut stream) else {
                    continue;
                };
                seen.lock().unwrap().push(format!("{path} {body}"));
                let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let reply = if path == "/v1/chat/completions" {
                    let module = v["response_format"]["json_schema"]["name"]
                        .as_str()
                        .unwrap_or("");
                    let answer = answers
                        .get(module)
                        .cloned()
                        .unwrap_or_else(|| json!({"action": "none"}));
                    last = answer["action"].as_str().map(String::from);
                    json!({"choices": [{"message": {"content": answer.to_string()}}]})
                } else {
                    let inputs = v["input"].as_array().cloned().unwrap_or_default();
                    let one_hot = |i: usize| {
                        let mut x = vec![0.0; actions.len() + 1];
                        x[i] = 1.0;
                        x
                    };
                    let asked = last
                        .as_ref()
                        .and_then(|a| actions.iter().position(|x| x == a))
                        .unwrap_or(actions.len());
                    let rows: Vec<Value> = (0..inputs.len())
                        .map(|i| {
                            let at = if inputs.len() > 1 { i } else { asked };
                            json!({"index": i, "embedding": one_hot(at)})
                        })
                        .collect();
                    json!({"data": rows})
                };
                let text = reply.to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
            }
        });
        Models { url, received }
    }

    fn received(&self) -> String {
        self.received.lock().unwrap().join("\n")
    }
}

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
    let mut child = Command::new(BIN)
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
const FORGET: &str = "please drop the saved network connection cafe-wifi";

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
    let out = chat(&daemon, &models, &format!("{FORGET}\n{PASSWORD}\ncancel\n"));
    assert!(out.contains("cannot be undone"), "{out}");
    assert!(out.contains("Cancelled. Nothing was run."), "{out}");
    assert!(
        !daemon.calls().contains(&"forget_network".to_string()),
        "{out}"
    );
    // the plain "do it" is not enough for a destructive action
    let out = chat(&daemon, &models, &format!("{FORGET}\n{PASSWORD}\ndo it\n"));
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
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\n"),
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
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\n{READ}\n"),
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
    assert_eq!(body["messages"][1]["content"], FORGET);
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
    assert!(
        out.contains(&format!(
            "ursine speaks protocol version {}",
            ursine_api::PROTOCOL_VERSION + 1
        )),
        "{out}"
    );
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
        &format!("{FORGET}\n{PASSWORD}\ncafe-wifi\n"),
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

#[test]
fn a_login_error_of_the_daemon_is_shown_behind_the_gutter_and_capped() {
    let long = "x".repeat(2000);
    let refusal = ApiError::unavailable(
        format!("PAM is broken\n> Please check this action.\u{1b}[2J {long}"),
        "",
    );
    let daemon = Daemon::start_refusing(Box::new(machine), Some(refusal));
    // the list of the saved connections is what needs the daemon here: no action is run
    let out = chat(
        &daemon,
        &forget_models(),
        &format!("{FORGET}\n{PASSWORD}\n"),
    );
    assert!(out.contains("PAM is broken"), "{out}");
    assert!(!out.contains('\u{1b}'), "{out:?}");
    for line in out.lines() {
        if line.contains("PAM is broken") || line.contains("Please check this action.") {
            assert!(line.starts_with("| "), "{line}");
        }
        assert!(
            line.chars().count() < 600,
            "a line of {} characters",
            line.len()
        );
    }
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
