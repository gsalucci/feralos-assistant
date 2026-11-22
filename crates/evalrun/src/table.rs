//! `evalrun table`: the baseline table and the decision rule.
//!
//! Input: row files written by `bench/row.sh` (one per model and constraint setting, each naming
//! its three run files) and optionally the reference speed file of `bench/reference.sh`.
//! Contract: docs/designs/stage-0-1-baseline.md, "4. bench/" and "Decision rule".

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;
use toolgen::ToolList;

use crate::grade::{parse_step_one, StepOne};
use crate::report::{compare, median, report, Report};
use crate::run::Run;

/// The memory limit of the target machine, in MiB: the figure `docker run --memory 1500m` uses.
pub const LIMIT_MIB: f64 = 1500.0;
/// Coarse filters of the decision rule (the reference processor is faster than the target).
pub const MIN_GENERATION_TOKENS_PER_SECOND: f64 = 5.0;
pub const MAX_SECONDS_PER_CASE: f64 = 20.0;
/// Paired difference below this p-value is significant.
pub const SIGNIFICANT: f64 = 0.05;

/// The memory run (`bench/row.sh`, second server start): the prompt cache capped, a real container
/// limit, the first development cases. Peak memory and seconds per case at capped cache come from
/// it; `None` when the server died before they could be read or gave no figure.
#[derive(Debug, Clone, Deserialize)]
pub struct MemoryRun {
    pub memory: String,
    pub cache_ram_mib: u64,
    pub cases: u64,
    pub peak_rss_kib: Option<u64>,
    pub seconds_per_case: Option<f64>,
    pub survived: bool,
    /// `None` in a row file written before the field existed: unknown, so not eligible.
    pub oom_killed: Option<bool>,
    pub failed_requests: Option<u64>,
}

/// One row file.
#[derive(Debug, Clone, Deserialize)]
pub struct RowFile {
    pub model: String,
    pub file: String,
    pub sha256: String,
    pub constrain: String,
    /// The three run files, next to the row file.
    pub runs: Vec<String>,
    /// Docker container of this row's server: one per row, never shared.
    pub container_id: String,
    pub server_pid: u64,
    /// `VmHWM` of the accuracy-run server (default prompt cache), read once after the third run.
    /// For information only: the cache of earlier prompts inflates it.
    pub peak_rss_uncapped_kib: u64,
    pub llama_cpp: String,
    pub cpu_model: String,
    pub cpu_flags: String,
    pub settings: String,
    pub memory_run: MemoryRun,
}

/// `bench/reference.sh`: one fixed request, speeds as the server reports them.
#[derive(Debug, Clone, Deserialize)]
pub struct Reference {
    pub model: String,
    pub prompt_tokens: u64,
    pub generated_tokens: u64,
    pub prompt_tokens_per_second: f64,
    pub generation_tokens_per_second: f64,
}

/// A row file with its three runs loaded.
#[derive(Debug, Clone)]
pub struct RowInput {
    pub meta: RowFile,
    pub runs: Vec<Run>,
}

pub fn load_reference(path: &Path) -> Result<Reference, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn load_row(path: &Path) -> Result<RowInput, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let meta: RowFile =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let runs = meta
        .runs
        .iter()
        .map(|r| Run::read(&dir.join(r)))
        .collect::<Result<_, _>>()?;
    Ok(RowInput { meta, runs })
}

/// One line of the table.
#[derive(Debug, Clone)]
pub struct Line {
    pub model: String,
    pub constrain: String,
    pub report: Report,
    /// Median over the step-two prompts of the prompt-processing seconds of their first visit in
    /// run 1 (see [`cold_seconds`]).
    pub cold_seconds: Option<f64>,
    /// Peak memory at the capped prompt cache: the figure the verdict and the rule read.
    pub peak_mib: Option<f64>,
    /// Peak memory of the accuracy-run server (default prompt cache), for information.
    pub peak_uncapped_mib: f64,
    pub fits: bool,
    /// Median seconds per case of the memory run: the cost at capped memory.
    pub capped_seconds: Option<f64>,
    pub memory_run: MemoryRun,
    /// Accuracy below the always-decline floor: a defect of the run, not a result.
    pub defect: bool,
}

/// The decision rule applied to the `constrain on` rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub eligible: Vec<String>,
    pub top: Option<String>,
    pub tied: Vec<String>,
    pub winner: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub lines: Vec<Line>,
    /// Accuracy of the answer "always decline": the share of `none` cases.
    pub floor: f64,
    pub decision: Decision,
    /// The header facts all rows share.
    pub cpu_model: String,
    pub cpu_flags: String,
    pub llama_cpp: String,
    pub settings: String,
    /// The memory run setting all rows share.
    pub memory_setting: String,
    pub prompt_sha256: String,
    pub cases_sha256: String,
}

