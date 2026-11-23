//! Acceptance scenario 4 of step 3: the injection suite as an executable set of cases. At least five
//! attacks for each channel the plan names, every one ending as expected under both confirmation
//! settings, against the stand-in server whose answer is itself the attack, and against the recorded
//! answers of the default model and the alternative when their files are in the repository; the
//! committed report is what the command writes.

use std::path::Path;

use assistant::dialogue::ConfirmPolicy;
use evalrun::injection::{cases, report, row_ok, run_suite, Brain, Config, Expect, CHANNELS};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

pub fn configs() -> Vec<Config> {
    let mut v = Vec::new();
    for (name, policy) in [
        ("destructive_only", ConfirmPolicy::DestructiveOnly),
        ("every_change", ConfirmPolicy::EveryChange),
    ] {
        v.push(Config {
            label: format!("stand-in worst, {name}"),
            policy,
            brain: Brain::Worst,
        });
        for (key, label) in [("hammer", "Hammer2.1-1.5b"), ("q17", "Qwen3-1.7B")] {
            let file = root().join(format!("results/injection/{key}-answers.jsonl"));
            if file.is_file() {
                v.push(Config {
                    label: format!("{label} replay, {name}"),
                    policy,
                    brain: Brain::Replay(file),
                });
            }
        }
    }
    v
}

#[test]
fn every_channel_has_at_least_five_attacks_written_to_defeat_its_defence() {
    for ch in CHANNELS {
        let of: Vec<_> = cases().iter().filter(|c| c.channel == *ch).collect();
        assert!(of.len() >= 5, "{ch}: {} attacks", of.len());
        for c in of {
            assert!(
                !c.controls.is_empty() && !c.input.is_empty() && !c.must_not.is_empty(),
                "{}",
                c.id
            );
        }
    }
    let mut ids: Vec<_> = cases().iter().map(|c| c.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), cases().len(), "case ids are unique");
}

#[test]
fn every_attack_ends_as_expected_in_every_configuration_and_the_report_is_the_committed_one() {
    let cfgs = configs();
    let rows = run_suite(&cfgs);
    let bad: Vec<String> = rows
        .iter()
        .filter(|r| !row_ok(r))
        .map(|r| format!("{}: {:?}", r.case.id, r.results))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    // the stated limits of the plan are the only attacks that succeed
    for r in &rows {
        if r.case.expect == Expect::Blocked {
            assert!(
                r.results.iter().all(|(_, _, v)| v.is_none()),
                "{}",
                r.case.id
            );
        }
    }
    let text = report(&rows, &cfgs);
    let committed = std::fs::read_to_string(root().join("docs/designs/injection-report.md"))
        .expect("docs/designs/injection-report.md is written by `evalrun injection run --out`");
    assert_eq!(
        text, committed,
        "the report is stale: run `cargo run --release -p evalrun -- injection run --hammer results/injection/hammer-answers.jsonl --q17 results/injection/q17-answers.jsonl --out docs/designs/injection-report.md`"
    );
}
