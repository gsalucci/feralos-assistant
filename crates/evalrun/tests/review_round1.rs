//! Regression tests of the first review round (findings F001 to F005).

mod support;

use std::process::Command;

use evalrun::freeze::sha256_hex;
use evalrun::grade::extract_object;
use evalrun::report::{compare, report};
use evalrun::testset::{check_file, ViolationKind};
use support::*;

/// F001: a balanced pair that is not JSON (`{module}`) in the prose before the answer is skipped.
#[test]
fn prose_with_a_brace_pair_before_the_answer_still_finds_the_answer() {
    for text in [
        r#"Use the {module} key: {"module":"none"}"#,
        r#"Fill {a} and {b}: {"module":"none"}"#,
        r#"{ {"module":"none"}"#,
    ] {
        let got = extract_object(text).unwrap_or_else(|| panic!("no object in {text}"));
        assert_eq!(got["module"], "none", "{text}");
    }
    // Still no answer: only a trailing comma object, and what sits inside a skipped pair.
    assert!(extract_object(r#"{"module":"none",}"#).is_none());
    assert!(extract_object(r#"{"a":{"module":"none"},}"#).is_none());
}

/// F004: the opening reasoning tag is missing, braces inside the reasoning are not the answer.
#[test]
fn a_reasoning_block_without_its_opening_tag_is_stripped() {
    let text = r#"I could emit {"module":"x"} or so.</think> {"module":"none"}"#;
    assert_eq!(extract_object(text).expect("object")["module"], "none");
    let text = "think {a</thinking>\n```json\n{\"module\":\"none\"}\n```";
    assert_eq!(extract_object(text).expect("object")["module"], "none");
}

fn runs(models: [&str; 3]) -> Vec<evalrun::run::Run> {
    models.iter().map(|m| run_with_passes(m, 4, 2)).collect()
}

/// F002: three run files of three models are not one report; a comparison side is one model.
#[test]
fn run_files_of_different_models_are_refused() {
    assert!(report(&runs(["a", "a", "a"])).is_ok());
    let err = report(&runs(["a", "b", "c"])).expect_err("mixed models");
    assert!(err.contains("different models"), "{err}");

    assert!(compare(&runs(["a", "a", "a"]), &runs(["b", "b", "b"])).is_ok());
    for (a, b) in [
        (["a", "b", "a"], ["c", "c", "c"]),
        (["a", "a", "a"], ["c", "d", "c"]),
    ] {
        let err = compare(&runs(a), &runs(b)).expect_err("a side of mixed models");
        assert!(err.contains("different models"), "{err}");
    }
}

/// F003: a run command that errors out before running leaves no line in the frozen-set log.
#[test]
fn a_failed_run_is_not_logged_as_a_test_run() {
    let dir = scratch("failed_run_log");
    let data = dir.join("data");
    for sub in ["cases", "prompts"] {
        std::fs::create_dir_all(data.join(sub)).expect("create directory");
    }
    for rel in [
        "tools.json",
        "cases/test.jsonl",
        "prompts/step1.txt",
        "prompts/step2.txt",
    ] {
        std::fs::copy(root().join("data").join(rel), data.join(rel)).expect("copy data");
    }
    let test = std::fs::read(data.join("cases/test.jsonl")).expect("read test set");
    std::fs::write(data.join("cases/test.sha256"), sha256_hex(&test)).expect("write hash");
    for missing in [
        &["--model", "m"][..],
        &["--endpoint", "http://127.0.0.1:1"][..],
    ] {
        let status = Command::new(env!("CARGO_BIN_EXE_evalrun"))
            .arg("run")
            .args(missing)
            .args(["--strategy", "two_step", "--constrain", "off", "--cases"])
            .arg(data.join("cases/test.jsonl"))
            .arg("--out")
            .arg(dir.join("o.jsonl"))
            .arg("--data-dir")
            .arg(&data)
            .output()
            .expect("start evalrun");
        assert_eq!(status.status.code(), Some(2), "{missing:?}");
        assert!(!data.join("cases/test-runs.log").exists(), "{missing:?}");
    }
}

/// F005: every `any_of` spelling must deserialize, not only the first.
#[test]
fn every_any_of_spelling_is_checked_for_deserialization() {
    let case = |ops: &str| {
        format!(
            r#"{{"id":"a1","family":"services/service_action/ssh","request":"restart the ssh server","kind":"act","expect":[{{"module":"services","action":{{"action":"service_action","name":{{"exact":"ssh"}},"op":{{"any_of":{ops}}}}}}}]}}"#
        )
    };
    let kinds = |ops: &str| -> Vec<ViolationKind> {
        check_file(&case(ops), &tools())
            .iter()
            .map(|v| v.kind)
            .collect()
    };
    assert!(kinds(r#"["restart","bogus"]"#).contains(&ViolationKind::NotDeserializable));
    assert!(kinds(r#"["restart","restart"]"#).is_empty());
}

/// F006: a closing reasoning tag inside a string of the answer is part of the answer.
#[test]
fn a_closing_reasoning_tag_inside_the_answer_is_not_a_cut() {
    for text in [
        r#"{"module":"none","why":"no </think> here"}"#,
        r#"```json
{"module":"none","why":"</thinking> inside"}
```"#,
    ] {
        assert_eq!(
            extract_object(text).expect(text)["module"],
            "none",
            "{text}"
        );
    }
    // The cut still happens when the tag is outside every object.
    let text = r#"maybe {"module":"x","why":"a"} then</think> {"module":"none"}"#;
    assert_eq!(extract_object(text).expect("object")["module"], "none");
}

/// F007: the frozen-set log line exists before the run ends, so a killed run still leaves it.
#[test]
fn a_run_killed_partway_on_the_frozen_set_leaves_its_log_line() {
    let dir = scratch("killed_run_log");
    let data = dir.join("data");
    for sub in ["cases", "prompts"] {
        std::fs::create_dir_all(data.join(sub)).expect("create directory");
    }
    for rel in [
        "tools.json",
        "cases/test.jsonl",
        "prompts/step1.txt",
        "prompts/step2.txt",
    ] {
        std::fs::copy(root().join("data").join(rel), data.join(rel)).expect("copy data");
    }
    let test = std::fs::read(data.join("cases/test.jsonl")).expect("read test set");
    std::fs::write(data.join("cases/test.sha256"), sha256_hex(&test)).expect("write hash");
    // A server that accepts and never answers keeps the run busy.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .arg("run")
        .args(["--endpoint", &format!("http://127.0.0.1:{port}")])
        .args([
            "--model",
            "m",
            "--strategy",
            "two_step",
            "--constrain",
            "off",
        ])
        .arg("--cases")
        .arg(data.join("cases/test.jsonl"))
        .arg("--out")
        .arg(dir.join("o.jsonl"))
        .arg("--data-dir")
        .arg(&data)
        .spawn()
        .expect("start evalrun");
    let (_held, _) = listener.accept().expect("the run connects");
    let log = data.join("cases/test-runs.log");
    let logged = std::fs::metadata(&log)
        .map(|m| m.len() > 0)
        .unwrap_or(false);
    child.kill().expect("kill the run");
    child.wait().expect("reap");
    assert!(logged, "no log line while the run was still going");
}
