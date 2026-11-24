//! The move to ursine's main branch, in the evaluation tool: a case file and a recorded answer
//! written before ursine renamed its nix actions grade as before, through the alias table that
//! `toolgen` writes from ursine's own aliases; the family label of a case does not move.

use evalrun::case::{parse_cases, Expect};
use evalrun::grade::{grade, understand, Verdict};
use evalrun::testset::compute_families;
use serde_json::json;

fn tools() -> toolgen::ToolList {
    toolgen::load_tools(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/tools.json"),
    )
    .unwrap()
}

const OLD: &str = r#"{"id":"n1","family":"packages_nix/search/htop","request":"look for htop in nixpkgs","kind":"act","expect":[{"module":"packages_nix","action":{"action":"search","query":{"exact":"htop"}}}]}
{"id":"f1","family":"packages_flatpak/list_flatpak/true","request":"which flatpaks are installed system-wide","kind":"act","expect":[{"module":"packages_flatpak","action":{"action":"list_flatpak","system":{"exact":true}}}]}
{"id":"u1","family":"packages_nix/upgrade/true","request":"upgrade every nix package","kind":"act","expect":[{"module":"packages_nix","action":{"action":"upgrade","all":{"exact":true}}}]}"#;

#[test]
fn a_case_and_an_answer_with_the_older_name_grade_as_the_renamed_action() {
    let tools = tools();
    let cases = parse_cases(OLD).unwrap();
    let Expect::Act { action, .. } = &cases[0].expect[0] else {
        panic!("an act case")
    };
    assert_eq!(action, "search_nix", "the case reads as the current name");
    let step1 = r#"{"module": "packages_nix"}"#;
    for answer in [
        r#"{"action": "search", "query": "htop"}"#,
        r#"{"action": "search_nix", "query": "htop"}"#,
    ] {
        assert_eq!(
            grade(&cases[0], &tools, step1, Some(answer)),
            Verdict::Pass,
            "{answer}"
        );
    }
    // another action of the module is still wrong, under either name
    for answer in [
        r#"{"action": "install", "package": "htop"}"#,
        r#"{"action": "install_nix", "package": "htop"}"#,
    ] {
        assert_ne!(grade(&cases[0], &tools, step1, Some(answer)), Verdict::Pass);
    }
    // the validity layer by itself, as the gated pipeline calls it
    let old = json!({"action": "rollback", "generation": 7});
    let seen = understand("packages_nix", old.as_object().unwrap(), &tools).unwrap();
    assert_eq!(seen.action, "rollback_nix");
}

/// The label of a family was written with the name and the identifying parameter the action had
/// when the files were frozen. It keeps both, so a frozen file's stored families still equal the
/// computed ones although the action is renamed and its flag became optional.
#[test]
fn the_family_of_a_case_keeps_the_name_and_the_key_it_was_frozen_with() {
    let tools = tools();
    let cases = parse_cases(OLD).unwrap();
    let stored: Vec<&str> = cases.iter().map(|c| c.family.as_str()).collect();
    assert_eq!(compute_families(&cases, &tools), stored);
    // the tool list itself no longer calls these parameters identifying
    for (action, param) in [("list_flatpak", "system"), ("upgrade_nix", "all")] {
        let t = tools.iter().find(|t| t.action == action).unwrap();
        assert_eq!(t.identifying, None, "{action}");
        assert!(t.params.iter().any(|p| p.name == param && !p.required));
    }
}

/// A frozen case that expects the question for the scope of a Flatpak action was written when
/// ursine required `system`. It has a default now, so a call of that module that leaves the scope
/// out misses no value and is not counted as a certain call where a value is missing. A call that
/// states a scope the request did not give, a call of another module, and a question for a value
/// that is still required are counted as before.
#[test]
fn a_question_the_catalogue_no_longer_needs_is_not_a_missing_value() {
    use assistant::catalog::Call;
    use evalrun::dialogue::{asks_for_defaults_only, Gold};
    let tools = tools();
    let call = |action: &str, args: serde_json::Value| Call {
        action: action.into(),
        args: serde_json::from_value(args).unwrap(),
    };
    let scope = Gold::Ask(vec![("packages_flatpak".into(), vec!["system".into()])]);
    let info = json!({"app_id": "org.mozilla.firefox"});
    assert!(asks_for_defaults_only(
        &tools,
        &call("get_flatpak_info", info.clone()),
        &scope
    ));
    let stated = json!({"app_id": "org.mozilla.firefox", "system": true});
    assert!(!asks_for_defaults_only(
        &tools,
        &call("get_flatpak_info", stated),
        &scope
    ));
    assert!(!asks_for_defaults_only(
        &tools,
        &call("list_users", json!({})),
        &scope
    ));
    let app = Gold::Ask(vec![("packages_flatpak".into(), vec!["app_id".into()])]);
    assert!(!asks_for_defaults_only(
        &tools,
        &call("get_flatpak_info", json!({})),
        &app
    ));
    assert!(!asks_for_defaults_only(
        &tools,
        &call("get_flatpak_info", info),
        &Gold::NoAction
    ));
}
