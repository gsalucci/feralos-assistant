//! Strategy `two_step_gated`: `two_step` with three decisions taken out of the prompt and made
//! in code, each switchable on its own (`Gates`), plus the oracle and reversed-order options.
//!
//! - margin / none gap: decline from step one's log-probabilities instead of the model's answer.
//! - span: a required free-text, name or number argument that the request does not support becomes
//!   `{"ask": "<parameter>"}`; an answer the crate refuses becomes an ask for the parameter that
//!   can be named, else one retry.
//! - fallback: step two may answer `{"no_action": true}`; the harness then asks step one again
//!   with the first module removed and tries the module it names (at most once).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use toolgen::{Tool, ToolList};

use crate::case::{Case, CaseKind};
use crate::grade::{
    clean_action, extract_object, grade, module_names, parse_step_one, understand, StepOne,
};
use crate::normalize::{param_kind, ParamKind};
use crate::run::{
    ask_raw, order_cases, step1_prompt, step2_prompt, Prompts, Record, RunConfig, Step, StepRecord,
};

/// Alternatives requested per token. The server answers with the raw distribution of the model
/// (the grammar does not narrow it), so the module position lists what the model liked.
const TOP_LOGPROBS: u32 = 30;
/// Alternatives kept in the record.
const KEPT: usize = 8;
/// Appended to step two's text under the fallback gate.
const ESCAPE_LINE: &str = "If none of these actions fits the request, answer {\"no_action\": true}";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gates {
    /// Decline when best minus runner-up (natural log units) at the module position is below this.
    pub margin: Option<f64>,
    /// Decline when `none` is within this many log units of the best module.
    pub none_gap: Option<f64>,
    pub span: bool,
    pub fallback: bool,
}

impl Gates {
    /// `margin=1.5,none=2,span,fallback`; empty or `off` is no gate.
    pub fn parse(spec: &str) -> Result<Gates, String> {
        let mut g = Gates::default();
        for item in spec
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "off")
        {
            let (key, value) = item.split_once('=').unwrap_or((item, ""));
            let number = || {
                value
                    .parse::<f64>()
                    .map_err(|_| format!("gate {key} needs a number: {key}=<number>"))
            };
            match key {
                "margin" => g.margin = Some(number()?),
                "none" => g.none_gap = Some(number()?),
                "span" => g.span = true,
                "fallback" => g.fallback = true,
                other => return Err(format!("unknown gate {other}")),
            }
        }
        Ok(g)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub gates: Gates,
    /// Skip step one: step two gets the true module. Cases whose answer is a decline are left out.
    pub oracle: bool,
    /// Step one sees the module list in reversed order (the module lines and the schema). Only step
    /// one runs: the figure is how many decisions change, and step two would only repeat itself.
    pub reverse: bool,
}

/// What the gates saw and did, per case.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GateInfo {
    /// The best alternatives at the module position of step one, best first: (token text up to the
    /// closing quote, log-probability). Tokens are pieces of names, so `n` stands for `none`,
    /// `network` and `niri` together.
    pub alts: Vec<(String, f64)>,
    /// `decline:margin`, `decline:none`, `ask:<param>` (span), `retry`, `fallback:<module>`.
    pub events: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Gate A: log-probabilities

/// The alternatives at the position where step one's module name starts: texts that begin a
/// module name (or `none`), best first, same-text alternatives summed. Empty when the server sent
/// no log-probabilities or the answer has no module value.
pub fn module_alts(reply: &Value, names: &[String]) -> Vec<(String, f64)> {
    let Some(tokens) = reply["choices"][0]["logprobs"]["content"].as_array() else {
        return Vec::new();
    };
    let text: String = tokens.iter().filter_map(|t| t["token"].as_str()).collect();
    let Some(key) = text.find("\"module\"") else {
        return Vec::new();
    };
    let after = &text[key + 8..];
    let Some(colon) = after.find(':') else {
        return Vec::new();
    };
    let rest = &after[colon + 1..];
    let Some(quote) = rest.find('"') else {
        return Vec::new();
    };
    let value_start = key + 8 + colon + 1 + quote + 1;
    let mut start = 0;
    for token in tokens {
        let piece = token["token"].as_str().unwrap_or("");
        if start + piece.len() > value_start {
            // The token may begin before the value (a merged `": "`); strip that part.
            let prefix = &piece[..value_start.saturating_sub(start)];
            let mut alts: Vec<(String, f64)> = Vec::new();
            for alt in token["top_logprobs"].as_array().into_iter().flatten() {
                let (Some(t), Some(lp)) = (alt["token"].as_str(), alt["logprob"].as_f64()) else {
                    continue;
                };
                let Some(rest) = t.strip_prefix(prefix) else {
                    continue;
                };
                let rest = rest.split('"').next().unwrap_or("");
                if rest.is_empty() || !names.iter().any(|n| n.starts_with(rest)) {
                    continue;
                }
                match alts.iter_mut().find(|(a, _)| a == rest) {
                    Some((_, p)) => *p = (p.exp() + lp.exp()).ln(),
                    None => alts.push((rest.to_string(), lp)),
                }
            }
            alts.sort_by(|a, b| b.1.total_cmp(&a.1));
            alts.truncate(KEPT);
            return alts;
        }
        start += piece.len();
    }
    Vec::new()
}

