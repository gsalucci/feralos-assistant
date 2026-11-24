//! Acceptance of the move from ursine v0.48.0 to v0.49.0: the tool list is built from the new tag
//! without losing an action, the three user actions take `uid` or `name`, `remove_files` is
//! optional, `template_vars` exists, and the read-only and destructive marks are ursine's own.
//! The expected values come from ursine's catalogue (`ursine_api::catalogue::ACTIONS`) and from the
//! committed list of the 142 names of 0.48.0, not from `toolgen`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use toolgen::{load_tools, Tool};
use ursine_api::catalogue::{Effect, Gate, ACTIONS};
use ursine_api::Action;

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tools() -> Vec<Tool> {
    load_tools(&workspace().join("data/tools.json")).expect("data/tools.json")
}

fn tool<'a>(tools: &'a [Tool], name: &str) -> &'a Tool {
    tools
        .iter()
        .find(|t| t.action == name)
        .unwrap_or_else(|| panic!("no tool {name}"))
}

#[test]
fn the_tool_list_is_built_from_ursine_0_49_0_and_loses_no_action() {
    let manifest = std::fs::read_to_string(workspace().join("vendor/ursine/Cargo.toml")).unwrap();
    assert!(
        manifest.contains("version = \"0.49.0\""),
        "vendor/ursine is not at v0.49.0"
    );
    let now: BTreeSet<String> = tools().into_iter().map(|t| t.action).collect();
    let before: BTreeSet<String> = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tool-names-0.48.0.txt"),
    )
    .unwrap()
    .lines()
    // ursine's main branch renamed the nix actions; the older names are aliases of the new ones
    .map(|name| toolgen::canonical(name).to_string())
    .collect();
    assert_eq!(before.len(), 142);
    let lost: Vec<_> = before.difference(&now).collect();
    assert!(lost.is_empty(), "actions lost by the move: {lost:?}");
    // 0.49.0 serves `list_scanners` (0.48.0 did not), and the main branch after it adds the two
    // power actions, the host name and the time zone: the list is its catalogue, 147 actions.
    let catalogue: BTreeSet<String> = ACTIONS.iter().map(|a| a.name.to_string()).collect();
    assert_eq!(now, catalogue);
    assert_eq!(now.len(), 147);
    let added: Vec<_> = now.difference(&before).collect();
    assert_eq!(
        added,
        [
            "list_scanners",
            "poweroff",
            "reboot",
            "set_hostname",
            "set_timezone"
        ]
    );
}

#[test]
fn the_user_actions_take_uid_or_name_and_are_not_required_to_have_either_alone() {
    let tools = tools();
    for a in ["delete_user", "set_password", "set_groups"] {
        let t = tool(&tools, a);
        for p in ["uid", "name"] {
            let param = t.params.iter().find(|x| x.name == p).expect(p);
            assert!(!param.required, "{a}.{p} is optional in 0.49.0");
        }
        assert_eq!(t.exactly_one, ["uid", "name"], "{a}");
    }
    // the other actions have no such group
    assert!(tools.iter().filter(|t| !t.exactly_one.is_empty()).all(|t| [
        "delete_user",
        "set_password",
        "set_groups"
    ]
    .contains(&t.action.as_str())));
    // the answer schema offers both properties and requires neither
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(workspace().join("data/schemas/users.json")).unwrap(),
    )
    .unwrap();
    let branch = schema["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["properties"]["action"]["const"] == "delete_user")
        .expect("delete_user branch");
    assert!(branch["properties"]["uid"].is_object());
    assert!(branch["properties"]["name"].is_object());
    let required = branch["required"].as_array().unwrap();
    assert!(!required.contains(&json!("uid")) && !required.contains(&json!("name")));
}

#[test]
fn remove_files_is_optional_and_defaults_to_false() {
    let tools = tools();
    let p = tool(&tools, "delete_user")
        .params
        .iter()
        .find(|p| p.name == "remove_files")
        .unwrap();
    assert!(!p.required);
    let a: Action = serde_json::from_value(json!({"action": "delete_user", "uid": 1001})).unwrap();
    assert_eq!(serde_json::to_value(a).unwrap()["remove_files"], false);
}

#[test]
fn template_vars_exists_and_is_optional() {
    let tools = tools();
    let p = tool(&tools, "apparmor_easyprof")
        .params
        .iter()
        .find(|p| p.name == "template_vars")
        .expect("template_vars");
    assert!(!p.required);
    assert_eq!(p.ty, "Vec<String>");
    let a: Action =
        serde_json::from_value(json!({"action": "apparmor_easyprof", "binary": "/bin/ls"}))
            .unwrap();
    assert_eq!(serde_json::to_value(a).unwrap()["template_vars"], json!([]));
}

#[test]
fn the_marks_of_the_tool_list_are_ursines_own() {
    for t in tools() {
        let spec = ACTIONS.iter().find(|s| s.name == t.action).unwrap();
        assert_eq!(
            t.read_only,
            spec.effect == Effect::ReadOnly,
            "{}: read_only differs from ursine's catalogue",
            t.action
        );
        assert_eq!(
            t.destructive,
            spec.gate != Gate::Never,
            "{}: destructive differs from ursine's catalogue",
            t.action
        );
    }
}
