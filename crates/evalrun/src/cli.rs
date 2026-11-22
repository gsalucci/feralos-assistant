//! Command line of the `evalrun` binary.
//!
//! ```text
//! evalrun run --endpoint <address> --model <name> --cases <file> --strategy <name>
//!             --constrain <on|off> --out <file> [--data-dir <dir>] [--timeout <seconds>]
//! evalrun report <run-file> [<run-file> <run-file>]
//! evalrun compare --a <run1> <run2> <run3> --b <run1> <run2> <run3>
//! ```
//!
//! `--data-dir` (default `data`) holds `tools.json`, `prompts/step1.txt`, `prompts/step2.txt`,
//! `cases/test.jsonl`, `cases/test.sha256` and `cases/test-runs.log`. `run` decides by content
//! (see `freeze`): a frozen run appends `date<TAB>model<TAB>strategy<TAB>hash` to the log, a
//! refused one prints `error: refused: ...` and sends no request.

use std::io::Write;

/// Exit status 0 on success; an `Err` is printed by `main` as `error: <message>` with status 2
/// and nothing else on standard output.
pub fn run_cli(_args: &[String], _out: &mut dyn Write) -> Result<(), String> {
    todo!("parse arguments and dispatch")
}
