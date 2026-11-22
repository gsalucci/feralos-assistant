//! One line of `dev.jsonl` / `test.jsonl`.

use std::collections::BTreeMap;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseKind {
    /// The right answer is an action.
    Act,
    /// JSON `"none"`: no action fits, the right answer is a decline.
    NoAction,
    /// A required argument is missing: the right answer is an ask.
    Ambiguous,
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

/// Parse a matcher object: exactly one key, `exact`, `any_of`, `free` (value `true`) or `set`.
pub fn parse_matcher(_value: &Value) -> Result<Matcher, String> {
    todo!("parse one matcher")
}

/// Parse one JSON line. Errors name what is wrong: unknown `kind`, empty `request`, an `expect`
/// that does not fit the `kind` (`none` is exactly `[{"decline":true}]`, `act` has only action
/// entries, `ambiguous` has only ask entries and each carries a `module`), a malformed matcher.
/// Unknown extra keys on the line are ignored.
pub fn parse_case(_line: &str) -> Result<Case, String> {
    todo!("parse one case line")
}

/// Parse a whole file (one case per non-empty line). The error names the line number.
pub fn parse_cases(_text: &str) -> Result<Vec<Case>, String> {
    todo!("parse a cases file")
}
