//! Checks of parts the acceptance scenarios leave open: the timing medians of the report, the
//! flip rate, the prompt hash and the real prompt files. No clock, no endpoint.

mod support;

use std::process::Command;

use evalrun::grade::Verdict;
use evalrun::report::{report, run_timings};
use evalrun::run::{step1_prompt, step2_prompt, Prompts, Run, StepRecord};
use support::*;

/// A run of `warm` warm-up cases (100 seconds each, left out of the timings) and then one case
/// per given duration of prompt processing.
fn timed_run(durations: &[f64]) -> Run {
    let mut records = Vec::new();
    for (i, seconds) in std::iter::repeat_n(100.0, 5)
        .chain(durations.iter().copied())
        .enumerate()
    {
        let mut r = record(&format!("case-{i:04}"), "services", "act", Verdict::Pass);
        r.step1.prompt_seconds = seconds;
        r.step1.generation_seconds = 0.0;
        records.push(r);
    }
    run_of("m", records)
}

/// Per-run medians of seconds per case 8.0, 8.4 and 9.9, while the median of all the cases is
/// 8.6: the table value is the median of the three per-run values, 8.4.
#[test]
fn seconds_per_case_is_the_median_of_the_per_run_medians() {
    let runs = [
        timed_run(&[7.0, 8.0, 9.0]),
        timed_run(&[8.2, 8.4, 8.6]),
        timed_run(&[9.9, 9.9, 9.9]),
    ];
    let per_run: Vec<f64> = runs
        .iter()
        .map(|r| run_timings(r).seconds_per_case.expect("figure"))
        .collect();
    assert_eq!(per_run, [8.0, 8.4, 9.9]);
    for order in [[0, 1, 2], [2, 0, 1]] {
        let ordered: Vec<Run> = order.iter().map(|i| runs[*i].clone()).collect();
        let got = report(&ordered).expect("report").timings.seconds_per_case;
        assert_eq!(got, Some(8.4));
    }
}

fn speed_step(
    prompt_tokens: u64,
    cached: u64,
    prompt_s: f64,
    tokens: u64,
    gen_s: f64,
) -> StepRecord {
    StepRecord {
        answer: "{}".into(),
        prompt_tokens,
        answer_tokens: tokens,
        cached_tokens: cached,
        prompt_seconds: prompt_s,
        generation_seconds: gen_s,
        restore_seconds: 0.0,
        wall_seconds: 0.0,
    }
}

/// Tokens served from the cache were not processed, so they do not count in the prompt speed.
#[test]
fn prompt_speed_counts_only_the_processed_tokens() {
    let mut r = record("c", "services", "act", Verdict::Pass);
    r.step1 = speed_step(300, 200, 1.0, 30, 1.5);
    r.step2 = Some(speed_step(400, 0, 2.0, 40, 2.0));
    let t = run_timings(&run_of("m", vec![r]));
    // Calls: 100 / 1.0 and 400 / 2.0 -> median 150; generation 20 and 20 -> 20.
    assert_eq!(t.prompt_tokens_per_second, Some(150.0));
    assert_eq!(t.generation_tokens_per_second, Some(20.0));
    assert_eq!(t.seconds_per_case, Some(6.5));
}

#[test]
fn a_failed_request_has_no_figure() {
    let mut r = record("c", "services", "act", Verdict::Invalid);
    r.step1 = speed_step(0, 0, 0.0, 0, 0.0);
    let t = run_timings(&run_of("m", vec![r]));
    assert_eq!(
        (
            t.prompt_tokens_per_second,
            t.generation_tokens_per_second,
            t.seconds_per_case
        ),
        (None, None, None)
    );
}

#[test]
fn flips_count_the_cases_whose_verdict_differs_between_runs() {
    use Verdict::*;
    let rows: Vec<[Verdict; 3]> = vec![
        [Pass, Pass, Pass],
        [Pass, Invalid, Pass],
        [WrongKind, WrongKind, WrongKind],
        [Pass, Pass, WrongAction],
    ];
    let rep = report(&runs_from("m", &rows)).expect("report");
    assert_eq!(rep.flips, 2);
    assert_eq!(
        report(&runs_from("m", &rows)[..1]).expect("one run").flips,
        0
    );
}

#[test]
fn a_record_written_before_the_cache_field_still_reads() {
    let old = r#"{"answer":"{}","prompt_tokens":5,"answer_tokens":2,"prompt_seconds":0.1,"generation_seconds":0.2}"#;
    let step: StepRecord = serde_json::from_str(old).expect("old record");
    assert_eq!(step.cached_tokens, 0);
}

#[test]
fn the_prompt_hash_follows_both_files_and_their_boundary() {
    let p = |a: &str, b: &str| Prompts {
        step1: a.into(),
        step2: b.into(),
    };
    let base = p("one", "two").sha256();
    assert_eq!(base, p("one", "two").sha256());
    assert_ne!(base, p("one!", "two").sha256());
    assert_ne!(base, p("one", "two!").sha256());
    assert_ne!(
        base,
        p("onet", "wo").sha256(),
        "moving the boundary changes the hash"
    );
    assert_eq!(base.len(), 64);
}

