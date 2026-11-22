//! `toolgen`: reads the ursine checkout and writes the tool list and the answer schemas.
//!
//! Contract: see `docs/designs/stage-0-1-baseline.md`, part 1. Nothing here is implemented yet;
//! the acceptance tests in `tests/` define what each function must do.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One parameter of one action, in the field order of the `ursine_api::Action` variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    /// The Rust type as written in `action.rs`, whitespace removed, `crate::` prefix removed
    /// (`Option<String>`, `u32`, `ServiceOp`).
    #[serde(rename = "type")]
    pub ty: String,
    /// True when `ursine_api::Action` fails to deserialize without this field.
    pub required: bool,
    pub doc: String,
    /// A JSON value that deserializes for this parameter (an addition to the plan: without it an
    /// example call cannot be built from an entry for enum and struct typed parameters).
    pub example: Value,
}

/// One entry of `data/tools.json`: one action of one module.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// Wire name of `ursine_api::ModuleId` (`packages_nix`).
    pub module: String,
    /// The serde tag of the variant (`service_action`).
    pub action: String,
    /// The doc comment of the variant.
    pub description: String,
    pub params: Vec<Param>,
    /// Name of the first required parameter in `params` order; absent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifying: Option<String>,
    /// True when ursinectl's `is_destructive` is true for some argument combination.
    pub destructive: bool,
    /// True when the action changes nothing on the system.
    pub read_only: bool,
}

/// The whole tool list, in the order `data/tools.json` stores it.
pub type ToolList = Vec<Tool>;

/// Read `data/tools.json` (a JSON array of [`Tool`]).
pub fn load_tools(_path: &Path) -> Result<ToolList, String> {
    todo!("read and parse the tool list")
}

/// Read the ursine checkout at `ursine_root` (`vendor/ursine`) and build the tool list: variants
/// and fields from `ursine-api/src/action.rs`, modules from the dispatch, destructive flags read
/// as data from `ursinectl/src/cli.rs`.
pub fn generate(_ursine_root: &Path) -> Result<ToolList, String> {
    todo!("parse the ursine sources")
}

/// Write `<out>/tools.json`, `<out>/schemas/modules.json` and `<out>/schemas/<module>.json`.
pub fn write_outputs(_tools: &ToolList, _out: &Path) -> Result<(), String> {
    todo!("write the files")
}

/// An example call of the tool: the tagged JSON object (`{"action": ..., <every param>: example}`).
pub fn example_call(_tool: &Tool) -> Value {
    todo!("assemble from the params' examples")
}

/// Schema of step one's answer: `{"module": <one of the module names or "none">}`.
pub fn modules_schema(_tools: &ToolList) -> Value {
    todo!("build the schema")
}

/// Schema of step two's answer for `module`: one of its actions with its parameters, or
/// `{"ask": <one of the parameter names of the module>}`.
pub fn module_schema(_tools: &ToolList, _module: &str) -> Value {
    todo!("build the schema")
}

/// Command line of the `toolgen` binary: `toolgen --ursine <dir> --out <dir>`.
pub fn run_cli(_args: &[String]) -> Result<(), String> {
    todo!("parse arguments, generate, write")
}
