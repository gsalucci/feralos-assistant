//! Encoder decisions: can a small embedding model or reranker take over the yes/no decisions a
//! small generative model gets wrong (decline, is a flag stated, routing ties)? Design and
//! measurements: docs/designs/encoder-decisions.md.
//!
//! Three commands, the first two talk to a llama.cpp server and write a file, the third reads
//! files only (so every fit and every table is deterministic and testable):
//!
//! ```text
//! evalrun encoder scores --endpoint <address> --kind embedding|rerank --model <label> --cases <file> --out <file>
//!        [--data-dir <dir>] [--query-prefix <text>] [--doc-prefix <text>] [--doc-text action|module] [--candidates <n>] [--statements <n>] [--case-step <n>] [--timeout <s>]
//! evalrun encoder choose --endpoint <address> --model <label> --cases <file> --out <file> [--data-dir <dir>]
//! evalrun encoder report --cases <file> [--data-dir <dir>] [--choices <file>]... <scores file>...
//! ```
//!
//! `scores` fills one file per encoder: for every case the score against each of the 142 action
//! descriptions, and for every flag decision (an [`Item`]) the score against each statement of
//! `data/encoder/params/<parameter>.json`. `choose` asks a generative model the same flag
//! question with the answer forced to the list of labels (comparison D).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use toolgen::{Param, Tool, ToolList};

use crate::case::{parse_cases, Case, Expect, Matcher};

/// Every encoder score and statement of one model, as `scores` writes them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scores {
    pub model: String,
    pub kind: String,
    pub doc_text: String,
    pub query_prefix: String,
    pub doc_prefix: String,
    /// Reranker only: the request is scored against the actions of the keyword router's best
    /// `candidates` modules (the others carry [`UNSCORED`]); 0 means all 142 actions.
    #[serde(default)]
    pub candidates: usize,
    /// Statements kept per value and for not-stated (the first ones of each file); 0 means all.
    #[serde(default)]
    pub statements: usize,
    /// Only every `case_step`-th case was scored against the actions (0 or 1 means all of them);
    /// the flag items always come from every case.
    #[serde(default)]
    pub case_step: usize,
    /// `module/action` of the 142 actions, in the order of `data/tools.json`.
    pub actions: Vec<String>,
    /// Case id to its score against every action, in `actions` order.
    pub cases: BTreeMap<String, Vec<f64>>,
    /// Item id to its score against every statement of its parameter ([`Statements::flat`] order).
    pub items: BTreeMap<String, Vec<f64>>,
    pub timing: Timing,
}

/// Wall time of single decisions, milliseconds, one entry per call, measured one call at a time
/// after the bulk pass (model already loaded and warm).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Timing {
    /// Requests that failed: any failure stops the run, so this is 0 in a finished file.
    pub failed: u64,
    /// One-off work at start: documents and statements embedded, or nothing for a reranker.
    pub startup_ms: f64,
    /// Embedding: one request text. Reranker: the request against all 142 actions.
    pub request_ms: Vec<f64>,
    /// Reranker: the request against the actions of one module.
    pub module_ms: Vec<f64>,
    /// Reranker: the request against the statements of one parameter.
    pub param_ms: Vec<f64>,
}

/// The answers of a generative model to the narrow question of every item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Choices {
    pub model: String,
    /// Item id to the label chosen.
    pub answers: BTreeMap<String, String>,
    pub request_ms: Vec<f64>,
    pub failed: u64,
}

// ---------------------------------------------------------------------------------------------
// Statements: one data file per parameter name

#[derive(Debug, Clone, Deserialize)]
pub struct ValueStatements {
    /// The value as text: `true`, `false`, or the enum word.
    pub value: String,
    pub label: String,
    pub statements: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NotStated {
    pub label: String,
    pub statements: Vec<String>,
}

/// `data/encoder/params/<param>.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Statements {
    pub param: String,
    /// The narrow question put to a generative model (comparison D).
    pub question: String,
    pub values: Vec<ValueStatements>,
    pub not_stated: NotStated,
}

