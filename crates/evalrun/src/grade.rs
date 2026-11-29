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
/// The reading of a model answer is the product's own (`assistant::model`).
pub use assistant::model::extract_object;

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
    // an answer recorded before ursine renamed an action names it by the older name
    let tag = toolgen::canonical(call.get("action")?.as_str()?);
    let tool = tools
        .iter()
        .find(|t| t.module == module && t.action == tag)?;
    let cleaned = clean_action(tool, call);
    // a recipe is no variant of ursine's type: its own schema says whether the object is a call, and it has no defaults
    // to fill in (its slots are all there is), so the round trip is the object itself
    if tool.recipe {
        let args = toolgen::check_recipe_call(tool, cleaned.as_object()?).ok()?;
        let defaults = args.iter().filter(|(k, _)| *k == "action" || tool.params.iter().any(|p| p.required && p.name == **k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        return Some(Understood { action: tag.to_string(), args, defaults });
    }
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

/// Is the object step two's decline, `{"action": "none"}` and nothing else: no action of the
/// module serves the request?
pub fn is_decline(obj: &Map<String, Value>) -> bool {
    obj.len() == 1 && obj.get("action").and_then(Value::as_str) == Some("none")
}

fn parse_step_two(text: &str, module: &str, tools: &ToolList) -> Option<StepTwo> {
    let obj = extract_object(text)?;
    let obj = obj.as_object()?;
    let action = obj.get("action").and_then(Value::as_str);
    let Some(ask) = obj.get("ask") else {
        return understand(module, obj, tools).map(StepTwo::Act);
    };
    // The question names its action (`{"action": <name>, "ask": <parameter>}`): an action of the
    // module that has the parameter. The bare form is what the gated pipeline writes itself for a
    // null value; the answer schema no longer lets a model write it.
    let name = ask.as_str()?;
    let known = |a: &str| {
        tools
            .iter()
            .any(|t| t.module == module && t.action == a && t.params.iter().any(|p| p.name == name))
    };
    action
        .is_none_or(known)
        .then(|| StepTwo::Ask(name.to_string()))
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
    // A decline in step two declines the request, as step one's does: right only when no action
    // fits, otherwise the wrong kind of answer (in the product a choice, never a call).
    let declines = |t| extract_object(t).is_some_and(|v| v.as_object().is_some_and(is_decline));
    if step2.is_some_and(declines) {
        return if case.kind == CaseKind::NoAction {
            Verdict::Pass
        } else {
            Verdict::WrongKind
        };
    }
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
