//! The which-module question: a request that fits several modules of one family ("remove firefox":
//! Alpine packages, Flatpak, Nix) is answered with one line for each module of the family and
//! nothing else, the most likely first. A tester saw the three right lines followed by "The Flatpak
//! remotes" and "Remove an Alpine package repository".

mod support;
use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const REMOVE: &str = r#"{"module":"packages_apk","request":"remove firefox","answer":{"action":"remove_apk","package":"firefox"}}
{"module":"packages_flatpak","request":"remove firefox","answer":{"action":"remove_flatpak","app_id":"firefox"}}
{"module":"packages_nix","request":"remove firefox","answer":{"action":"remove_nix","package":"firefox"}}
"#;

fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| {
            l.split_once(". ")
                .is_some_and(|(n, _)| n.parse::<u8>().is_ok())
        })
        .collect()
}

#[test]
fn one_line_for_each_module_and_nothing_else() {
    let t = ask(BIN, REMOVE, "{}", "remove firefox\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    let l = lines(&t[0].text);
    assert_eq!(l.len(), 3, "{}", t[0].text);
    for word in ["Alpine", "Flatpak", "Nix"] {
        assert_eq!(l.iter().filter(|x| x.contains(word)).count(), 1, "{l:?}");
    }
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

/// The package is installed in one of the three (the system lists it there): that line is first,
/// whatever the order of the other signals.
#[test]
fn the_module_where_the_system_lists_the_name_comes_first() {
    for (key, word) in [
        ("list_apk.packages", "Alpine"),
        ("list_installed.packages", "Nix"),
    ] {
        let lists = format!(r#"{{"{key}": [{{"name": "firefox", "value": "firefox"}}]}}"#);
        let t = ask(BIN, REMOVE, &lists, "remove firefox\n");
        let l = lines(&t[0].text);
        assert_eq!(l.len(), 3, "{}", t[0].text);
        assert!(
            l[0].contains(word) && l[0].contains("firefox"),
            "{key}: {l:?}"
        );
    }
}

/// A module the model has no answer for keeps its line, after the answers: the person may mean it
/// all the same (the model answers nothing for Bluetooth when the wireless is to be turned off).
#[test]
fn a_module_without_an_answer_keeps_its_line_after_the_answers() {
    let p = r#"{"module":"packages_apk","request":"update firefox","answer":{"action":"upgrade_apk_package","package":"firefox"}}
{"module":"packages_flatpak","request":"update firefox","answer":{"action":"none"}}
{"module":"packages_nix","request":"update firefox","answer":{"action":"upgrade_nix","package":"firefox"}}
"#;
    let t = ask(BIN, p, "{}", "update firefox\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    let l = lines(&t[0].text);
    assert_eq!(l.len(), 3, "{}", t[0].text);
    assert!(l[2].contains("Flatpak"), "{l:?}");
    assert!(!l[..2].iter().any(|x| x.contains("Flatpak")), "{l:?}");
}

/// The pick goes on as every pick does: the confirmation of that module's action.
#[test]
fn a_pick_opens_the_confirmation_of_its_module() {
    let lists = r#"{"list_apk.packages": [{"name": "firefox", "value": "firefox"}]}"#;
    let t = ask(BIN, REMOVE, lists, "remove firefox\n1\n");
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(
        t[1].text.contains("Alpine") && t[1].text.contains("firefox"),
        "{}",
        t[1].text
    );
    assert!(t.iter().all(|x| x.calls.is_empty()));
}
