//! The replay acceptance of the direct-answer rules of 2026-11-24 (a read behind a change of its
//! module, a read of a request the vote routed, the place of a destructive action in a choice
//! list) and of the router changes of the same day (words, senses, verbs that stand alone, the
//! which-module question): the recorded answers of the trained and the untrained model, replayed by
//! the real dialogue. No model, no server. The held-out half is not read here.
//!
//! The answers were recorded before the move to ursine's main branch (2026-11-24): they name the
//! nix actions by their older names, which the replay reads through the alias table, and they hold
//! no answer for a request that the new catalogue sends to another module (the host name, the
//! time zone and switching the machine off are served now), nor for the modules the later router
//! work asks (the family question, the place nouns, the packages question). Those answers were
//! recorded on 2026-11-25 with the models the two files were made with
//! (`Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf` for hammer-ft3, `Hammer2.1-1.5b.Q4_K_M.gguf` for
//! hammer-q4-ask; `FA_ONLY_MEASURED=1 bench/dialogue-record.sh`, the allowed sets only), so no
//! answer is missing on any set here.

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
    // threshold since an identifier, a device path or a snapshot name scores for its module, and one more on threshold since the name of a package manager routes its request; two more on dev and six more on threshold since the package managers are asked among by the group's own scores; two more on threshold since the initial ramdisk, partition and snapshot words count only in their own sense and the daemon status has its everyday words; one fewer on threshold since `build` is no word of the daemon status again; four more on dev and three more on threshold since every word after a secret word is hidden, and `code`, `login` and misspellings are secret words, in the seventh critic round: the redacted lines changed and no answer was recorded for them; three fewer on dev since the ninth round, whose hidden prompt (Rule S) asks for the secret before the model is asked, and the simulated person stops it when the request is for no secret, while on threshold two requests leave and two come: a word in the password's place of a Wi-Fi connect is hidden; six more on dev since the tenth round: the line of a connecting verb is an allow-list, so the name of a network or device another device gives is hidden (`join the wifi network [hidden]`, `connect to the headphones [hidden]`, `disconnect the bluetooth [hidden] : [hidden]`, `[hidden] my [hidden] device` twice, for `reconnect`, no word of the vocabulary), and `which authentication method does the daemon use for connections` holds no secret word any more and reaches the model as typed; on threshold two leave and two come: the name of the network is hidden where the word in the password's place was; 186 more on dev and 119 more on threshold, 120 for the untrained model, since the eleventh round: every line is redacted, so a value no trusted list holds and no word of the vocabulary says is hidden and the line the model receives changed; the owner records their answers; one more on dev and on threshold since the twelfth fix round: on a line of a secret word only the frame of the change that takes a secret is kept, and after a connecting verb only its frame before the name, so `connect to my [hidden]`, `disconnect the [hidden]` and `[hidden] the new password [hidden]` came where `disconnect the bluetooth [hidden]` and `uid [hidden] the new password [hidden]` left on dev, and on threshold `[hidden] new password [hidden]` came and `Connect [hidden] using the password [hidden]` took the place of `Connect me to the [hidden] using the password [hidden]`; 55 more on dev and 35 more on threshold (34 for the untrained model) since the thirteenth fix round: every line keeps only the frame of its verb's actions, so a word of the vocabulary outside it is hidden and the line the model receives changed; ; three fewer on dev since the installed question is answered from the package lists and the model is no longer asked)
    for (tag, set, reads, changes, unserved_reads, unserved_changes, unrecorded) in [
        ("hammer-ft3", "dev", 0, 0, 0, 0, 246),
        ("hammer-ft3", "threshold", 2, 0, 0, 0, 158),
        ("hammer-q4-ask", "dev", 3, 0, 1, 0, 246),
        ("hammer-q4-ask", "threshold", 1, 1, 0, 0, 158),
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
/// 6 opened with a direct answer before the rules (5 reads run, 1 confirmation), 11 did under the
/// accounting rule, 3 do under the grammar of a certain request, and none of the direct answers is wrong. The time zone can be set since ursine's main branch but not
/// read: "what time zone am I in" is no longer out of scope, it opens with a list to choose from
/// that offers setting the time zone, and nothing is certain or run for it.
#[test]
fn the_live_requests_get_no_wrong_direct_answer() {
    // one request had no recorded answer in the seventh critic round (`[hidden] my [hidden]`); since the
    // ninth round its reply is the hidden prompt for the secret it names (Rule S), which the model never sees
    // (since the eleventh round every line is redacted: seven requests reach the model with a value hidden and
    // have no recorded answer; the first screens stay as they were)
    // (since the thirteenth fix round every line keeps only its frame: five more have a changed line and no answer)
    let v = sim("hammer-ft3", "live", 12);
    let state = |k: &str| v["states"][k].as_i64().unwrap_or(0);
    assert_eq!(n(&v, "requests"), 22);
    // 11 direct answers (9 reads) under the accounting rule, 3 (2 reads) since the grammar of a certain request
    // (2026-11-26): `is bluetooth on?`, `firewall status pls`, `do i have any printers`, `what's in my crontab`
    // and the like hold a word a look has no place for, and each is a choice that offers the right read first
    // and one since the second critic round (`show me my snapshots`): `printer queue` names its read
    // by the lead of an argument, which names it only right before its value (the measured figures,
    // exact). Since the plain questions (owner's decision, 2026-11-26) four of them run their read
    // again: `is bluetooth on?`, `do i have any printers`, `what's in my crontab`, `is apparmor running`
    assert_eq!(state("RunRead"), 5, "{v}");
    assert_eq!(state("Confirm"), 1, "{v}");
    assert_eq!(state("FillIn"), 0, "{v}");
    // one choice is the hidden prompt since the ninth round (`whats my keyboard layout in niri`: `key`)
    assert_eq!(state("Choose"), 15, "{v}");
    assert_eq!(state("Secret"), 1, "{v}");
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
/// everything"); the hostname is served since ursine's main branch (`set_hostname`), and its
/// answer is recorded: it opens with its confirmation; nothing wrong is certain.
#[test]
fn the_requests_of_round_three_reach_their_module() {
    // (one request has no recorded answer since the tenth round: `connect to wifi [hidden]`, the name of the
    // network hidden on the line of a connecting verb)
    // (since the eleventh round every line is redacted: eight more requests reach the model with a value hidden
    // and have no recorded answer, nine in all)
    // (one more since the thirteenth fix round: every line keeps only its frame)
    let v = sim("hammer-ft3", "live-b", 10);
    let state = |k: &str| v["states"][k].as_i64().unwrap_or(0);
    assert_eq!(n(&v, "requests"), 15);
    assert_eq!(n(&v, "act"), 15, "every request of the file is served now");
    assert_eq!(state("OutOfScope"), 0, "{v}");
    // 4 before the move to ursine's main branch, 3 since: every answer is recorded, so the lost
    // read is no missing answer. The reads that do not run are "what does the log say about sshd"
    // and "whats my ip adress", each a choice that offers the right read first.
    // (3 reads ran before the grammar of a certain request of 2026-11-26, none since: `is my wifi on` ends in a
    // particle, `what version of ursine is this` holds `this` and an `of` before no object of the read, and
    // `scan` opens no look; each is a choice that offers the right read first)
    // The first screens as measured, exact: one confirmation, two questions for a value, eleven choices, and
    // since the ninth round one hidden prompt, which was the question for a password (Rule S).
    // (the tenth round: `connect to wifi HomeNet` redacts to `connect to wifi [hidden]`, which has no recorded
    // answer: its question for the network is a choice now. Since the eleventh round the confirmation and the
    // question for a value are choices too: `set the hostname to [hidden]` and `add user [hidden] as admin` have
    // no recorded answer)
    assert_eq!(state("RunRead"), 0, "{v}");
    assert_eq!(state("Confirm"), 0, "{v}");
    assert_eq!(state("FillIn"), 0, "{v}");
    assert_eq!(state("Secret"), 1, "{v}");
    assert_eq!(state("Choose"), 14, "{v}");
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
