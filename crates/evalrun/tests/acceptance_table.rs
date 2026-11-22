//! Acceptance scenario 5 of the plan, the parts that need no model: the table, the decision rule
//! on synthetic row files, the cold cost, and what `bench/row.sh` must do. The per-run median of
//! 8.0, 8.4 and 9.9 seconds per case is in `runner_extras.rs`.

mod support;

use evalrun::cli::run_cli;
use evalrun::grade::Verdict;
use evalrun::run::Run;
use evalrun::table::{analyze, cold_seconds, format_table, MemoryRun, RowFile, RowInput};
use support::*;

const CASES: usize = 100;
const NONE_CASES: usize = 20; // floor 0.2

/// Three runs of a model: the first `passes` cases pass; each case takes 0.7 s of which the
/// generation is 10 tokens in 0.2 s (50 tokens per second) unless `slow` is given.
fn runs(model: &str, constrain: bool, passes: usize, slow: bool) -> Vec<Run> {
    (0..3)
        .map(|_| {
            let records = (0..CASES)
                .map(|i| {
                    let kind = if i < NONE_CASES { "none" } else { "act" };
                    let v = if i < passes {
                        Verdict::Pass
                    } else {
                        Verdict::WrongArguments
                    };
                    let mut r = record(&format!("case-{i:03}"), "services", kind, v);
                    if slow {
                        r.step1.generation_seconds = 10.0; // 1 token per second
                    }
                    r
                })
                .collect();
            let mut run = run_of(model, records);
            run.header.constrain = constrain;
            run
        })
        .collect()
}

fn row(model: &str, constrain: &str, container: &str, peak_mib: u64, passes: usize) -> RowInput {
    row_with(
        model,
        constrain,
        container,
        peak_mib,
        runs(model, constrain == "on", passes, false),
    )
}

fn row_with(
    model: &str,
    constrain: &str,
    container: &str,
    peak_mib: u64,
    runs: Vec<Run>,
) -> RowInput {
    RowInput {
        meta: RowFile {
            model: model.into(),
            file: format!("{model}.gguf"),
            sha256: "2".repeat(64),
            constrain: constrain.into(),
            runs: (1..=3)
                .map(|n| format!("{model}-{constrain}-run{n}.jsonl"))
                .collect(),
            container_id: container.into(),
            server_pid: 1000,
            peak_rss_uncapped_kib: peak_mib * 1024,
            llama_cpp: "version: 1.0.0".into(),
            cpu_model: "test cpu".into(),
            cpu_flags: "avx avx2 fma".into(),
            settings: "settings".into(),
            memory_run: MemoryRun {
                memory: "1500m".into(),
                cache_ram_mib: 128,
                cases: 60,
                peak_rss_kib: Some(peak_mib * 1024),
                seconds_per_case: Some(1.0),
                survived: true,
                oom_killed: Some(false),
                failed_requests: Some(0),
            },
        },
        runs,
    }
}

fn winner(rows: &[RowInput]) -> evalrun::table::Decision {
    analyze(rows, &tools()).expect("analysis").decision
}

/// The most accurate model is above 1.5 GB: it is not eligible, so it is not chosen.
#[test]
fn an_ineligible_model_with_the_best_accuracy_is_not_chosen() {
    let rows = [
        row("big", "on", "c1", 2000, 95),
        row("small", "on", "c2", 900, 80),
        row("other", "on", "c3", 1100, 60),
    ];
    let d = winner(&rows);
    assert_eq!(d.eligible, ["small", "other"]);
    assert_eq!(d.top.as_deref(), Some("small"));
    assert_eq!(d.winner.as_deref(), Some("small"));
}

/// 90 and 88 passes with the same cases failing in a nested way differ in 2 cases: not
/// significant, tied; the lower memory wins although its accuracy is lower. A model 30 passes
/// behind is significantly worse: not tied, whatever its memory.
#[test]
fn a_non_significant_difference_is_a_tie_and_the_lower_memory_wins() {
    let rows = [
        row("accurate", "on", "c1", 1200, 90),
        row("lean", "on", "c2", 800, 88),
        row("tiny", "on", "c3", 300, 60),
    ];
    let d = winner(&rows);
    assert_eq!(d.top.as_deref(), Some("accurate"));
    assert_eq!(d.tied, ["accurate", "lean"]);
    assert_eq!(d.winner.as_deref(), Some("lean"));
}

