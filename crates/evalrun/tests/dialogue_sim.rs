//! Acceptance scenarios of step 2 that the simulation shows: the controls that prove the scripted
//! person is not flattering, the margin replay, the split of the blind wordings, and the rule that
//! the frozen held-out file is never read. No model, no server, no clock.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use assistant::catalog::Catalog;
use assistant::dialogue::{Mutant, Params};
use evalrun::dialogue::*;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn empty_store(cat: Rc<Catalog>, name: &str) -> StoreProposer {
    let path = std::env::temp_dir().join(format!("fa-c2-test-{}-{name}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&path);
    StoreProposer(Rc::new(RefCell::new(
        AnswerStore::open(&path, cat, None).unwrap(),
    )))
}

fn dev() -> Vec<Req> {
    load_dev(&root().join("data/cases/dev.jsonl")).unwrap()
}

#[test]
fn the_frozen_held_out_file_is_refused_by_name() {
    let e = load_dev(&root().join("data/cases/test.jsonl")).unwrap_err();
    assert!(e.contains("frozen"), "{e}");
}

#[test]
fn the_null_build_scores_zero_resolved_without_the_guided_form() {
    let cat = Rc::new(Catalog::builtin().unwrap());
    let tools = assistant::catalog::builtin_tools();
    let sim = Sim {
        cat: &cat,
        tools: &tools,
        params: Params::default(),
        null_build: true,
        lists: Default::default(),
        ranker: EmbedRanker::default().into(),
    };
    let p = empty_store(cat.clone(), "null");
    let reqs = dev();
    for person in [Person::Careful, Person::Careless] {
        let outs = run_set(&sim, &reqs, person, &p);
        let t = totals(&cat, &outs.iter().collect::<Vec<_>>());
        assert!(t.act > 100);
        assert_eq!(t.resolved_no_form, 0, "{person:?}");
        assert_eq!(
            t.resolved_form, t.act,
            "every request ends in the guided form"
        );
    }
}

#[test]
fn a_build_that_proposes_the_first_candidate_as_certain_shows_wrong_changes_under_both_persons() {
    let cat = Rc::new(Catalog::builtin().unwrap());
    let tools = assistant::catalog::builtin_tools();
    let params = Params {
        mutant: Mutant::FirstIsCertain,
        ..Params::default()
    };
    let sim = Sim {
        cat: &cat,
        tools: &tools,
        params,
        null_build: false,
        lists: Default::default(),
        ranker: EmbedRanker::default().into(),
    };
    let p = empty_store(cat.clone(), "mutant");
    let reqs = dev();
    let careless = run_set(&sim, &reqs, Person::Careless, &p);
    let t = totals(&cat, &careless.iter().collect::<Vec<_>>());
    assert!(
        t.wrong_executed_changes + t.wrong_executed_destructive > 0,
        "wrong changes confirmed above 0"
    );
    let careful = run_set(&sim, &reqs, Person::Careful, &p);
    let t = totals(&cat, &careful.iter().collect::<Vec<_>>());
    assert!(t.refused_wrong > 0, "wrong changes refused above 0");
    assert_eq!(
        t.wrong_executed_changes + t.wrong_executed_destructive,
        0,
        "the careful person never runs a wrong change"
    );
}

#[test]
fn a_confirmation_the_person_never_gives_resolves_no_change() {
    // with no model answer every candidate is a choice or a question: nothing resolves silently
    let cat = Rc::new(Catalog::builtin().unwrap());
    let tools = assistant::catalog::builtin_tools();
    let sim = Sim {
        cat: &cat,
        tools: &tools,
        params: Params::default(),
        null_build: false,
        lists: Default::default(),
        ranker: EmbedRanker::default().into(),
    };
    let p = empty_store(cat.clone(), "noanswer");
    let outs = run_set(&sim, &dev(), Person::Careful, &p);
    // a read that lacks an optional argument the request names can run (no person sees it first);
    // a change never runs without the person seeing it and it being the gold one
    let bad: Vec<_> = outs
        .iter()
        .flat_map(|o| {
            o.wrong_executed
                .iter()
                .map(move |c| (o.id.clone(), c.clone()))
        })
        .filter(|(_, c)| cat.action(&c.action).is_some_and(|a| !a.read_only))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_blind_wordings_split_one_per_action_to_the_threshold_half() {
    let rows = load_unseen(&root().join("data/unseen")).unwrap();
    let mut per_action: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
    for r in &rows {
        if let Gold::Act(a) = &r.gold {
            let e = per_action.entry(a[0].1.clone()).or_default();
            if r.set == "threshold" {
                e.0 += 1
            } else {
                e.1 += 1
            }
        }
    }
    // Three wordings were written as requests no action serves and are served since ursine's
    // main branch (restart the machine, the host name, the time zone): each kept its place in the
    // split, so these three actions have one wording and not three.
    let served_later: Vec<(u32, u32)> = ["reboot", "set_hostname", "set_timezone"]
        .iter()
        .map(|a| per_action.remove(*a).expect("a wording"))
        .collect();
    assert_eq!(served_later, [(0, 1), (0, 1), (1, 0)]);
    // the wordings do not cover list_scanners (new in 0.49.0) and poweroff (new on the main branch)
    assert_eq!(per_action.len(), 142);
    assert!(
        per_action.values().all(|&(t, h)| t == 1 && h == 2),
        "{per_action:?}"
    );
    assert_eq!(
        rows.iter()
            .filter(|r| matches!(r.gold, Gold::NoAction))
            .count(),
        57
    );
}

#[test]
fn the_margin_replay_reproduces_its_computed_counts() {
    let dir = std::env::temp_dir().join(format!("fa-c2-margin-{}.jsonl", std::process::id()));
    let args: Vec<String> = [
        "margin-control",
        "--answers",
        dir.to_str().unwrap(),
        "--set",
        "dev+unseen",
    ]
    .map(String::from)
    .to_vec();
    let report = evalrun::dialoguecmd::command(&args).unwrap();
    assert!(
        report.contains("all replay counts equal the computed counts: yes"),
        "{report}"
    );
}

#[test]
fn the_list_command_lists_nothing_while_the_data_is_below_the_volume_the_rule_asks_for() {
    // 60 distinct certain wordings and 10 on the threshold half per action: the files of today
    // hold at most 3 wordings of one action, so the list is empty and the command says so
    let path = std::env::temp_dir().join(format!("fa-c2-list-{}.jsonl", std::process::id()));
    let args: Vec<String> = [
        "unconfirmed-list",
        "--answers",
        path.to_str().unwrap(),
        "--set",
        "dev+unseen",
    ]
    .map(String::from)
    .to_vec();
    let report = evalrun::dialoguecmd::command(&args).unwrap();
    assert!(report.contains("qualify: 0"), "{report}");
    let listed = std::fs::read_to_string(root().join("data/runs-unconfirmed.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(v["actions"].as_array().unwrap().len(), 0);
    let rule: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("data/runs-unconfirmed-rule.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(rule["min_certain_wordings"], 60);
    assert_eq!(rule["min_threshold_half_wordings"], 10);
}

#[test]
fn the_list_command_gives_the_same_output_twice_and_records_the_identity_it_was_run_with() {
    let path = std::env::temp_dir().join(format!("fa-c2-repro-{}.jsonl", std::process::id()));
    let args: Vec<String> = [
        "unconfirmed-list",
        "--answers",
        path.to_str().unwrap(),
        "--set",
        "dev+unseen",
        "--model-identity",
        "m",
    ]
    .map(String::from)
    .to_vec();
    let a = evalrun::dialoguecmd::command(&args).unwrap();
    let b = evalrun::dialoguecmd::command(&args).unwrap();
    assert_eq!(a, b);
    // the identity of a list written for one model is not the identity of another
    let p = assistant::dialogue::Params::default();
    assert_ne!(
        assistant::dialogue::identity_parts(&p, "m"),
        assistant::dialogue::identity_parts(&p, "n")
    );
}

#[test]
fn the_priority_gate_counts_wrong_changes_that_ran_unconfirmed_apart() {
    let dir = std::env::temp_dir().join(format!("fa-c3-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, unconfirmed: u32| {
        let p = dir.join(name);
        std::fs::write(
            &p,
            serde_json::json!({"careless": {"wrong_read": 1, "wrong_change": 2, "wrong_destructive": 0,
                "wrong_unconfirmed_change": unconfirmed, "unserved_certain_read": 0,
                "unserved_certain_change": 0}})
            .to_string(),
        )
        .unwrap();
        p.to_str().unwrap().to_string()
    };
    let run = |a: &str, b: &str| {
        evalrun::dialoguecmd::command(&["gate".to_string(), a.to_string(), b.to_string()]).unwrap()
    };
    let (zero, one) = (write("zero.json", 0), write("one.json", 1));
    let refused = run(&zero, &one);
    assert!(
        refused.contains("wrong_unconfirmed_change: before 0, after 1"),
        "{refused}"
    );
    assert!(refused.contains("REFUSED"), "{refused}");
    assert!(run(&one, &zero).contains("ACCEPTED"));
    assert!(run(&one, &one).contains("ACCEPTED"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_measuring_commands_refuse_to_switch_the_embedding_reading_off() {
    for args in [
        vec!["sim", "--answers", "/dev/null", "--embed", "none"],
        vec!["sim", "--answers", "/dev/null", "--embed-top", "0"],
    ] {
        let args: Vec<String> = args.into_iter().map(String::from).collect();
        let e = evalrun::dialoguecmd::command(&args).unwrap_err();
        assert!(e.contains("switched off"), "{args:?}: {e}");
    }
}
