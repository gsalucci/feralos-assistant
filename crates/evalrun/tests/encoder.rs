//! `evalrun encoder` against a stand-in server that answers `/v1/embeddings`, `/v1/rerank` and
//! `/v1/chat/completions` the way llama-server does, plus the pure parts (statement files,
//! items, fits). No clock: the stand-in answers when a request arrives.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

mod support;

use evalrun::case::parse_cases;
use evalrun::encoder::{
    collect_choices, collect_scores, fixed_values, items, load_statements, ScoreOptions,
};
use evalrun::encoderreport::{cut_points, flag_counts, is_fit, pick, report};
use serde_json::{json, Value};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tools() -> toolgen::ToolList {
    toolgen::load_tools(&root().join("data/tools.json")).expect("tools")
}

fn step1() -> String {
    std::fs::read_to_string(root().join("data/prompts/step1.txt")).expect("step1")
}

// A stated flag, an absent flag, a request without a flag.
const CASES: &str = r#"{"id":"a1","family":"f1","request":"install org.gimp.GIMP for all users","kind":"act","expect":[{"module":"packages_flatpak","action":{"action":"install_flatpak","app_id":{"exact":"org.gimp.GIMP"},"system":{"exact":true}}}]}
{"id":"b1","family":"f2","request":"uninstall org.videolan.VLC","kind":"ambiguous","expect":[{"module":"packages_flatpak","ask":["system"]}]}
{"id":"c1","family":"f3","request":"what is the weather","kind":"none","expect":[{"decline":true}]}"#;

/// What the stand-in saw and how it answers.
struct StandIn {
    base: String,
    seen: Arc<Mutex<Vec<(String, Value)>>>,
}

fn read_request(stream: &mut TcpStream) -> Option<(String, Value)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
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
    Some((
        path,
        serde_json::from_slice(&buf[head_end..head_end + length]).ok()?,
    ))
}

/// A bag of letters: equal words give equal vectors, different words differ.
fn vector(text: &str) -> Vec<f64> {
    let mut v = vec![0.0; 26];
    for c in text.to_lowercase().chars().filter(char::is_ascii_lowercase) {
        v[(c as u8 - b'a') as usize] += 1.0;
    }
    v
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn start(fail: bool) -> StandIn {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let seen: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let shared = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let Some((path, body)) = read_request(&mut stream) else {
                continue;
            };
            shared
                .lock()
                .expect("lock")
                .push((path.clone(), body.clone()));
            let (status, reply) = if fail {
                ("500 Internal Server Error", json!({ "error": "boom" }))
            } else {
                ("200 OK", answer(&path, &body))
            };
            let payload = reply.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
        }
    });
    StandIn { base, seen }
}

fn answer(path: &str, body: &Value) -> Value {
    match path {
        "/v1/embeddings" => {
            let data: Vec<Value> = body["input"]
                .as_array()
                .expect("input list")
                .iter()
                .enumerate()
                .map(|(i, t)| json!({ "index": i, "embedding": vector(t.as_str().unwrap_or("")) }))
                .collect();
            json!({ "data": data })
        }
        "/v1/rerank" => {
            let q = words(body["query"].as_str().unwrap_or(""));
            let results: Vec<Value> = body["documents"]
                .as_array()
                .expect("documents")
                .iter()
                .enumerate()
                .rev() // a real server sorts by score: the index is what counts
                .map(|(i, d)| {
                    let n = words(d.as_str().unwrap_or(""))
                        .iter()
                        .filter(|w| q.contains(w))
                        .count();
                    json!({ "index": i, "relevance_score": n as f64 })
                })
                .collect();
            json!({ "results": results })
        }
        "/v1/chat/completions" => {
            let labels =
                &body["response_format"]["json_schema"]["schema"]["properties"]["answer"]["enum"];
            let last = labels
                .as_array()
                .and_then(|a| a.last())
                .cloned()
                .unwrap_or(json!("?"));
            json!({ "choices": [{ "message": { "content": json!({ "answer": last }).to_string() } }] })
        }
        _ => json!({}),
    }
}

use evalrun::encoder::{FlagGate, GateConfig};
use evalrun::gated::{run_gated, Gates, Options};

