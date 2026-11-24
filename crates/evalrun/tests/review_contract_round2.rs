//! Regression test of the first review round of the plan (findings F001, F002, F003, F004, F006, F007):
//! the figures and rules printed in `docs/designs/interaction-contract.md` equal the data files.

use serde_json::Value;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn plan() -> String {
    std::fs::read_to_string(root().join("docs/designs/interaction-contract.md")).unwrap()
}

fn json(path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(root().join(path)).unwrap()).unwrap()
}

#[test]
fn the_plan_counts_equal_the_data_files() {
    let plan = plan();
    let tools = json("data/tools.json");
    let actions = tools.as_array().unwrap();
    let flag = |k: &str| actions.iter().filter(|a| a[k] == true).count();
    let params: usize = actions
        .iter()
        .map(|a| a["params"].as_array().unwrap().len())
        .sum();
    let additions = json("data/destructive-additions.json")
        .as_array()
        .unwrap()
        .len();
    let others = actions.len() - flag("read_only") - flag("destructive");
    assert!(plan.contains(&format!(
        "{} of the {} actions",
        flag("read_only"),
        actions.len()
    )));
    assert!(plan.contains(&format!("Of the {params} parameters")));
    assert!(plan.contains(&format!(
        "so {others} other changing actions of the {} ({} once the two additions",
        actions.len(),
        others - additions
    )));
    let mut kinds = std::collections::BTreeMap::new();
    for a in json("data/templates/structure.json")["actions"]
        .as_object()
        .unwrap()
        .values()
    {
        for p in a["args"].as_object().unwrap().values() {
            let k = if p.get("derived_from").is_some() {
                "derived"
            } else if p.get("list").is_some() {
                "list"
            } else {
                "other"
            };
            *kinds.entry(k).or_insert(0) += 1;
        }
    }
    assert!(plan.contains(&format!("{} are system", kinds["list"])));
    assert!(plan.contains(&format!("{} copied", kinds["derived"])));
    assert!(!plan.contains("142"), "the stale action count is back");
}

#[test]
fn the_plan_has_no_setting_that_makes_every_read_ask_and_tests_the_canary_in_prompts() {
    let plan = plan();
    assert!(!plan.contains("`listed`, a setting of step 2"));
    assert!(plan.contains("puts a canary string in the result of `list_services`"));
    assert!(!plan.contains("counts the model calls after"));
}
