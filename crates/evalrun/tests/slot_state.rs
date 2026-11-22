//! Prompt states on disk: `prepare_slots` saves the fixed start of every prompt, and a run with a
//! slot directory restores the right one before a step. The contract with the server is the one
//! of llama-server's `--slot-save-path`: `POST /slots/0?action=save|restore` with a file name,
//! `POST /apply-template` and `POST /completion` for the prefix. The stand-in answers those the
//! way the server does. No clock: the tests look at the requests, never at durations.

mod support;

use evalrun::run::{prepare_slots, run_cases, slot_file, step1_prompt, step2_prompt};
use support::*;

fn paths(stand_in: &StandIn) -> Vec<String> {
    stand_in.requests().into_iter().map(|r| r.path).collect()
}

/// One saved state per prompt: step one and step two of every module of the tool list. Each is
/// made from the system text and everything the chat template puts before the request, no more.
#[test]
fn prepare_saves_one_state_per_prompt_and_stops_at_the_request() {
    let (tools, prompts) = (tools(), prompts());
    let dir = scratch("slot_prepare");
    let stand_in = StandIn::start_with_slots(Vec::new(), Some(dir.clone()));
    let mut config = config(&stand_in.base, true);
    config.slot_dir = Some(dir.clone());

    let saved = prepare_slots(&config, &prompts, &tools).expect("prepare");

    let modules = evalrun::grade::module_names(&tools);
    assert_eq!(saved.len(), modules.len() + 1, "step one and each module");
    let first = &saved[0];
    assert_eq!(
        first.file,
        slot_file("step1", &step1_prompt(&prompts, &tools))
    );
    assert!(
        dir.join(&first.file).is_file(),
        "the file is in the slot directory"
    );
    assert_eq!((first.tokens, first.bytes), (7, 5));
    for (saved, module) in saved[1..].iter().zip(&modules) {
        let system = step2_prompt(&prompts, &tools, module);
        assert_eq!(saved.file, slot_file(&format!("step2-{module}"), &system));
    }

    // The raw prompt sent for step one ends where the request would start.
    let raw: Vec<String> = stand_in
        .requests()
        .into_iter()
        .filter(|r| r.path == "/completion")
        .map(|r| r.body["prompt"].as_str().expect("prompt").to_string())
        .collect();
    assert_eq!(raw.len(), saved.len());
    assert_eq!(
        raw[0],
        format!("SYSTEM:{}|USER:", step1_prompt(&prompts, &tools))
    );
    let completion = stand_in
        .requests()
        .into_iter()
        .find(|r| r.path == "/completion")
        .expect("completion request");
    assert_eq!(
        completion.body["n_predict"], 0,
        "nothing is appended to the state"
    );
}

/// A file only for step one: the restore comes before step one's request and not before step two.
#[test]
fn a_step_restores_its_state_when_a_file_exists() {
    let (tools, prompts) = (tools(), prompts());
    let case = fixture_cases("grader/cases.jsonl")
        .into_iter()
        .find(|c| c.kind.name() == "act")
        .expect("an act case");
    let dir = scratch("slot_restore");
    let file = slot_file("step1", &step1_prompt(&prompts, &tools));
    std::fs::write(dir.join(&file), b"state").expect("write");

    let stand_in = StandIn::start_with_slots(replay_script(&[&case]), Some(dir.clone()));
    let mut config = config(&stand_in.base, true);
    config.slot_dir = Some(dir);
    let records = run_cases(&config, &prompts, &[case], &tools);

    assert_eq!(
        paths(&stand_in),
        [
            "/slots/0?action=restore",
            "/v1/chat/completions",
            "/v1/chat/completions"
        ]
    );
    assert_eq!(stand_in.requests()[0].body["filename"], file.as_str());
    assert!(records[0].step1.wall_seconds >= records[0].step1.restore_seconds);
    assert_eq!(
        records[0].step2.as_ref().map(|s| s.restore_seconds),
        Some(0.0)
    );
}

/// Without a slot directory nothing is restored, and a file in some directory changes nothing.
#[test]
fn without_a_slot_directory_no_slot_request_is_sent() {
    let (tools, prompts) = (tools(), prompts());
    let case = fixture_cases("grader/cases.jsonl")
        .into_iter()
        .find(|c| c.kind.name() == "act")
        .expect("an act case");
    let stand_in = StandIn::start_with_slots(replay_script(&[&case]), Some(scratch("slot_none")));
    run_cases(&config(&stand_in.base, true), &prompts, &[case], &tools);
    assert!(paths(&stand_in).iter().all(|p| p == "/v1/chat/completions"));
}

/// A server that cannot restore (the request fails) costs speed, not the answer.
#[test]
fn a_failed_restore_does_not_stop_the_run() {
    let (tools, prompts) = (tools(), prompts());
    let case = fixture_cases("grader/cases.jsonl")
        .into_iter()
        .find(|c| c.kind.name() == "act")
        .expect("an act case");
    let dir = scratch("slot_failed");
    std::fs::write(
        dir.join(slot_file("step1", &step1_prompt(&prompts, &tools))),
        b"state",
    )
    .expect("write");
    // This stand-in has no slot directory, so it answers the restore with 404.
    let stand_in = StandIn::start(replay_script(&[&case]));
    let mut config = config(&stand_in.base, true);
    config.slot_dir = Some(dir);
    let records = run_cases(&config, &prompts, &[case], &tools);
    assert_eq!(records[0].verdict, evalrun::grade::Verdict::Pass);
}

/// A changed prompt gets another file name, so a stale state is never restored.
#[test]
fn the_file_name_follows_the_prompt_text() {
    assert_eq!(slot_file("step1", "a"), slot_file("step1", "a"));
    assert_ne!(slot_file("step1", "a"), slot_file("step1", "b"));
    assert_ne!(slot_file("step1", "a"), slot_file("step2-x", "a"));
}

/// `keep_order` runs the cases as the file lists them; the default sorts by module.
#[test]
fn keep_order_runs_the_file_order() {
    let (tools, prompts) = (tools(), prompts());
    let cases = fixture_cases("grader/cases.jsonl");
    let given: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    let sorted: Vec<&str> = evalrun::run::order_cases(&cases)
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_ne!(given, sorted, "the fixture is not already sorted");

    let ordered: Vec<&evalrun::case::Case> = cases.iter().collect();
    let stand_in = StandIn::start(replay_script(&ordered));
    let mut config = config(&stand_in.base, true);
    config.keep_order = true;
    let records = run_cases(&config, &prompts, &cases, &tools);
    let ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, given);
}
