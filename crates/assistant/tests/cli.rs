//! The command line driver: answers from a script, what the person would see on standard output.

use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

fn run(args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn a_script_on_standard_input_reaches_would_run_and_stops_there() {
    // module 13? find by name: the form takes a module's name as well as its number
    let (code, out, err) = run(&["form"], "disks\nlist_disks\n");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("would run"), "{out}");
    assert!(out.contains("\"action\":\"list_disks\""), "{out}");
}

#[test]
fn a_destructive_action_through_the_driver_waits_for_its_typed_string() {
    let (code, out, _) = run(&["form"], "packages_apk\nremove_apk\nbash\ndo it\n");
    assert_eq!(code, 0);
    assert!(!out.contains("would run"), "{out}");
    let (_, out, _) = run(&["form"], "packages_apk\nremove_apk\nbash\nbash\n");
    assert!(
        out.contains("would run") && out.contains("remove_apk"),
        "{out}"
    );
}

#[test]
fn the_driver_never_prints_a_secret_or_the_answer_to_a_hidden_prompt() {
    let (code, out, err) = run(
        &["form"],
        "network\nconnect_wifi\nCafe\nZx9-hunter2-Qq\ndo it\n",
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("would run") && out.contains("[hidden]"),
        "{out}"
    );
    assert!(
        !out.contains("hunter2") && !err.contains("hunter2"),
        "{out}{err}"
    );
}

#[test]
fn a_script_file_with_lists_and_a_clock_directive() {
    let dir = std::env::temp_dir().join(format!("assistant-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lists = dir.join("lists.json");
    std::fs::write(
        &lists,
        r#"{"list_users.users":[{"name":"bob","value":1001}]}"#,
    )
    .unwrap();
    let script = dir.join("script.txt");
    std::fs::write(&script, "users\nset_groups\nbob\nwheel\n@wait 200\ndo it\n").unwrap();
    let (code, out, err) = run(
        &[
            "form",
            "--lists",
            lists.to_str().unwrap(),
            "--script",
            script.to_str().unwrap(),
        ],
        "",
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(code, 0, "{err}");
    assert!(
        !out.contains("would run"),
        "the confirmation was 200 seconds old: {out}"
    );
}

#[test]
fn the_driver_lists_the_similar_pairs_and_checks_the_data() {
    let (code, out, err) = run(&["check"], "");
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, _) = run(&["similar-pairs"], "");
    assert_eq!(code, 0);
    assert!(!out.is_empty());
    let (code, _, err) = run(&["no-such-command"], "");
    assert_eq!(code, 2);
    assert!(!err.is_empty());
}
