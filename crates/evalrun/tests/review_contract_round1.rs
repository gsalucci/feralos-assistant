//! Regression test of the first review round of step 2 (finding F004).

use std::process::Command;

fn sim(answers: &std::path::Path, extra: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .args(["dialogue", "sim", "--set", "dev", "--answers"])
        .arg(answers)
        .args(["--person", "careless", "--json"])
        .args(extra)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// F004: a run without flags measures the shipped build, whose decline rule is `choose`.
#[test]
fn a_dialogue_run_without_flags_measures_the_shipped_decline_rule() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let copy = std::env::temp_dir().join(format!("fa-review1-ans-{}.jsonl", std::process::id()));
    std::fs::copy(root.join("results/dialogue/hammer-answers.jsonl"), &copy).unwrap();
    let plain = sim(&copy, &[]);
    let choose = sim(&copy, &["--decline", "choose"]);
    std::fs::remove_file(&copy).unwrap();
    assert_eq!(plain, choose);
}
