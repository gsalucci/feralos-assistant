//! The development case file against the tool list of ursine v0.49.0. Reads only
//! `data/cases/dev.jsonl`; the same checks over both files live in `acceptance_testset.rs`.

use evalrun::case::parse_cases;
use evalrun::testset::{check_file, check_shares, check_stored_families, DEV_SHARES};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text() -> String {
    std::fs::read_to_string(root().join("data/cases/dev.jsonl")).expect("dev.jsonl")
}

fn tools() -> toolgen::ToolList {
    toolgen::load_tools(&root().join("data/tools.json")).expect("tools")
}

#[test]
fn the_dev_cases_are_well_formed_stored_families_hold_and_shares_hold() {
    let tools = tools();
    assert_eq!(check_file(&text(), &tools), vec![]);
    let cases = parse_cases(&text()).unwrap();
    assert_eq!(check_stored_families(&cases, &tools), vec![]);
    assert_eq!(check_shares(&cases, &tools, &DEV_SHARES), vec![]);
}

/// A request that names no user gets an ask for either way of naming one.
#[test]
fn a_request_that_names_no_user_accepts_an_ask_for_the_number_or_the_name() {
    let cases = parse_cases(&text()).unwrap();
    for id in ["users-ask-delete-user-164", "users-ask-setgroups-413"] {
        let c = cases.iter().find(|c| c.id == id).expect(id);
        let asks: Vec<Vec<String>> = c
            .expect
            .iter()
            .filter_map(|e| match e {
                evalrun::case::Expect::Ask { ask, .. } => Some(ask.clone()),
                _ => None,
            })
            .collect();
        assert!(
            asks.contains(&vec!["uid".to_string()]) && asks.contains(&vec!["name".to_string()]),
            "{id}: {asks:?}"
        );
    }
}
