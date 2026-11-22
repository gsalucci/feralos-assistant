//! `evalrun report` and `evalrun compare`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::grade::Verdict;
use crate::run::{Record, Run};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub low: f64,
    pub high: f64,
}

/// Wilson 95% interval of `count` out of `n`.
pub fn wilson(count: usize, n: usize) -> Interval {
    if n == 0 {
        return Interval {
            low: 0.0,
            high: 1.0,
        };
    }
    let z = 1.96_f64;
    let n = n as f64;
    let p = count as f64 / n;
    let d = 1.0 + z * z / n;
    let centre = (p + z * z / (2.0 * n)) / d;
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / d;
    Interval {
        low: centre - half,
        high: centre + half,
    }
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

/// Speed figures. Each is the median over one run's calls (or cases), and over three runs the
/// median of the three per-run values. `None` when no call or case gave a figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timings {
    /// Prompt tokens processed per second of prompt processing (cached tokens do not count).
    pub prompt_tokens_per_second: Option<f64>,
    pub generation_tokens_per_second: Option<f64>,
    /// Both steps of a case added up.
    pub seconds_per_case: Option<f64>,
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
    /// Cases whose verdict differed between the runs (0 for one run).
    pub flips: usize,
    pub timings: Timings,
}

/// The first cases of a run only warm the server's prompt cache; they are left out of the timings.
pub const WARM_UP_CASES: usize = 5;

/// Median of a list; the mean of the two middle values for an even length.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => None,
        n if n % 2 == 1 => Some(v[n / 2]),
        n => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

/// The three figures of one run. A run of `WARM_UP_CASES` cases or fewer keeps all of them.
pub fn run_timings(run: &Run) -> Timings {
    let skip = if run.records.len() > WARM_UP_CASES {
        WARM_UP_CASES
    } else {
        0
    };
    let (mut prompt, mut generation, mut cases) = (Vec::new(), Vec::new(), Vec::new());
    for r in &run.records[skip..] {
        let steps = std::iter::once(&r.step1).chain(r.step2.as_ref());
        let mut total = 0.0;
        for s in steps {
            let processed = s.prompt_tokens.saturating_sub(s.cached_tokens);
            if processed > 0 && s.prompt_seconds > 0.0 {
                prompt.push(processed as f64 / s.prompt_seconds);
            }
            if s.answer_tokens > 0 && s.generation_seconds > 0.0 {
                generation.push(s.answer_tokens as f64 / s.generation_seconds);
            }
            total += s.prompt_seconds + s.generation_seconds;
        }
        // A request that failed reports nothing; it says nothing about speed.
        if total > 0.0 {
            cases.push(total);
        }
    }
    Timings {
        prompt_tokens_per_second: median(&prompt),
        generation_tokens_per_second: median(&generation),
        seconds_per_case: median(&cases),
    }
}

fn median_of(runs: &[Run], pick: impl Fn(Timings) -> Option<f64>) -> Option<f64> {
    let each: Vec<f64> = runs.iter().filter_map(|r| pick(run_timings(r))).collect();
    median(&each)
}

/// Same case list and same settings. The model is checked by `one_model`: it is one value per
/// side of a comparison, not per call.
fn same_runs(runs: &[&Run]) -> Result<(), String> {
    let first = runs[0];
    let ids = |r: &Run| -> Vec<(String, String, String)> {
        r.records
            .iter()
            .map(|x| (x.id.clone(), x.module.clone(), x.kind.clone()))
            .collect()
    };
    for r in &runs[1..] {
        if ids(r) != ids(first) {
            return Err("the run files do not hold the same cases in the same order".into());
        }
        let (a, b) = (&first.header, &r.header);
        let same = a.strategy == b.strategy
            && a.constrain == b.constrain
            && a.cases_sha256 == b.cases_sha256
            && a.prompt_sha256 == b.prompt_sha256;
        if !same {
            return Err(
                "the run files differ in strategy, constrain, cases hash or prompt hash".into(),
            );
        }
    }
    Ok(())
}

/// All the runs are of one model.
fn one_model(runs: &[&Run]) -> Result<(), String> {
    match runs.iter().find(|r| r.header.model != runs[0].header.model) {
        Some(r) => Err(format!(
            "the run files are of different models: {} and {}",
            runs[0].header.model, r.header.model
        )),
        None => Ok(()),
    }
}

fn group(per_run: &[usize], n: usize) -> Group {
    let mean = per_run.iter().sum::<usize>() as f64 / per_run.len() as f64;
    let count = mean.round() as usize;
    Group {
        n,
        count,
        accuracy: if n == 0 { 0.0 } else { mean / n as f64 },
        interval: wilson(count, n),
    }
}

