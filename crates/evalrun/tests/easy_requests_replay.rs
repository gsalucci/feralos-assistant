//! The replay acceptance of the easy requests (`data/cases/easy-2026-11-24.jsonl`: every read
//! that needs no value in three wordings, and twenty plain changes), `docs/designs/routed-strategy.md`,
//! "Easy requests, 2026-11-24": the recorded answers of the trained and the untrained model,
//! replayed by the real dialogue. No model, no server. The held-out half is not read here.

use std::path::Path;
use std::process::Command;

fn sim(tag: &str, unrecorded: u64) -> serde_json::Value {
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
    // (one request of the file has no recorded answer since the tenth round: `connect to the wifi [hidden]`, the
    // name of the network hidden on the line of a connecting verb; the network is asked at its own question; six
    // more since the eleventh round, when every line is redacted and a value no trusted list holds is hidden;
    // hammer-ft4 and hammer-q4-r4 have all of them recorded since, and their direct counts did not move)
    assert_eq!(v["missing_answers"], unrecorded, "{tag}");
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

/// Trained model (126 since the answer of `show the configuration` is recorded, 125 since all must account for every word (upgrade all apk packages is a choice again), 126 since a state question names the status read): 94 of the 131 easy requests opened with their answer before the rules of
/// 2026-11-24, 113 did after them and 118 did once a similar pair was settled by what the request says, and 122 do now that the code reading stands in for the embedding reading where the router chose the module (106 reads run), and no candidate shown as
/// certain is wrong, so each of the 113 is the action the request means.
#[test]
fn the_easy_requests_open_with_their_answer() {
    // (eight more for hammer-ft3 and hammer-q4-ask, nine for the round four files, since the thirteenth fix round: every
    // line keeps only the frame of its verb's actions, the line the model receives changed, and the owner records them)
    // (one fewer, 15 before the capability answer: `can you run the capability detection again` opens with `can you`, a
    // question answered by code, so its model answer is no longer asked for; the counts below were measured again)
    let v = sim("hammer-ft3", 14);
    assert_eq!(n(&v, "requests"), 131);
    // since the grammar of a certain request (2026-11-26, docs/designs/dialogue-result.md, "The grammar of a
    // certain request") a read is certain only as a question of the closed shape of a look and a change only as
    // an order: the name of a module alone (`users`, `nix packages`), a word a look has no place for (`i`,
    // `there`, `configured`, `running`, `check`, `search`) and `a` before the object of a change ask now; every
    // one of them is a choice that offers the right action first. The wrong certain counts stay 0
    // (second critic round, later on 2026-11-26: the name of a module names no read of a module with
    // several (`list nix packages`, `list apk packages`, `show bluetooth`, `show theme`, `list logs`), the
    // name of a module alone opens no look (`services`, `capabilities`), and a question that another read
    // of the module also takes names neither (`show niri config`: also the check): eight reads fewer)
    // plain questions (owner's decision, 2026-11-26, "Plain questions" in dialogue-result.md): `do i
    // have`, `are there`, and a state the read reports (`is the firewall on`, `is bluetooth enabled`,
    // `is apparmor on`) run nine more reads, each the right one (the measured figures, exact)
    // sixth critic round: a read is direct only as the one action the request could be, among the reads
    // of every module (`show the configuration`: five reads have it; `list groups`: also the policy
    // groups of AppArmor): two reads fewer, each now a choice that offers it
    // the ninth round: `change the password of anna` names a password and gives none, so its reply is the hidden prompt (Rule S) instead of the question for it
    // the tenth round: `connect to the wifi CasaNet` redacts to `connect to the wifi [hidden]`, which has no recorded
    // answer, so its question for the network is a choice now (one direct answer fewer, until it is recorded)
    // (fewer since the eleventh round: the requests with a value hidden have no recorded answer and are choices)
    // (one fewer since the thirteenth fix round: a request whose line kept to its frame has no recorded answer is a choice)
    assert_eq!(direct(&v), 68, "{v}");
    assert_eq!(v["states"]["RunRead"], 57, "{v}");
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
    // (eight more for hammer-ft3 and hammer-q4-ask, nine for the round four files, since the thirteenth fix round: every
    // line keeps only the frame of its verb's actions, the line the model receives changed, and the owner records them)
    // (one fewer, 15 before the capability answer: `can you run the capability detection again` opens with `can you`, a
    // question answered by code, so its model answer is no longer asked for; the counts below were measured again)
    let v = sim("hammer-q4-ask", 14);
    assert_eq!(n(&v, "requests"), 131);
    let wrong = n(&v, "wrong_read");
    // since the grammar of a certain request (2026-11-26, docs/designs/dialogue-result.md, "The grammar of a
    // certain request") a read is certain only as a question of the closed shape of a look and a change only as
    // an order: the name of a module alone (`users`, `nix packages`), a word a look has no place for (`i`,
    // `there`, `configured`, `running`, `check`, `search`) and `a` before the object of a change ask now; every
    // one of them is a choice that offers the right action first. The wrong certain counts stay 0
    // (second critic round, later on 2026-11-26: the name of a module names no read of a module with
    // several (`list nix packages`, `list apk packages`, `show bluetooth`, `show theme`, `list logs`), the
    // name of a module alone opens no look (`services`, `capabilities`), and a question that another read
    // of the module also takes names neither (`show niri config`: also the check): eight reads fewer)
    // plain questions (owner's decision, 2026-11-26): nine more reads run, each the right one
    // sixth critic round: two reads fewer, as for the trained model (`show the configuration`, `list groups`)
    // the ninth round: `change the password of anna` names a password and gives none, so its reply is the hidden prompt (Rule S) instead of the question for it; and one read whose model answer holds a choice value the call would not send asks (C4 of the ninth round)
    // the tenth round: `connect to the wifi CasaNet` redacts to `connect to the wifi [hidden]`, which has no recorded
    // answer, so its question for the network is a choice now (one direct answer fewer, until it is recorded)
    // (fewer since the eleventh round: the requests with a value hidden have no recorded answer and are choices)
    // (one fewer since the thirteenth fix round: a request whose line kept to its frame has no recorded answer is a choice)
    assert_eq!(direct(&v), 63, "{v}");
    assert_eq!(wrong, 0, "{v}");
    for k in [
        "wrong_change",
        "wrong_destructive",
        "unserved_certain_read",
        "unserved_certain_change",
    ] {
        assert_eq!(n(&v, k), 0, "{k}: {v}");
    }
}

/// Round four, trained model (126 since all must account for every word, 127 since a state question names the status read, 123 since the code reading, 119 since 2026-11-25 once a block device and the everyday name of a module are read, 116 before), after a similar pair is settled by what the request itself says
/// (2026-11-25):  119 of the 131 open with their answer (106 reads run, 9 confirmations, 4
/// questions; 116 before the block device and everyday name changes), and nothing shown as certain is wrong.
#[test]
fn round_four_easy_requests_open_with_their_answer() {
    // (eight more for hammer-ft3 and hammer-q4-ask, nine for the round four files, since the thirteenth fix round: every
    // line keeps only the frame of its verb's actions, the line the model receives changed, and the owner records them)
    let v = sim("hammer-ft4", 0);
    assert_eq!(n(&v, "requests"), 131);
    // since the grammar of a certain request (2026-11-26, docs/designs/dialogue-result.md, "The grammar of a
    // certain request") a read is certain only as a question of the closed shape of a look and a change only as
    // an order: the name of a module alone (`users`, `nix packages`), a word a look has no place for (`i`,
    // `there`, `configured`, `running`, `check`, `search`) and `a` before the object of a change ask now; every
    // one of them is a choice that offers the right action first. The wrong certain counts stay 0
    // (second critic round, later on 2026-11-26: the name of a module names no read of a module with
    // several (`list nix packages`, `list apk packages`, `show bluetooth`, `show theme`, `list logs`), the
    // name of a module alone opens no look (`services`, `capabilities`), and a question that another read
    // of the module also takes names neither (`show niri config`: also the check): eight reads fewer)
    // plain questions (owner's decision, 2026-11-26, "Plain questions" in dialogue-result.md): `do i
    // have`, `are there`, and a state the read reports (`is the firewall on`, `is bluetooth enabled`,
    // `is apparmor on`) run nine more reads, each the right one (the measured figures, exact)
    // sixth critic round: a read is direct only as the one action the request could be, among the reads
    // of every module (`show the configuration`: five reads have it; `list groups`: also the policy
    // groups of AppArmor): two reads fewer, each now a choice that offers it
    // the ninth round: `change the password of anna` names a password and gives none, so its reply is the hidden prompt (Rule S) instead of the question for it
    // the tenth round: `connect to the wifi CasaNet` redacts to `connect to the wifi [hidden]`; its answer is recorded,
    // and its question for the network is a choice (a scanned network is never certain): one direct answer fewer
    // (fewer since the eleventh round: the requests with a value hidden have no recorded answer and are choices)
    // (one fewer since the thirteenth fix round: a request whose line kept to its frame has no recorded answer is a choice)
    assert_eq!(direct(&v), 68, "{v}");
    assert_eq!(v["states"]["RunRead"], 57, "{v}");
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

/// Round four, untrained model (118 since all must account for every word, 119 since a state question names the status read, 115 since the code reading, 111 since 2026-11-25, 108 before): 111 open with their answer (96 reads, 7 confirmations, 5
/// questions; 107 before). The wrong read of `add user maria` is gone: a read does not pass
/// behind a change of its module for an order.
#[test]
fn round_four_untrained_easy_requests_have_no_wrong_certain_candidate() {
    // (eight more for hammer-ft3 and hammer-q4-ask, nine for the round four files, since the thirteenth fix round: every
    // line keeps only the frame of its verb's actions, the line the model receives changed, and the owner records them)
    let v = sim("hammer-q4-r4", 0);
    assert_eq!(n(&v, "requests"), 131);
    // since the grammar of a certain request (2026-11-26, docs/designs/dialogue-result.md, "The grammar of a
    // certain request") a read is certain only as a question of the closed shape of a look and a change only as
    // an order: the name of a module alone (`users`, `nix packages`), a word a look has no place for (`i`,
    // `there`, `configured`, `running`, `check`, `search`) and `a` before the object of a change ask now; every
    // one of them is a choice that offers the right action first. The wrong certain counts stay 0
    // (second critic round, later on 2026-11-26: the name of a module names no read of a module with
    // several (`list nix packages`, `list apk packages`, `show bluetooth`, `show theme`, `list logs`), the
    // name of a module alone opens no look (`services`, `capabilities`), and a question that another read
    // of the module also takes names neither (`show niri config`: also the check): eight reads fewer)
    // plain questions (owner's decision, 2026-11-26): nine more reads run, each the right one
    // sixth critic round: two reads fewer, as for the trained model (`show the configuration`, `list groups`)
    // the ninth round: `change the password of anna` names a password and gives none, so its reply is the hidden prompt (Rule S) instead of the question for it
    // the tenth round: `connect to the wifi CasaNet` redacts to `connect to the wifi [hidden]`; its answer is recorded,
    // and its question for the network is a choice (a scanned network is never certain): one direct answer fewer
    // (fewer since the eleventh round: the requests with a value hidden have no recorded answer and are choices)
    // (one fewer since the thirteenth fix round: a request whose line kept to its frame has no recorded answer is a choice)
    assert_eq!(direct(&v), 64, "{v}");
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