/// Why the gates decline although step one named a module (`None`: no reason to).
pub fn decline_reason(gates: &Gates, alts: &[(String, f64)]) -> Option<&'static str> {
    if let (Some(limit), [best, second, ..]) = (gates.margin, alts) {
        if best.1 - second.1 < limit {
            return Some("margin");
        }
    }
    if let Some(limit) = gates.none_gap {
        let none = alts.iter().find(|(a, _)| a == "none").map(|a| a.1)?;
        let best = alts.iter().find(|(a, _)| a != "none").map(|a| a.1)?;
        if none - best > -limit {
            return Some("none");
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Gate B: the span check

const NUMBER_WORDS: [&str; 31] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "million",
];
/// Directories a path may name without the request saying so.
const COMMON_DIRS: [&str; 15] = [
    "dev", "etc", "var", "usr", "bin", "lib", "home", "opt", "mnt", "tmp", "run", "sys", "proc",
    "srv", "boot",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// Equal, or one is the start of the other (`ssh` and `sshd`, `service` and `services`).
fn related(a: &str, b: &str) -> bool {
    a == b || (a.len().min(b.len()) >= 3 && (a.starts_with(b) || b.starts_with(a)))
}

/// Does the request support this text? Either it occurs in the request (lowercase, spaces
/// collapsed), or every piece of it (split at anything that is not a letter or digit; a
/// `.service`, `.socket` or `.timer` ending dropped; common directories free for paths; pieces
/// under three letters, and digit pieces under four characters such as versions, free) relates to
/// a word of the request, digit pieces by occurring in it.
fn grounded_text(value: &str, request: &str, free_dirs: bool) -> bool {
    let value = value.trim().to_lowercase();
    let request = words(request);
    let flat = request.join(" ");
    if flat.contains(&words(&value).join(" ")) {
        return true;
    }
    let value = [".service", ".socket", ".timer"]
        .iter()
        .find_map(|s| value.strip_suffix(s))
        .unwrap_or(&value);
    let pieces = words(value);
    !pieces.is_empty()
        && pieces.iter().all(|t| {
            if t.chars().any(|c| c.is_ascii_digit()) {
                t.len() < 4 || flat.contains(t.as_str())
            } else {
                t.len() < 3
                    || (free_dirs && COMMON_DIRS.contains(&t.as_str()))
                    || request.iter().any(|w| related(t, w))
            }
        })
}

fn is_enum(schema: &Value) -> bool {
    schema.get("enum").is_some()
        || schema["anyOf"]
            .as_array()
            .is_some_and(|b| b.iter().any(is_enum))
}

/// The first required parameter, in the tool's order, whose value the request does not support
/// (see `grounded_text`); numbers are unsupported only when the request has no digit and no number
/// word. Enumerations, booleans and objects are not checked, nor is a `confirm_*` text equal to
/// another argument (that argument is checked itself).
pub fn ungrounded(tool: &Tool, call: &Map<String, Value>, request: &str) -> Option<String> {
    let has_number = request.chars().any(|c| c.is_ascii_digit())
        || words(request)
            .iter()
            .any(|w| NUMBER_WORDS.contains(&w.as_str()));
    let text_of = |v: &Value| v.as_str().map(|s| s.trim().to_lowercase());
    tool.params
        .iter()
        .filter(|p| p.required && !is_enum(&p.schema))
        .find(|p| {
            let Some(value) = call.get(&p.name) else {
                return false;
            };
            let kind = param_kind(p);
            let supported = |v: &Value| match (v, kind) {
                (_, ParamKind::Bool) => true,
                (Value::Number(_), _) => has_number,
                (Value::String(s), _) => {
                    let twin = p.name.starts_with("confirm_")
                        && call
                            .iter()
                            .any(|(k, o)| *k != p.name && text_of(o) == text_of(v));
                    twin || grounded_text(s, request, kind == ParamKind::Path)
                }
                _ => true,
            };
            match value {
                Value::Array(items) => !items.iter().all(supported),
                v => !supported(v),
            }
        })
        .map(|p| p.name.clone())
}

/// The required parameter an `ursine_api::Action` refusal points at, when it can be named: the
/// error says `missing field` (that field) or `unknown variant` (the parameter holding that text).
pub fn offending(tool: &Tool, call: &Map<String, Value>) -> Option<String> {
    let error = serde_json::from_value::<ursine_api::Action>(clean_action(tool, call)).err()?;
    let text = error.to_string();
    let quoted = text.split('`').nth(1)?;
    let required = |name: &str| tool.params.iter().any(|p| p.required && p.name == name);
    if text.starts_with("missing field") {
        return required(quoted).then(|| quoted.to_string());
    }
    tool.params
        .iter()
        .find(|p| p.required && call.get(&p.name).and_then(Value::as_str) == Some(quoted))
        .map(|p| p.name.clone())
}

/// Gate B on one step-two answer. `Ok`: the text to grade and the event if it was replaced.
/// `Err`: broken (not an object, unknown action, refused by the crate with no parameter to name).
#[allow(clippy::result_unit_err)]
pub fn span_gate(
    text: &str,
    module: &str,
    request: &str,
    tools: &ToolList,
) -> Result<(String, Option<String>), ()> {
    let obj = extract_object(text).ok_or(())?;
    let map = obj.as_object().ok_or(())?;
    if map.contains_key("ask") {
        return Ok((text.to_string(), None));
    }
    let tool = map
        .get("action")
        .and_then(Value::as_str)
        .and_then(|a| tools.iter().find(|t| t.module == module && t.action == a))
        .ok_or(())?;
    let ask = |p: String| (json!({ "ask": p }).to_string(), Some(format!("ask:{p}")));
    if understand(module, map, tools).is_none() {
        return offending(tool, map).map(ask).ok_or(());
    }
    Ok(ungrounded(tool, map, request).map_or_else(|| (text.to_string(), None), ask))
}

// ---------------------------------------------------------------------------------------------
// The strategy

/// The module lines of a step-one text in reversed order, `none` and the rest where they are.
pub fn reverse_modules(text: &str, names: &[String]) -> String {
    let is_module = |l: &str| {
        l.split_once(':')
            .is_some_and(|(n, _)| names.iter().any(|m| m == n && m != "none"))
    };
    let mut lines: Vec<&str> = text.lines().collect();
    let mut at: Vec<usize> = (0..lines.len()).filter(|&i| is_module(lines[i])).collect();
    let picked: Vec<&str> = at.iter().rev().map(|&i| lines[i]).collect();
    for (i, l) in at.drain(..).zip(picked) {
        lines[i] = l;
    }
    lines.join("\n")
}

struct Ctx<'a> {
    agent: ureq::Agent,
    config: &'a RunConfig,
    prompts: &'a Prompts,
    tools: &'a ToolList,
    opts: &'a Options,
    names: Vec<String>,
}

impl Ctx<'_> {
    fn schema_on(&self, name: &str, schema: Value) -> Option<(String, Value)> {
        self.config.constrain.then(|| (name.to_string(), schema))
    }

    /// Step one; `without` leaves a module out of the answers (the fallback).
    fn step_one(&self, case: &Case, without: Option<&str>) -> (StepRecord, Vec<(String, f64)>) {
        let mut schema = toolgen::modules_schema(self.tools);
        let names = schema["properties"]["module"]["enum"]
            .as_array_mut()
            .expect("enum");
        names.retain(|n| Some(n.as_str().unwrap_or("")) != without);
        if self.opts.reverse {
            let n = names.len() - 1;
            names[..n].reverse();
        }
        let mut system = step1_prompt(self.prompts, self.tools);
        if self.opts.reverse {
            system = reverse_modules(&system, &self.names);
        }
        let (record, reply) = ask_raw(
            &self.agent,
            self.config,
            &format!("{} step one", case.id),
            &Step {
                name: "step1".into(),
                system,
                user: &case.request,
                schema: self.schema_on("module", schema),
                top_logprobs: Some(TOP_LOGPROBS),
                retry: false,
            },
        );
        (record, module_alts(&reply, &self.names))
    }

    fn step_two(&self, case: &Case, module: &str, escape: bool, retry: bool) -> StepRecord {
        let mut system = step2_prompt(self.prompts, self.tools, module);
        let mut schema = toolgen::module_schema(self.tools, module);
        if escape {
            system = format!("{}\n{ESCAPE_LINE}", system.trim_end());
            schema["oneOf"].as_array_mut().expect("oneOf").push(json!({
                "type": "object",
                "properties": { "no_action": { "const": true } },
                "required": ["no_action"],
                "additionalProperties": false,
            }));
        }
        ask_raw(
            &self.agent,
            self.config,
            &format!("{} step two", case.id),
            &Step {
                name: format!("step2-{module}"),
                system,
                user: &case.request,
                schema: self.schema_on(module, schema),
                top_logprobs: None,
                retry,
            },
        )
        .0
    }

    /// Step two with gate B: the record, the text to grade (`None`: the model took the escape) and
    /// the events.
    fn step_two_gated(
        &self,
        case: &Case,
        module: &str,
        escape: bool,
    ) -> (StepRecord, Option<String>, Vec<String>) {
        let mut events = Vec::new();
        let mut record = self.step_two(case, module, escape, false);
        if escape && extract_object(&record.answer).is_some_and(|o| o.get("no_action").is_some()) {
            return (record, None, events);
        }
        if !self.opts.gates.span {
            let text = record.answer.clone();
            return (record, Some(text), events);
        }
        let check = |text: &str| span_gate(text, module, &case.request, self.tools);
        let mut checked = check(&record.answer);
        if checked.is_err() {
            events.push("retry".into());
            record = self.step_two(case, module, escape, true);
            checked = check(&record.answer);
        }
        let (text, event) = checked.unwrap_or_else(|()| (record.answer.clone(), None));
        events.extend(event);
        (record, Some(text), events)
    }
}

