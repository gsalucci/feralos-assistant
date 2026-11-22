//! Acceptance scenario 1 (tool list) of docs/designs/stage-0-1-baseline.md.
//!
//! The oracle (`support::expected`, `support::all_variants`) is independent of `toolgen`. Tests
//! that call `toolgen` fail today because it is not implemented; the first test checks the
//! oracle itself against two other sources in the ursine checkout and passes today.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::{json, Value};
use support::{all_variants, expected};
use toolgen::{Tool, ToolList};
use ursine_api::Action;

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ursine() -> PathBuf {
    workspace().join("vendor/ursine")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn snake(camel: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in camel.chars() {
        if c.is_ascii_uppercase() && prev_lower {
            out.push('_');
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The module tree of `ursinectl` (its USAGE text): module wire name to action names.
fn tree() -> BTreeMap<String, BTreeSet<String>> {
    let cli = read(&ursine().join("src/ursinectl/src/cli.rs"));
    let block = cli
        .split("MODULES (wire name; short alias in parentheses):\n")
        .nth(1)
        .expect("MODULES block in ursinectl USAGE")
        .split("\n\n")
        .next()
        .expect("end of MODULES block");
    let mut tree: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in block.lines() {
        let deep = line.starts_with("   ");
        let trimmed = line.trim();
        if deep {
            let words = trimmed.split(',').map(str::trim).filter(|w| !w.is_empty());
            tree.get_mut(&current)
                .expect("continuation line")
                .extend(words.map(String::from));
        } else {
            // `  packages_nix(nix)   list_installed, search, ...` or a bare `packages_flatpak(flatpak)`.
            let (head, rest) = trimmed
                .split_once(char::is_whitespace)
                .unwrap_or((trimmed, ""));
            current = head.split('(').next().expect("module").to_string();
            let words = rest.split(',').map(str::trim).filter(|w| !w.is_empty());
            tree.insert(current.clone(), words.map(String::from).collect());
        }
    }
    tree
}

/// Action names from ursine-core's `action_name`, itself an exhaustive match in ursine.
fn core_action_names() -> BTreeSet<String> {
    let src = read(&ursine().join("src/ursine-core/src/modules/mod.rs"));
    let body = src
        .split("pub fn action_name")
        .nth(1)
        .expect("action_name")
        .split("\n}\n")
        .next()
        .expect("end of action_name");
    body.lines()
        .filter(|l| l.contains("Action::"))
        .map(|l| {
            l.split("=> \"")
                .nth(1)
                .expect("name")
                .split('"')
                .next()
                .expect("name")
                .to_string()
        })
        .collect()
}

/// Variants named in `is_destructive`'s `matches!`, plus the mode-dependent one.
fn destructive_variants() -> BTreeSet<String> {
    let cli = read(&ursine().join("src/ursinectl/src/cli.rs"));
    let body = cli
        .split("pub fn is_destructive")
        .nth(1)
        .expect("is_destructive");
    let list = body
        .split("matches!(\n        action,\n")
        .nth(1)
        .expect("matches! list")
        .split("\n    )\n}")
        .next()
        .expect("end of matches!");
    let mut names: BTreeSet<String> = list
        .split('|')
        .map(|alt| {
            let ident: String = alt
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            snake(&ident)
        })
        .collect();
    names.insert("apparmor_set_mode".to_string());
    names
}

struct Generated {
    dir: PathBuf,
    tools: ToolList,
}

/// Runs the real `toolgen` binary once against the pinned checkout.
fn generated() -> &'static Generated {
    static G: OnceLock<Result<Generated, String>> = OnceLock::new();
    G.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("toolgen-out");
        let _ = std::fs::remove_dir_all(&dir);
        let out = Command::new(env!("CARGO_BIN_EXE_toolgen"))
            .arg("--ursine")
            .arg(ursine())
            .arg("--out")
            .arg(&dir)
            .output()
            .map_err(|e| format!("cannot start toolgen: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "toolgen failed ({}): {}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        let tools = toolgen::load_tools(&dir.join("tools.json"))?;
        Ok(Generated { dir, tools })
    })
    .as_ref()
    .unwrap_or_else(|e| panic!("{e}"))
}

fn find<'a>(tools: &'a ToolList, action: &str) -> &'a Tool {
    tools
        .iter()
        .find(|t| t.action == action)
        .unwrap_or_else(|| panic!("tool list has no action {action}"))
}

const MODULES: [&str; 21] = [
    "system",
    "config",
    "capabilities",
    "packages_nix",
    "packages_apk",
    "packages_flatpak",
    "printers",
    "scanners",
    "firewall",
    "services",
    "disks",
    "bluetooth",
    "network",
    "snapshots",
    "users",
    "niri",
    "theming",
    "logs",
    "crontab",
    "booster",
    "apparmor",
];

/// Passes today: the oracle is checked against two other sources before anything relies on it.
#[test]
fn oracle_is_complete_and_agrees_with_ursine() {
    let mut names = BTreeSet::new();
    let mut module_of = BTreeMap::new();
    for v in &all_variants() {
        let (module, name) = expected(v);
        let tag = serde_json::to_value(v).expect("serialize");
        assert_eq!(
            tag["action"], name,
            "declared name differs from the serde tag"
        );
        assert!(
            names.insert(name.to_string()),
            "variant listed twice: {name}"
        );
        module_of.insert(name.to_string(), module.to_string());
    }
    assert_eq!(
        names,
        core_action_names(),
        "oracle differs from ursine-core action_name"
    );
    let tree = tree();
    let tree_names: BTreeSet<String> = tree.values().flatten().cloned().collect();
    assert_eq!(
        names, tree_names,
        "oracle differs from the ursinectl command tree"
    );
    for (module, actions) in &tree {
        for a in actions {
            assert_eq!(
                &module_of[a], module,
                "module of {a} differs from the ursinectl tree"
            );
        }
    }
    assert_eq!(tree.keys().map(String::as_str).collect::<Vec<_>>(), {
        let mut m = MODULES.to_vec();
        m.sort_unstable();
        m
    });
    for m in MODULES {
        serde_json::from_value::<ursine_api::ModuleId>(json!(m)).expect("module wire name");
    }
}

/// Variants the daemon does not serve, left out of the tool list (decision of the owner):
/// the scanners handler answers `list_scanners` with "action is not valid for module scanners"
/// (`ursine-core/src/modules/scanners/mod.rs:54`).
const EXCLUDED: [&str; 1] = ["list_scanners"];

/// Test 1: `toolgen` writes every variant except the named exclusions, each with the module of
/// the oracle, and names the same exclusions itself.
#[test]
fn tool_list_is_exactly_the_action_set() {
    let g = generated();
    let mut declared: Vec<&str> = toolgen::EXCLUDED.iter().map(|(a, _)| *a).collect();
    declared.sort_unstable();
    assert_eq!(declared, EXCLUDED, "toolgen names other exclusions");
    let want: BTreeSet<(String, String)> = all_variants()
        .iter()
        .map(|v| {
            let (m, a) = expected(v);
            (m.to_string(), a.to_string())
        })
        .filter(|(_, a)| !EXCLUDED.contains(&a.as_str()))
        .collect();
    let got: Vec<(String, String)> = g
        .tools
        .iter()
        .map(|t| (t.module.clone(), t.action.clone()))
        .collect();
    let got_set: BTreeSet<(String, String)> = got.iter().cloned().collect();
    assert_eq!(got.len(), got_set.len(), "an action appears twice");
    let missing: Vec<_> = want.difference(&got_set).collect();
    let extra: Vec<_> = got_set.difference(&want).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:?}, extra {extra:?}"
    );
}