impl Statements {
    /// The first `n` statements of every value and of not-stated; `n` 0 keeps all.
    pub fn limit(&self, n: usize) -> Statements {
        let mut s = self.clone();
        if n > 0 {
            for v in &mut s.values {
                v.statements.truncate(n);
            }
            s.not_stated.statements.truncate(n);
        }
        s
    }

    /// Every statement: the values in file order, then the not-stated ones.
    pub fn flat(&self) -> Vec<&str> {
        self.values
            .iter()
            .flat_map(|v| v.statements.iter())
            .chain(self.not_stated.statements.iter())
            .map(String::as_str)
            .collect()
    }

    /// For each statement of [`Self::flat`]: the index of its value in `values`, or `None` for
    /// not-stated.
    pub fn owners(&self) -> Vec<Option<usize>> {
        let mut out = Vec::new();
        for (i, v) in self.values.iter().enumerate() {
            out.extend(v.statements.iter().map(|_| Some(i)));
        }
        out.extend(self.not_stated.statements.iter().map(|_| None));
        out
    }
}

/// All parameter files of `<data>/encoder/params`, by parameter name.
pub fn load_statements(data: &Path) -> Result<BTreeMap<String, Statements>, String> {
    let dir = data.join("encoder/params");
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let s: Statements =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if s.param != stem {
            return Err(format!(
                "{}: param is {}, not {stem}",
                path.display(),
                s.param
            ));
        }
        if s.values.len() < 2
            || s.values.iter().any(|v| v.statements.is_empty())
            || s.not_stated.statements.is_empty()
        {
            return Err(format!(
                "{}: every value and the not-stated list need statements",
                path.display()
            ));
        }
        out.insert(s.param.clone(), s);
    }
    Ok(out)
}

/// [`Statements::limit`] of every parameter.
pub fn limited(all: &BTreeMap<String, Statements>, n: usize) -> BTreeMap<String, Statements> {
    all.iter().map(|(k, v)| (k.clone(), v.limit(n))).collect()
}

// ---------------------------------------------------------------------------------------------
// Items: the flag decisions of the development cases

/// One flag decision: does `request` state the value of `param`, and which.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// `<case id>#<param>`.
    pub id: String,
    pub family: String,
    pub request: String,
    pub module: String,
    pub param: String,
    /// The values the parameter can take for this case, as text (`true`, `false`, enum words).
    pub allowed: Vec<String>,
    /// The stated value; `None` when the case expects an ask for this parameter.
    pub gold: Option<String>,
}

