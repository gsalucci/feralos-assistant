//! Shared helpers of the evalrun acceptance tests: fixtures, a stand-in OpenAI-compatible
//! endpoint, expected answers and synthetic runs. No timing, no sleeping: the stand-in answers
//! when a request arrives, and the tests wait on the runner, never on the clock.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use evalrun::case::{parse_cases, Case, Expect, Matcher};
use evalrun::grade::Verdict;
use evalrun::run::{Header, Prompts, Record, Run, RunConfig, StepRecord};
use serde_json::{json, Map, Value};
use toolgen::ToolList;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn fixtures() -> PathBuf {
    root().join("tests/fixtures")
}

pub fn read_fixture(rel: &str) -> String {
    let path = fixtures().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

pub fn fixture_cases(rel: &str) -> Vec<Case> {
    parse_cases(&read_fixture(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The small tool list of `tests/fixtures/tools.json` (see the subset test in toolgen).
pub fn tools() -> ToolList {
    toolgen::load_tools(&fixtures().join("tools.json")).unwrap_or_else(|e| panic!("{e}"))
}

pub fn prompts() -> Prompts {
    Prompts {
        step1: read_fixture("data/prompts/step1.txt"),
        step2: read_fixture("data/prompts/step2.txt"),
    }
}

/// A clean directory under the target directory of this test run.
pub fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

// ---------------------------------------------------------------------------------------------
// Expected answers

/// A value that satisfies the matcher.
fn representative(m: &Matcher) -> Value {
    match m {
        Matcher::Exact(v) => v.clone(),
        Matcher::AnyOf(vs) => vs[0].clone(),
        Matcher::Free => json!("free text"),
        Matcher::Set(vs) => Value::Array(vs.clone()),
    }
}

/// The texts a perfect model would answer: step one, and step two when step one names a module.
pub fn expected_texts(case: &Case) -> (String, Option<String>) {
    match &case.expect[0] {
        Expect::Decline => (json!({ "module": "none" }).to_string(), None),
        Expect::AskModule { modules } => (json!({ "ask_module": modules }).to_string(), None),
        Expect::Ask { module, ask } => (
            json!({ "module": module }).to_string(),
            Some(json!({ "ask": ask[0] }).to_string()),
        ),
        Expect::Act {
            module,
            action,
            args,
        } => {
            let mut obj = Map::new();
            obj.insert("action".into(), json!(action));
            for (name, m) in args {
                obj.insert(name.clone(), representative(m));
            }
            (
                json!({ "module": module }).to_string(),
                Some(Value::Object(obj).to_string()),
            )
        }
    }
}

/// The replies of a perfect model for the cases in the given order.
pub fn replay_script(cases: &[&Case]) -> Vec<Reply> {
    let mut script = Vec::new();
    for c in cases {
        let (one, two) = expected_texts(c);
        script.push(Reply::say(one));
        script.extend(two.map(Reply::say));
    }
    script
}

pub fn config(base: &str, constrain: bool) -> RunConfig {
    RunConfig {
        endpoint: base.to_string(),
        model: "stand-in".into(),
        strategy: "two_step".into(),
        constrain,
        timeout_secs: 30,
        slot_dir: None,
        keep_order: false,
    }
}

// ---------------------------------------------------------------------------------------------
// Stand-in endpoint

pub enum Reply {
    /// A normal completion with the `timings` object llama-server returns.
    Content {
        text: String,
        prompt_n: u64,
        prompt_ms: f64,
        predicted_n: u64,
        predicted_ms: f64,
    },
    /// A normal completion with this whole body (for answers that carry log-probabilities).
    Body(Value),
    /// HTTP 500.
    ServerError,
    /// Accept the request and never answer.
    Hang,
}

impl Reply {
    pub fn say(text: impl Into<String>) -> Reply {
        Reply::Content {
            text: text.into(),
            prompt_n: 120,
            prompt_ms: 250.0,
            predicted_n: 14,
            predicted_ms: 70.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub path: String,
    pub body: Value,
}

struct State {
    script: VecDeque<Reply>,
    requests: Vec<Request>,
    held: Vec<TcpStream>,
    /// Where a `/slots/0?action=save` writes its file, as a real server does under `--slot-save-path`.
    slot_dir: Option<PathBuf>,
    /// What `GET /props` and `GET /v1/models` answer; without it both answer 404.
    server_info: Option<(Value, Value)>,
}

/// An OpenAI-compatible endpoint on a free loopback port. Replies are taken from the script in
/// arrival order, one per request; the runner is sequential, so the order is the run order.
pub struct StandIn {
    pub base: String,
    state: Arc<Mutex<State>>,
}

impl StandIn {
    pub fn start(script: Vec<Reply>) -> StandIn {
        StandIn::start_with_slots(script, None)
    }

    /// A stand-in that also answers `/apply-template`, `/completion` and `/slots/0` (restore, save)
    /// the way llama-server does, saving into `slot_dir`.
    pub fn start_with_slots(script: Vec<Reply>, slot_dir: Option<PathBuf>) -> StandIn {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let base = format!("http://{}", listener.local_addr().expect("local address"));
        let state = Arc::new(Mutex::new(State {
            script: script.into(),
            requests: Vec::new(),
            held: Vec::new(),
            slot_dir,
            server_info: None,
        }));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let st = Arc::clone(&shared);
                std::thread::spawn(move || serve(conn, &st));
            }
        });
        StandIn { base, state }
    }

    /// Make `GET /props` and `GET /v1/models` answer the way a server that runs one model file
    /// does: `model_path` and `build_info`, and the model list with its `meta`.
    pub fn with_info(self, model_path: &str, build_info: &str, size: u64) -> StandIn {
        self.state.lock().expect("lock").server_info = Some((
            json!({ "model_path": model_path, "build_info": build_info }),
            json!({ "data": [{ "id": "model", "meta": { "size": size } }] }),
        ));
        self
    }

    pub fn requests(&self) -> Vec<Request> {
        self.state.lock().expect("lock").requests.clone()
    }

    /// Replies not yet used.
    pub fn remaining(&self) -> usize {
        self.state.lock().expect("lock").script.len()
    }
}

fn read_request(stream: &mut TcpStream) -> Option<(String, Value)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let path = head.lines().next()?.split_whitespace().nth(1)?.to_string();
    let length = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while buf.len() < head_end + length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = serde_json::from_slice(&buf[head_end..head_end + length]).unwrap_or(Value::Null);
    Some((path, body))
}

fn respond(stream: &mut TcpStream, status: &str, body: &Value) {
    let payload = body.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(payload.as_bytes());
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) {
    let Some((path, body)) = read_request(&mut stream) else {
        return;
    };
    if path == "/props" || path == "/v1/models" {
        let info = state.lock().expect("lock").server_info.clone();
        match info {
            Some((props, models)) => respond(
                &mut stream,
                "200 OK",
                if path == "/props" { &props } else { &models },
            ),
            None => respond(&mut stream, "404 Not Found", &json!({})),
        }
        return;
    }
    if let Some(answer) = slot_endpoint(&path, &body, state) {
        respond(&mut stream, "200 OK", &answer);
        return;
    }
    let reply = {
        let mut s = state.lock().expect("lock");
        s.requests.push(Request {
            path: path.clone(),
            body,
        });
        if path == "/v1/chat/completions" {
            s.script.pop_front()
        } else {
            None
        }
    };
    match reply {
        None => respond(
            &mut stream,
            "404 Not Found",
            &json!({ "error": "unexpected request" }),
        ),
        Some(Reply::ServerError) => {
            respond(
                &mut stream,
                "500 Internal Server Error",
                &json!({ "error": "boom" }),
            );
        }
        Some(Reply::Body(body)) => respond(&mut stream, "200 OK", &body),
        Some(Reply::Hang) => {
            // Keep the connection open, silent, until the process ends.
            if let Ok(clone) = stream.try_clone() {
                state.lock().expect("lock").held.push(clone);
            }
        }
        Some(Reply::Content {
            text,
            prompt_n,
            prompt_ms,
            predicted_n,
            predicted_ms,
        }) => {
            let body = json!({
                "id": "chatcmpl-stand-in",
                "object": "chat.completion",
                "model": "stand-in",
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": text },
                    "finish_reason": "stop"
                }],
                "usage": {
                    "prompt_tokens": prompt_n,
                    "completion_tokens": predicted_n,
                    "total_tokens": prompt_n + predicted_n
                },
                "timings": {
                    "prompt_n": prompt_n,
                    "prompt_ms": prompt_ms,
                    "predicted_n": predicted_n,
                    "predicted_ms": predicted_ms
                }
            });
            respond(&mut stream, "200 OK", &body);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Synthetic runs

pub fn header(model: &str) -> Header {
    Header {
        model: model.into(),
        strategy: "two_step".into(),
        constrain: true,
        cases_sha256: "0".repeat(64),
        prompt_sha256: "1".repeat(64),
    }
}

fn step(answer: &str) -> StepRecord {
    StepRecord {
        answer: answer.into(),
        prompt_tokens: 100,
        answer_tokens: 10,
        cached_tokens: 0,
        prompt_seconds: 0.5,
        generation_seconds: 0.2,
        restore_seconds: 0.0,
        wall_seconds: 0.0,
    }
}

pub fn record(id: &str, module: &str, kind: &str, verdict: Verdict) -> Record {
    Record {
        id: id.into(),
        module: module.into(),
        kind: kind.into(),
        verdict,
        step1: step("{}"),
        step2: None,
        gate: None,
    }
}

pub fn run_of(model: &str, records: Vec<Record>) -> Run {
    Run {
        header: header(model),
        records,
    }
}

/// One run of `n` act cases in module `services` where the first `passes` pass.
pub fn run_with_passes(model: &str, n: usize, passes: usize) -> Run {
    let records = (0..n)
        .map(|i| {
            let v = if i < passes {
                Verdict::Pass
            } else {
                Verdict::WrongArguments
            };
            record(&format!("case-{i:04}"), "services", "act", v)
        })
        .collect();
    run_of(model, records)
}

/// Three runs of one model; `per_case[i][r]` is the verdict of case `i` in run `r`.
pub fn runs_from(model: &str, per_case: &[[Verdict; 3]]) -> Vec<Run> {
    (0..3)
        .map(|r| {
            let records = per_case
                .iter()
                .enumerate()
                .map(|(i, v)| record(&format!("case-{i:04}"), "services", "act", v[r]))
                .collect();
            run_of(model, records)
        })
        .collect()
}

/// The endpoints of a server started with `--slot-save-path`, for a stand-in that has a slot
/// directory: the chat template (`SYSTEM:<system>|USER:<request>`), a raw prompt, and the state
/// of slot 0 saved to or restored from a file of that directory.
fn slot_endpoint(path: &str, body: &Value, state: &Mutex<State>) -> Option<Value> {
    let mut s = state.lock().expect("lock");
    let dir = s.slot_dir.clone()?;
    let answer = match path {
        "/apply-template" => {
            let text = |i: usize| body["messages"][i]["content"].as_str().unwrap_or("");
            json!({ "prompt": format!("SYSTEM:{}|USER:{}|END", text(0), text(1)) })
        }
        "/completion" => json!({ "content": "" }),
        "/slots/0?action=save" => {
            let file = body["filename"].as_str().expect("filename");
            std::fs::write(dir.join(file), b"state").expect("write state");
            json!({ "n_saved": 7, "n_written": 5 })
        }
        "/slots/0?action=restore" => json!({ "n_restored": 7 }),
        _ => return None,
    };
    s.requests.push(Request {
        path: path.to_string(),
        body: body.clone(),
    });
    Some(answer)
}