/// Test 2: an example call built from each entry deserializes into the same variant.
#[test]
fn example_call_deserializes_into_the_same_variant() {
    for t in &generated().tools {
        let call = toolgen::example_call(t);
        assert_eq!(call["action"], t.action.as_str(), "{}: tag", t.action);
        let action: Action = serde_json::from_value(call.clone()).unwrap_or_else(|e| {
            panic!(
                "{}: example call {call} does not deserialize: {e}",
                t.action
            )
        });
        assert_eq!(
            expected(&action),
            (t.module.as_str(), t.action.as_str()),
            "{}",
            t.action
        );
    }
}

/// Test 3a: the flags, against lists written by hand from the `ursinectl` source.
#[test]
fn flags_match_the_hand_written_lists() {
    let tools = &generated().tools;
    // From the `matches!` list of `is_destructive`; none of these depend on an argument.
    for a in [
        "format_disk",
        "delete_user",
        "set_password",
        "remove_all",
        "store_gc",
        "delete_snapshot",
        "partition_delete",
        "unmount_disk",
        "crontab_set",
        "forget_network",
    ] {
        let t = find(tools, a);
        assert!(
            t.destructive && !t.read_only,
            "{a} must be destructive and not read only"
        );
    }
    // Pure reads.
    for a in [
        "status",
        "list_services",
        "list_users",
        "get_network",
        "list_disks",
        "get_firewall",
        "list_installed",
        "crontab_get",
        "list_printers",
        "log_read",
    ] {
        let t = find(tools, a);
        assert!(
            t.read_only && !t.destructive,
            "{a} must be read only and not destructive"
        );
    }
    // Changes the system, yet `is_destructive` does not list it: neither flag.
    for a in [
        "install",
        "service_action",
        "connect_wifi",
        "add_firewall_port",
    ] {
        let t = find(tools, a);
        assert!(
            !t.read_only && !t.destructive,
            "{a} changes the system and is not destructive"
        );
    }
    // Destructive only for some arguments (`dry_run: false`, `enabled: false`, `mode: "disable"`):
    // the flag is true when any argument combination gates (choice made by the plan's silence).
    for a in [
        "wipe_history",
        "remove_regex",
        "set_firewall_enabled",
        "apparmor_set_mode",
    ] {
        assert!(
            find(tools, a).destructive,
            "{a} is destructive for some arguments"
        );
    }
}