/// The `off` rows are reported and never decide: a better `off` row changes nothing.
#[test]
fn off_rows_never_decide() {
    let rows = [
        row("a", "on", "c1", 1000, 80),
        row("a", "off", "c2", 1000, 99),
        row("b", "on", "c3", 900, 50),
        row("b", "off", "c4", 900, 99),
    ];
    let d = winner(&rows);
    assert_eq!(d.eligible, ["a", "b"]);
    assert_eq!(d.winner.as_deref(), Some("a"));
}

/// A model below the always-decline floor (0.2 here) is a defect of the run, never a result;
/// a model too slow for the filters is not eligible either.
#[test]
fn a_model_below_the_floor_is_a_defect_and_a_slow_one_is_not_eligible() {
    let rows = [
        row("broken", "on", "c1", 100, 10),
        row_with("slow", "on", "c2", 100, runs("slow", true, 90, true)),
        row("fine", "on", "c3", 1000, 50),
    ];
    let a = analyze(&rows, &tools()).expect("analysis");
    let by = |m: &str| a.lines.iter().find(|l| l.model == m).expect("line");
    assert!(by("broken").defect && !by("slow").defect && !by("fine").defect);
    assert!((a.floor - 0.2).abs() < 1e-9);
    assert_eq!(a.decision.eligible, ["fine"]);
    assert_eq!(a.decision.winner.as_deref(), Some("fine"));
    let text = format_table(&a, None);
    assert!(text.contains("DEFECT: broken on"), "{text}");
    assert!(
        text.contains("winner (lowest peak memory among the tied): fine"),
        "{text}"
    );
}

/// Peak memory and the cost filter read the memory run (capped prompt cache), not the accuracy
/// server: an uncapped peak above 1500 MiB is information only.
#[test]
fn a_model_over_the_limit_only_with_the_uncapped_cache_is_eligible() {
    let mut capped = row("capped", "on", "c1", 900, 80);
    capped.meta.peak_rss_uncapped_kib = 2000 * 1024;
    let a = analyze(&[capped], &tools()).expect("analysis");
    assert_eq!(a.decision.eligible, ["capped"]);
    assert!(a.lines[0].fits && a.lines[0].peak_uncapped_mib > 1500.0);
    let text = format_table(&a, None);
    assert!(text.contains("| 900 | 2000 | yes | yes |"), "{text}");

    // The reverse: a small uncapped peak does not rescue a capped peak above the limit.
    let mut over = row("over", "on", "c2", 1600, 80);
    over.meta.peak_rss_uncapped_kib = 900 * 1024;
    assert!(winner(&[over]).eligible.is_empty());
}

/// The seconds-per-case filter reads the capped-cache figure; the row warm figure is 0.7 s here.
/// A server that died in the memory run has no peak and is not eligible.
#[test]
fn the_cost_filter_reads_the_capped_cache_figure() {
    let mut slow = row("slow-capped", "on", "c1", 900, 80);
    slow.meta.memory_run.seconds_per_case = Some(25.0);
    let mut none = row("no-figure", "on", "c2", 900, 80);
    none.meta.memory_run.seconds_per_case = None;
    let mut dead = row("dead", "on", "c3", 900, 80);
    dead.meta.memory_run.peak_rss_kib = None;
    dead.meta.memory_run.survived = false;
    let ok = row("ok", "on", "c4", 900, 80);
    let a = analyze(&[slow, none, dead, ok], &tools()).expect("analysis");
    assert_eq!(a.decision.eligible, ["ok"]);
    assert!(format_table(&a, None).contains("at the capped cache, the state a 4 GB machine"));
}

/// Each row has its own server: two rows with one container are refused, and so is a model
/// measured twice under one setting, or rows measured on different settings.
#[test]
fn rows_must_come_from_separate_servers_and_one_setting() {
    let shared = [
        row("a", "on", "same", 900, 80),
        row("a", "off", "same", 900, 80),
    ];
    let err = analyze(&shared, &tools()).expect_err("shared process");
    assert!(err.contains("share the server process"), "{err}");
    let twice = [row("a", "on", "c1", 900, 80), row("a", "on", "c2", 900, 80)];
    assert!(analyze(&twice, &tools()).is_err());
    let mut other = row("b", "on", "c4", 900, 80);
    other.meta.llama_cpp = "version: 2".into();
    let mixed = [row("a", "on", "c3", 900, 80), other];
    let err = analyze(&mixed, &tools()).expect_err("mixed versions");
    assert!(err.contains("llama.cpp version"), "{err}");
}

