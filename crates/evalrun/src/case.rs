//! One line of `dev.jsonl` / `test.jsonl`.

use std::collections::BTreeMap;

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseKind {
    /// The right answer is an action.
    Act,
    /// JSON `"none"`: no action fits, the right answer is a decline.
    NoAction,
    /// A required argument is missing: the right answer is an ask.
    Ambiguous,
}

impl CaseKind {
    /// The word of the case file and of the run record.
    pub fn name(self) -> &'static str {
        match self {
            CaseKind::Act => "act",
            CaseKind::NoAction => "none",
            CaseKind::Ambiguous => "ambiguous",
        }
    }
}

/// How one argument of an expected action is matched.
#[derive(Debug, Clone, PartialEq)]
pub enum Matcher {
    /// `{"exact": v}`
    Exact(Value),
    /// `{"any_of": [v, ...]}`, at least one value.
    AnyOf(Vec<Value>),
    /// `{"free": true}`: present and non-empty.
    Free,
    /// `{"set": [v, ...]}`: a list whose order does not matter.
    Set(Vec<Value>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    /// `{"module": m, "action": {"action": a, <param>: <matcher>, ...}}`
    Act {
        module: String,
        action: String,
        args: BTreeMap<String, Matcher>,
    },
    /// `{"module": m, "ask": [<parameter name>, ...]}`, at least one name.
    Ask { module: String, ask: Vec<String> },
    /// `{"ask_module": [m, ...]}`: the request does not say which of these modules it means, so
    /// the right answer asks. At least two distinct names, kept sorted: the order is not significant.
    AskModule { modules: Vec<String> },
    /// `{"decline": true}`
    Decline,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// Unique within its own file only.
    pub id: String,
    /// The stored label; `testset::compute_families` is the truth.
    pub family: String,
    pub request: String,
    pub kind: CaseKind,
    pub expect: Vec<Expect>,
}

impl Case {
    /// The sort key of the case: the module of its first `expect` entry, `none` for a decline.
    pub fn module(&self) -> &str {
        match self.expect.first() {
            Some(Expect::Act { module, .. } | Expect::Ask { module, .. }) => module,
            // The first of the sorted set, so a per-module count has a module to put the case under.
            Some(Expect::AskModule { modules }) => &modules[0],
            _ => "none",
        }
    }
}

/// Parse a matcher object: exactly one key, `exact`, `any_of`, `free` (value `true`) or `set`.
pub fn parse_matcher(value: &Value) -> Result<Matcher, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| format!("matcher {value} is not an object"))?;
    let mut entries = obj.iter();
    let (Some((key, v)), None) = (entries.next(), entries.next()) else {
        return Err(format!("matcher {value} must have exactly one key"));
    };
    let list = |what: &str| -> Result<Vec<Value>, String> {
        match v.as_array() {
            Some(a) if !a.is_empty() => Ok(a.clone()),
            _ => Err(format!("`{what}` needs a non-empty list, got {v}")),
        }
    };
    match key.as_str() {
        "exact" => Ok(Matcher::Exact(v.clone())),
        "any_of" => list("any_of").map(Matcher::AnyOf),
        "set" => list("set").map(Matcher::Set),
        "free" if *v == json!(true) => Ok(Matcher::Free),
        "free" => Err(format!("`free` must be true, got {v}")),
        other => Err(format!("unknown matcher `{other}`")),
    }
}

fn string_field<'a>(obj: &'a serde_json::Map<String, Value>, key: &str) -> Result<&'a str, String> {
    match obj.get(key).and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Ok(s),
        _ => Err(format!("`{key}` must be a non-empty string")),
    }
}

fn parse_expect(kind: CaseKind, entry: &Value) -> Result<Expect, String> {
    let obj = entry
        .as_object()
        .ok_or_else(|| format!("expect entry {entry} is not an object"))?;
    match kind {
        CaseKind::NoAction => unreachable!("a `none` case is parsed apart"),
        CaseKind::Act => {
            let module = string_field(obj, "module")?.to_string();
            let action = obj
                .get("action")
                .and_then(Value::as_object)
                .ok_or("an `act` entry needs an `action` object")?;
            // a case written before ursine renamed an action names it by the older name: the file
            // stays as it is and the name is read as the current one
            let name = toolgen::canonical(string_field(action, "action")?).to_string();
            let mut args = BTreeMap::new();
            for (k, v) in action.iter().filter(|(k, _)| *k != "action") {
                args.insert(
                    k.clone(),
                    parse_matcher(v).map_err(|e| format!("{k}: {e}"))?,
                );
            }
            Ok(Expect::Act {
                module,
                action: name,
                args,
            })
        }
        CaseKind::Ambiguous if obj.contains_key("ask_module") => {
            let names = obj
                .get("ask_module")
                .and_then(Value::as_array)
                .ok_or("`ask_module` must be a list of module names")?;
            let mut modules = names
                .iter()
                .map(|n| match n.as_str() {
                    Some(s) if !s.is_empty() => Ok(s.to_string()),
                    _ => Err(format!("ask_module name {n} is not a non-empty string")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            modules.sort();
            modules.dedup();
            if modules.len() < 2 || modules.len() != names.len() {
                return Err("`ask_module` needs at least two distinct module names".into());
            }
            Ok(Expect::AskModule { modules })
        }
        CaseKind::Ambiguous => {
            let module = string_field(obj, "module")?.to_string();
            let names = obj
                .get("ask")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty())
                .ok_or("an `ambiguous` entry needs a non-empty `ask` list")?;
            let ask = names
                .iter()
                .map(|n| match n.as_str() {
                    Some(s) if !s.is_empty() => Ok(s.to_string()),
                    _ => Err(format!("ask name {n} is not a non-empty string")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Expect::Ask { module, ask })
        }
    }
}

/// Parse one JSON line. Errors name what is wrong: unknown `kind`, empty `request`, an `expect`
/// that does not fit the `kind` (`none` is exactly `[{"decline":true}]`, `act` has only action
/// entries, `ambiguous` has only ask entries, each carrying a `module`, or `ask_module` entries), a malformed matcher.
/// Unknown extra keys on the line are ignored.
pub fn parse_case(line: &str) -> Result<Case, String> {
    let v: Value = assistant::catalog::read_data(line).map_err(|e| format!("not JSON: {e}"))?;
    let obj = v.as_object().ok_or("a case is a JSON object")?;
    let id = string_field(obj, "id")?.to_string();
    let family = obj
        .get("family")
        .and_then(Value::as_str)
        .ok_or("`family` must be a string")?
        .to_string();
    let request = string_field(obj, "request")?.to_string();
    let kind = match obj.get("kind").and_then(Value::as_str) {
        Some("act") => CaseKind::Act,
        Some("none") => CaseKind::NoAction,
        Some("ambiguous") => CaseKind::Ambiguous,
        other => return Err(format!("unknown kind {other:?}")),
    };
    let entries = obj
        .get("expect")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("`expect` must be a non-empty list")?;
    let expect = if kind == CaseKind::NoAction {
        if *entries != [json!({ "decline": true })] {
            return Err("a `none` case expects exactly [{\"decline\":true}]".into());
        }
        vec![Expect::Decline]
    } else {
        entries
            .iter()
            .map(|e| parse_expect(kind, e))
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(Case {
        id,
        family,
        request,
        kind,
        expect,
    })
}

/// Parse a whole file (one case per non-empty line). The error names the line number.
pub fn parse_cases(text: &str) -> Result<Vec<Case>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| parse_case(l).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect()
}
