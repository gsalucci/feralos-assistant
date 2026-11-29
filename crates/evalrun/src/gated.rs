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

use crate::router;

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
    /// Step two may answer `null` for a required parameter the request does not state; code turns
    /// it into an ask.
    pub null: bool,
    /// Drop an optional argument whose parameter name the request does not mention.
    pub optional: bool,
}

impl Gates {
    /// The switched-on gates as `span+optional`, `off` when none.
    pub fn names(&self) -> String {
        let mut on: Vec<String> = Vec::new();
        on.extend(self.margin.map(|v| format!("margin={v}")));
        on.extend(self.none_gap.map(|v| format!("none={v}")));
        for (set, name) in [
            (self.span, "span"),
            (self.fallback, "fallback"),
            (self.null, "null"),
            (self.optional, "optional"),
        ] {
            if set {
                on.push(name.into());
            }
        }
        if on.is_empty() {
            "off".into()
        } else {
            on.join("+")
        }
    }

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
                "null" => g.null = true,
                "optional" => g.optional = true,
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
    /// How step one picks the module.
    pub step_one: StepOneMode,
    /// Stop after step one (the second step is composed from an oracle run afterwards).
    pub only_step_one: bool,
    /// The router also reads the first sentence of every action description (`--router-text full`).
    pub router_full: bool,
    /// Strategy `routed`: the router alone takes step one (no request; it declines when its best
    /// score is under this threshold), one step-two request follows on the module it picked.
    pub routed: Option<f64>,
    /// Strategy `routed`: when the router answers with a question about which module is meant.
    pub ask: router::AskRule,
    /// Strategy `routed` only: after the rules of code, an embedding model decides whether the
    /// request states each required flag, and an answer with an unstated flag becomes an ask.
    pub encoder: Option<crate::encoder::FlagGate>,
}

/// How step one names the module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StepOneMode {
    /// The module name, the prompt of `data/prompts/step1.txt`.
    #[default]
    Plain,
    /// The same list with a one-letter label per module; the answer is the label, one token, so
    /// the log-probabilities score every module apart.
    Labels,
    /// The keyword router picks three modules; the model chooses among them and `none` by label.
    Router,
}

impl StepOneMode {
    pub fn parse(s: &str) -> Result<StepOneMode, String> {
        match s {
            "plain" => Ok(StepOneMode::Plain),
            "labels" => Ok(StepOneMode::Labels),
            "router" => Ok(StepOneMode::Router),
            other => Err(format!(
                "--step-one takes plain, labels or router, not {other}"
            )),
        }
    }
}

/// Label of `none` in the labelled modes; modules get `A`, `B`, ... in the order shown.
pub const NONE_LABEL: &str = "Z";
/// Modules the router passes on to the model.
pub const ROUTER_TOP: usize = 3;
/// Step two's extra sentence under the `null` gate.
const NULL_LINE: &str = "Write null for a required parameter the request does not state.";
const LABEL_ANSWER: &str = "Answer with JSON only: {\"choice\": \"<letter>\"}";
const ROUTER_SYSTEM: &str = "Pick the module that handles the system administration request. The candidate modules follow the request; Z means: not a system administration task, or no candidate fits.";

/// `A`, `B`, ... for the i-th candidate.
pub fn label_of(i: usize) -> String {
    char::from(b'A' + u8::try_from(i).expect("fewer than 26 candidates")).to_string()
}

/// A null in a required parameter becomes an ask for that parameter (the first one in the action's
/// parameter order), before anything validates the action.
pub fn null_gate(text: &str, module: &str, tools: &ToolList) -> (String, Option<String>) {
    let ask = (|| {
        let obj = extract_object(text)?;
        let map = obj.as_object()?;
        let action = map.get("action")?.as_str()?;
        let tool = tools
            .iter()
            .find(|t| t.module == module && t.action == action)?;
        tool.params
            .iter()
            .find(|p| p.required && map.get(&p.name).is_some_and(Value::is_null))
            .map(|p| p.name.clone())
    })();
    match ask {
        Some(p) => (json!({ "ask": p }).to_string(), Some(format!("null:{p}"))),
        None => (text.to_string(), None),
    }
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
    choice_alts(reply, "module", names)
}

