//! The runner: prompts, requests, records and run files.

use serde::{Deserialize, Serialize};
use toolgen::ToolList;

use crate::case::Case;
use crate::grade::Verdict;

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
    pub prompt_tokens: u64,
    pub answer_tokens: u64,
    pub prompt_seconds: f64,
    pub generation_seconds: f64,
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
}

/// The settings that must be equal for runs to be compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub model: String,
    pub strategy: String,
    pub constrain: bool,
    pub cases_sha256: String,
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
    pub fn read(_path: &std::path::Path) -> Result<Run, String> {
        todo!("read a run file")
    }

    pub fn write(&self, _path: &std::path::Path) -> Result<(), String> {
        todo!("write a run file")
    }
}

/// Run order: sorted by module (the sort key of [`Record::module`]), then id.
pub fn order_cases(_cases: &[Case]) -> Vec<&Case> {
    todo!("sort the cases")
}

/// Send every case in run order: step one, then step two only when step one named a module.
/// Request body: `model`, `messages` (system: the step prompt, user: the request), `temperature`
/// 0, `seed` [`SEED`], `max_tokens` [`MAX_ANSWER_TOKENS`], and with `constrain` a
/// `response_format` of type `json_schema` carrying `toolgen::modules_schema` (step one) or
/// `toolgen::module_schema` (step two). A timeout or a server error is an `invalid` record.
pub fn run_cases(
    _config: &RunConfig,
    _prompts: &Prompts,
    _cases: &[Case],
    _tools: &ToolList,
) -> Vec<Record> {
    todo!("run the cases")
}
