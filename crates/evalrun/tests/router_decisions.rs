//! The keyword router must give, for every development request, the decision it gave before it
//! moved into the `assistant` crate (one copy of the router, used by `evalrun` and by the product).
//! `data/cases/dev-router-decisions.jsonl` was written from the old code; set `WRITE_GOLDEN=1` to
//! write it again (only when the router is meant to change).

use evalrun::case::parse_cases;
use evalrun::router::{self, AskRule, Route, Text};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn decisions() -> String {
    let tools = toolgen::load_tools(&root().join("data/tools.json")).expect("tools");
    let step1 = std::fs::read_to_string(root().join("data/prompts/step1.txt")).expect("step1");
    let descs = router::descriptions(&step1, &tools);
    let cases =
        parse_cases(&std::fs::read_to_string(root().join("data/cases/dev.jsonl")).expect("dev"))
            .expect("cases");
    let rule = AskRule::parse("group:0.7:1.0:0.65").expect("rule");
    let mut out = String::new();
    for c in &cases {
        let ranked = router::rank(&tools, &descs, &c.request, Text::Full);
        let route = match router::decide(&ranked, &c.request, 4.5, rule) {
            Route::Module(m, _) => format!("module:{m}"),
            Route::Decline(_) => "decline".to_string(),
            Route::AskModule(ms) => format!("ask:{}", ms.join("+")),
        };
        let top: Vec<String> = ranked
            .iter()
            .take(3)
            .map(|(m, s)| format!("{m}={s:.6}"))
            .collect();
        out.push_str(&format!("{}\t{route}\t{}\n", c.id, top.join(" ")));
    }
    out
}

#[test]
fn the_router_decides_every_development_request_as_before_the_move() {
    let now = decisions();
    let path = root().join("data/cases/dev-router-decisions.tsv");
    if std::env::var("WRITE_GOLDEN").is_ok() {
        std::fs::write(&path, &now).expect("write");
        return;
    }
    let was = std::fs::read_to_string(&path).expect("data/cases/dev-router-decisions.tsv");
    assert_eq!(now.lines().count(), 388);
    for (a, b) in now.lines().zip(was.lines()) {
        assert_eq!(a, b);
    }
    assert_eq!(now, was);
}
