//! Router defect found by the adversarial review of the engine (finding F008).
//! The model's answers come from files, so no test needs a model, a clock or a network.

mod support;

use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

/// A request with no model answer at all: only the router speaks.
fn first(request: &str) -> support::Turn {
    ask(BIN, "", "{}", &format!("{request}\n")).remove(0)
}

/// F008: a name between the verb and `password` is the user whose password it is: the users
/// module, not out of scope. The request reaches the router with the name hidden.
#[test]
fn a_password_of_a_named_person_is_the_users_module() {
    for request in [
        "change alice's password",
        "set alice's password",
        "reset bob's password",
        "change my password",
    ] {
        let t = first(request);
        assert_ne!(t.state, "OutOfScope", "{request}: {}", t.text);
        assert!(t.text.contains("password"), "{request}: {}", t.text);
    }
}

