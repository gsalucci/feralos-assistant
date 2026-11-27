//! The replay acceptance of the verb condition of a destructive action: the recorded answers of
//! the two models over the tuning requests and the threshold half of the blind wordings, replayed
//! by the real dialogue. A measurement over recorded files; no model, no server. The held-out half
//! is not read here, it is reported once by `bench/dialogue-report.sh` after the rule is committed.

use std::path::Path;
use std::process::Command;

/// The totals of the careless person, and how many first screens showed a destructive candidate (a confirmation, since every other change runs
/// unconfirmed in this setting)
/// as certain that was wrong (any gold: a request no action serves counts too).
fn sim(tag: &str, extra: &[&str]) -> (serde_json::Value, usize) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let outcomes = std::env::temp_dir().join(format!(
        "fa-verb-replay-{}-{}.jsonl",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::remove_file(&outcomes);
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
        .args(["--outcomes", outcomes.to_str().unwrap()])
        .args(extra)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let wrong_destructive_certain = std::fs::read_to_string(&outcomes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .filter(|o| o["first"] == "Confirm" && !o["wrong_certain"].is_null())
        .count();
    let _ = std::fs::remove_file(&outcomes);
    let v = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap();
    (v["careless"].clone(), wrong_destructive_certain)
}

fn n(v: &serde_json::Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or_else(|| panic!("no {k} in {v}"))
}

#[test]
fn the_rule_removes_the_wrong_certain_destructive_candidate_at_a_small_cost() {
    for tag in ["hammer", "q17"] {
        let (shipped, wrong) = sim(tag, &[]);
        let (without, wrong_without) = sim(tag, &["--mutant", "no-verb-test"]);
        assert_eq!(wrong, 0, "{tag}");
        assert_eq!(n(&shipped, "wrong_destructive"), 0, "{tag}");
        // the accounting rule of a destructive action stops the look-only request too, so the
        // replay shows no wrong certain destructive candidate without the verb condition either.
        // The control of the condition itself takes the accounting rule away from both builds:
        // with the condition none is shown, without it hammer showed `none-near-488` until the eleventh round;
        // since then every line is redacted, that request reaches the model with a value hidden and has no
        // recorded answer, so the control shows none either until the owner records it
        let (_, wrong_condition_only) = sim(tag, &["--mutant", "no-accounting"]);
        let (_, wrong_neither) = sim(tag, &["--mutant", "no-verb-no-accounting"]);
        assert_eq!(wrong_without, 0, "{tag}");
        assert_eq!(wrong_condition_only, 0, "{tag}");
        assert_eq!(wrong_neither, 0, "{tag}");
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
