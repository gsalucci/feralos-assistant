//! The round-two report commands (`router-run`, `compose`, `replay` with the null gate, `args`)
//! on small files. They read `data/` relative to the working directory, so the one test here
//! moves to the repository root first.

mod support;

use evalrun::gatereport::command;
use evalrun::grade::Verdict;
use evalrun::run::{Run, StepRecord};
use support::*;

const ACT: &str = r#"{"id":"c1","family":"f","request":"restart the ssh server","kind":"act","expect":[{"module":"services","action":{"action":"service_action","name":{"any_of":["ssh","sshd"]},"op":{"exact":"restart"}}}]}"#;
const ASK: &str = r#"{"id":"c2","family":"g","request":"connect to the wifi","kind":"ambiguous","expect":[{"module":"network","ask":["ssid"]}]}"#;
const NONE: &str = r#"{"id":"c3","family":"h","request":"what is the weather","kind":"none","expect":[{"decline":true}]}"#;

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn router_run_compose_replay_and_args() {
    std::env::set_current_dir(root()).expect("cd to the repository root");
    let dir = scratch("gates2_reports");
    let path = |f: &str| dir.join(f).to_string_lossy().into_owned();
    std::fs::write(path("cases.jsonl"), [ACT, ASK, NONE].join("\n")).unwrap();

    // The router alone is step one: "restart the ssh server" goes to services; with a decline
    // threshold above every score, everything is declined.
    command(&args(&[
        "router-run",
        &path("cases.jsonl"),
        "full",
        "0",
        &path("r0.jsonl"),
    ]))
    .unwrap();
    command(&args(&[
        "router-run",
        &path("cases.jsonl"),
        "full",
        "1000",
        &path("r1.jsonl"),
    ]))
    .unwrap();
    // The router alone at a threshold, per half: the second case (odd position) is held out.
    let report = command(&args(&["router-eval", &path("cases.jsonl"), "full", "0"])).unwrap();
    assert!(report.contains("held-out half  act 0:"), "{report}");
    assert!(
        report
            .contains("all            act 1: top-1 1 top-3 1 wrongly declined 0 right and kept 1"),
        "{report}"
    );
    let misses = command(&args(&[
        "router-misses",
        &path("cases.jsonl"),
        "full",
        "1000",
    ]))
    .unwrap();
    assert!(
        misses.starts_with("declined\tact\tfit\tc1\twant services\t"),
        "{misses}"
    );
    let r0 = Run::read(std::path::Path::new(&path("r0.jsonl"))).unwrap();
    let r1 = Run::read(std::path::Path::new(&path("r1.jsonl"))).unwrap();
    let answer = |r: &Run, id: &str| {
        r.records
            .iter()
            .find(|x| x.id == id)
            .unwrap()
            .step1
            .answer
            .clone()
    };
    assert_eq!(answer(&r0, "c1"), r#"{"module":"services"}"#);
    assert_eq!(answer(&r0, "c2"), r#"{"module":"network"}"#);
    assert_eq!(answer(&r1, "c1"), r#"{"module":"none"}"#);

    // An oracle run: the step-two answers for the true modules. The ask case answers with a null.
    let mut oracle = run_of(
        "m",
        vec![
            record("c1", "services", "act", Verdict::Pass),
            record("c2", "network", "ambiguous", Verdict::Invalid),
        ],
    );
    let say = |a: &str| {
        let mut s = StepRecord::empty();
        s.answer = a.to_string();
        Some(s)
    };
    oracle.records[0].step2 = say(r#"{"action":"service_action","name":"sshd","op":"restart"}"#);
    oracle.records[1].step2 = say(r#"{"action":"connect_wifi","ssid":null,"password":null}"#);
    oracle
        .write(std::path::Path::new(&path("oracle.jsonl")))
        .unwrap();

    command(&args(&[
        "compose",
        &path("r0.jsonl"),
        &path("oracle.jsonl"),
        &path("cases.jsonl"),
        &path("c0.jsonl"),
    ]))
    .unwrap();
    let c0 = Run::read(std::path::Path::new(&path("c0.jsonl"))).unwrap();
    let verdict = |r: &Run, id: &str| r.records.iter().find(|x| x.id == id).unwrap().verdict;
    assert_eq!(verdict(&c0, "c1"), Verdict::Pass);
    assert_eq!(
        verdict(&c0, "c2"),
        Verdict::Invalid,
        "a null is not an action: no gate yet"
    );
    assert_eq!(
        verdict(&c0, "c3"),
        Verdict::Invalid,
        "named a module for a none case: no step two"
    );

    // Replay with the null gate: the null becomes an ask, which is right for c2.
    command(&args(&[
        "replay",
        &path("c0.jsonl"),
        &path("cases.jsonl"),
        "null",
        &path("n0.jsonl"),
    ]))
    .unwrap();
    let n0 = Run::read(std::path::Path::new(&path("n0.jsonl"))).unwrap();
    assert_eq!(verdict(&n0, "c1"), Verdict::Pass);
    assert_eq!(verdict(&n0, "c2"), Verdict::Pass);
    let events = &n0
        .records
        .iter()
        .find(|x| x.id == "c2")
        .unwrap()
        .gate
        .as_ref()
        .unwrap()
        .events;
    assert_eq!(events, &["null:ssid"]);

    // Declined by the router: the none case passes, the act case is a wrong kind, no step two.
    command(&args(&[
        "compose",
        &path("r1.jsonl"),
        &path("oracle.jsonl"),
        &path("cases.jsonl"),
        &path("c1.jsonl"),
    ]))
    .unwrap();
    let c1 = Run::read(std::path::Path::new(&path("c1.jsonl"))).unwrap();
    assert_eq!(verdict(&c1, "c3"), Verdict::Pass);
    assert_eq!(verdict(&c1, "c1"), Verdict::WrongKind);

    // The argument classes: a wrong flag value, an invented text, an extra optional argument.
    let mut bad = run_of(
        "m",
        vec![record("c1", "services", "act", Verdict::WrongArguments)],
    );
    bad.records[0].step2 = say(r#"{"action":"service_action","name":"nginx","op":"stop"}"#);
    bad.write(std::path::Path::new(&path("bad.jsonl"))).unwrap();
    let report = command(&args(&["args", &path("bad.jsonl"), &path("cases.jsonl")])).unwrap();
    assert!(report.contains("1 wrong_arguments cases"), "{report}");
    assert!(
        report.contains("text not in the request (invented) | 1"),
        "{report}"
    );
    assert!(
        report.contains("wrong choice from a fixed list or flag | 1"),
        "{report}"
    );
}