/// Step two's prompt differs per module: the cold cost is the median, over modules, of the first
/// visit's prompt seconds, when nothing of it came from the cache.
#[test]
fn cold_cost_is_the_median_of_the_first_visits_with_nothing_cached() {
    let visit = |module: &str, seconds: f64, cached: u64| {
        let mut r = record(&format!("{module}-{seconds}"), module, "act", Verdict::Pass);
        r.step1.answer = format!(r#"{{"module":"{module}"}}"#);
        let mut s2 = r.step1.clone();
        s2.prompt_seconds = seconds;
        s2.cached_tokens = cached;
        r.step2 = Some(s2);
        r
    };
    let run = run_of(
        "m",
        vec![
            visit("services", 5.0, 0),
            visit("services", 0.5, 90),
            visit("firewall", 9.0, 0),
            visit("network", 40.0, 30), // first visit but partly cached: not a cold figure
            visit("network", 0.4, 90),
        ],
    );
    assert_eq!(cold_seconds(&run, &tools()), Some(7.0));
}

/// The command prints the header, the table and the decision from row files on disk.
#[test]
fn the_command_prints_the_table_from_row_files() {
    let dir = scratch("table-command");
    let mut files = Vec::new();
    for (i, (constrain, passes)) in [("on", 90), ("off", 70)].into_iter().enumerate() {
        let r = row("m", constrain, &format!("c{i}"), 900, passes);
        for (name, run) in r.meta.runs.iter().zip(&r.runs) {
            run.write(&dir.join(name)).expect("write run");
        }
        let json = serde_json::json!({
            "model": r.meta.model, "file": r.meta.file, "sha256": r.meta.sha256,
            "constrain": r.meta.constrain, "runs": r.meta.runs, "container_id": r.meta.container_id,
            "server_pid": r.meta.server_pid,
            "peak_rss_uncapped_kib": r.meta.peak_rss_uncapped_kib,
            "llama_cpp": r.meta.llama_cpp, "cpu_model": r.meta.cpu_model,
            "cpu_flags": r.meta.cpu_flags, "settings": r.meta.settings,
            "memory_run": {"memory": "1500m", "cache_ram_mib": 128, "cases": 60,
                           "peak_rss_kib": 921600, "seconds_per_case": 3.5, "survived": true,
                           "oom_killed": false, "failed_requests": 0},
        });
        let path = dir.join(format!("m-{constrain}.row.json"));
        std::fs::write(&path, json.to_string()).expect("write row");
        files.push(path.display().to_string());
    }
    let reference = dir.join("reference.json");
    std::fs::write(
        &reference,
        r#"{"model":"ref.gguf","prompt_tokens":1051,"generated_tokens":64,
            "prompt_tokens_per_second":123.4,"generation_tokens_per_second":47.4}"#,
    )
    .expect("write reference");
    let mut args = vec![
        "table".to_string(),
        "--data-dir".into(),
        fixtures().display().to_string(),
    ];
    args.extend(["--reference".to_string(), reference.display().to_string()]);
    args.extend(files);
    let mut out = Vec::new();
    run_cli(&args, &mut out).expect("table");
    let text = String::from_utf8(out).expect("utf8");
    for want in [
        "host processor: test cpu",
        "reference speed (ref.gguf",
        "| m | on | 0.9000",
        "| m | off | 0.7000",
        "winner (lowest peak memory among the tied): m",
        "prompt cache of the memory run",
        "--cache-ram 128 under --memory 1500m",
        "s per case at capped cache",
        "peak MiB at uncapped cache (information)",
        "| 3.50 |",
        "| 900 | 900 |",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
}

/// `bench/row.sh` reads `VmHWM` of each server once: the accuracy server after the third run, the
/// memory server (capped cache, real limit, a second process) after its run; each before its
/// container is removed. The memory run uses the development file, never the test file.
#[test]
fn row_script_reads_each_peak_once_after_its_runs_before_stopping() {
    let script = std::fs::read_to_string(root().join("bench/row.sh")).expect("row.sh");
    assert_eq!(script.matches("/^VmHWM:/").count(), 2);
    let at = |needle: &str| script.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    let first = at("/^VmHWM:/");
    let second = script[first + 1..].find("/^VmHWM:/").expect("second") + first + 1;
    let (third_run, cleanup1) = (at("for n in 1 2 3"), at("\ncleanup\n"));
    assert!(third_run < first && first < cleanup1 && cleanup1 < second);
    assert!(script.contains("--cache-ram \"$CACHE_RAM_MIB\""));
    assert!(script.contains("--memory \"$LIMIT\""));
    assert!(script.contains("data/cases/dev.jsonl"));
    assert!(!script.contains("test.jsonl"));
    let lib = std::fs::read_to_string(root().join("bench/lib.sh")).expect("lib.sh");
    assert!(
        lib.contains("CACHE_RAM_MIB=128")
            && lib.contains("MEMORY_CASES=60")
            && lib.contains("LIMIT=1500m")
    );
}

/// A memory run that lost requests, or whose server was killed, makes the row ineligible even
/// when the few answered cases were fast and small.
#[test]
fn a_memory_run_with_failed_requests_or_a_kill_is_not_eligible() {
    for (failed, killed, survived) in [(59, false, true), (0, true, true), (0, false, false)] {
        let mut bad = row("bad", "on", "c1", 900, 95);
        bad.meta.memory_run.failed_requests = Some(failed);
        bad.meta.memory_run.oom_killed = Some(killed);
        bad.meta.memory_run.survived = survived;
        let d = winner(&[bad, row("good", "on", "c2", 1100, 60)]);
        assert_eq!(d.eligible, ["good"], "{failed} {killed} {survived}");
        assert_eq!(d.winner.as_deref(), Some("good"));
    }
}

/// The table text for row files whose memory run is the given JSON, one model each.
fn table_text(label: &str, memory_runs: &[(&str, serde_json::Value)]) -> String {
    let dir = scratch(label);
    let mut args = vec![
        "table".to_string(),
        "--data-dir".into(),
        fixtures().display().to_string(),
    ];
    for (i, (model, memory_run)) in memory_runs.iter().enumerate() {
        let r = row(model, "on", &format!("c{i}"), 900, 90);
        for (name, run) in r.meta.runs.iter().zip(&r.runs) {
            run.write(&dir.join(name)).expect("write run");
        }
        let json = serde_json::json!({
            "model": r.meta.model, "file": r.meta.file, "sha256": r.meta.sha256,
            "constrain": "on", "runs": r.meta.runs, "container_id": r.meta.container_id,
            "server_pid": r.meta.server_pid,
            "peak_rss_uncapped_kib": r.meta.peak_rss_uncapped_kib,
            "llama_cpp": r.meta.llama_cpp, "cpu_model": r.meta.cpu_model,
            "cpu_flags": r.meta.cpu_flags, "settings": r.meta.settings,
            "memory_run": memory_run,
        });
        let path = dir.join(format!("{model}.row.json"));
        std::fs::write(&path, json.to_string()).expect("write row");
        args.push(path.display().to_string());
    }
    let mut out = Vec::new();
    run_cli(&args, &mut out).expect("table");
    String::from_utf8(out).expect("utf8")
}

fn memory_run_json(extra: serde_json::Value) -> serde_json::Value {
    let mut m = serde_json::json!({"memory": "1500m", "cache_ram_mib": 128, "cases": 60,
        "peak_rss_kib": 921600, "seconds_per_case": 3.5, "survived": true});
    m.as_object_mut()
        .expect("object")
        .extend(extra.as_object().expect("object").clone());
    m
}

/// The table shows how many requests of the memory run failed.
#[test]
fn the_table_shows_the_failed_requests_of_the_memory_run() {
    let text = table_text(
        "table-failed",
        &[(
            "lossy",
            memory_run_json(serde_json::json!({"oom_killed": false, "failed_requests": 17})),
        )],
    );
    assert!(text.contains("memory run failed requests"), "{text}");
    assert!(text.contains("| 17 |"), "{text}");
    assert!(text.contains("eligible (`on` row"), "{text}");
    assert!(
        text.contains("): none"),
        "a lossy row is not eligible\n{text}"
    );
}

/// An old row file without `failed_requests` or `oom_killed` is unknown: not eligible, with the
/// reason printed, and the table still loads.
#[test]
fn a_row_without_the_failure_fields_is_unknown_and_not_eligible() {
    let old = memory_run_json(serde_json::json!({}));
    let clean = memory_run_json(serde_json::json!({"oom_killed": false, "failed_requests": 0}));
    let text = table_text("table-old", &[("old", old), ("clean", clean)]);
    assert!(text.contains("unknown"), "{text}");
    assert!(
        text.contains("old on is not eligible: the memory run did not record failed_requests"),
        "{text}"
    );
    assert!(text.contains("): clean\n"), "only the clean row\n{text}");
}
