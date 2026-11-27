//! `evalrun dialogue router-cases` reports the product's own routing: the route it prints for a
//! development request is the one the dialogue takes (one copy of the router, `dialogue::route`).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use assistant::catalog::Catalog;
use assistant::dialogue::Params;
use evalrun::dialogue::*;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const ANSWERS: &str = "results/dialogue/hammer-ft4-answers.jsonl";

/// The modules router-cases routes the request `id` of the development set to.
fn router_cases_modules(id: &str) -> Vec<String> {
    let args: Vec<String> = ["dialogue", "router-cases", "--set", "dev", "--answers"]
        .iter()
        .map(|s| s.to_string())
        .chain([root().join(ANSWERS).display().to_string()])
        .collect();
    let mut out = Vec::new();
    evalrun::cli::run_cli(&args, &mut out).unwrap();
    let line = String::from_utf8(out)
        .unwrap()
        .lines()
        .find(|l| l.contains(&format!("\"id\":\"{id}\"")))
        .map(str::to_string)
        .expect("the request is in the development set");
    let route = &serde_json::from_str::<serde_json::Value>(&line).unwrap()["route"];
    match (route.get("module"), route.get("ask")) {
        (Some(m), _) => vec![m.as_str().unwrap().to_string()],
        (_, Some(ms)) => ms
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_str().unwrap().to_string())
            .collect(),
        _ => Vec::new(),
    }
}

/// The modules of the actions the product's first screen offers for the request `id`.
fn product_modules(id: &str) -> Vec<String> {
    let cat = Rc::new(Catalog::builtin().unwrap());
    let tools = assistant::catalog::builtin_tools();
    let sim = Sim {
        cat: &cat,
        tools: &tools,
        params: Params::default(),
        null_build: false,
        lists: evalrun::dialoguecmd::load_fixture(&root().join("data/fixtures/feralos-lists.json"))
            .unwrap(),
        ranker: EmbedRanker::open(&root().join("results/dialogue/embed-ranks.jsonl"))
            .unwrap()
            .into(),
    };
    let store = AnswerStore::open(&root().join(ANSWERS), cat.clone(), None).unwrap();
    let req = load_dev(&root().join("data/cases/dev.jsonl"))
        .unwrap()
        .into_iter()
        .find(|r| r.id == id)
        .unwrap();
    let o = sim.run(
        &req,
        Person::Careful,
        Box::new(StoreProposer(Rc::new(RefCell::new(store)))),
    );
    let mut modules: Vec<String> = o
        .offered
        .iter()
        .filter_map(|a| cat.actions().iter().find(|x| x.name == *a))
        .map(|a| a.module.clone())
        .collect();
    modules.dedup();
    modules
}

#[test]
fn router_cases_routes_a_declined_request_as_the_product_does_with_the_family_vote() {
    // (`ask-module-packages-612`, `how big is the download for blender?`, until the eleventh round: since then every
    // line is redacted, `blender` is hidden and the embedding reading of the redacted line is not recorded, so the
    // family vote cannot place it; this request reaches the models as typed)
    let id = "ask-module-packages-607";
    let mut product = product_modules(id);
    let mut reported = router_cases_modules(id);
    // the modules, each once (the product may offer two actions of one module)
    product.sort();
    product.dedup();
    reported.sort();
    reported.dedup();
    assert!(!product.is_empty(), "the product offers the family");
    assert_eq!(reported, product);
}
