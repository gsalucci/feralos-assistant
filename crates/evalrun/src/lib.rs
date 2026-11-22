//! `evalrun`: the grader, the runner, the report and the test-set checks.
//!
//! Contract: docs/designs/stage-0-1-baseline.md, parts 2 and 3. Nothing here is implemented yet;
//! the acceptance tests in `tests/` define what each function must do.

pub mod case;
pub mod cli;
pub mod freeze;
pub mod grade;
pub mod normalize;
pub mod report;
pub mod run;
pub mod testset;
