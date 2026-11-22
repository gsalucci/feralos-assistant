//! `evalrun report` and `evalrun compare`.

use std::collections::BTreeMap;

use crate::grade::Verdict;
use crate::run::Run;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub low: f64,
    pub high: f64,
}

/// Wilson 95% interval of `count` out of `n`.
pub fn wilson(_count: usize, _n: usize) -> Interval {
    todo!("Wilson interval")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub n: usize,
    /// The mean of the per-run accuracies times `n`, rounded.
    pub count: usize,
    /// The mean of the per-run accuracies.
    pub accuracy: f64,
    /// `wilson(count, n)`: never from one run, never from the pooled verdicts.
    pub interval: Interval,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub runs: usize,
    pub overall: Group,
    /// Keys `act`, `none`, `ambiguous`.
    pub per_kind: BTreeMap<String, Group>,
    pub per_module: BTreeMap<String, Group>,
    /// Summed over the runs.
    pub verdicts: BTreeMap<Verdict, usize>,
}

/// One file gives that run's figures; three files give the table figure. Any other number of
/// files, or files whose case lists differ, is an error and no figures.
pub fn report(_runs: &[Run]) -> Result<Report, String> {
    todo!("build the report")
}

pub fn format_report(_report: &Report) -> String {
    todo!("print the report")
}

/// `Pass` when at least 2 of the verdicts are `Pass`, otherwise the most frequent failing verdict;
/// a tie goes to the verdict that comes first in the precedence order.
pub fn majority(_verdicts: &[Verdict]) -> Verdict {
    todo!("majority verdict")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub a_pass_b_fail: usize,
    pub b_pass_a_fail: usize,
    pub both_pass: usize,
    pub both_fail: usize,
    /// McNemar's exact two-sided test over the discordant pairs.
    pub p_value: f64,
    /// The majority verdict of each case, in case order.
    pub a_verdicts: Vec<Verdict>,
    pub b_verdicts: Vec<Verdict>,
}

/// McNemar's exact test: twice the binomial tail of the smaller discordant count, at most 1.
pub fn mcnemar_exact(_a_pass_b_fail: usize, _b_pass_a_fail: usize) -> f64 {
    todo!("exact test")
}

/// Each side is three runs of one model. Refuses file sets of other sizes, different case lists,
/// and settings (strategy, constrain, cases hash, prompt hash) that differ anywhere.
pub fn compare(_a: &[Run], _b: &[Run]) -> Result<Comparison, String> {
    todo!("compare two models")
}