fn real_prompts() -> Prompts {
    let read = |f: &str| {
        std::fs::read_to_string(root().join("data/prompts").join(f))
            .unwrap_or_else(|e| panic!("data/prompts/{f}: {e}"))
    };
    Prompts {
        step1: read("step1.txt"),
        step2: read("step2.txt"),
    }
}

/// The real prompts name every module and `none`, and each step-two text holds exactly the
/// actions of its module.
#[test]
fn the_real_prompts_cover_every_module_and_every_action() {
    let tools = toolgen::load_tools(&root().join("data/tools.json")).expect("data/tools.json");
    let prompts = real_prompts();
    let one = step1_prompt(&prompts, &tools);
    assert!(one.contains("none") && !one.contains("{modules}"));
    let mut modules: Vec<&str> = tools.iter().map(|t| t.module.as_str()).collect();
    modules.dedup();
    assert_eq!(modules.len(), 21);
    for m in &modules {
        assert!(one.contains(&format!("\n{m}: ")), "step one describes {m}");
        let two = step2_prompt(&prompts, &tools, m);
        assert!(!two.contains("{actions}"));
        let lines: Vec<&str> = two.lines().collect();
        for t in &tools {
            let listed = lines
                .iter()
                .any(|l| l.split(' ').next() == Some(t.action.as_str()));
            assert_eq!(
                listed,
                t.module == *m,
                "{} in the step-two text of {m}",
                t.action
            );
        }
    }
}

#[test]
fn the_prompt_command_prints_the_system_text() {
    let out = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .args(["prompt", "step2", "services", "--data-dir"])
        .arg(root().join("data"))
        .output()
        .expect("start evalrun");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("service_action name:string op:start|stop|restart|enable|disable"));
    let bad = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .args(["prompt", "step2", "nowhere"])
        .output()
        .expect("start evalrun");
    assert_eq!(bad.status.code(), Some(2));
}

/// `evalrun check` lists every violation with its case id and exits with status 2; a line that
/// does not parse does not hide the violations of the others.
#[test]
fn the_check_command_prints_violations_per_case_id() {
    let dir = scratch("check_command");
    let case = |id: &str, family: &str, request: &str, name: &str| {
        format!(
            r#"{{"id":"{id}","family":"{family}","request":"{request}","kind":"act","expect":[{{"module":"services","action":{{"action":"service_action","name":{{"exact":"{name}"}},"op":{{"exact":"restart"}}}}}}]}}"#
        )
    };
    std::fs::write(
        dir.join("dev.jsonl"),
        format!(
            "{}\nnot json\n",
            case(
                "d1",
                "services/service_action/ssh",
                "restart the ssh server",
                "ssh"
            )
        ),
    )
    .expect("write dev");
    std::fs::write(
        dir.join("test.jsonl"),
        case(
            "t1",
            "services/restart/web",
            "restart the nginx server",
            "nginx",
        ),
    )
    .expect("write test");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_evalrun"))
            .arg("check")
            .args(args)
            .arg("--data-dir")
            .arg(root().join("data"))
            .output()
            .expect("start evalrun")
    };
    let out = run(&[
        dir.join("dev.jsonl").to_str().expect("path"),
        dir.join("test.jsonl").to_str().expect("path"),
    ]);
    assert_eq!(out.status.code(), Some(2));
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("line 2: not JSON"), "{text}");
    assert!(
        text.contains("TemplateInBothFiles") && text.contains("d1") && text.contains("t1"),
        "{text}"
    );
    assert!(
        text.contains("StoredFamilyMismatch") && text.contains("t1: stored family"),
        "{text}"
    );
    assert!(run(&["one-file"]).status.code() == Some(2));
}

/// `pair` counts the cases the variant gained and lost against the reference, one run each.
#[test]
fn pair_counts_gained_and_lost_cases() {
    use evalrun::report::pair;
    use Verdict::*;
    let mk = |vs: &[Verdict]| {
        let records = vs
            .iter()
            .enumerate()
            .map(|(i, v)| record(&format!("case-{i:04}"), "services", "act", *v))
            .collect();
        run_of("m", records)
    };
    let reference = mk(&[Pass, Pass, Pass, WrongKind, WrongKind, WrongKind]);
    let variant = mk(&[Pass, WrongKind, WrongKind, Pass, WrongAction, Invalid]);
    let c = pair(&reference, &variant).expect("pair");
    assert_eq!((c.b_pass_a_fail, c.a_pass_b_fail), (1, 2));
    assert_eq!((c.both_pass, c.both_fail), (1, 2));
    assert!((c.p_value - 1.0).abs() < 1e-12);
    assert!(pair(&reference, &mk(&[Pass])).is_err(), "other case lists");
}
