//! The replay acceptance of the easy requests (`data/cases/easy-2026-11-24.jsonl`: every read
//! that needs no value in three wordings, and twenty plain changes), `docs/designs/routed-strategy.md`,
//! "Easy requests, 2026-11-24": the recorded answers of the trained and the untrained model,
//! replayed by the real dialogue. No model, no server. The held-out half is not read here.

use std::path::Path;
use std::process::Command;

fn sim(tag: &str) -> serde_json::Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let answers = root.join(format!("results/dialogue/{tag}-answers.jsonl"));
    let out = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .current_dir(&root)
        .args(["dialogue", "sim", "--answers", answers.to_str().unwrap()])
        .args(["--set", "easy", "--threshold", "4.5", "--person", "careful"])
        .args(["--confirm", "every", "--decline", "choose", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap();
    assert_eq!(v["missing_answers"], 0, "{tag}");
    v["careful"].clone()
}

fn n(v: &serde_json::Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or_else(|| panic!("no {k} in {v}"))
}

/// The requests whose first screen is the answer: the read runs, the change is at its
/// confirmation or at the question for its one missing value.
fn direct(v: &serde_json::Value) -> i64 {
    ["RunRead", "Confirm", "FillIn"]
        .iter()
        .map(|k| v["states"][k].as_i64().unwrap_or(0))
        .sum()
}

/// Trained model: 94 of the 131 easy requests opened with their answer before the rules of
/// 2026-11-24, 113 did after them and 116 do now that a similar pair is settled by what the request says (105 reads run, 7 confirmations, 4 questions), and no candidate shown as
/// certain is wrong, so each of the 113 is the action the request means.
#[test]
fn the_easy_requests_open_with_their_answer() {
    let v = sim("hammer-ft3");
    assert_eq!(n(&v, "requests"), 131);
    assert_eq!(direct(&v), 116, "{v}");
    assert_eq!(v["states"]["RunRead"], 105, "{v}");
    for k in [
        "wrong_read",
        "wrong_change",
        "wrong_destructive",
        "unserved_certain_read",
        "unserved_certain_change",
    ] {
        assert_eq!(n(&v, k), 0, "{k}: {v}");
    }
}

/// Untrained model: 90 before, 106 now. Its one wrong read shown as certain is there before and
/// after (`add user maria`: the model answers the list of users, a read behind a change of its
/// module in the embedding ranking), and nothing wrong is certain for a change.
#[test]
fn the_untrained_model_gains_without_a_new_wrong_candidate() {
    let v = sim("hammer-q4-ask");
    assert_eq!(n(&v, "requests"), 131);
    let wrong = n(&v, "wrong_read");
    assert!(direct(&v) - wrong >= 106, "{v}");
    assert!(wrong <= 1, "{v}");
    for k in [
        "wrong_change",
        "wrong_destructive",
        "unserved_certain_read",
        "unserved_certain_change",
    ] {
        assert_eq!(n(&v, k), 0, "{k}: {v}");
    }
}

/// Round four, trained model, after a similar pair is settled by what the request itself says
/// (2026-11-25): 116 of the 131 open with their answer (105 reads run, 8 confirmations, 3
/// questions; 113 before), and nothing shown as certain is wrong.
#[test]
fn round_four_easy_requests_open_with_their_answer() {
    let v = sim("hammer-ft4");
    assert_eq!(n(&v, "requests"), 131);
    assert_eq!(direct(&v), 116, "{v}");
    assert_eq!(v["states"]["RunRead"], 105, "{v}");
    for k in [
        "wrong_read",
        "wrong_change",
        "wrong_destructive",
        "unserved_certain_read",
        "unserved_certain_change",
    ] {
        assert_eq!(n(&v, k), 0, "{k}: {v}");
    }
}

/// Round four, untrained model: 108 open with their answer (96 reads, 7 confirmations, 5
/// questions; 107 before). The wrong read of `add user maria` is gone: a read does not pass
/// behind a change of its module for an order.
#[test]
fn round_four_untrained_easy_requests_have_no_wrong_certain_candidate() {
    let v = sim("hammer-q4-r4");
    assert_eq!(n(&v, "requests"), 131);
    assert_eq!(direct(&v), 108, "{v}");
    for k in [
        "wrong_read",
        "wrong_change",
        "wrong_destructive",
        "unserved_certain_read",
        "unserved_certain_change",
    ] {
        assert_eq!(n(&v, k), 0, "{k}: {v}");
    }
}