/// Test 3b: the destructive flag follows the whole `is_destructive` list, read independently.
#[test]
fn destructive_flag_equals_the_ursinectl_list() {
    let want = destructive_variants();
    let got: BTreeSet<String> = generated()
        .tools
        .iter()
        .filter(|t| t.destructive)
        .map(|t| t.action.clone())
        .collect();
    assert_eq!(got, want);
    for t in &generated().tools {
        assert!(
            !(t.read_only && t.destructive),
            "{} is both read only and destructive",
            t.action
        );
    }
}

/// Test 3c: the module of each entry equals the module in `ursinectl`'s command tree.
#[test]
fn modules_equal_the_ursinectl_tree() {
    let tree = tree();
    for t in &generated().tools {
        let actions = tree
            .get(&t.module)
            .unwrap_or_else(|| panic!("module {} not in the tree", t.module));
        assert!(
            actions.contains(&t.action),
            "{} is not under {} in the tree",
            t.action,
            t.module
        );
    }
}

/// Test 4: `identifying` is the first required parameter, absent when there is none. Required-ness
/// is measured with the crate itself: an example call with one parameter removed must fail.
#[test]
fn identifying_is_the_first_required_parameter() {
    let tools = &generated().tools;
    for t in tools {
        let full = toolgen::example_call(t);
        let mut first_required: Option<&str> = None;
        for p in &t.params {
            let mut cut = full.clone();
            cut.as_object_mut().expect("object").remove(&p.name);
            let needed = serde_json::from_value::<Action>(cut).is_err();
            assert_eq!(p.required, needed, "{}.{}: required flag", t.action, p.name);
            if needed && first_required.is_none() {
                first_required = Some(&p.name);
            }
        }
        assert_eq!(
            t.identifying.as_deref(),
            first_required,
            "{}: identifying",
            t.action
        );
    }
    // Hand-written cases. Two required parameters: the first in field order wins.
    let want: [(&str, Option<&str>, &[&str]); 8] = [
        ("add_firewall_service", Some("zone"), &["zone", "service"]),
        ("set_printer_options", Some("name"), &["name", "options"]),
        // `package` is optional, so `all` is the first required parameter.
        ("upgrade", Some("all"), &["package", "all"]),
        ("wipe_history", Some("dry_run"), &["older_than", "dry_run"]),
        ("log_read", Some("file"), &["file", "lines", "cursor"]),
        ("rollback", None, &["generation"]),
        ("list_services", None, &[]),
        ("theme_apply", None, &["show_minimize"]),
    ];
    for (action, ident, params) in want {
        let t = find(tools, action);
        assert_eq!(t.identifying.as_deref(), ident, "{action}: identifying");
        let names: Vec<&str> = t.params.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, params, "{action}: parameters in field order");
    }
}

/// Types and doc comments come from `action.rs` as written.
#[test]
fn types_and_docs_come_from_the_source() {
    let tools = &generated().tools;
    let op = find(tools, "service_action");
    assert_eq!(
        op.description,
        "Start/stop/restart/enable/disable one service."
    );
    assert_eq!(op.params[1].ty, "ServiceOp", "`crate::` prefix removed");
    assert_eq!(find(tools, "upgrade").params[0].ty, "Option<String>");
    assert_eq!(find(tools, "set_groups").params[1].ty, "Vec<String>");
    // `status` has no doc comment: its description is written from the handler.
    assert_eq!(
        find(tools, "status").description,
        "Report the daemon version, the protocol version and the authentication method."
    );
    // Several doc lines are joined with one space.
    assert!(find(tools, "set_update_auto").description.starts_with(
        "Persist the per-manager \"check updates automatically\" preference (`manager` = apk"
    ));
    assert_eq!(
        find(tools, "format_disk").params[1].doc,
        "`ext4`, `xfs`, `btrfs`, `vfat`, `exfat`, `f2fs`, `ntfs`."
    );
}

