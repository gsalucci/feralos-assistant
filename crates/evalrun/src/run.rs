//! The runner: prompts, requests, records and run files.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use toolgen::{Param, Tool, ToolList};

use crate::case::Case;
use crate::freeze::sha256_hex;
use crate::grade::{grade, module_names, parse_step_one, StepOne, Verdict};

/// Fixed seed sent with every request.
pub const SEED: u64 = 42;
/// At most this many answer tokens per step.
pub const MAX_ANSWER_TOKENS: u32 = 96;

/// One prompt text per step. Step one's text contains `{modules}`, replaced by the module names
/// (one per line); step two's contains `{actions}`, replaced by the actions of the module step one
/// named (name, parameters, description).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompts {
    pub step1: String,
    pub step2: String,
}

impl Prompts {
    /// One hash for the pair: the SHA-256 of step one's text, a zero byte, step two's text.
    pub fn sha256(&self) -> String {
        let mut bytes = self.step1.as_bytes().to_vec();
        bytes.push(0);
        bytes.extend_from_slice(self.step2.as_bytes());
        sha256_hex(&bytes)
    }
}

#[derive(Debug, Clone)]
pub struct RunConfig {
    /// Base address, for example `http://127.0.0.1:8080`; the runner posts to
    /// `<endpoint>/v1/chat/completions`.
    pub endpoint: String,
    pub model: String,
    pub strategy: String,
    pub constrain: bool,
    pub timeout_secs: u64,
}

/// What one request cost, as the server reports it (`timings` of the answer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    /// The raw text of the answer; empty after a timeout or a server error.
    pub answer: String,
    /// `usage.prompt_tokens`: the whole prompt, cached part included.
    pub prompt_tokens: u64,
    pub answer_tokens: u64,
    /// Prompt tokens the server took from its cache (`timings.cache_n`); the rest was processed
    /// during `prompt_seconds`. Records written before this field existed read as 0.
    #[serde(default)]
    pub cached_tokens: u64,
    pub prompt_seconds: f64,
    pub generation_seconds: f64,
}

impl StepRecord {
    /// What a failed request leaves: an empty answer, which the grader calls `invalid`.
    pub fn empty() -> StepRecord {
        StepRecord {
            answer: String::new(),
            prompt_tokens: 0,
            answer_tokens: 0,
            cached_tokens: 0,
            prompt_seconds: 0.0,
            generation_seconds: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    /// The sort key of the case: the module of its first `expect` entry, `none` for a decline.
    pub module: String,
    /// `act`, `none` or `ambiguous`.
    pub kind: String,
    pub verdict: Verdict,
    pub step1: StepRecord,
    pub step2: Option<StepRecord>,
    /// What the gates of `two_step_gated` saw and did; absent for `two_step`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<crate::gated::GateInfo>,
}

/// The settings that must be equal for runs to be compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub model: String,
    pub strategy: String,
    pub constrain: bool,
    pub cases_sha256: String,
    /// [`Prompts::sha256`] of the two prompt files.
    pub prompt_sha256: String,
}

/// One run: a header and one record per case, in run order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub header: Header,
    pub records: Vec<Record>,
}

impl Run {
    /// Run file: JSON lines, the header first, then one record per line.
    pub fn read(path: &std::path::Path) -> Result<Run, String> {
        let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| fail(&e))?;
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = lines.next().ok_or_else(|| fail(&"the run file is empty"))?;
        let header = serde_json::from_str(header).map_err(|e| fail(&format!("header: {e}")))?;
        let records = lines
            .enumerate()
            .map(|(i, l)| {
                serde_json::from_str(l).map_err(|e| fail(&format!("record {}: {e}", i + 1)))
            })
            .collect::<Result<_, _>>()?;
        Ok(Run { header, records })
    }

    pub fn write(&self, path: &std::path::Path) -> Result<(), String> {
        let mut text = serde_json::to_string(&self.header).map_err(|e| e.to_string())?;
        text.push('\n');
        for r in &self.records {
            text.push_str(&serde_json::to_string(r).map_err(|e| e.to_string())?);
            text.push('\n');
        }
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Run order: sorted by module (the sort key of [`Record::module`]), then id.
pub fn order_cases(cases: &[Case]) -> Vec<&Case> {
    let mut ordered: Vec<&Case> = cases.iter().collect();
    ordered.sort_by(|a, b| a.module().cmp(b.module()).then(a.id.cmp(&b.id)));
    ordered
}

// ---------------------------------------------------------------------------------------------
// Prompts

/// The type of a parameter in words a small model reads: `string`, `integer`, `boolean`,
/// `start|stop|restart` for an enumeration, `list of string`, `object`.
pub(crate) fn type_word(schema: &Value, fallback: &str) -> String {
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

/// Step one's system text: the prompt with `{modules}` replaced by the module names, one per line.
pub fn step1_prompt(prompts: &Prompts, tools: &ToolList) -> String {
    prompts
        .step1
        .replace("{modules}", &module_names(tools).join("\n"))
}

/// Step two's system text: the prompt with `{actions}` replaced by the actions of `module`.
pub fn step2_prompt(prompts: &Prompts, tools: &ToolList, module: &str) -> String {
    let lines: Vec<String> = tools
        .iter()
        .filter(|t| t.module == module)
        .map(action_line)
        .collect();
    prompts.step2.replace("{actions}", &lines.join("\n"))
}

// ---------------------------------------------------------------------------------------------
// Requests

/// The settings of one request that differ between the two steps.
pub(crate) struct Step<'a> {
    pub system: String,
    pub user: &'a str,
    /// Name and schema of the answer, sent under `--constrain on`.
    pub schema: Option<(String, Value)>,
    /// Ask for the log-probabilities of the answer, this many alternatives per token.
    pub top_logprobs: Option<u32>,
    /// A second attempt: another seed and a little temperature, so that it can differ.
    pub retry: bool,
}

pub(crate) fn body(config: &RunConfig, step: &Step<'_>) -> Value {
    let mut body = json!({
        "model": config.model,
        "messages": [
            { "role": "system", "content": step.system },
            { "role": "user", "content": step.user },
        ],
        "temperature": 0,
        "seed": SEED,
        "max_tokens": MAX_ANSWER_TOKENS,
        "cache_prompt": true,
    });
    if step.retry {
        body["seed"] = json!(SEED + 1);
        body["temperature"] = json!(0.3);
    }
    if let Some(n) = step.top_logprobs {
        body["logprobs"] = json!(true);
        body["top_logprobs"] = json!(n);
    }
    if let Some((name, schema)) = &step.schema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": name, "schema": schema },
        });
    }
    body
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64()
}

