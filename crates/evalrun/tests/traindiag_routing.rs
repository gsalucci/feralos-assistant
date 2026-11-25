//! `traindiag` follows the real routing path (`assistant::dialogue` analyze): scores, the easy
//! case, then the embedding vote. A request only the easy case or the vote places is not a router
//! failure. Invented requests, recorded answers and rankings written here.

use evalrun::dialogue::{Gold, Req};
use evalrun::traindiag::{Diagnosis, ROUTER, VOTED};

fn req(request: &str, action: &str, module: &str) -> Req {
    Req {
        id: "t".into(),
        request: request.into(),
        register: "terse".into(),
        set: "dev".into(),
        gold: Gold::Act(vec![(module.into(), action.into(), Default::default())]),
        second: None,
    }
}

fn open(dir: &str, answers: &str, ranks: &str) -> Diagnosis {
    let d = std::env::temp_dir().join(format!("traindiag-routing-{dir}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("answers.jsonl"), answers).unwrap();
    std::fs::write(d.join("ranks.jsonl"), ranks).unwrap();
    Diagnosis::open_with(&d.join("answers.jsonl"), &d.join("ranks.jsonl")).unwrap()
}

#[test]
fn a_request_the_easy_case_places_is_not_a_router_failure() {
    let mut d = open("easy", "", "");
    let v = d.verdict(&req("apk look ripgrep", "search_apk", "packages_apk"));
    assert_ne!(v.class, ROUTER, "{}", v.got);
}

#[test]
fn a_request_only_the_vote_places_carries_the_vote_class() {
    let request = "ripgrep dependencies";
    let answers = serde_json::json!({"module": "packages_apk", "request": request,
        "answer": r#"{"action": "search_apk", "query": "ripgrep"}"#});
    let ranks = serde_json::json!({"request": request,
        "ranking": ["search_apk", "info_apk", "install_apk"]});
    let mut d = open("vote", &format!("{answers}\n"), &format!("{ranks}\n"));
    let v = d.verdict(&req(request, "search_apk", "packages_apk"));
    assert_eq!(v.class, VOTED, "{}", v.got);
}