fn schema_file(dir: &Path, name: &str) -> Value {
    serde_json::from_str(&read(&dir.join("schemas").join(format!("{name}.json"))))
        .unwrap_or_else(|e| panic!("schemas/{name}.json is not JSON: {e}"))
}

fn valid(schema: &Value, instance: &Value) -> bool {
    jsonschema::validator_for(schema)
        .expect("schema compiles")
        .is_valid(instance)
}

/// Test 5: every action has a schema in `schemas/<module>.json` that accepts its example call,
/// and the schemas narrow: a parameter name of another module, or an action of another module, is
/// refused. The files equal what the library functions build.
#[test]
fn schemas_accept_example_calls_and_narrow() {
    let g = generated();
    let modules: BTreeSet<&str> = g.tools.iter().map(|t| t.module.as_str()).collect();
    assert_eq!(modules, MODULES.iter().copied().collect::<BTreeSet<_>>());

    let step_one = schema_file(&g.dir, "modules");
    assert_eq!(step_one, toolgen::modules_schema(&g.tools), "modules.json");
    for m in MODULES {
        assert!(
            valid(&step_one, &json!({ "module": m })),
            "step one accepts {m}"
        );
    }
    assert!(
        valid(&step_one, &json!({ "module": "none" })),
        "step one accepts none"
    );
    assert!(!valid(&step_one, &json!({ "module": "nonexistent" })));

    for (i, m) in MODULES.iter().enumerate() {
        let schema = schema_file(&g.dir, m);
        assert_eq!(schema, toolgen::module_schema(&g.tools, m), "{m}.json");
        let own: Vec<&Tool> = g.tools.iter().filter(|t| t.module == *m).collect();
        for t in &own {
            assert!(
                valid(&schema, &toolgen::example_call(t)),
                "{m}.json refuses {}",
                t.action
            );
        }
        if let Some(p) = own
            .iter()
            .flat_map(|t| &t.params)
            .map(|p| p.name.clone())
            .next()
        {
            assert!(
                valid(&schema, &json!({ "ask": p })),
                "{m}.json refuses ask {p}"
            );
        }
        assert!(
            !valid(&schema, &json!({ "ask": "no_such_parameter_anywhere" })),
            "{m}.json"
        );
        let other = MODULES[(i + 1) % MODULES.len()];
        let foreign = g
            .tools
            .iter()
            .find(|t| t.module == other)
            .expect("other module");
        assert!(
            !valid(&schema, &toolgen::example_call(foreign)),
            "{m}.json accepts {} of {other}",
            foreign.action
        );
    }
    // An ask names a parameter of that module only: `zone` exists in firewall, not in services.
    let services = schema_file(&g.dir, "services");
    assert!(valid(&services, &json!({ "ask": "name" })));
    assert!(!valid(&services, &json!({ "ask": "zone" })));
}

/// The small tool list the evalrun tests use (`tests/fixtures/tools.json`) must be a faithful
/// subset of what `toolgen` writes, so the grader tests and the real list cannot drift apart.
#[test]
fn fixture_tool_list_is_a_subset_of_the_generated_one() {
    let fixture = toolgen::load_tools(&workspace().join("tests/fixtures/tools.json"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        fixture.len() >= 10,
        "fixture list is too small to mean anything"
    );
    let tools = &generated().tools;
    for f in &fixture {
        let t = find(tools, &f.action);
        assert_eq!(f.module, t.module, "{}", f.action);
        assert_eq!(f.identifying, t.identifying, "{}", f.action);
        assert_eq!(
            (f.destructive, f.read_only),
            (t.destructive, t.read_only),
            "{}",
            f.action
        );
        let sig = |t: &Tool| -> Vec<(String, String, bool)> {
            t.params
                .iter()
                .map(|p| (p.name.clone(), p.ty.clone(), p.required))
                .collect()
        };
        assert_eq!(sig(f), sig(t), "{}", f.action);
        let call: Action = serde_json::from_value(toolgen::example_call(f))
            .unwrap_or_else(|e| panic!("fixture {}: {e}", f.action));
        assert_eq!(expected(&call).1, f.action);
    }
}
