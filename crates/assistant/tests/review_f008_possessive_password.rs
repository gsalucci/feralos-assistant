//! Router defect found by the adversarial review of the engine (finding F008).
//! The model's answers come from files, so no test needs a model, a clock or a network.

mod support;

use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const LISTS: &str = r#"{
 "list_users.users": [{"name": "alice", "value": 1001}, {"name": "bob", "value": 1002}]
}"#;

/// A request with no model answer at all: only the router speaks. A request that names a password
/// and gives none gets the hidden prompt first (Rule S); the value typed there, the request is read
/// as it was, and that reply is the one returned.
fn first(request: &str) -> support::Turn {
    let mut t = ask(BIN, "", LISTS, &format!("{request}\nZq9typedPw\n"));
    if t[0].state == "Secret" { t.remove(1) } else { t.remove(0) }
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

/// Second review, finding 4: the owner of a possessive is a person only when the system lists that
/// name. The password of a website, a program or a device is no account of this computer: the
/// users module must not take it (it had been declined before the possessive was let through).
#[test]
fn the_password_of_another_thing_is_no_users_request() {
    for request in [
        "change github's password",
        "change firefox's password",
        "change netflix's password",
        "change steam's password",
        "change the bank's password",
        "change the website's password",
        "change postgres's password",
        "change mysql's root password",
        "change the router's admin password",
    ] {
        let t = first(request);
        assert_eq!(t.state, "OutOfScope", "{request}: {}", t.text);
        assert!(!t.text.contains("Set a new password"), "{request}: {}", t.text);
    }
}

/// With no user list (the daemon cannot give it) nobody is known as a person.
#[test]
fn without_a_user_list_no_possessive_owner_is_a_person() {
    let t = ask(BIN, "", "{}", "change alice's password\nZq9typedPw\n");
    assert_eq!(t[0].state, "Secret", "{}", t[0].text);
    assert_eq!(t[1].state, "OutOfScope", "{}", t[1].text);
}
