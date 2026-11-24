//! The replay acceptance of the direct-answer rules of 2026-11-24 (a read behind a change of its
//! module, a read of a request the vote routed, the place of a destructive action in a choice
//! list) and of the router changes of the same day (words, senses, verbs that stand alone, the
//! which-module question): the recorded answers of the trained and the untrained model, replayed by
//! the real dialogue. No model, no server. The held-out half is not read here.

use std::path::Path;
use std::process::Command;

fn sim(tag: &str, set: &str) -> serde_json::Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let answers = root.join(format!("results/dialogue/{tag}-answers.jsonl"));
    let out = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .current_dir(&root)
        .args(["dialogue", "sim", "--answers", answers.to_str().unwrap()])
        .args(["--set", set, "--threshold", "4.5", "--person", "careful"])
        .args(["--confirm", "every", "--decline", "choose", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap();
    assert_eq!(v["missing_answers"], 0, "{tag} {set}");
    v["careful"].clone()
}

fn n(v: &serde_json::Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or_else(|| panic!("no {k} in {v}"))
}

/// The limits of the change: no wrong destructive candidate shown as certain, and no more wrong
/// reads, wrong changes or unserved requests shown as certain than before it (the figures of
/// `results/dialogue/<tag>/summary-*-careful.md` as committed in 12d07a1, for the two models
/// recorded under the question form that names its action).
#[test]
fn wrong_certain_candidates_did_not_rise_on_the_tuning_sets() {
    // tag, set, wrong reads, wrong changes, unserved reads, unserved changes
    for (tag, set, reads, changes, unserved_reads, unserved_changes) in [
        ("hammer-ft3", "dev", 0, 0, 0, 0),
        ("hammer-ft3", "threshold", 2, 0, 0, 0),
        ("hammer-q4-ask", "dev", 3, 0, 1, 0),
        ("hammer-q4-ask", "threshold", 1, 1, 0, 0),
    ] {
        let v = sim(tag, set);
        assert_eq!(n(&v, "wrong_destructive"), 0, "{tag} {set}");
        assert!(n(&v, "wrong_read") <= reads, "{tag} {set}: {v}");
        assert!(n(&v, "wrong_change") <= changes, "{tag} {set}: {v}");
        assert!(
            n(&v, "unserved_certain_read") <= unserved_reads,
            "{tag} {set}: {v}"
        );
        assert!(
            n(&v, "unserved_certain_change") <= unserved_changes,
            "{tag} {set}: {v}"
        );
    }
}

/// The tester's 22 requests of 2026-11-24 (`data/cases/live-2026-11-24.jsonl`), trained model:
/// 6 opened with a direct answer before the rules (5 reads run, 1 confirmation), 11 do now, none
/// of the direct answers is wrong, and the time zone, which nothing serves, is out of scope.
#[test]
fn eleven_of_the_live_requests_get_a_direct_answer() {
    let v = sim("hammer-ft3", "live");
    let state = |k: &str| v["states"][k].as_i64().unwrap_or(0);
    assert_eq!(n(&v, "requests"), 22);
    assert!(state("RunRead") >= 9, "{v}");
    assert!(
        state("RunRead") + state("Confirm") + state("FillIn") >= 11,
        "{v}"
    );
    assert_eq!(state("OutOfScope"), 1, "{v}");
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

/// The tester's 15 requests of round three (`data/cases/live-2026-11-24-b.jsonl`), trained model.
/// Four of the six the router declined outright reach their module or the which-module question
/// ("whats my ip adress", "what version of ursine is this", "remove firefox", "update
/// everything"); the hostname, which nothing serves, stays out of scope; nothing wrong is certain.
#[test]
fn the_requests_of_round_three_reach_their_module() {
    let v = sim("hammer-ft3", "live-b");
    let state = |k: &str| v["states"][k].as_i64().unwrap_or(0);
    assert_eq!(n(&v, "requests"), 15);
    assert_eq!(state("OutOfScope"), 1, "{v}");
    assert!(state("RunRead") >= 4, "{v}");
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