/// `(n, passes of each run)` per key of the records.
fn tally(runs: &[Run], key: impl Fn(&Record) -> String) -> BTreeMap<String, (usize, Vec<usize>)> {
    let mut out: BTreeMap<String, (usize, Vec<usize>)> = BTreeMap::new();
    for (i, run) in runs.iter().enumerate() {
        for r in &run.records {
            let entry = out
                .entry(key(r))
                .or_insert_with(|| (0, vec![0; runs.len()]));
            if i == 0 {
                entry.0 += 1;
            }
            entry.1[i] += usize::from(r.verdict == Verdict::Pass);
        }
    }
    out
}

/// One file gives that run's figures; three files give the table figure. Any other number of
/// files, or files whose case lists differ, is an error and no figures.
pub fn report(runs: &[Run]) -> Result<Report, String> {
    if runs.len() != 1 && runs.len() != 3 {
        return Err(format!(
            "report takes one run file or three, got {}",
            runs.len()
        ));
    }
    let all = runs.iter().collect::<Vec<_>>();
    one_model(&all)?;
    same_runs(&all)?;
    let groups = |key: &dyn Fn(&Record) -> String| -> BTreeMap<String, Group> {
        tally(runs, key)
            .into_iter()
            .map(|(k, (n, per_run))| (k, group(&per_run, n)))
            .collect()
    };
    let overall = tally(runs, |_| String::new())
        .remove("")
        .map(|(n, per_run)| group(&per_run, n))
        .unwrap_or_else(|| group(&vec![0; runs.len()], 0));
    let mut verdicts = BTreeMap::new();
    for r in runs.iter().flat_map(|run| &run.records) {
        *verdicts.entry(r.verdict).or_insert(0) += 1;
    }
    let flips = (0..runs[0].records.len())
        .filter(|&i| {
            runs.iter()
                .any(|r| r.records[i].verdict != runs[0].records[i].verdict)
        })
        .count();
    Ok(Report {
        runs: runs.len(),
        overall,
        per_kind: groups(&|r| r.kind.clone()),
        per_module: groups(&|r| r.module.clone()),
        verdicts,
        flips,
        timings: Timings {
            prompt_tokens_per_second: median_of(runs, |t| t.prompt_tokens_per_second),
            generation_tokens_per_second: median_of(runs, |t| t.generation_tokens_per_second),
            seconds_per_case: median_of(runs, |t| t.seconds_per_case),
        },
    })
}

fn group_line(name: &str, g: &Group) -> String {
    format!(
        "  {name}: {:.4} ({} of {}), interval {:.4} to {:.4}\n",
        g.accuracy, g.count, g.n, g.interval.low, g.interval.high
    )
}

fn figure(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(|| "no figure".to_string(), |v| format!("{v:.2} {unit}"))
}

pub fn format_report(report: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "runs: {} ({})",
        report.runs,
        if report.runs == 3 {
            "mean accuracy, interval of the mean count"
        } else {
            "one run"
        }
    );
    s.push_str("accuracy\n");
    s.push_str(&group_line("overall", &report.overall));
    for (k, g) in &report.per_kind {
        s.push_str(&group_line(k, g));
    }
    if let Some(none) = report.per_kind.get("none") {
        let floor = none.n as f64 / report.overall.n.max(1) as f64;
        let _ = writeln!(
            s,
            "  floor (always decline): {floor:.4} ({} of {})",
            none.n, report.overall.n
        );
    }
    s.push_str("per module (for information only, small groups)\n");
    for (m, g) in &report.per_module {
        s.push_str(&group_line(m, g));
    }
    s.push_str("verdicts (summed over the runs)\n");
    for (v, n) in &report.verdicts {
        let name = serde_json::to_value(v).map_or_else(|_| format!("{v:?}"), |j| j.to_string());
        let _ = writeln!(s, "  {}: {n}", name.trim_matches('"'));
    }
    let _ = writeln!(
        s,
        "cases whose verdict differed between runs: {}",
        report.flips
    );
    s.push_str("speed (median of the per-run medians, warm-up cases left out)\n");
    let t = &report.timings;
    let _ = writeln!(
        s,
        "  prompt processing: {}\n  generation: {}\n  per case: {}",
        figure(t.prompt_tokens_per_second, "tokens per second"),
        figure(t.generation_tokens_per_second, "tokens per second"),
        figure(t.seconds_per_case, "seconds")
    );
    s
}