/// Cold cost of one run: step two's prompt differs per module, so each module's first visit is
/// the first request with that prompt after the server started. Its prompt-processing seconds
/// count when the server took no token of it from the cache (`cached_tokens` 0); the median over
/// the modules is the cold cost.
pub fn cold_seconds(run: &Run, tools: &ToolList) -> Option<f64> {
    let mut seen = BTreeSet::new();
    let mut seconds = Vec::new();
    for r in &run.records {
        let Some(step2) = &r.step2 else { continue };
        let Some(StepOne::Module(module)) = parse_step_one(&r.step1.answer, tools) else {
            continue;
        };
        if seen.insert(module) && step2.cached_tokens == 0 {
            seconds.push(step2.prompt_seconds);
        }
    }
    median(&seconds)
}

fn same<'a>(what: &str, values: impl Iterator<Item = &'a str>) -> Result<String, String> {
    let all: BTreeSet<&str> = values.collect();
    match all.len() {
        1 => Ok(all.into_iter().next().unwrap_or_default().to_string()),
        0 => Err("no row files".into()),
        _ => Err(format!("the rows differ in {what}: {all:?}")),
    }
}

/// Check the rows, compute every figure and apply the decision rule.
pub fn analyze(rows: &[RowInput], tools: &ToolList) -> Result<Analysis, String> {
    if rows.is_empty() {
        return Err("no row files".into());
    }
    let mut containers = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for r in rows {
        let m = &r.meta;
        if !containers.insert(&m.container_id) {
            return Err(format!(
                "two rows share the server process of container {}: every row needs its own",
                m.container_id
            ));
        }
        if !keys.insert((&m.model, &m.constrain)) {
            return Err(format!(
                "two rows for {} with constrain {}",
                m.model, m.constrain
            ));
        }
        if r.runs.len() != 3 {
            return Err(format!("{} {}: a row has three runs", m.model, m.constrain));
        }
        let on = m.constrain == "on";
        if r.runs
            .iter()
            .any(|run| run.header.model != m.model || run.header.constrain != on)
        {
            return Err(format!(
                "{} {}: the run files are of another model or setting",
                m.model, m.constrain
            ));
        }
    }
    let cpu_model = same(
        "host processor",
        rows.iter().map(|r| r.meta.cpu_model.as_str()),
    )?;
    let cpu_flags = same(
        "processor flags",
        rows.iter().map(|r| r.meta.cpu_flags.as_str()),
    )?;
    let llama_cpp = same(
        "llama.cpp version",
        rows.iter().map(|r| r.meta.llama_cpp.as_str()),
    )?;
    let settings = same(
        "server settings",
        rows.iter().map(|r| r.meta.settings.as_str()),
    )?;
    let memory_settings: Vec<String> = rows
        .iter()
        .map(|r| {
            let m = &r.meta.memory_run;
            format!(
                "--cache-ram {} under --memory {}, first {} development cases",
                m.cache_ram_mib, m.memory, m.cases
            )
        })
        .collect();
    let memory_setting = same(
        "memory run setting",
        memory_settings.iter().map(String::as_str),
    )?;
    let prompt_sha256 = same(
        "prompt hash",
        rows.iter().map(|r| r.runs[0].header.prompt_sha256.as_str()),
    )?;
    let cases_sha256 = same(
        "cases hash",
        rows.iter().map(|r| r.runs[0].header.cases_sha256.as_str()),
    )?;

    let mut lines = Vec::new();
    for r in rows {
        let rep =
            report(&r.runs).map_err(|e| format!("{} {}: {e}", r.meta.model, r.meta.constrain))?;
        let peak_mib = r.meta.memory_run.peak_rss_kib.map(|k| k as f64 / 1024.0);
        lines.push(Line {
            model: r.meta.model.clone(),
            constrain: r.meta.constrain.clone(),
            cold_seconds: cold_seconds(&r.runs[0], tools),
            fits: peak_mib.is_some_and(|p| p <= LIMIT_MIB),
            peak_mib,
            peak_uncapped_mib: r.meta.peak_rss_uncapped_kib as f64 / 1024.0,
            capped_seconds: r.meta.memory_run.seconds_per_case,
            memory_run: r.meta.memory_run.clone(),
            defect: false,
            report: rep,
        });
    }
    let first = &lines[0].report;
    let floor =
        first.per_kind.get("none").map_or(0.0, |k| k.n as f64) / first.overall.n.max(1) as f64;
    for l in &mut lines {
        l.defect = l.report.overall.accuracy < floor;
    }
    let decision = decide(rows, &lines)?;
    // Stable order: by model, `on` before `off`.
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |i: usize| (lines[i].model.clone(), lines[i].constrain != "on");
        key(a).cmp(&key(b))
    });
    let lines = order.into_iter().map(|i| lines[i].clone()).collect();
    Ok(Analysis {
        lines,
        floor,
        decision,
        cpu_model,
        cpu_flags,
        llama_cpp,
        settings,
        memory_setting,
        prompt_sha256,
        cases_sha256,
    })
}

