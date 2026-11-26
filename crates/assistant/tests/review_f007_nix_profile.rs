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


/// Second review, finding 3: the word `profile` of the AppArmor module made "set the power
/// profile to performance" or "change my user profile picture" a read of the AppArmor status when
/// the model answered that read (the Nix profile line had taken the Nix score away, so AppArmor
/// won). The word counts for AppArmor and for Nix only next to a word of that module; no module
/// read runs for a profile that is none of theirs, whatever the model answers.
#[test]
fn a_profile_that_is_no_module_profile_runs_no_read_whatever_the_model_answers() {
    for request in [
        "change my user profile picture",
        "set the power profile to performance",
        "is my profile picture set",
        "show my profile settings",
        "change the profile picture",
        "change my firefox profile",
        "show me the profile photo",
        // third review: a list of compounds missed every profile it did not name
        "set the power plan profile to balanced",
        "set the fan profile to quiet",
        "set the icc profile for my screen",
        "set the camera profile",
        "set the cpu profile to powersave",
        "check alice's profile",
        "check my edge profile",
        "status of my edge profile",
    ] {
        for (module, answer) in [
            ("apparmor", serde_json::json!({"action": "apparmor_status"})),
            ("packages_nix", serde_json::json!({"action": "list_installed_nix"})),
            ("network", serde_json::json!({"action": "get_network"})),
        ] {
            let p = format!(
                "{}\n",
                serde_json::json!({"module": module, "request": request, "answer": answer})
            );
            let t = ask(BIN, &p, "{}", &format!("{request}\n")).remove(0);
            assert!(t.calls.is_empty(), "{module}: {request}: {}", t.text);
            assert_ne!(t.state, "RunRead", "{module}: {request}: {}", t.text);
        }
    }
}

/// The AppArmor profile itself is still read: named with an AppArmor word, or by the shape of its
/// name (the path of its program).
#[test]
fn an_apparmor_profile_is_still_an_apparmor_profile() {
    // (`which apparmor profiles are enforcing` ran the read before the grammar of a certain request:
    // `enforcing` has no place in a look)
    for request in [
        "which apparmor profiles",
        "show the apparmor profiles",
    ] {
        let p = format!(
            "{}\n",
            serde_json::json!({"module": "apparmor", "request": request,
                "answer": {"action": "apparmor_status"}})
        );
        let t = ask(BIN, &p, "{}", &format!("{request}\n")).remove(0);
        assert_eq!(t.state, "RunRead", "{request}: {}", t.text);
    }
    // the name of one profile (`usr.bin.foo`) is a word nothing in the system knows, and the status
    // read shows all of them: since the one accounting rule it is a choice, but of the AppArmor
    // actions, not of the Nix profile (the wording `show the profile usr.bin.foo` ran the status read)
    let request = "show the profile usr.bin.foo";
    let p = format!(
        "{}\n",
        serde_json::json!({"module": "apparmor", "request": request,
            "answer": {"action": "apparmor_status"}})
    );
    let t = ask(BIN, &p, "{}", &format!("{request}\n")).remove(0);
    assert_eq!(t.state, "Choose", "{request}: {}", t.text);
    assert!(t.text.contains("AppArmor"), "{request}: {}", t.text);
    assert!(!t.text.contains("Nix"), "{request}: {}", t.text);
    // a path the status read does not carry makes it a choice, but of the AppArmor actions
    let request = "show the profile of /usr/bin/foo";
    let p = format!(
        "{}\n",
        serde_json::json!({"module": "apparmor", "request": request,
            "answer": {"action": "apparmor_status"}})
    );
    let t = ask(BIN, &p, "{}", &format!("{request}\n")).remove(0);
    assert!(t.text.contains("AppArmor"), "{request}: {}", t.text);
}