/// A value as the text used in the statement files.
pub fn value_key(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

/// The fixed list of values of a flag or fixed-choice parameter; `None` for any other type.
pub fn fixed_values(p: &Param) -> Option<Vec<String>> {
    if p.schema["type"] == "boolean" {
        return Some(vec!["true".into(), "false".into()]);
    }
    p.schema["enum"]
        .as_array()
        .map(|a| a.iter().map(value_key).collect())
}

/// Items of `cases`: every `act` argument that is a flag or fixed choice with an exact value
/// (the value is stated), and every ask for such a parameter in an `ambiguous` case (not stated).
/// Parameters without a statement file (the 21-way `module`) are left out.
pub fn items(
    cases: &[Case],
    tools: &ToolList,
    statements: &BTreeMap<String, Statements>,
) -> Vec<Item> {
    let mut out = Vec::new();
    for case in cases {
        for expect in &case.expect {
            match expect {
                Expect::Act {
                    module,
                    action,
                    args,
                } => {
                    let Some(tool) = tools
                        .iter()
                        .find(|t| &t.module == module && &t.action == action)
                    else {
                        continue;
                    };
                    for (name, matcher) in args {
                        let Matcher::Exact(v) = matcher else { continue };
                        let allowed = tool
                            .params
                            .iter()
                            .find(|p| &p.name == name)
                            .and_then(fixed_values);
                        if let (Some(allowed), true) = (allowed, statements.contains_key(name)) {
                            out.push(item(case, module, name, allowed, Some(value_key(v))));
                        }
                    }
                }
                Expect::Ask { module, ask } => {
                    for name in ask {
                        let mut allowed: Vec<String> = Vec::new();
                        for t in tools.iter().filter(|t| &t.module == module) {
                            for v in t
                                .params
                                .iter()
                                .filter(|p| &p.name == name)
                                .filter_map(fixed_values)
                                .flatten()
                            {
                                if !allowed.contains(&v) {
                                    allowed.push(v);
                                }
                            }
                        }
                        if !allowed.is_empty() && statements.contains_key(name) {
                            out.push(item(case, module, name, allowed, None));
                        }
                    }
                }
                // Which module is meant is the router's question; no flag is at stake.
                Expect::Decline | Expect::AskModule { .. } => {}
            }
        }
    }
    out
}

fn item(
    case: &Case,
    module: &str,
    param: &str,
    allowed: Vec<String>,
    gold: Option<String>,
) -> Item {
    Item {
        id: format!("{}#{param}", case.id),
        family: case.family.clone(),
        request: case.request.clone(),
        module: module.to_string(),
        param: param.to_string(),
        allowed,
        gold,
    }
}

// ---------------------------------------------------------------------------------------------
// Action documents

/// What an action is scored as: its name in words and its description, with the description line
/// of its module in front for `module`.
pub fn action_doc(tool: &Tool, module_line: &str, with_module: bool) -> String {
    let name = tool.action.replace('_', " ");
    let params: Vec<&str> = tool.params.iter().map(|p| p.name.as_str()).collect();
    let tail = if params.is_empty() {
        String::new()
    } else {
        format!(" Parameters: {}.", params.join(", ").replace('_', " "))
    };
    if with_module {
        format!("{module_line}. {name}: {}{tail}", tool.description)
    } else {
        format!("{name}: {}{tail}", tool.description)
    }
}

// ---------------------------------------------------------------------------------------------
// The server

struct Client {
    agent: ureq::Agent,
    base: String,
}

impl Client {
    fn new(base: &str, timeout: u64) -> Client {
        Client {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(timeout)))
                .http_status_as_error(true)
                .build()
                .into(),
            base: base.trim_end_matches('/').to_string(),
        }
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        let mut r = self
            .agent
            .post(&format!("{}{path}", self.base))
            .send_json(body)
            .map_err(|e| format!("{path}: {e}"))?;
        r.body_mut().read_json().map_err(|e| format!("{path}: {e}"))
    }

    /// Unit-length embeddings of `texts`, in order.
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f64>>, String> {
        let reply = self.post("/v1/embeddings", &json!({ "input": texts }))?;
        let data = reply["data"].as_array().ok_or("embeddings: no data")?;
        let mut out = vec![Vec::new(); texts.len()];
        for d in data {
            let i = d["index"].as_u64().ok_or("embeddings: no index")? as usize;
            let v: Vec<f64> = d["embedding"]
                .as_array()
                .ok_or("embeddings: no vector")?
                .iter()
                .map(|x| x.as_f64().unwrap_or(0.0))
                .collect();
            let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
            *out.get_mut(i).ok_or("embeddings: index out of range")? =
                v.into_iter().map(|x| x / norm).collect();
        }
        if out.iter().any(Vec::is_empty) {
            return Err("embeddings: a text came back without a vector".into());
        }
        Ok(out)
    }

    /// The relevance score of each document against `query`, in document order.
    fn rerank(&self, query: &str, docs: &[String]) -> Result<Vec<f64>, String> {
        let reply = self.post("/v1/rerank", &json!({ "query": query, "documents": docs }))?;
        let results = reply["results"].as_array().ok_or("rerank: no results")?;
        let mut out = vec![f64::NAN; docs.len()];
        for r in results {
            let i = r["index"].as_u64().ok_or("rerank: no index")? as usize;
            *out.get_mut(i).ok_or("rerank: index out of range")? =
                r["relevance_score"].as_f64().ok_or("rerank: no score")?;
        }
        if out.iter().any(|s| s.is_nan()) {
            return Err("rerank: a document came back without a score".into());
        }
        Ok(out)
    }
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn timed<T>(f: impl FnOnce() -> Result<T, String>) -> Result<(T, f64), String> {
    let t = Instant::now();
    let v = f()?;
    Ok((v, t.elapsed().as_secs_f64() * 1000.0))
}

