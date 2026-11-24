//! `evalrun`: the grader, the runner, the report and the test-set checks.
//!
//! Contract: docs/designs/stage-0-1-baseline.md, parts 2 and 3. The acceptance tests in `tests/`
//! pin what each function does.

pub use assistant::router;
pub mod case;
pub mod cli;
pub mod dialogue;
pub mod dialoguecmd;
pub mod encoder;
pub mod encoderreport;
pub mod freeze;
pub mod gated;
pub mod gatereport;
pub mod grade;
pub mod injection;
pub mod normalize;
pub mod report;
pub mod run;
pub mod table;
pub mod testset;
pub mod traindiag;
pub mod trainset;
pub mod validate;