/// [`module_alts`] for the answer key `key` (`choice` under labels).
pub fn choice_alts(reply: &Value, key: &str, names: &[String]) -> Vec<(String, f64)> {
    let Some(tokens) = reply["choices"][0]["logprobs"]["content"].as_array() else {
        return Vec::new();
    };
    let text: String = tokens.iter().filter_map(|t| t["token"].as_str()).collect();
    let marker = format!("\"{key}\"");
    let Some(key) = text.find(&marker) else {
        return Vec::new();
    };
    let after = &text[key + marker.len()..];
    let Some(colon) = after.find(':') else {
        return Vec::new();
    };
    let rest = &after[colon + 1..];
    let Some(quote) = rest.find('"') else {
        return Vec::new();
    };
    let value_start = key + marker.len() + colon + 1 + quote + 1;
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
pub fn grounded_text(value: &str, request: &str, free_dirs: bool) -> bool {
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

pub fn is_enum(schema: &Value) -> bool {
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
        // a member of a group of which a call names exactly one (`uid`, `name`) counts as required
        .filter(|p| (p.required || tool.exactly_one.contains(&p.name)) && !is_enum(&p.schema))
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
    // a recipe has no ursine refusal to read: the first required slot that is missing or does not fit its schema
    if tool.recipe {
        let wrong = |p: &toolgen::Param| call.get(&p.name).filter(|v| !v.is_null()).is_none_or(|v| !toolgen::slot_accepts(p, v));
        return tool.params.iter().filter(|p| p.required).find(|p| wrong(p)).map(|p| p.name.clone());
    }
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
    if map.contains_key("ask") || crate::grade::is_decline(map) {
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
    descs: Vec<(String, String)>,
}

impl Ctx<'_> {
    fn schema_on(&self, name: &str, schema: Value) -> Option<(String, Value)> {
        self.config.constrain.then(|| (name.to_string(), schema))
    }

    /// Step one; `without` leaves a module out of the answers (the fallback).
    fn step_one(&self, case: &Case, without: Option<&str>) -> (StepRecord, Vec<(String, f64)>) {
        if self.opts.step_one != StepOneMode::Plain {
            return self.step_one_labeled(case, without);
        }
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

    /// Step one by labels: the modules shown (all of them, or the router's best three), in the
    /// order shown or reversed, each with a letter; `none` is `Z`. The answer is the letter, mapped
    /// back to the module name in the record, and so are the alternatives.
    fn step_one_labeled(
        &self,
        case: &Case,
        without: Option<&str>,
    ) -> (StepRecord, Vec<(String, f64)>) {
        let router = self.opts.step_one == StepOneMode::Router;
        let mut shown: Vec<String> = if router {
            router::rank(
                self.tools,
                &self.descs,
                &case.request,
                if self.opts.router_full {
                    router::Text::Full
                } else {
                    router::Text::Names
                },
            )
            .into_iter()
            .filter(|(m, _)| Some(m.as_str()) != without)
            .take(ROUTER_TOP)
            .map(|(m, _)| m)
            .collect()
        } else {
            let mut all = module_names(self.tools);
            all.retain(|m| Some(m.as_str()) != without);
            all
        };
        if self.opts.reverse {
            shown.reverse();
        }
        let mut labelled: Vec<(String, String)> = shown
            .into_iter()
            .enumerate()
            .map(|(i, m)| (label_of(i), m))
            .collect();
        labelled.push((NONE_LABEL.into(), "none".into()));
        let desc = |m: &str| {
            self.descs
                .iter()
                .find(|d| d.0 == m)
                .map_or("", |d| d.1.as_str())
        };
        let lines: Vec<String> = labelled
            .iter()
            .map(|(l, m)| format!("{l} {m}: {}", desc(m)))
            .collect();
        let (system, user) = if router {
            (
                format!("{ROUTER_SYSTEM}\n{LABEL_ANSWER}"),
                format!("Request: {}\nModules:\n{}", case.request, lines.join("\n")),
            )
        } else {
            let head = self.prompts.step1.lines().next().unwrap_or("");
            (
                format!("{head}\n{}\n{LABEL_ANSWER}", lines.join("\n")),
                case.request.clone(),
            )
        };
        let letters: Vec<String> = labelled.iter().map(|l| l.0.clone()).collect();
        let schema = json!({
            "type": "object",
            "properties": { "choice": { "enum": letters } },
            "required": ["choice"],
            "additionalProperties": false,
        });
        let (mut record, reply) = ask_raw(
            &self.agent,
            self.config,
            &format!("{} step one", case.id),
            &Step {
                name: "step1".into(),
                system,
                user: &user,
                schema: self.schema_on("choice", schema),
                top_logprobs: Some(TOP_LOGPROBS),
                retry: false,
            },
        );
        let module_of = |l: &str| {
            labelled
                .iter()
                .find(|(x, _)| x == l)
                .map(|(_, m)| m.clone())
        };
        let chosen = extract_object(&record.answer)
            .and_then(|o| o.get("choice")?.as_str().map(String::from))
            .and_then(|l| module_of(&l));
        if let Some(m) = chosen {
            record.answer = say_module(&m);
        }
        let alts = choice_alts(&reply, "choice", &letters)
            .into_iter()
            .filter_map(|(l, p)| module_of(&l).map(|m| (m, p)))
            .collect();
        (record, alts)
    }

    fn step_two(&self, case: &Case, module: &str, escape: bool, retry: bool) -> StepRecord {
        let mut system = step2_prompt(self.prompts, self.tools, module);
        if self.opts.gates.null {
            system = format!("{}\n{NULL_LINE}", system.trim_end());
        }
        let mut schema = if self.opts.gates.null {
            toolgen::module_schema_nullable(self.tools, module)
        } else {
            toolgen::module_schema(self.tools, module)
        };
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

    /// Strategy `routed` for one case: the router picks the module or declines (no request at
    /// all), then one step-two request, then the optional-argument rule and the span check as the
    /// gates say. The span check never retries: one model call per request. The step-one record
    /// is empty but names the router's choice, so no tool counts it as a failed request.
    fn routed(&self, case: &Case, threshold: f64) -> Record {
        let ranked = router::rank(
            self.tools,
            &self.descs,
            &case.request,
            if self.opts.router_full {
                router::Text::Full
            } else {
                router::Text::Names
            },
        );
        let route = router::decide(&ranked, &case.request, threshold, self.opts.ask);
        let mut step1 = StepRecord::empty();
        let (module, score, picked) = match &route {
            router::Route::AskModule(modules) => {
                step1.answer = json!({ "ask_module": modules }).to_string();
                (
                    String::new(),
                    ranked[0].1,
                    format!("ask:{}", modules.join("+")),
                )
            }
            router::Route::Decline(score) => {
                step1.answer = say_module("none");
                (String::new(), *score, "none".to_string())
            }
            router::Route::Module(module, score) => {
                step1.answer = say_module(module);
                (module.clone(), *score, module.clone())
            }
        };
        let declined = !matches!(route, router::Route::Module(..));
        let mut info = GateInfo {
            events: vec![format!("router:{picked}:{score:.2}")],
            ..GateInfo::default()
        };
        let (mut step2, mut graded2) = (None, None);
        if !declined {
            let record = self.step_two(case, &module, false, false);
            let (mut text, events) = pre_gates(
                &record.answer,
                &module,
                &case.request,
                self.tools,
                &self.opts.gates,
            );
            info.events.extend(events);
            if self.opts.gates.span {
                if let Ok((checked, event)) = span_gate(&text, &module, &case.request, self.tools) {
                    text = checked;
                    info.events.extend(event);
                }
            }
            if let Some(gate) = &self.opts.encoder {
                match encoder_ask(gate, &text, &module, &case.request, self.tools) {
                    Ok(Some(param)) => {
                        text = json!({ "ask": param }).to_string();
                        info.events.push(format!("ask-encoder:{param}"));
                    }
                    Ok(None) => {}
                    Err(e) => info.events.push(format!("encoder-error:{e}")),
                }
            }
            step2 = Some(record);
            graded2 = Some(text);
        }
        let verdict = grade(case, self.tools, &step1.answer, graded2.as_deref());
        Record {
            id: case.id.clone(),
            module: case.module().to_string(),
            kind: case.kind.name().to_string(),
            verdict,
            step1,
            step2,
            gate: Some(info),
        }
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
        let nulled = |text: &str, events: &mut Vec<String>| {
            let (text, more) = pre_gates(text, module, &case.request, self.tools, &self.opts.gates);
            events.extend(more);
            text
        };
        if !self.opts.gates.span {
            let text = nulled(&record.answer, &mut events);
            return (record, Some(text), events);
        }
        let check = |text: &str| span_gate(text, module, &case.request, self.tools);
        let first = nulled(&record.answer, &mut events);
        let mut checked = check(&first);
        if checked.is_err() {
            events.push("retry".into());
            record = self.step_two(case, module, escape, true);
            let again = nulled(&record.answer, &mut events);
            checked = check(&again);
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
        descs: router::descriptions(&prompts.step1, tools),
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
            if let Some(threshold) = opts.routed {
                return ctx.routed(case, threshold);
            }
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
                parse_step_one(&graded1, tools).filter(|_| !(opts.reverse || opts.only_step_one))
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

// ---------------------------------------------------------------------------------------------
// Gate: optional arguments the request does not support

fn stems(s: &str) -> Vec<String> {
    crate::router::terms(s)
}

/// Is the name of a parameter (`dry_run`) mentioned in the request: some piece of it of three
/// letters or more equals or begins a request word, or the other way round?
fn name_mentioned(param: &str, request: &str) -> bool {
    let request = stems(request);
    stems(param)
        .iter()
        .any(|p| p.len() >= 3 && request.iter().any(|w| related(p, w)))
}

/// Drop the optional arguments whose parameter name the request does not mention (an absent
/// optional argument is the documented default, which the grader expects unless the case names the
/// argument, and a case names an argument the request speaks of).
pub fn drop_optional(
    text: &str,
    module: &str,
    request: &str,
    tools: &ToolList,
) -> (String, Option<String>) {
    let unchanged = || (text.to_string(), None);
    let Some(obj) = extract_object(text) else {
        return unchanged();
    };
    let Some(map) = obj.as_object() else {
        return unchanged();
    };
    let Some(tool) = map
        .get("action")
        .and_then(Value::as_str)
        .and_then(|a| tools.iter().find(|t| t.module == module && t.action == a))
    else {
        return unchanged();
    };
    let dropped: Vec<&str> = tool
        .params
        .iter()
        .filter(|p| !p.required && !tool.exactly_one.contains(&p.name))
        .filter(|p| map.get(&p.name).is_some_and(|v| !v.is_null()))
        .filter(|p| !name_mentioned(&p.name, request))
        .map(|p| p.name.as_str())
        .collect();
    if dropped.is_empty() {
        return unchanged();
    }
    let kept: Map<String, Value> = map
        .iter()
        .filter(|(k, _)| !dropped.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    (
        Value::Object(kept).to_string(),
        Some(format!("drop:{}", dropped.join("+"))),
    )
}

/// The code steps before the span check: a null in a required parameter becomes an ask, then the
/// optional-argument rule. Events say what changed.
pub fn pre_gates(
    text: &str,
    module: &str,
    request: &str,
    tools: &ToolList,
    gates: &Gates,
) -> (String, Vec<String>) {
    let mut events = Vec::new();
    let mut text = text.to_string();
    if gates.null {
        let (t, e) = null_gate(&text, module, tools);
        (text, events) = (t, events.into_iter().chain(e).collect());
    }
    if gates.optional {
        let (t, e) = drop_optional(&text, module, request, tools);
        text = t;
        events.extend(e);
    }
    (text, events)
}

/// The parameter the encoder says the request leaves unstated, for a step-two answer that is an
/// action of `module` (an ask or a broken answer has nothing to check).
fn encoder_ask(
    gate: &crate::encoder::FlagGate,
    text: &str,
    module: &str,
    request: &str,
    tools: &ToolList,
) -> Result<Option<String>, String> {
    let Some(map) = extract_object(text).and_then(|o| o.as_object().cloned()) else {
        return Ok(None);
    };
    let tool = map
        .get("action")
        .and_then(Value::as_str)
        .and_then(|a| tools.iter().find(|t| t.module == module && t.action == a));
    tool.map_or(Ok(None), |t| gate.unstated(t, request))
}
