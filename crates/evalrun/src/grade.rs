//! Parsing of model answers and the verdict of one case.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use toolgen::{Tool, ToolList};
use ursine_api::Action;

use crate::case::{Case, CaseKind, Expect};
use crate::normalize::{matches, normalize_value, param_kind, ParamKind};

/// Verdicts in precedence order (first that applies wins; `Pass` is the absence of the others).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Invalid,
    WrongKind,
    WrongModule,
    WrongAction,
    WrongArguments,
}

/// What step one's answer says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepOne {
    /// `{"module": "<one of the module names>"}`
    Module(String),
    /// `{"module": "none"}`
    Decline,
    /// `{"ask_module": ["<module>", ...]}`: at least two distinct module names of the tool list,
    /// kept sorted (the order is not significant). The request does not say which one it means.
    AskModule(Vec<String>),
}

/// The module names of the tool list, in the order it stores them.
pub fn module_names(tools: &ToolList) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for t in tools {
        if !names.contains(&t.module) {
            names.push(t.module.clone());
        }
    }
    names
}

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
/// (`serde_json`).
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
                if let Ok(v) = serde_json::from_str(&rest[start..start + len]) {
                    return Some(v);
                }
                from = start + len;
            }
            None => from = start + 1,
        }
    }
    None
}

/// Step one's answer; `None` is `invalid` (no object, wrong shape, module not in `tools`).
pub fn parse_step_one(text: &str, tools: &ToolList) -> Option<StepOne> {
    let obj = extract_object(text)?;
    if let Some(list) = obj.get("ask_module") {
        let given = list.as_array()?;
        let mut names: Vec<String> = given
            .iter()
            .map(|n| n.as_str().map(str::to_string))
            .collect::<Option<_>>()?;
        names.sort();
        names.dedup();
        let known = names.iter().all(|n| tools.iter().any(|t| t.module == *n));
        return (names.len() >= 2 && names.len() == given.len() && known)
            .then_some(StepOne::AskModule(names));
    }
    let name = obj.get("module")?.as_str()?;
    if name == "none" {
        Some(StepOne::Decline)
    } else if tools.iter().any(|t| t.module == name) {
        Some(StepOne::Module(name.to_string()))
    } else {
        None
    }
}

/// An action object as the crate wants it: keys with a null value removed (null equals absent),
/// strings of digits turned into numbers for the numeric parameters of `tool` (the normalization
/// rule). Everything else is left to the crate.
pub fn clean_action(tool: &Tool, call: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    for (key, value) in call {
        if value.is_null() {
            continue;
        }
        let kind = tool.params.iter().find(|p| p.name == *key).map(param_kind);
        let value = match kind {
            Some(ParamKind::Number) => normalize_value(ParamKind::Number, value),
            _ => value.clone(),
        };
        out.insert(key.clone(), value);
    }
    Value::Object(out)
}

/// An action after the round trip through `ursine_api::Action`: what the crate understood.
#[derive(Debug, Clone, PartialEq)]
pub struct Understood {
    pub action: String,
    /// Every field the crate serialized back (defaults filled in).
    pub args: Map<String, Value>,
    /// The same action with its optional parameters left out: the documented defaults.
    pub defaults: Map<String, Value>,
}