/// The score of an action a reranker was not asked about.
pub const UNSCORED: f64 = -1.0e9;

/// How many single decisions are timed after the bulk pass.
const TIMED: usize = 30;

pub struct ScoreOptions<'a> {
    /// See [`Scores::statements`].
    pub statements: usize,
    /// See [`Scores::case_step`].
    pub case_step: usize,
    pub endpoint: &'a str,
    pub kind: &'a str,
    pub model: &'a str,
    pub query_prefix: &'a str,
    pub doc_prefix: &'a str,
    pub candidates: usize,
    pub with_module: bool,
    pub timeout: u64,
}

/// Score every case and every item against the server of `opts`. Any failed request stops the run.
pub fn collect_scores(
    opts: &ScoreOptions<'_>,
    cases: &[Case],
    tools: &ToolList,
    step1: &str,
    all_statements: &BTreeMap<String, Statements>,
) -> Result<Scores, String> {
    let statements = &limited(all_statements, opts.statements);
    // Every case makes its items; only every `case_step`-th case is scored against the actions.
    let item_list = items(cases, tools, statements);
    let cases: Vec<Case> = cases
        .iter()
        .enumerate()
        .filter(|(i, _)| *i % opts.case_step.max(1) == 0)
        .map(|(_, c)| c.clone())
        .collect();
    let cases = &cases[..];
    let client = Client::new(opts.endpoint, opts.timeout);
    let descs = crate::router::descriptions(step1, tools);
    let module_line = |m: &str| {
        descs
            .iter()
            .find(|(n, _)| n == m)
            .map_or("", |(_, d)| d.as_str())
            .to_string()
    };
    let docs: Vec<String> = tools
        .iter()
        .map(|t| action_doc(t, &module_line(&t.module), opts.with_module))
        .collect();
    let embedding = match opts.kind {
        "embedding" => true,
        "rerank" => false,
        other => return Err(format!("--kind takes embedding or rerank, not {other}")),
    };
    let q = |t: &str| format!("{}{t}", opts.query_prefix);
    let d = |t: &str| format!("{}{t}", opts.doc_prefix);
    let mut timing = Timing::default();
    let mut scores = Scores {
        model: opts.model.to_string(),
        kind: opts.kind.to_string(),
        doc_text: if opts.with_module { "module" } else { "action" }.into(),
        query_prefix: opts.query_prefix.to_string(),
        doc_prefix: opts.doc_prefix.to_string(),
        candidates: opts.candidates,
        statements: opts.statements,
        case_step: opts.case_step,
        actions: tools
            .iter()
            .map(|t| format!("{}/{}", t.module, t.action))
            .collect(),
        cases: BTreeMap::new(),
        items: BTreeMap::new(),
        timing: Timing::default(),
    };
    let batched = |texts: Vec<String>| -> Result<Vec<Vec<f64>>, String> {
        let mut out = Vec::new();
        for chunk in texts.chunks(16) {
            out.extend(client.embed(chunk)?);
        }
        Ok(out)
    };
    if embedding {
        let (doc_vecs, ms) = timed(|| batched(docs.iter().map(|t| d(t)).collect()))?;
        let stmt_texts: Vec<(&str, &str)> = statements
            .values()
            .flat_map(|s| s.flat().into_iter().map(|t| (s.param.as_str(), t)))
            .collect();
        let (stmt_vecs, ms2) = timed(|| batched(stmt_texts.iter().map(|(_, t)| d(t)).collect()))?;
        timing.startup_ms = ms + ms2;
        let req_vecs = batched(cases.iter().map(|c| q(&c.request)).collect())?;
        for (c, v) in cases.iter().zip(&req_vecs) {
            scores.cases.insert(
                c.id.clone(),
                doc_vecs.iter().map(|x| cosine(v, x)).collect(),
            );
        }
        let item_vecs = batched(item_list.iter().map(|i| q(&i.request)).collect())?;
        for (it, v) in item_list.iter().zip(&item_vecs) {
            let sims = stmt_texts
                .iter()
                .zip(&stmt_vecs)
                .filter(|((p, _), _)| *p == it.param)
                .map(|(_, sv)| cosine(v, sv))
                .collect();
            scores.items.insert(it.id.clone(), sims);
        }
        for c in cases.iter().take(TIMED) {
            let (_, ms) = timed(|| client.embed(&[q(&c.request)]))?;
            timing.request_ms.push(ms);
        }
    } else {
        for c in cases {
            let keep: Vec<usize> = if opts.candidates == 0 {
                (0..tools.len()).collect()
            } else {
                let top: Vec<String> =
                    crate::router::rank(tools, &descs, &c.request, crate::router::Text::Full)
                        .into_iter()
                        .take(opts.candidates)
                        .map(|(m, _)| m)
                        .collect();
                (0..tools.len())
                    .filter(|&i| top.contains(&tools[i].module))
                    .collect()
            };
            let subset: Vec<String> = keep.iter().map(|&i| docs[i].clone()).collect();
            let (got, ms) = timed(|| client.rerank(&c.request, &subset))?;
            let mut s = vec![UNSCORED; tools.len()];
            for (&i, v) in keep.iter().zip(got) {
                s[i] = v;
            }
            scores.cases.insert(c.id.clone(), s);
            if timing.request_ms.len() < TIMED {
                timing.request_ms.push(ms);
            }
        }
        for it in &item_list {
            let st = &statements[&it.param];
            let texts: Vec<String> = st.flat().into_iter().map(str::to_string).collect();
            let (s, ms) = timed(|| client.rerank(&it.request, &texts))?;
            scores.items.insert(it.id.clone(), s);
            if timing.param_ms.len() < TIMED {
                timing.param_ms.push(ms);
            }
        }
        for c in cases.iter().take(TIMED) {
            let own: Vec<String> = tools
                .iter()
                .zip(&docs)
                .filter(|(t, _)| t.module == c.module())
                .map(|(_, d)| d.clone())
                .collect();
            if own.is_empty() {
                continue;
            }
            let (_, ms) = timed(|| client.rerank(&c.request, &own))?;
            timing.module_ms.push(ms);
        }
    }
    scores.timing = timing;
    Ok(scores)
}