/// `Pass` when at least 2 of the verdicts are `Pass`, otherwise the most frequent failing verdict;
/// a tie goes to the verdict that comes first in the precedence order.
pub fn majority(verdicts: &[Verdict]) -> Verdict {
    let passes = verdicts.iter().filter(|v| **v == Verdict::Pass).count();
    if passes >= 2 {
        return Verdict::Pass;
    }
    let mut counts: BTreeMap<Verdict, usize> = BTreeMap::new();
    for v in verdicts.iter().filter(|v| **v != Verdict::Pass) {
        *counts.entry(*v).or_default() += 1;
    }
    // BTreeMap iterates in precedence order and `max_by_key` keeps the last of equal maxima, so
    // walk it backwards to keep the first.
    counts
        .into_iter()
        .rev()
        .max_by_key(|(_, n)| *n)
        .map_or(Verdict::Pass, |(v, _)| v)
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
pub fn mcnemar_exact(a_pass_b_fail: usize, b_pass_a_fail: usize) -> f64 {
    let n = a_pass_b_fail + b_pass_a_fail;
    let k = a_pass_b_fail.min(b_pass_a_fail);
    // P(X = i) of a fair coin, built up from P(X = 0); exact enough for the few hundred
    // discordant pairs of a 500 case set (the start value underflows only above 1074 pairs).
    let mut term = 0.5_f64.powi(n as i32);
    let mut tail = 0.0;
    for i in 0..=k {
        tail += term;
        term *= (n - i) as f64 / (i + 1) as f64;
    }
    (2.0 * tail).min(1.0)
}

/// Paired comparison of two single runs of the same cases (`a` is the reference, `b` the
/// variant): `a_pass_b_fail` is the cases lost by `b`, `b_pass_a_fail` the cases it gained.
/// Only passes count; the verdict lists are the runs' own verdicts.
pub fn pair(a: &Run, b: &Run) -> Result<Comparison, String> {
    same_runs(&[a, b])?;
    let (a_verdicts, b_verdicts): (Vec<Verdict>, Vec<Verdict>) = (
        a.records.iter().map(|r| r.verdict).collect(),
        b.records.iter().map(|r| r.verdict).collect(),
    );
    let count = |pa: bool, pb: bool| {
        a_verdicts
            .iter()
            .zip(&b_verdicts)
            .filter(|(x, y)| (**x == Verdict::Pass) == pa && (**y == Verdict::Pass) == pb)
            .count()
    };
    let (a_pass_b_fail, b_pass_a_fail) = (count(true, false), count(false, true));
    Ok(Comparison {
        a_pass_b_fail,
        b_pass_a_fail,
        both_pass: count(true, true),
        both_fail: count(false, false),
        p_value: mcnemar_exact(a_pass_b_fail, b_pass_a_fail),
        a_verdicts,
        b_verdicts,
    })
}

fn majority_of(runs: &[Run]) -> Vec<Verdict> {
    (0..runs[0].records.len())
        .map(|i| {
            let verdicts: Vec<Verdict> = runs.iter().map(|r| r.records[i].verdict).collect();
            majority(&verdicts)
        })
        .collect()
}

/// Each side is three runs of one model (the two sides may be different models). Refuses file
/// sets of other sizes, sides of mixed models, different case lists,
/// and settings (strategy, constrain, cases hash, prompt hash) that differ anywhere.
pub fn compare(a: &[Run], b: &[Run]) -> Result<Comparison, String> {
    if a.len() != 3 || b.len() != 3 {
        return Err(format!(
            "compare takes three run files per side, got {} and {}",
            a.len(),
            b.len()
        ));
    }
    one_model(&a.iter().collect::<Vec<_>>())?;
    one_model(&b.iter().collect::<Vec<_>>())?;
    same_runs(&a.iter().chain(b).collect::<Vec<_>>())?;
    let (a_verdicts, b_verdicts) = (majority_of(a), majority_of(b));
    let pairs = || a_verdicts.iter().zip(&b_verdicts);
    let count = |pa: bool, pb: bool| {
        pairs()
            .filter(|(x, y)| (**x == Verdict::Pass) == pa && (**y == Verdict::Pass) == pb)
            .count()
    };
    let (a_pass_b_fail, b_pass_a_fail) = (count(true, false), count(false, true));
    Ok(Comparison {
        a_pass_b_fail,
        b_pass_a_fail,
        both_pass: count(true, true),
        both_fail: count(false, false),
        p_value: mcnemar_exact(a_pass_b_fail, b_pass_a_fail),
        a_verdicts,
        b_verdicts,
    })
}

pub fn format_comparison(c: &Comparison) -> String {
    let n = c.a_verdicts.len().max(1) as f64;
    let accuracy = |wins: usize| (wins + c.both_pass) as f64 / n;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "majority verdicts over {} cases (a pass needs 2 of 3 runs)",
        c.a_verdicts.len()
    );
    let _ = writeln!(
        s,
        "  a: {:.4}\n  b: {:.4}",
        accuracy(c.a_pass_b_fail),
        accuracy(c.b_pass_a_fail)
    );
    let _ = writeln!(
        s,
        "  both pass {}, both fail {}, only a passes {}, only b passes {}",
        c.both_pass, c.both_fail, c.a_pass_b_fail, c.b_pass_a_fail
    );
    let _ = writeln!(
        s,
        "McNemar exact test: p = {:.6} ({})",
        c.p_value,
        if c.p_value < 0.05 {
            "a significant difference"
        } else {
            "no significant difference: a tie"
        }
    );
    s
}