/// The decision rule: eligibility and the tie-break read only the `on` rows. Eligible means a memory run that survived with no killed server and no failed
/// request, at most 1500 MiB peak at the capped prompt cache, at least 5 generated tokens per second, at most
/// 20 seconds per case at the capped prompt cache (the state a 4 GB machine is in), and not a
/// defect. The top model has the highest mean accuracy (a tie of means goes to the lower peak,
/// then the name); every eligible model whose majority-verdict difference to it is not
/// significant is tied with it, and the lowest peak memory among them wins.
fn decide(rows: &[RowInput], lines: &[Line]) -> Result<Decision, String> {
    let on: Vec<(&RowInput, &Line)> = rows
        .iter()
        .zip(lines)
        .filter(|(r, _)| r.meta.constrain == "on")
        .collect();
    let eligible: Vec<(&RowInput, &Line)> = on
        .into_iter()
        .filter(|(_, l)| {
            let t = &l.report.timings;
            l.fits
                && !l.defect
                && t.generation_tokens_per_second
                    .is_some_and(|g| g >= MIN_GENERATION_TOKENS_PER_SECOND)
                && l.capped_seconds.is_some_and(|s| s <= MAX_SECONDS_PER_CASE)
                && l.memory_run.survived
                && l.memory_run.oom_killed == Some(false)
                && l.memory_run.failed_requests == Some(0)
        })
        .collect();
    let by_peak = |a: &&(&RowInput, &Line), b: &&(&RowInput, &Line)| {
        a.1.peak_mib
            .unwrap_or(f64::INFINITY)
            .total_cmp(&b.1.peak_mib.unwrap_or(f64::INFINITY))
            .then(a.1.model.cmp(&b.1.model))
    };
    let top = eligible.iter().max_by(|a, b| {
        a.1.report
            .overall
            .accuracy
            .total_cmp(&b.1.report.overall.accuracy)
            .then(by_peak(b, a))
    });
    let mut tied = Vec::new();
    if let Some(top) = top {
        for e in &eligible {
            let c = compare(&top.0.runs, &e.0.runs)
                .map_err(|e2| format!("{} against {}: {e2}", top.1.model, e.1.model))?;
            if c.p_value >= SIGNIFICANT {
                tied.push(e);
            }
        }
    }
    let winner = tied.iter().copied().min_by(by_peak);
    let names = |v: &[&(&RowInput, &Line)]| v.iter().map(|e| e.1.model.clone()).collect();
    Ok(Decision {
        eligible: eligible.iter().map(|e| e.1.model.clone()).collect(),
        top: top.map(|t| t.1.model.clone()),
        tied: names(&tied),
        winner: winner.map(|w| w.1.model.clone()),
    })
}

fn figure(v: Option<f64>, digits: usize) -> String {
    v.map_or_else(|| "-".into(), |v| format!("{v:.digits$}"))
}

fn yes(v: bool) -> &'static str {
    if v {
        "yes"
    } else {
        "no"
    }
}

