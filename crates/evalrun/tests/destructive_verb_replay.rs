//! The replay acceptance of the verb condition of a destructive action: the recorded answers of
//! the two models over the tuning requests and the threshold half of the blind wordings, replayed
//! by the real dialogue. A measurement over recorded files; no model, no server. The held-out half
//! is not read here, it is reported once by `bench/dialogue-report.sh` after the rule is committed.

use std::path::Path;
use std::process::Command;

fn sim(tag: &str, extra: &[&str]) -> serde_json::Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let answers = root.join(format!("results/dialogue/{tag}-answers.jsonl"));
    let out = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .current_dir(&root)
        .args(["dialogue", "sim", "--answers", answers.to_str().unwrap()])
        .args([
            "--set",
            "dev+threshold",
            "--threshold",
            "4.5",
            "--person",
            "careless",
        ])
        .args(["--confirm", "destructive", "--unconfirmed", "all", "--json"])
        .args(extra)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["careless"].clone()
}

fn n(v: &serde_json::Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or_else(|| panic!("no {k} in {v}"))
}

#[test]
fn the_rule_removes_the_wrong_certain_destructive_candidate_at_a_small_cost() {
    for tag in ["hammer", "q17"] {
        let shipped = sim(tag, &[]);
        let without = sim(tag, &["--mutant", "no-verb-test"]);
        assert_eq!(n(&shipped, "wrong_destructive"), 0, "{tag}");
        // not vacuous: without the condition hammer shows `none-near-488` as certain
        if tag == "hammer" {
            assert_eq!(n(&without, "wrong_destructive"), 1, "{tag}");
        }
        // the cost: at most 4 requests fewer resolved in two turns
        assert!(
            n(&without, "resolved_two_turns") - n(&shipped, "resolved_two_turns") <= 4,
            "{tag}: {} against {}",
            n(&without, "resolved_two_turns"),
            n(&shipped, "resolved_two_turns")
        );
        // nothing that is not destructive changes
        for k in ["wrong_read", "wrong_change", "act_read", "act_change"] {
            assert_eq!(n(&shipped, k), n(&without, k), "{tag} {k}");
        }
    }
}
