//! The stand-ins of the real parts, for tests of `assistant chat` and of the service: ursine's daemon
//! (a unix socket that speaks the real protocol with ursine's own types) and the two model servers
//! (every byte they receive is kept). No real daemon, no model and no clock.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use ursine_api::{Action, ApiError, Request, RequestBody, Response, SessionToken};

pub const PASSWORD: &str = "Tr0ub4dor-canary-9";
pub const TOKEN: &str = "token-of-this-session";
pub const READ_TOKEN: &str = "token-of-the-reading-session";
/// An answer with this message makes the stand-in daemon close the connection without a reply.
pub const HANG_UP: &str = "close the connection without a reply";

// ---------------------------------------------------------------------------------------------
// The stand-in daemon

pub type Answer = dyn Fn(&Action) -> Result<Value, ApiError> + Send;

pub struct Daemon {
    pub path: PathBuf,
    pub requests: Arc<Mutex<Vec<Request>>>,
}

impl Daemon {
    /// A daemon that accepts `PASSWORD` and answers every call with `answer`.
    pub fn start(answer: Box<Answer>) -> Daemon {
        Daemon::start_refusing(answer, None)
    }

    /// As `start`; with `refusal` every login is answered with that error.
    pub fn start_refusing(answer: Box<Answer>, refusal: Option<ApiError>) -> Daemon {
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
    pub fn calls(&self) -> Vec<String> {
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
    pub fn full_logins(&self) -> usize {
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

    pub fn logins(&self) -> usize {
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

pub fn network() -> Value {
    // the network the tests connect to is in range: a request names a Wi-Fi network for certain only as
    // one of the scanned ones
    json!({"wifi_enabled": true, "devices": [],
        "wifi": [{"ssid": "Cafe", "signal": 70, "security": "WPA2", "active": false}],
        "profiles": [{"name": "cafe-wifi", "kind": "802-11-wireless", "active": false}]})
}

pub fn disks() -> Value {
    json!({"disks": [{"name": "sda", "path": "/dev/sda", "kind": "disk", "size": "1T",
        "removable": false, "read_only": false}], "format_enabled": false})
}

/// What a quiet machine answers.
pub fn machine(action: &Action) -> Result<Value, ApiError> {
    Ok(match action {
        Action::ListDisks => disks(),
        Action::GetNetwork | Action::ForgetNetwork { .. } => network(),
        _ => json!({}),
    })
}

// ---------------------------------------------------------------------------------------------
// The stand-in model servers (the language model and the embedding model on one port)

pub struct Models {
    pub url: String,
    pub received: Arc<Mutex<Vec<String>>>,
}

pub fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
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
    pub fn start(answers: &[(&str, Value)]) -> Models {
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

    pub fn received(&self) -> String {
        self.received.lock().unwrap().join("\n")
    }
}

// ---------------------------------------------------------------------------------------------
// A daemon that runs package changes as background jobs, as ursine does

pub const JOB_ID: &str = "aab31d9e86c4e7cc";

/// The log of a Nix job that ended on an unfree package (the recorded one, shortened to its decisive line).
pub const UNFREE_LOG: &str = "unpacking 'github:NixOS/nixpkgs/5b31ff94' into the Git cache...\nerror: Refusing to evaluate package 'vscode-1.119.0' because it has an unfree license (\u{2018}unfree\u{2019})\n a) To temporarily allow unfree packages, you can use an environment variable\n";

/// A daemon that accepts the install of a package (Nix or Alpine) as the job `JOB_ID`, and answers every read of
/// that job with `log` and its end: `exit_code` (`None`: the job still runs). Every list answers `listing`.
pub fn job_daemon(log: &'static str, exit_code: Option<i32>, listing: Value) -> Daemon {
    Daemon::start(Box::new(move |a| match a {
        Action::Install { .. } | Action::InstallApk { .. } => Ok(json!({"job_id": JOB_ID})),
        Action::JobOutput { job_id, .. } if job_id == JOB_ID => Ok(match exit_code {
            Some(code) => json!({"lines": log, "offset": log.len(), "status": "done", "exit_code": code}),
            None => json!({"lines": "", "offset": 0, "status": "running"}),
        }),
        Action::ListInstalled | Action::ListApk => Ok(listing.clone()),
        _ => machine(a),
    }))
}
