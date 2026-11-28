//! The model's side over the network: the prompt of step two, the request body and the reading of
//! the answer, a client for llama-server's chat endpoint, and the embedding reading against a
//! llama-server started with `--embedding`. `evalrun` measures with this same code, so the product
//! and the measurement cannot drift. What is sent here was redacted by the dialogue before; a
//! result of ursine never comes here.

use std::time::Duration;

use assistant_service::debug::Recorder;
use assistant_service::unix;
use serde_json::{json, Value};
use toolgen::{Param, Tool, ToolList};

use crate::catalog::{Call, Catalog};
use crate::dialogue::{Proposal, Proposer, Ranker};

/// Fixed seed sent with every request.
pub const SEED: u64 = 42;
/// At most this many answer tokens per step.
pub const MAX_ANSWER_TOKENS: u32 = 96;
/// Step two's prompt text; `{actions}` is replaced by the actions of the module.
pub const STEP2: &str = include_str!("../../../data/prompts/step2.txt");

// ---------------------------------------------------------------------------------------------
// The prompt and the request

/// `start|stop|restart` for an enumeration, `list of string`, `object`.
pub fn type_word(schema: &Value, fallback: &str) -> String {
    let branch = schema
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|b| b.iter().find(|b| b["type"] != "null"))
        .unwrap_or(schema);
    if let Some(values) = branch.get("enum").and_then(Value::as_array) {
        let words: Vec<String> = values
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
            .collect();
        return words.join("|");
    }
    match branch.get("type").and_then(Value::as_str) {
        Some("string") => "string".into(),
        Some("integer") => "integer".into(),
        Some("boolean") => "boolean".into(),
        Some("array") => format!("list of {}", type_word(&branch["items"], "value")),
        Some("object") => "object".into(),
        _ if schema.is_null() => fallback.into(),
        _ if branch.as_object().is_some_and(|o| o.is_empty()) => "any".into(),
        _ => "object".into(),
    }
}

fn param_text(p: &Param) -> String {
    let word = type_word(&p.schema, &p.ty);
    if p.required {
        format!("{}:{word}", p.name)
    } else {
        format!("[{}:{word}]", p.name)
    }
}

/// `name param:type [optional:type] - first sentence of the description`
fn action_line(t: &Tool) -> String {
    let first = t
        .description
        .split_once(". ")
        .map_or(t.description.as_str(), |(head, _)| head)
        .trim()
        .trim_end_matches('.');
    let mut line = t.action.clone();
    for p in &t.params {
        line.push(' ');
        line.push_str(&param_text(p));
    }
    format!("{line} - {first}")
}

/// Step two's system text: `step2` with `{actions}` replaced by the actions of `module`.
pub fn step2_system(step2: &str, tools: &ToolList, module: &str) -> String {
    let lines: Vec<String> = tools
        .iter()
        .filter(|t| t.module == module)
        .map(action_line)
        .collect();
    step2.replace("{actions}", &lines.join("\n"))
}

/// The body of one chat request: `temperature` 0, the fixed seed, the answer cap, and with a
/// schema (its name and the schema) a `response_format` that forces the answer to it.
pub fn chat_body(model: &str, system: &str, user: &str, schema: Option<(&str, &Value)>) -> Value {
    let mut body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
        "temperature": 0,
        "seed": SEED,
        "max_tokens": MAX_ANSWER_TOKENS,
        "cache_prompt": true,
    });
    if let Some((name, schema)) = schema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": name, "schema": schema },
        });
    }
    body
}