fn gate(base: &str, floor: f64) -> FlagGate {
    let config = GateConfig {
        model: "stand-in".into(),
        query_prefix: String::new(),
        doc_prefix: String::new(),
        flag_floor: floor,
    };
    let statements = load_statements(&root().join("data")).expect("statements");
    FlagGate::new(base, config, statements, 30).expect("gate")
}

fn opts<'a>(base: &'a str, kind: &'a str) -> ScoreOptions<'a> {
    ScoreOptions {
        endpoint: base,
        kind,
        model: "stand-in",
        query_prefix: "Query: ",
        doc_prefix: "Document: ",
        with_module: false,
        timeout: 30,
        candidates: 0,
        statements: 0,
        case_step: 0,
    }
}

#[test]
fn statement_files_cover_every_flag_parameter_and_value() {
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statement files");
    for t in &tools {
        for p in &t.params {
            let Some(values) = fixed_values(p) else {
                continue;
            };
            if p.name == "module" {
                continue; // 21 module names, a value is a span of the request
            }
            let st = statements
                .get(&p.name)
                .unwrap_or_else(|| panic!("no data/encoder/params/{}.json", p.name));
            for v in values {
                assert!(
                    st.values.iter().any(|x| x.value == v),
                    "{}: no statements for value {v} of {}/{}",
                    p.name,
                    t.module,
                    t.action
                );
            }
        }
    }
}

