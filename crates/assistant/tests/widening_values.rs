//! Round 14: an optional value that widens a destructive or system-wide change (`widens` of `structure.json`) comes
//! from the person's own phrase only. A loose cue word of the request (`delete` of `delete the user bob`) and the
//! model's proposal never ground it; the safe default is then asked, never the wide value.
use assistant::ground::evaluate;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

mod support;
use support::cat;

/// (action, the widening argument, the other arguments proposed, a request that says the action but not the wide value,
/// a request that says the wide value in the person's own phrase)
fn families() -> Vec<(&'static str, &'static str, Value, &'static str, &'static str)> {
    vec![
        ("delete_user", "remove_files", json!({"name": "bob"}), "delete user bob", "delete user bob and their files"),
        ("upgrade_nix", "all", json!({}), "upgrade nix packages everything now", "upgrade all packages in nix"),
        ("add_nix_repository", "system", json!({"name": "x", "url": "https://git.example/repo"}), "add the nix repository x https://git.example/repo, a global one, shared", "add the nix repository x https://git.example/repo for the whole system"),
        ("install_flatpak", "system", json!({"app": "org.gnome.Calculator", "remote": "flathub"}), "install the flatpak org.gnome.Calculator from flathub for everyone", "install the flatpak org.gnome.Calculator from flathub for the whole system"),
        ("add_flatpak_remote", "system", json!({"name": "flathub", "url": "https://flathub.example/repo"}), "add the flatpak remote flathub https://flathub.example/repo, global and shared", "add the flatpak remote flathub https://flathub.example/repo for the whole system"),
    ]
}

fn sent(action: &str, arg: &str, others: &Value, line: &str) -> Option<Value> {
    let c = cat();
    let a = c.action(action).unwrap_or_else(|| panic!("{action}"));
    let mut proposed = assistant::catalog::Args::new();
    for (k, v) in others.as_object().unwrap() {
        proposed.insert(k.clone(), v.clone());
    }
    let wide = a.arg(arg).unwrap().widens.clone().unwrap_or_else(|| panic!("{action}.{arg} widens nothing"));
    proposed.insert(arg.into(), wide);
    evaluate(&c, a, &proposed, line, &StaticLists(Default::default())).sent.get(arg).cloned()
}

#[test]
fn a_wide_value_the_model_proposed_is_not_sent_unless_the_person_said_it() {
    for (action, arg, others, loose, phrase) in families() {
        assert_eq!(sent(action, arg, &others, loose), None, "{action}.{arg}: {loose:?}");
        assert!(sent(action, arg, &others, phrase).is_some(), "{action}.{arg}: {phrase:?}");
    }
}

#[test]
fn every_argument_that_widens_is_in_this_test() {
    let c = cat();
    let mut marked: Vec<String> = c
        .actions().iter()
        .flat_map(|a| a.args.iter().filter(|x| x.widens.is_some()).map(move |x| format!("{}.{}", a.name, x.name)))
        .collect();
    marked.sort();
    let mut tested: Vec<String> = families().iter().map(|f| format!("{}.{}", f.0, f.1)).collect();
    tested.sort();
    assert_eq!(marked, tested);
}
