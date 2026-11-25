//! Router defect found by the adversarial review of the engine (finding F007).
//! The model's answers come from files, so no test needs a model, a clock or a network.

mod support;

use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

/// A request with no model answer at all: only the router speaks.
fn first(request: &str) -> support::Turn {
    ask(BIN, "", "{}", &format!("{request}\n")).remove(0)
}

/// F007: a request no module serves must not run a Nix read because the word `profile` is in the
/// Nix module's text (a profile picture, the profile of a browser).
#[test]
fn a_profile_that_is_no_nix_profile_runs_no_nix_read() {
    for request in [
        "change the profile picture",
        "change my firefox profile",
        "show me the profile photo",
    ] {
        let t = first(request);
        assert!(t.calls.is_empty(), "{request}: {}", t.text);
        assert!(!t.text.contains("Nix"), "{request}: {}", t.text);
    }
}

/// The Nix profile itself is still read.
#[test]
fn the_nix_profile_is_still_a_nix_profile() {
    let t = first("what is in my nix profile");
    assert!(t.text.contains("Nix"), "{}", t.text);
}