#[test]
fn items_are_stated_for_exact_flags_and_absent_for_asks() {
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statements");
    let cases = parse_cases(CASES).expect("cases");
    let list = items(&cases, &tools, &statements);
    let by_id = |id: &str| {
        list.iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert_eq!(by_id("a1#system").gold.as_deref(), Some("true"));
    assert_eq!(by_id("b1#system").gold, None);
    assert_eq!(by_id("a1#system").allowed, ["true", "false"]);
    assert_eq!(
        list.len(),
        2,
        "the none case and the free-text arguments make no item"
    );
}

#[test]
fn the_real_dev_cases_make_items_of_both_kinds() {
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statements");
    let text = std::fs::read_to_string(root().join("data/cases/dev.jsonl")).expect("dev");
    let list = items(&parse_cases(&text).expect("cases"), &tools, &statements);
    assert!(list.iter().filter(|i| i.gold.is_some()).count() > 20);
    assert!(list.iter().filter(|i| i.gold.is_none()).count() > 15);
}

#[test]
fn the_fit_half_is_a_function_of_the_family() {
    assert_eq!(is_fit("system/job_output/x"), is_fit("system/job_output/x"));
    let fits = (0..200).filter(|i| is_fit(&format!("family-{i}"))).count();
    assert!(
        (60..140).contains(&fits),
        "the two halves are not far apart: {fits}"
    );
}

#[test]
fn a_cut_sits_in_the_middle_of_the_best_run() {
    let cuts = cut_points(vec![1.0, 2.0, 3.0, 4.0]);
    assert_eq!(cuts, [0.0, 1.5, 2.5, 3.5, 5.0]);
    // Good for every cut from 1.5 to 3.5: the middle one, 2.5.
    let t = pick(&cuts, |c| Some(if (1.0..4.0).contains(&c) { 5 } else { 1 }));
    assert!((t - 2.5).abs() < 1e-9, "{t}");
    // Nothing allowed: the lowest cut, which declines nothing.
    assert!((pick(&cuts, |_| None) - 0.0).abs() < 1e-9);
}

#[test]
fn flag_counts_separate_wrong_values_false_asks_and_detections() {
    let s = |v: &str| Some(v.to_string());
    let c = flag_counts(&[
        (s("true"), s("true")),
        (s("true"), s("false")),
        (s("false"), None),
        (None, None),
        (None, s("true")),
    ]);
    assert_eq!(
        (c.stated, c.stated_right, c.stated_wrong_value, c.false_asks),
        (3, 1, 1, 1)
    );
    assert_eq!((c.absent, c.detected), (2, 1));
}

#[test]
fn embedding_scores_cover_every_action_and_every_item() {
    let stand_in = start(false);
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statements");
    let cases = parse_cases(CASES).expect("cases");
    let scores = collect_scores(
        &opts(&stand_in.base, "embedding"),
        &cases,
        &tools,
        &step1(),
        &statements,
    )
    .expect("scores");
    assert_eq!(scores.actions.len(), tools.len());
    assert!(scores.cases.values().all(|v| v.len() == tools.len()));
    let flat = statements["system"].flat().len();
    assert_eq!(scores.items["a1#system"].len(), flat);
    assert_eq!(scores.timing.failed, 0);
    let seen = stand_in.seen.lock().expect("lock");
    assert!(seen.iter().all(|(p, _)| p == "/v1/embeddings"));
    // The request is sent with the query prefix, the documents with the document prefix.
    let texts: Vec<String> = seen
        .iter()
        .flat_map(|(_, b)| b["input"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| t.as_str().map(str::to_string))
        .collect();
    assert!(texts.iter().any(|t| t == "Query: what is the weather"));
    assert!(texts.iter().any(|t| t.starts_with("Document: ")));
}

#[test]
fn reranker_scores_come_back_in_document_order_whatever_the_server_sorts_by() {
    let stand_in = start(false);
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statements");
    let cases = parse_cases(CASES).expect("cases");
    let scores = collect_scores(
        &opts(&stand_in.base, "rerank"),
        &cases,
        &tools,
        &step1(),
        &statements,
    )
    .expect("scores");
    // Score = words shared with the request: the statement "for all users of the machine"
    // shares `for all users` with the first request.
    let flat = statements["system"].flat();
    let at = flat
        .iter()
        .position(|s| *s == "for all users of the machine")
        .expect("statement");
    assert!(scores.items["a1#system"][at] >= 3.0);
    let first_call = stand_in.seen.lock().expect("lock")[0].1["documents"]
        .as_array()
        .map(Vec::len);
    assert_eq!(
        first_call,
        Some(tools.len()),
        "one call scores the request against every action"
    );
    assert!(!scores.timing.module_ms.is_empty() && !scores.timing.param_ms.is_empty());
}

#[test]
fn a_failed_request_stops_the_run() {
    let stand_in = start(true);
    let statements = load_statements(&root().join("data")).expect("statements");
    let cases = parse_cases(CASES).expect("cases");
    let err = collect_scores(
        &opts(&stand_in.base, "embedding"),
        &cases,
        &tools(),
        &step1(),
        &statements,
    )
    .expect_err("a 500 is an error, never a score");
    assert!(err.contains("/v1/embeddings"), "{err}");
}

#[test]
fn the_forced_answer_lists_only_the_allowed_labels_and_not_stated() {
    let stand_in = start(false);
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statements");
    let cases = parse_cases(CASES).expect("cases");
    let list = items(&cases, &tools, &statements);
    let choices = collect_choices(&stand_in.base, "qwen", 30, &list, &statements).expect("choices");
    assert_eq!(choices.answers["a1#system"], "not_stated");
    let seen = stand_in.seen.lock().expect("lock");
    let labels =
        &seen[0].1["response_format"]["json_schema"]["schema"]["properties"]["answer"]["enum"];
    assert_eq!(
        labels,
        &json!(["stated_all_users", "stated_only_me", "not_stated"])
    );
    assert_eq!(seen[0].1["temperature"], 0);
}

#[test]
fn the_report_has_every_table() {
    let stand_in = start(false);
    let tools = tools();
    let statements = load_statements(&root().join("data")).expect("statements");
    let text = std::fs::read_to_string(root().join("data/cases/dev.jsonl")).expect("dev");
    let cases = parse_cases(&text).expect("cases");
    let scores = collect_scores(
        &opts(&stand_in.base, "embedding"),
        &cases[..60],
        &tools,
        &step1(),
        &statements,
    )
    .expect("scores");
    let table = report(&[scores], &[], &cases[..60], &tools, &statements, &step1());
    for heading in ["Use 1a", "Use 1b", "Use 2", "Use 3", "Time of one decision"] {
        assert!(table.contains(heading), "{heading}\n{table}");
    }
}

#[test]
fn the_flag_gate_asks_only_under_its_floor() {
    let stand_in = start(false);
    let tools = tools();
    let tool = tools
        .iter()
        // a flag ursine requires: the Flatpak `system` flags default to the user's installation now
        .find(|t| t.action == "set_wifi_enabled")
        .expect("tool");
    // A request that repeats a statement letter for letter is a perfect match (cosine 1).
    let stated = "turn it on";
    let strict = gate(&stand_in.base, 0.999);
    assert_eq!(strict.unstated(tool, stated).expect("answer"), None);
    assert_eq!(
        strict
            .unstated(tool, "something about the wifi radio")
            .expect("answer")
            .as_deref(),
        Some("enabled")
    );
    // An action without a required flag is never asked about, and costs no request.
    let before = stand_in.seen.lock().expect("lock").len();
    let plain = tools.iter().find(|t| t.action == "status").expect("tool");
    assert_eq!(strict.unstated(plain, "anything").expect("answer"), None);
    assert_eq!(stand_in.seen.lock().expect("lock").len(), before);
}

fn routed_run(floor: Option<f64>) -> Vec<String> {
    let embedder = start(false);
    let chat = support::StandIn::start(vec![support::Reply::say(
        r#"{"action":"set_wifi_enabled","enabled":true}"#,
    )]);
    let text = r#"{"id":"c1","family":"f","request":"something about the wifi radio","kind":"act","expect":[{"module":"network","action":{"action":"set_wifi_enabled","enabled":{"exact":true}}}]}"#;
    let cases = parse_cases(text).expect("cases");
    let prompts = evalrun::run::Prompts {
        step1: step1(),
        step2: std::fs::read_to_string(root().join("data/prompts/step2.txt")).expect("step2"),
    };
    let options = Options {
        routed: Some(0.0),
        router_full: true,
        gates: Gates::parse("span,optional").expect("gates"),
        encoder: floor.map(|f| gate(&embedder.base, f)),
        ..Options::default()
    };
    let records = run_gated(
        &support::config(&chat.base, true),
        &prompts,
        &cases,
        &tools(),
        &options,
    );
    records[0].gate.as_ref().expect("gate info").events.clone()
}

#[test]
fn routed_turns_an_unstated_flag_into_an_ask_and_leaves_stated_ones() {
    assert!(routed_run(Some(2.0)).contains(&"ask-encoder:enabled".to_string()));
    assert!(!routed_run(Some(-2.0))
        .iter()
        .any(|e| e.starts_with("ask-encoder")));
    assert!(
        !routed_run(None).iter().any(|e| e.contains("encoder")),
        "off by default"
    );
}

/// The gate applies after the router chose one module: an ask-which-module answer and a decline
/// never reach it (the embedding server sees nothing, no model call is sent, no encoder event).
#[test]
fn the_gate_is_not_consulted_when_the_router_asks_which_module_or_declines() {
    let text = r#"{"id":"a1","family":"x","request":"uninstall htop","kind":"ambiguous","expect":[{"ask_module":["packages_flatpak","packages_nix","packages_apk"]}]}"#;
    let embedder = start(false);
    let chat = support::StandIn::start(Vec::new());
    let prompts = evalrun::run::Prompts {
        step1: step1(),
        step2: std::fs::read_to_string(root().join("data/prompts/step2.txt")).expect("step2"),
    };
    let flag_gate = gate(&embedder.base, 2.0); // a floor that would ask about every flag
                                               // Building the gate embeds its statements; only what follows counts.
    let before = embedder.seen.lock().expect("lock").len();
    let run = |ask: evalrun::router::AskRule, threshold: f64| {
        let options = Options {
            routed: Some(threshold),
            router_full: true,
            gates: Gates::parse("span,optional").expect("gates"),
            ask,
            encoder: Some(flag_gate.clone()),
            ..Options::default()
        };
        run_gated(
            &support::config(&chat.base, true),
            &prompts,
            &parse_cases(text).expect("cases"),
            &tools(),
            &options,
        )
    };
    let asked = run(
        evalrun::router::AskRule::Group {
            ratio: 0.7,
            floor: 1.0,
            members: 0.65,
        },
        5.0,
    );
    assert_eq!(asked[0].verdict, evalrun::grade::Verdict::Pass);
    assert!(asked[0].step2.is_none());
    let declined = run(evalrun::router::AskRule::Off, 1.0e9);
    assert!(declined[0].step2.is_none());
    for r in asked.iter().chain(&declined) {
        assert!(!r
            .gate
            .as_ref()
            .expect("gate")
            .events
            .iter()
            .any(|e| e.contains("encoder")));
    }
    assert_eq!(embedder.seen.lock().expect("lock").len(), before);
    assert!(chat.requests().is_empty());
}