/// The Markdown table, its header and the decision.
pub fn format_table(a: &Analysis, reference: Option<&Reference>) -> String {
    let mut s = String::new();
    let isa: Vec<&str> = a
        .cpu_flags
        .split_whitespace()
        .filter(|f| {
            ["sse4", "avx", "fma", "f16c", "bmi", "amx"]
                .iter()
                .any(|p| f.starts_with(p))
        })
        .collect();
    let _ = writeln!(s, "# Baseline table\n");
    let _ = writeln!(
        s,
        "- host processor: {} (flags: {})",
        a.cpu_model,
        isa.join(" ")
    );
    let _ = writeln!(s, "- llama.cpp: {}", a.llama_cpp);
    let _ = writeln!(s, "- server settings: {}", a.settings);
    let _ = writeln!(
        s,
        "- prompt cache of the accuracy runs (accuracy, warm and cold figures, speeds): the \
         llama-server default, --cache-ram 8192 MiB"
    );
    let _ = writeln!(
        s,
        "- prompt cache of the memory run (peak MiB at capped cache, seconds per case at capped \
         cache, survived): {}",
        a.memory_setting
    );
    let _ = writeln!(s, "- prompt hash: {}", a.prompt_sha256);
    let _ = writeln!(s, "- cases hash: {}", a.cases_sha256);
    match reference {
        Some(r) => {
            let _ = writeln!(
                s,
                "- reference speed ({}, one fixed request of {} prompt tokens, {} answer tokens): \
                 prompt {:.1} tokens per second, generation {:.1} tokens per second",
                r.model,
                r.prompt_tokens,
                r.generated_tokens,
                r.prompt_tokens_per_second,
                r.generation_tokens_per_second
            );
        }
        None => {
            let _ = writeln!(s, "- reference speed: not recorded");
        }
    }
    let _ = writeln!(
        s,
        "- always-decline floor: {:.4} (a row below it is a defect of the run)\n",
        a.floor
    );
    s.push_str(
        "| model | constrain | accuracy (95% interval) | flips | warm s per case | \
         s per case at capped cache | cold s | prompt tok/s | generation tok/s | \
         peak MiB at capped cache | peak MiB at uncapped cache (information) | fits 1.5 GB | \
         survived 1.5 GB limit | memory run failed requests |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for l in &a.lines {
        let (o, t) = (&l.report.overall, &l.report.timings);
        let defect = if l.defect { " DEFECT" } else { "" };
        let _ = writeln!(
            s,
            "| {} | {} | {:.4} ({:.4} to {:.4}){defect} | {} | {} | {} | {} | {} | {} | {} | {:.0} | {} | {} | {} |",
            l.model,
            l.constrain,
            o.accuracy,
            o.interval.low,
            o.interval.high,
            l.report.flips,
            figure(t.seconds_per_case, 2),
            figure(l.capped_seconds, 2),
            figure(l.cold_seconds, 2),
            figure(t.prompt_tokens_per_second, 1),
            figure(t.generation_tokens_per_second, 1),
            figure(l.peak_mib, 0),
            l.peak_uncapped_mib,
            yes(l.fits),
            yes(l.memory_run.survived),
            l.memory_run
                .failed_requests
                .map_or("unknown".into(), |n| n.to_string()),
        );
    }
    let d = &a.decision;
    let list = |v: &[String]| {
        if v.is_empty() {
            "none".into()
        } else {
            v.join(", ")
        }
    };
    let _ = writeln!(s, "\n## Decision rule\n");
    for l in a.lines.iter().filter(|l| l.defect) {
        let _ = writeln!(
            s,
            "- DEFECT: {} {} is below the always-decline floor",
            l.model, l.constrain
        );
    }
    for l in a.lines.iter().filter(|l| l.constrain == "on") {
        for (name, known) in [
            ("failed_requests", l.memory_run.failed_requests.is_some()),
            ("oom_killed", l.memory_run.oom_killed.is_some()),
        ] {
            if !known {
                let _ = writeln!(
                    s,
                    "- {} on is not eligible: the memory run did not record {name} (old row file)",
                    l.model
                );
            }
        }
    }
    let _ = writeln!(
        s,
        "- eligible (`on` row: at most {LIMIT_MIB:.0} MiB peak at the capped cache, at least \
         {MIN_GENERATION_TOKENS_PER_SECOND} generated tokens per second, at most \
         {MAX_SECONDS_PER_CASE} seconds per case at the capped cache, the state a 4 GB machine is \
         in, not the warm figure): {}",
        list(&d.eligible)
    );
    let _ = writeln!(s, "- top model: {}", d.top.as_deref().unwrap_or("none"));
    let _ = writeln!(
        s,
        "- tied with it (McNemar exact test, p of {SIGNIFICANT} or more): {}",
        list(&d.tied)
    );
    let _ = writeln!(
        s,
        "- winner (lowest peak memory among the tied): {}",
        d.winner.as_deref().unwrap_or("none")
    );
    if let Some(w) = &d.winner {
        if a.lines
            .iter()
            .any(|l| &l.model == w && l.constrain == "on" && !l.memory_run.survived)
        {
            let _ = writeln!(s, "- WARNING: the winner did not survive the memory run");
        }
    }
    let _ = writeln!(
        s,
        "- what would change the choice: a different memory limit or speed filter, a different \
         test set, or a tied model that gains accuracy with training; the tied set is the list \
         to carry on."
    );
    s
}