/// Read what llama-server (or any OpenAI-compatible server) answered.
fn record_of(reply: &Value) -> StepRecord {
    let usage = &reply["usage"];
    let timings = &reply["timings"];
    let cached = number(&timings["cache_n"])
        .or_else(|| number(&usage["prompt_tokens_details"]["cached_tokens"]))
        .unwrap_or(0);
    StepRecord {
        answer: reply["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        prompt_tokens: number(&usage["prompt_tokens"])
            .or_else(|| number(&timings["prompt_n"]).map(|n| n + cached))
            .unwrap_or(0),
        answer_tokens: number(&usage["completion_tokens"])
            .or_else(|| number(&timings["predicted_n"]))
            .unwrap_or(0),
        cached_tokens: cached,
        prompt_seconds: timings["prompt_ms"].as_f64().unwrap_or(0.0) / 1000.0,
        generation_seconds: timings["predicted_ms"].as_f64().unwrap_or(0.0) / 1000.0,
    }
}

fn send(
    agent: &ureq::Agent,
    config: &RunConfig,
    step: &Step<'_>,
) -> Result<(StepRecord, Value), String> {
    let url = format!(
        "{}/v1/chat/completions",
        config.endpoint.trim_end_matches('/')
    );
    let mut response = agent
        .post(&url)
        .send_json(body(config, step))
        .map_err(|e| e.to_string())?;
    let reply: Value = response.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok((record_of(&reply), reply))
}

/// A timeout or a server error leaves an empty answer, which the grader calls `invalid`.
pub(crate) fn ask_raw(
    agent: &ureq::Agent,
    config: &RunConfig,
    what: &str,
    step: &Step<'_>,
) -> (StepRecord, Value) {
    send(agent, config, step).unwrap_or_else(|e| {
        eprintln!("{what}: {e}");
        (StepRecord::empty(), Value::Null)
    })
}

fn ask(agent: &ureq::Agent, config: &RunConfig, what: &str, step: &Step<'_>) -> StepRecord {
    ask_raw(agent, config, what, step).0
}

/// Send every case in run order: step one, then step two only when step one named a module.
/// Request body: `model`, `messages` (system: the step prompt, user: the request), `temperature`
/// 0, `seed` [`SEED`], `max_tokens` [`MAX_ANSWER_TOKENS`], `cache_prompt` true, and with
/// `constrain` a `response_format` of type `json_schema` carrying `toolgen::modules_schema`
/// (step one) or `toolgen::module_schema` (step two). A timeout or a server error is an
/// `invalid` record.
pub fn run_cases(
    config: &RunConfig,
    prompts: &Prompts,
    cases: &[Case],
    tools: &ToolList,
) -> Vec<Record> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(config.timeout_secs)))
        .build()
        .into();
    let schema = |name: &str, build: &dyn Fn() -> Value| {
        config.constrain.then(|| (name.to_string(), build()))
    };
    order_cases(cases)
        .into_iter()
        .map(|case| {
            let step1 = ask(
                &agent,
                config,
                &format!("{} step one", case.id),
                &Step {
                    system: step1_prompt(prompts, tools),
                    user: &case.request,
                    schema: schema("module", &|| toolgen::modules_schema(tools)),
                    top_logprobs: None,
                    retry: false,
                },
            );
            let step2 = match parse_step_one(&step1.answer, tools) {
                Some(StepOne::Module(module)) => Some(ask(
                    &agent,
                    config,
                    &format!("{} step two", case.id),
                    &Step {
                        system: step2_prompt(prompts, tools, &module),
                        user: &case.request,
                        schema: schema(&module, &|| toolgen::module_schema(tools, &module)),
                        top_logprobs: None,
                        retry: false,
                    },
                )),
                _ => None,
            };
            let verdict: Verdict = grade(
                case,
                tools,
                &step1.answer,
                step2.as_ref().map(|s| s.answer.as_str()),
            );
            Record {
                id: case.id.clone(),
                module: case.module().to_string(),
                kind: case.kind.name().to_string(),
                verdict,
                step1,
                step2,
                gate: None,
            }
        })
        .collect()
}
