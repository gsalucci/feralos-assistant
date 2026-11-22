//! Parsing of model answers and the verdict of one case.

use serde::{Deserialize, Serialize};
use toolgen::ToolList;

use crate::case::Case;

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
}

/// Strip a leading reasoning block (`<think>...</think>`) and a markdown code fence, then take
/// the first complete JSON object in the text; text around it is ignored. `None` when there is
/// none. A trailing comma inside the object makes it invalid JSON: not an object.
pub fn extract_object(_text: &str) -> Option<serde_json::Value> {
    todo!("find the first complete JSON object")
}

/// Step one's answer; `None` is `invalid` (no object, wrong shape, module not in `tools`).
pub fn parse_step_one(_text: &str, _tools: &ToolList) -> Option<StepOne> {
    todo!("parse step one")
}

/// The verdict of a case from the raw texts of its two steps. `step2` is `None` when step one
/// declined or was invalid (the runner asks step two only when step one named a module).
///
/// An action is valid when its object deserializes into `ursine_api::Action` and its tag belongs
/// to the module step one named (module of the tool list). Before the crate sees the object, keys
/// with a null value are removed (null equals absent) and numeric strings are turned into
/// numbers for numeric parameters (the normalization rule). The grader judges the action after
/// that round trip, so unknown keys vanish and defaults are filled in.
pub fn grade(_case: &Case, _tools: &ToolList, _step1: &str, _step2: Option<&str>) -> Verdict {
    todo!("grade one case")
}