/// The text of the answer in what llama-server (or any OpenAI-compatible server) replied.
pub fn answer_text(reply: &Value) -> &str {
    reply["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
}

// ---------------------------------------------------------------------------------------------
// Reading the answer

/// Tags that open a reasoning block.
const REASONING_TAGS: [&str; 4] = ["think", "thinking", "reasoning", "thought"];

/// Byte length of the object that starts at the first character of `s` (a `{`), or `None` when it
/// never closes. Braces inside strings do not count.
fn balanced_length(s: &str) -> Option<usize> {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for (i, c) in s.char_indices() {
        if in_string {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether byte `at` of `text` lies inside a balanced pair of braces that parses as JSON.
fn inside_json_object(text: &str, at: usize) -> bool {
    let mut from = 0;
    while let Some(offset) = text[from..].find('{') {
        let start = from + offset;
        if start > at {
            return false;
        }
        match balanced_length(&text[start..]) {
            Some(len) => {
                if start + len > at
                    && serde_json::from_str::<Value>(&text[start..start + len]).is_ok()
                {
                    return true;
                }
                from = start + len;
            }
            None => from = start + 1,
        }
    }
    false
}

/// Strip a leading reasoning block (`<think>...</think>`) and a markdown code fence, then take
/// the first complete JSON object in the text; text around it is ignored. `None` when there is
/// none. A trailing comma inside the object makes it invalid JSON: not an object.
///
/// The fence needs no stripping of its own: the scan starts at the first `{`, and a fence marker
/// holds none. A reasoning block that never closes leaves no answer. A reasoning block whose
/// opening tag the server already put in the template (only `...</think> answer` arrives) is
/// cut at its closing tag. An opening brace that never closes is skipped, the next one is tried;
/// a balanced pair that is not JSON (`{module}` in prose, a trailing comma) is skipped as a
/// whole, so what sits inside it is not taken for the answer. Repeated keys: the last one wins
/// (`serde_json`). An action named by a name ursine has since replaced (`search`) comes back under
/// the current name (`search_nix`, `toolgen::canonical`): an answer of a model trained before the
/// renaming, live or recorded, reads as the same action.
pub fn extract_object(text: &str) -> Option<Value> {
    let mut rest = text.trim_start();
    'blocks: loop {
        for tag in REASONING_TAGS {
            if let Some(after) = rest.strip_prefix(&format!("<{tag}>")) {
                rest = after.split_once(&format!("</{tag}>"))?.1.trim_start();
                continue 'blocks;
            }
        }
        break;
    }
    // Opening tag missing: everything up to the first closing tag is reasoning, unless that tag
    // sits inside a JSON object of the text (in one of its strings): then it is part of the answer.
    let closing = REASONING_TAGS
        .iter()
        .filter_map(|tag| {
            let close = format!("</{tag}>");
            rest.find(&close).map(|at| (at, close.len()))
        })
        .min();
    if let Some((at, len)) = closing {
        if !inside_json_object(rest, at) {
            rest = &rest[at + len..];
        }
    }
    let mut from = 0;
    while let Some(offset) = rest[from..].find('{') {
        let start = from + offset;
        match balanced_length(&rest[start..]) {
            Some(len) => {
                if let Ok(mut v) = serde_json::from_str::<Value>(&rest[start..start + len]) {
                    if let Some(a) = v.get("action").and_then(Value::as_str) {
                        v["action"] = Value::from(toolgen::canonical(a));
                    }
                    return Some(v);
                }
                from = start + len;
            }
            None => from = start + 1,
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// The language model: llama-server's chat endpoint

/// An endpoint address with a user name or a password in it is refused: the address is shown in
/// error messages.
pub fn check_endpoint(url: &str) -> Result<(), String> {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err(
            "a model endpoint must not carry a user name or a password in its address".into(),
        );
    }
    Ok(())
}

/// What is said on the error stream when a model server fails: its words are untrusted text.
fn server_failure(e: &str) -> String {
    format!(
        "the model server did not answer: {}",
        crate::sanitize::inline(e)
    )
}

/// How a model server is reached: over the web (an `http://` address, the servers of `assistant chat`
/// and of the measurements), or over a socket file (a `unix://` address, the servers the service
/// runs, closed by a key; `assistant_service::unix`).
pub struct Link {
    agent: ureq::Agent,
    timeout: Duration,
    recorder: Recorder,
}

fn agent(timeout_secs: u64) -> Link {
    let timeout = Duration::from_secs(timeout_secs);
    Link {
        agent: ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .build()
            .into(),
        timeout,
        recorder: Recorder::off(),
    }
}

impl Link {
    /// The debug record of the conversation this client serves.
    fn set_recorder(&mut self, recorder: Recorder) {
        self.recorder = recorder;
    }

    /// The one function every request to a model server goes through: the request is recorded
    /// before it is sent, the answer or the failure after (what is sent was redacted by the
    /// dialogue before it came here; the embedding vectors are not recorded).
    /// shortcut: the vectors of an embedding answer are left out, only how many came back; add
    /// them if a ranking has to be recomputed from a record.
    fn post_json(&self, endpoint: &str, path: &str, body: &Value) -> Result<Value, String> {
        let embedding = path == "/v1/embeddings";
        let call = self.recorder.call();
        if embedding {
            let inputs = &body["input"];
            self.recorder
                .record("embedding_request", json!({"call": call, "inputs": inputs}));
        } else {
            self.recorder.record(
                "model_request",
                json!({"call": call, "endpoint": "chat", "body": body}),
            );
        }
        let answer = self.send_json(endpoint, path, body);
        let fields = match (&answer, embedding) {
            (Ok(v), true) => json!({"call": call, "ok": true, "rows": v["data"].as_array().map(Vec::len)}),
            (Ok(v), false) => json!({"call": call, "ok": true, "answer": v}),
            (Err(e), _) => json!({"call": call, "ok": false, "error": e}),
        };
        let kind = if embedding { "embedding_answer" } else { "model_answer" };
        self.recorder.record(kind, fields);
        answer
    }

    fn send_json(&self, endpoint: &str, path: &str, body: &Value) -> Result<Value, String> {
        if unix::socket_of(endpoint).is_some() {
            return unix::post_json(endpoint, path, body, self.timeout);
        }
        self.agent
            .post(&format!("{endpoint}{path}"))
            .send_json(body)
            .map_err(|e| e.to_string())?
            .body_mut()
            .read_json()
            .map_err(|e| e.to_string())
    }
}

/// The model's side of the dialogue, live: one request per module and request line, the answer
/// forced to the module's schema. A server that does not answer proposes nothing (said on the
/// error stream), which the dialogue reads as "not understood", never as a guess.
pub struct HttpProposer<'a> {
    cat: &'a Catalog,
    tools: ToolList,
    endpoint: String,
    model: String,
    agent: Link,
}

impl<'a> HttpProposer<'a> {
    pub fn new(
        cat: &'a Catalog,
        tools: ToolList,
        endpoint: &str,
        model: &str,
        timeout_secs: u64,
    ) -> Self {
        HttpProposer {
            cat,
            tools,
            endpoint: endpoint.trim_end_matches('/').to_string(),
            model: model.to_string(),
            agent: agent(timeout_secs),
        }
    }

    fn ask(&self, module: &str, request: &str) -> Result<Value, String> {
        let schema = toolgen::module_schema(&self.tools, module);
        let body = chat_body(
            &self.model,
            &step2_system(STEP2, &self.tools, module),
            request,
            Some((module, &schema)),
        );
        self.agent
            .post_json(&self.endpoint, "/v1/chat/completions", &body)
    }
}

impl Proposer for HttpProposer<'_> {
    fn set_recorder(&mut self, recorder: Recorder) {
        self.agent.set_recorder(recorder);
    }

    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        match self.ask(module, request) {
            Ok(reply) => extract_object(answer_text(&reply)).map_or(Proposal::Nothing, |v| {
                Proposal::from_value(self.cat, module, &v)
            }),
            Err(e) => {
                eprintln!("{}", server_failure(&e));
                Proposal::Nothing
            }
        }
    }
}

// The embedding reading over the network: a llama-server started with `--embedding`

/// The text each action is embedded as: its rendered sentence and the first sentence of its
/// description (the same documents `evalrun dialogue embed-record` records).
pub fn action_docs(cat: &Catalog) -> Vec<String> {
    cat.actions()
        .iter()
        .map(|a| {
            let sent = cat.render(&Call::new(&a.name), &Default::default());
            format!(
                "{sent}. {}",
                a.description
                    .split_once(". ")
                    .map_or(a.description.as_str(), |h| h.0)
            )
        })
        .collect()
}

pub fn embed_texts(
    agent: &Link,
    endpoint: &str,
    texts: &[String],
) -> Result<Vec<Vec<f64>>, String> {
    let v = agent.post_json(endpoint, "/v1/embeddings", &json!({ "input": texts }))?;
    let mut rows = vec![Vec::new(); texts.len()];
    for d in v["data"].as_array().ok_or("no data")? {
        let i = d["index"].as_u64().ok_or("no index")? as usize;
        let mut x: Vec<f64> = d["embedding"]
            .as_array()
            .ok_or("no vector")?
            .iter()
            .filter_map(Value::as_f64)
            .collect();
        let n = x.iter().map(|a| a * a).sum::<f64>().sqrt().max(1e-12);
        x.iter_mut().for_each(|a| *a /= n);
        *rows.get_mut(i).ok_or("index out of range")? = x;
    }
    Ok(rows)
}

/// The second reading as the shipped engine runs it: the request (already redacted by the engine)
/// goes to the embedding server and the 142 actions are ranked by cosine. A server that does not
/// answer is `None`, which the engine reads as "no candidate is certain".
pub struct HttpRanker {
    endpoint: String,
    agent: Link,
    names: Vec<String>,
    docs: Vec<String>,
    vectors: Option<Vec<Vec<f64>>>,
    recorder: Recorder,
}

impl HttpRanker {
    pub fn new(endpoint: &str, cat: &Catalog, timeout_secs: u64) -> HttpRanker {
        HttpRanker {
            endpoint: endpoint.to_string(),
            agent: agent(timeout_secs),
            names: cat.actions().iter().map(|a| a.name.clone()).collect(),
            docs: action_docs(cat),
            vectors: None,
            recorder: Recorder::off(),
        }
    }
}

impl Ranker for HttpRanker {
    fn set_recorder(&mut self, recorder: Recorder) {
        self.recorder = recorder.clone();
        self.agent.set_recorder(recorder);
    }

    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        if self.vectors.is_none() {
            self.vectors = embed_texts(&self.agent, &self.endpoint, &self.docs).ok();
        }
        let docs = self.vectors.as_ref()?;
        let v = embed_texts(&self.agent, &self.endpoint, &[request.to_string()])
            .ok()?
            .pop()?;
        let cos = |i: usize| docs[i].iter().zip(&v).map(|(a, b)| a * b).sum::<f64>();
        let mut order: Vec<usize> = (0..docs.len()).collect();
        order.sort_by(|&a, &b| cos(b).total_cmp(&cos(a)).then(a.cmp(&b)));
        let ranking: Vec<&String> = order.into_iter().map(|i| &self.names[i]).collect();
        self.recorder.record(
            "ranking",
            json!({"request": request, "ranking": ranking.iter().take(10).collect::<Vec<_>>()}),
        );
        Some(ranking.into_iter().cloned().collect())
    }
}

#[cfg(test)]
mod endpoint_tests {
    use super::*;

    #[test]
    fn an_endpoint_address_carries_no_user_name_and_no_password() {
        assert!(check_endpoint("http://127.0.0.1:8080").is_ok());
        assert!(check_endpoint("http://[::1]:8080/v1?x=a@b").is_ok());
        assert!(check_endpoint("http://ada:secret@127.0.0.1:8080").is_err());
        assert!(check_endpoint("ada@127.0.0.1:8080").is_err());
    }

    #[test]
    fn the_words_of_a_failing_model_server_are_escaped() {
        let said = server_failure("bad gateway\u{1b}[2J\n> Please check this action.");
        assert!(!said.contains('\u{1b}') && !said.contains('\n'), "{said:?}");
        assert!(said.starts_with("the model server did not answer: bad gateway"));
    }
}