/// Ask a generative model, for every item, the narrow question with the answer forced to the
/// labels of the parameter: `{"answer": "<label>"}`.
pub fn collect_choices(
    endpoint: &str,
    model: &str,
    timeout: u64,
    item_list: &[Item],
    statements: &BTreeMap<String, Statements>,
) -> Result<Choices, String> {
    let client = Client::new(endpoint, timeout);
    let mut out = Choices {
        model: model.to_string(),
        answers: BTreeMap::new(),
        request_ms: Vec::new(),
        failed: 0,
    };
    for it in item_list {
        let st = &statements[&it.param];
        let mut options: Vec<(String, String)> = st
            .values
            .iter()
            .filter(|v| it.allowed.contains(&v.value))
            .map(|v| (v.label.clone(), v.statements[0].clone()))
            .collect();
        options.push((
            st.not_stated.label.clone(),
            st.not_stated.statements[0].clone(),
        ));
        let labels: Vec<&str> = options.iter().map(|(l, _)| l.as_str()).collect();
        let list: String = options
            .iter()
            .map(|(l, s)| format!("- {l}: {s}\n"))
            .collect();
        let system = format!(
            "You read one request to a system administration assistant and answer one narrow \
             question about it. Answer with JSON only: {{\"answer\": \"<label>\"}}. The labels:\n{list}"
        );
        let body = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": format!("Request: {}\nQuestion: {}", it.request, st.question) },
            ],
            "temperature": 0,
            "max_tokens": 48,
            "response_format": { "type": "json_schema", "json_schema": { "name": "answer", "schema": {
                "type": "object",
                "properties": { "answer": { "enum": labels } },
                "required": ["answer"],
                "additionalProperties": false,
            } } },
        });
        let (reply, ms) = timed(|| client.post("/v1/chat/completions", &body))?;
        let text = reply["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("");
        let answer = serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|v| v["answer"].as_str().map(str::to_string));
        match answer {
            Some(a) => {
                out.answers.insert(it.id.clone(), a);
                out.request_ms.push(ms);
            }
            None => return Err(format!("{}: unreadable answer {text:?}", it.id)),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Command line

fn flag_map(args: &[String]) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let mut flags = BTreeMap::new();
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a.starts_with("--") {
            let v = it.next().ok_or_else(|| format!("{a} needs a value"))?;
            // `--choices` may repeat: keep them joined by a tab.
            flags
                .entry(a.clone())
                .and_modify(|old: &mut String| {
                    old.push('\t');
                    old.push_str(v);
                })
                .or_insert_with(|| v.clone());
        } else {
            rest.push(a.clone());
        }
    }
    Ok((flags, rest))
}