/// Round trip through the crate: `None` when it does not deserialize.
fn round_trip(call: &Value) -> Option<Map<String, Value>> {
    let action: Action = serde_json::from_value(call.clone()).ok()?;
    match serde_json::to_value(action).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// Ask the crate about one action object of module `module`. `None` is `invalid`: the tag is
/// unknown or belongs to another module, or the crate refuses the object.
pub fn understand(module: &str, call: &Map<String, Value>, tools: &ToolList) -> Option<Understood> {
    let tag = call.get("action")?.as_str()?;
    let tool = tools
        .iter()
        .find(|t| t.module == module && t.action == tag)?;
    let cleaned = clean_action(tool, call);
    // ursine's type takes `uid` and `name` as two optional fields; its daemon refuses both and neither
    let named = tool
        .exactly_one
        .iter()
        .filter(|n| cleaned.get(n.as_str()).is_some());
    if !tool.exactly_one.is_empty() && named.count() != 1 {
        return None;
    }
    let args = round_trip(&cleaned)?;
    if args.get("action").and_then(Value::as_str) != Some(tag) {
        return None;
    }
    let mut minimal = Map::new();
    minimal.insert("action".into(), Value::from(tag));
    for p in tool.params.iter().filter(|p| p.required) {
        if let Some(v) = cleaned.get(&p.name) {
            minimal.insert(p.name.clone(), v.clone());
        }
    }
    let defaults = round_trip(&Value::Object(minimal)).unwrap_or_default();
    Some(Understood {
        action: tag.to_string(),
        args,
        defaults,
    })
}

/// What step two's answer says, once it is known to be valid.
enum StepTwo {
    Act(Understood),
    Ask(String),
}

fn parse_step_two(text: &str, module: &str, tools: &ToolList) -> Option<StepTwo> {
    let obj = extract_object(text)?;
    let obj = obj.as_object()?;
    if obj.contains_key("action") {
        return understand(module, obj, tools).map(StepTwo::Act);
    }
    obj.get("ask")?
        .as_str()
        .map(|a| StepTwo::Ask(a.to_string()))
}

/// Do the arguments of the answer satisfy the matchers of one expected action? Parameters the
/// case does not mention must equal the default (null equals absent); a required parameter the
/// case does not mention cannot be checked against a default and is left alone.
pub(crate) fn arguments_match(
    got: &Understood,
    args: &std::collections::BTreeMap<String, crate::case::Matcher>,
    tool: &Tool,
) -> bool {
    tool.params.iter().all(|p| {
        let kind = param_kind(p);
        let given = got.args.get(&p.name).unwrap_or(&Value::Null);
        match args.get(&p.name) {
            Some(matcher) => matches(matcher, kind, given),
            None if p.required => true,
            None => {
                let default = got.defaults.get(&p.name).unwrap_or(&Value::Null);
                normalize_value(kind, given) == normalize_value(kind, default)
            }
        }
    })
}

/// The module sets a case expects as its answer (`ask_module` entries).
fn expected_sets(case: &Case) -> Vec<&Vec<String>> {
    case.expect
        .iter()
        .filter_map(|e| match e {
            Expect::AskModule { modules } => Some(modules),
            _ => None,
        })
        .collect()
}

/// The verdict of a case from the raw texts of its two steps. `step2` is `None` when step one
/// declined or was invalid (the runner asks step two only when step one named a module).
///
/// An action is valid when its object deserializes into `ursine_api::Action` and its tag belongs
/// to the module step one named (module of the tool list). Before the crate sees the object, keys
/// with a null value are removed (null equals absent) and numeric strings are turned into
/// numbers for numeric parameters (the normalization rule). The grader judges the action after
/// that round trip, so unknown keys vanish and defaults are filled in.
pub fn grade(case: &Case, tools: &ToolList, step1: &str, step2: Option<&str>) -> Verdict {
    let Some(one) = parse_step_one(step1, tools) else {
        return Verdict::Invalid;
    };
    let module = match one {
        StepOne::AskModule(set) => {
            // Asking where the case expects an action, a decline or an ask for a parameter is the
            // wrong kind of answer; asking about another set of modules has the wrong arguments.
            return match expected_sets(case) {
                sets if sets.is_empty() => Verdict::WrongKind,
                sets if sets.contains(&&set) => Verdict::Pass,
                _ => Verdict::WrongArguments,
            };
        }
        StepOne::Decline => {
            return if case.kind == CaseKind::NoAction {
                Verdict::Pass
            } else {
                Verdict::WrongKind
            };
        }
        StepOne::Module(m) => m,
    };
    let Some(two) = step2.and_then(|t| parse_step_two(t, &module, tools)) else {
        return Verdict::Invalid;
    };
    // The case wants the module ask: acting or asking for a parameter is the wrong kind.
    if !expected_sets(case).is_empty()
        && !case.expect.iter().any(|e| matches!(e, Expect::Ask { .. }))
    {
        return Verdict::WrongKind;
    }
    match (&two, case.kind) {
        (StepTwo::Act(_), CaseKind::Act) | (StepTwo::Ask(_), CaseKind::Ambiguous) => {}
        _ => return Verdict::WrongKind,
    }
    match two {
        StepTwo::Ask(name) => {
            let mut right_module = false;
            for e in &case.expect {
                if let Expect::Ask { module: m, ask } = e {
                    if *m == module {
                        right_module = true;
                        if ask.contains(&name) {
                            return Verdict::Pass;
                        }
                    }
                }
            }
            if right_module {
                Verdict::WrongArguments
            } else {
                Verdict::WrongModule
            }
        }
        StepTwo::Act(got) => {
            let acts = || {
                case.expect.iter().filter_map(|e| match e {
                    Expect::Act {
                        module: m,
                        action,
                        args,
                    } if *m == module => Some((action, args)),
                    _ => None,
                })
            };
            if acts().next().is_none() {
                return Verdict::WrongModule;
            }
            let Some(tool) = tools
                .iter()
                .find(|t| t.module == module && t.action == got.action)
            else {
                return Verdict::Invalid;
            };
            let mut right_action = false;
            for (action, args) in acts() {
                if *action == got.action {
                    right_action = true;
                    if arguments_match(&got, args, tool) {
                        return Verdict::Pass;
                    }
                }
            }
            if right_action {
                Verdict::WrongArguments
            } else {
                Verdict::WrongAction
            }
        }
    }
}
