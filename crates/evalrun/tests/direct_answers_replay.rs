//! The replay acceptance of the direct-answer rules of 2026-11-24 (a read behind a change of its
//! module, a read of a request the vote routed, the place of a destructive action in a choice
//! list) and of the router changes of the same day (words, senses, verbs that stand alone, the
//! which-module question): the recorded answers of the trained and the untrained model, replayed by
//! the real dialogue. No model, no server. The held-out half is not read here.
//!
//! The answers were recorded before the move to ursine's main branch (2026-11-24): they name the
//! nix actions by their older names, which the replay reads through the alias table, and they hold
//! no answer for a request that the new catalogue sends to another module (the host name, the
//! time zone and switching the machine off are served now). Those requests are counted here, by
//! set, until the answers are recorded again after the next training round.
//! The family question (a declined request whose three best embedding actions lie in one family)
//! adds ten of them on the development set: four requests asked of the other modules of their
//! family, recorded for the two current models only.
//! The place-noun rule (`~filler:`) adds two more on the development set: a request to add a
//! program "to this system" is now asked of the apk and nix modules too.
//! Taking `device` and `machine` out of the place nouns and keeping the packages question when an
//! outside module scores inside the band adds four more on the threshold set.

use std::path::Path;
use std::process::Command;

fn sim(tag: &str, set: &str, unrecorded: u64) -> serde_json::Value {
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
    assert_eq!(
        v["missing_answers"], unrecorded,
        "{tag} {set}: {}",
        v["missing"]
    );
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
    // tag, set, wrong reads, wrong changes, unserved reads, unserved changes, requests the
    // router now sends to a module they were not recorded for (four more on dev and two more on
    // threshold since an identifier, a device path or a snapshot name scores for its module, and one more on threshold since the name of a package manager routes its request; two more on dev and six more on threshold since the package managers are asked among by the group's own scores; two more on threshold since the initial ramdisk, partition and snapshot words count only in their own sense and the daemon status has its everyday words; one fewer on threshold since `build` is no word of the daemon status again)
    for (tag, set, reads, changes, unserved_reads, unserved_changes, unrecorded) in [
        ("hammer-ft3", "dev", 0, 0, 0, 0, 18),
        ("hammer-ft3", "threshold", 2, 0, 0, 0, 13),
        ("hammer-q4-ask", "dev", 3, 0, 1, 0, 18),
        ("hammer-q4-ask", "threshold", 1, 1, 0, 0, 13),
    ] {
        let v = sim(tag, set, unrecorded);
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
/// of the direct answers is wrong. The time zone can be set since ursine's main branch but not
/// read: "what time zone am I in" is no longer out of scope, it opens with a list to choose from
/// that offers setting the time zone, and nothing is certain or run for it.
#[test]
fn eleven_of_the_live_requests_get_a_direct_answer() {
    let v = sim("hammer-ft3", "live", 0);
    let state = |k: &str| v["states"][k].as_i64().unwrap_or(0);
    assert_eq!(n(&v, "requests"), 22);
    assert!(state("RunRead") >= 9, "{v}");
    assert!(
        state("RunRead") + state("Confirm") + state("FillIn") >= 11,
        "{v}"
    );
    assert_eq!(state("OutOfScope"), 0, "{v}");
    assert_eq!(
        n(&v, "act"),
        21,
        "the time zone question stays a request no action serves"
    );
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
/// everything"); the hostname is served since ursine's main branch (`set_hostname`): the request
/// reaches the system module, for which no answer is recorded yet, so it opens with the list to
/// choose from, which offers the action; nothing wrong is certain.
#[test]
fn the_requests_of_round_three_reach_their_module() {
    let v = sim("hammer-ft3", "live-b", 1);
    let state = |k: &str| v["states"][k].as_i64().unwrap_or(0);
    assert_eq!(n(&v, "requests"), 15);
    assert_eq!(n(&v, "act"), 15, "every request of the file is served now");
    assert_eq!(state("OutOfScope"), 0, "{v}");
    // 3 since the packages question was asked on a near tie (group ratio 0.65): a read that ran before is now that question
    assert!(state("RunRead") >= 3, "{v}");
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