fn say_module(module: &str) -> String {
    json!({ "module": module }).to_string()
}

/// Run every case like `two_step` does, with the gates and options of `opts`. Records carry the
/// raw answers; `verdict` is the verdict after the gates; `gate` says what they saw and did.
pub fn run_gated(
    config: &RunConfig,
    prompts: &Prompts,
    cases: &[Case],
    tools: &ToolList,
    opts: &Options,
) -> Vec<Record> {
    let ctx = Ctx {
        agent: ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(config.timeout_secs)))
            .build()
            .into(),
        config,
        prompts,
        tools,
        opts,
        names: module_names(tools)
            .into_iter()
            .chain(["none".into()])
            .collect(),
    };
    let ordered: Vec<&Case> = if config.keep_order {
        cases.iter().collect()
    } else {
        order_cases(cases)
    };
    ordered
        .into_iter()
        .filter(|c| !(opts.oracle && c.kind == CaseKind::NoAction))
        .map(|case| {
            let mut info = GateInfo::default();
            let (step1, graded1) = if opts.oracle {
                let mut s = StepRecord::empty();
                s.answer = say_module(case.module());
                let text = s.answer.clone();
                (s, text)
            } else {
                let (s, alts) = ctx.step_one(case, None);
                info.alts = alts;
                let text = s.answer.clone();
                (s, text)
            };
            let (mut graded1, mut step2, mut graded2) = (graded1, None, None);
            if let Some(StepOne::Module(module)) =
                parse_step_one(&graded1, tools).filter(|_| !opts.reverse)
            {
                if let Some(why) = decline_reason(&opts.gates, &info.alts) {
                    info.events.push(format!("decline:{why}"));
                    graded1 = say_module("none");
                } else {
                    let (mut record, mut text, events) =
                        ctx.step_two_gated(case, &module, opts.gates.fallback);
                    info.events.extend(events);
                    if text.is_none() {
                        // The escape: the second best module, once, without an escape of its own.
                        let (s1b, _) = ctx.step_one(case, Some(&module));
                        match parse_step_one(&s1b.answer, tools) {
                            Some(StepOne::Module(second)) => {
                                info.events.push(format!("fallback:{second}"));
                                (record, text, _) = ctx.step_two_gated(case, &second, false);
                                graded1 = say_module(&second);
                            }
                            _ => graded1 = say_module("none"),
                        }
                    }
                    step2 = Some(record);
                    graded2 = text;
                }
            }
            let verdict = grade(case, tools, &graded1, graded2.as_deref());
            Record {
                id: case.id.clone(),
                module: case.module().to_string(),
                kind: case.kind.name().to_string(),
                verdict,
                step1,
                step2,
                gate: Some(info),
            }
        })
        .collect()
}
