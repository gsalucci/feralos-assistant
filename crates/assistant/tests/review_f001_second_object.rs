//! Finding F001 of the adversarial review of the engine: "install hello and ripgrep with nix",
//! answered by the install of `hello`, was a single certain install of `hello`; `ripgrep` was
//! dropped without a question. A name the request joins to one the answer carries, and the answer
//! leaves out, makes the candidate a choice, whatever reading stands in for the embedding.

mod support;

use support::{ask, ask_ranked};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

fn proposal(module: &str, request: &str, answer: serde_json::Value) -> String {
    format!(
        "{}\n",
        serde_json::json!({"module": module, "request": request, "answer": answer})
    )
}

fn ranking(request: &str, actions: &[&str]) -> String {
    format!("{}\n", serde_json::json!({"request": request, "ranking": actions}))
}

/// The review's own repro: the embedding ranking names no install, so the code reading stands in.
#[test]
fn two_packages_and_one_answer_is_a_choice_not_a_certain_install() {
    for (module, request, answer, rank) in [
        (
            "packages_nix",
            "install hello and ripgrep with nix",
            serde_json::json!({"action": "install_nix", "package": "hello"}),
            ["list_installed_nix", "search_nix"],
        ),
        (
            "packages_apk",
            "install thunderbird and firefox from alpine",
            serde_json::json!({"action": "install_apk", "package": "thunderbird"}),
            ["list_apk", "search_apk"],
        ),
    ] {
        let p = proposal(module, request, answer);
        let t = ask_ranked(BIN, &p, Some(&ranking(request, &rank)), "{}", &format!("{request}\n"));
        assert_ne!(t[0].state, "Confirm", "{request}: {}", t[0].text);
        assert!(t.iter().all(|x| x.calls.is_empty()), "{request}");
    }
}

/// The same when the embedding reading agrees with the answer.
#[test]
fn the_embedding_agreeing_does_not_make_the_dropped_name_certain() {
    let request = "install hello and ripgrep with nix";
    let p = proposal(
        "packages_nix",
        request,
        serde_json::json!({"action": "install_nix", "package": "hello"}),
    );
    let t = ask(BIN, &p, "{}", &format!("{request}\n"));
    assert_ne!(t[0].state, "Confirm", "{}", t[0].text);
}

/// One name next to words the templates know ("and then show the list") names no second object,
/// but it is a second clause: `then`, `show` and `list` are words no part of the install accounts
/// for (one accounting rule for every change, 2026-11-25), so the request is no certain install.
/// The plain request stays one; since the grammar of a certain request (2026-11-26) the name of the
/// manager after the order and a closing courtesy after a comma ask (they were certain before).
#[test]
fn a_second_clause_of_known_words_asks_and_the_plain_install_stays_certain() {
    let answer = serde_json::json!({"action": "install_nix", "package": "hello"});
    for (request, wanted) in [
        ("install hello with nix and then show the list", "Choose"),
        // (since the eleventh round `hello`, a name no list holds, is hidden from the model; since 2026-11-29 the
        // code carries the typed word into the call, so the order is certain and goes to its confirmation, and the
        // name of the manager after the order is part of it)
        ("nix install hello", "Confirm"),
        ("install the nix package hello", "Confirm"),
        ("install hello with nix", "Confirm"),
        ("install hello with nix, thanks", "Choose"),
    ] {
        let p = proposal("packages_nix", request, answer.clone());
        let t = ask(BIN, &p, "{}", &format!("{request}\n"));
        assert_eq!(t[0].state, wanted, "{request}: {}", t[0].text);
    }
}