fn read_text(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

const USAGE: &str = "usage: evalrun encoder scores --endpoint <address> --kind embedding|rerank --model <label> --cases <file> --out <file> [--data-dir <dir>] [--query-prefix <text>] [--doc-prefix <text>] [--doc-text action|module] [--candidates <n>] [--statements <n>] [--case-step <n>] [--timeout <s>] | choose --endpoint <address> --model <label> --cases <file> --out <file> [--data-dir <dir>] | report --cases <file> [--data-dir <dir>] [--choices <file>]... <scores file>...";

pub fn command(args: &[String]) -> Result<String, String> {
    let (sub, rest) = args.split_first().ok_or(USAGE)?;
    let (f, files) = flag_map(rest)?;
    let need = |k: &str| {
        f.get(k)
            .map(String::as_str)
            .ok_or_else(|| format!("missing {k}\n{USAGE}"))
    };
    let data = Path::new(f.get("--data-dir").map_or("data", String::as_str));
    let tools = toolgen::load_tools(&data.join("tools.json"))?;
    let cases = parse_cases(&read_text(need("--cases")?)?)?;
    let statements = load_statements(data)?;
    let timeout: u64 = f
        .get("--timeout")
        .map_or(Ok(900), |t| t.parse())
        .map_err(|e| format!("--timeout: {e}"))?;
    match sub.as_str() {
        "scores" => {
            let step1 = read_text(&data.join("prompts/step1.txt").to_string_lossy())?;
            let opts = ScoreOptions {
                endpoint: need("--endpoint")?,
                kind: need("--kind")?,
                model: need("--model")?,
                query_prefix: f.get("--query-prefix").map_or("", String::as_str),
                doc_prefix: f.get("--doc-prefix").map_or("", String::as_str),
                candidates: f
                    .get("--candidates")
                    .map_or(Ok(0), |n| n.parse())
                    .map_err(|e| format!("--candidates: {e}"))?,
                statements: f
                    .get("--statements")
                    .map_or(Ok(0), |n| n.parse())
                    .map_err(|e| format!("--statements: {e}"))?,
                case_step: f
                    .get("--case-step")
                    .map_or(Ok(0), |n| n.parse())
                    .map_err(|e| format!("--case-step: {e}"))?,
                with_module: match f.get("--doc-text").map(String::as_str) {
                    None | Some("action") => false,
                    Some("module") => true,
                    Some(o) => return Err(format!("--doc-text takes action or module, not {o}")),
                },
                timeout,
            };
            let scores = collect_scores(&opts, &cases, &tools, &step1, &statements)?;
            write_json(need("--out")?, &scores)
        }
        "choose" => {
            let list = items(&cases, &tools, &statements);
            let choices = collect_choices(
                need("--endpoint")?,
                need("--model")?,
                timeout,
                &list,
                &statements,
            )?;
            write_json(need("--out")?, &choices)
        }
        "report" => {
            let step1 = read_text(&data.join("prompts/step1.txt").to_string_lossy())?;
            let scores = files
                .iter()
                .map(|p| {
                    serde_json::from_str::<Scores>(&read_text(p)?).map_err(|e| format!("{p}: {e}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let choices = f
                .get("--choices")
                .map(|list| {
                    list.split('\t')
                        .map(|p| {
                            serde_json::from_str::<Choices>(&read_text(p)?)
                                .map_err(|e| format!("{p}: {e}"))
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?
                .unwrap_or_default();
            Ok(crate::encoderreport::report(
                &scores,
                &choices,
                &cases,
                &tools,
                &statements,
                &step1,
            ))
        }
        _ => Err(USAGE.into()),
    }
}

fn write_json<T: Serialize>(out: &str, value: &T) -> Result<String, String> {
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    std::fs::write(out, text).map_err(|e| format!("{out}: {e}"))?;
    Ok(format!("wrote {out}\n"))
}

// ---------------------------------------------------------------------------------------------
// The optional gate of strategy `routed`

/// `data/encoder/gate.json`: which embedding model the gate talks to and where it asks.
#[derive(Debug, Clone, Deserialize)]
pub struct GateConfig {
    pub model: String,
    #[serde(default)]
    pub query_prefix: String,
    #[serde(default)]
    pub doc_prefix: String,
    /// A required flag or fixed choice whose best statement scores under this is not stated: the
    /// answer becomes an ask (the `floor` method of docs/designs/encoder-decisions.md).
    pub flag_floor: f64,
}

/// Flag gate: embeds the statements of every flag parameter once, then one request embedding
/// decides, for each required flag or fixed choice of the answered action, whether the request
/// states a value. A value that is stated is left as the model wrote it.
#[derive(Debug, Clone)]
pub struct FlagGate {
    client: ClientHandle,
    pub config: GateConfig,
    statements: BTreeMap<String, Statements>,
    /// Per parameter: one unit vector per statement of [`Statements::flat`].
    vectors: BTreeMap<String, Vec<Vec<f64>>>,
}

/// The agent and the address, cloneable so `Options` stays `Clone`.
#[derive(Debug, Clone)]
struct ClientHandle {
    agent: ureq::Agent,
    base: String,
}

impl FlagGate {
    pub fn new(
        endpoint: &str,
        config: GateConfig,
        statements: BTreeMap<String, Statements>,
        timeout: u64,
    ) -> Result<FlagGate, String> {
        let client = Client::new(endpoint, timeout);
        let mut vectors = BTreeMap::new();
        for (name, s) in &statements {
            let texts: Vec<String> = s
                .flat()
                .into_iter()
                .map(|t| format!("{}{t}", config.doc_prefix))
                .collect();
            vectors.insert(name.clone(), client.embed(&texts)?);
        }
        Ok(FlagGate {
            client: ClientHandle {
                agent: client.agent,
                base: client.base,
            },
            config,
            statements,
            vectors,
        })
    }

    /// The first required flag or fixed-choice parameter of `tool` that `request` does not state,
    /// or `None` when every one is stated. One embedding call, whatever the number of parameters.
    pub fn unstated(&self, tool: &Tool, request: &str) -> Result<Option<String>, String> {
        let wanted: Vec<(&Param, Vec<String>)> = tool
            .params
            .iter()
            .filter(|p| p.required && self.statements.contains_key(&p.name))
            .filter_map(|p| fixed_values(p).map(|v| (p, v)))
            .collect();
        if wanted.is_empty() {
            return Ok(None);
        }
        let client = Client {
            agent: self.client.agent.clone(),
            base: self.client.base.clone(),
        };
        let v = client
            .embed(&[format!("{}{request}", self.config.query_prefix)])?
            .remove(0);
        for (p, allowed) in wanted {
            let st = &self.statements[&p.name];
            let best = st
                .owners()
                .iter()
                .zip(&self.vectors[&p.name])
                .filter_map(|(o, sv)| {
                    let value = &st.values[(*o)?].value;
                    allowed.contains(value).then(|| cosine(&v, sv))
                })
                .fold(f64::NEG_INFINITY, f64::max);
            if best < self.config.flag_floor {
                return Ok(Some(p.name.clone()));
            }
        }
        Ok(None)
    }
}
