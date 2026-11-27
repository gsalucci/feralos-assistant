//! Review of step 4: the outcome "unknown" in the audit log, and the program identity.

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

struct Model(Value);
impl Proposer for Model {
    fn propose(&mut self, module: &str, _r: &str) -> Proposal {
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
    }
}
struct First(String);
impl Ranker for First {
    fn rank(&mut self, _r: &str) -> Option<Vec<String>> {
        Some(vec![self.0.clone()])
    }
}
/// A daemon whose answer never arrives: `unknown` says whether the request had gone out.
struct Lost {
    unknown: bool,
}
impl Ursine for Lost {
    fn execute(&mut self, _c: &Call) -> Result<String, String> {
        Err("the connection was closed".into())
    }
    fn outcome_unknown(&self) -> bool {
        self.unknown
    }
}

fn create_a_user(unknown: bool) -> (Reply, String) {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let answer = json!({"action": "create_user", "name": "bob", "fullname": "Bob", "admin": false});
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Model(answer)),
        Box::new(Lost { unknown }),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(First("create_user".into())));
    let mut r = d.message(
        "create the user bob with the full name Bob as a normal user",
        1,
    );
    // (since the eleventh round `bob` and `Bob`, which no list holds, are hidden from the model and asked)
    let mut answers = ["bob", "Bob", "2"].into_iter();
    for t in 2..8 {
        r = match r.tag {
            Tag::Choose => d.message("1", t),
            Tag::FillIn => d.message(answers.next().unwrap(), t),
            Tag::Confirm => d.message("do it", t),
            _ => break,
        };
    }
    assert_eq!(r.tag, Tag::Executed, "{}", r.text);
    let outcome = d.audit().last().unwrap().outcome.clone();
    (r, outcome)
}

#[test]
fn a_change_whose_answer_was_lost_is_audited_as_unknown() {
    let (r, outcome) = create_a_user(true);
    assert_eq!(outcome, "unknown");
    assert!(
        r.text.contains("not known whether the change ran"),
        "{}",
        r.text
    );
    assert!(
        !r.text.contains("refused") && !r.text.contains("ursine ran"),
        "{}",
        r.text
    );
    // a change ursine did not get is still a refusal
    let (r, outcome) = create_a_user(false);
    assert_eq!(outcome, "refused");
    assert!(r.text.contains("ursine refused"), "{}", r.text);
}

/// Every data file the program embeds is part of the identity the list `runs_unconfirmed` is
/// recorded for, so a changed prompt or table voids the list.
#[test]
fn every_embedded_data_file_is_part_of_the_running_identity() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let identity = std::fs::read_to_string(src.join("unconf.rs")).unwrap();
    let embed = regex::Regex::new(r#"include_str!\("(\.\./\.\./\.\./data/[^"]+)"\)"#).unwrap();
    for file in std::fs::read_dir(&src).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for m in embed.captures_iter(&text) {
            // the list itself is recorded for the identity and cannot be a part of it
            if m[1].ends_with("/runs-unconfirmed.json") {
                continue;
            }
            assert!(
                identity.contains(&format!("include_str!(\"{}\")", &m[1])),
                "{} embeds {} but unconf.rs does not hash it",
                path.display(),
                &m[1]
            );
        }
    }
}
