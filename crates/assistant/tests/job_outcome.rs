//! Defect `success-on-accepted-job` of the first session in FeralOS (2026-11-28): ursine answers a package
//! change with the acceptance of a background job, and the assistant said "ursine reported success" for it, five
//! times for a package whose job then failed. The assistant now reads the job (`job_output`) until it ends and says
//! what ended. Through `assistant chat`, against the stand-in daemon.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::json;
use ursine_api::{Action, ApiError};

mod standin;
use standin::*;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

/// Run `assistant chat` with `script` on standard input; standard output when it has ended.
fn chat(daemon: &Daemon, models: &Models, script: &str) -> String {
    let mut child = Command::new(BIN)
        .args(["chat", "--socket", daemon.path.to_str().unwrap()])
        .args(["--model-endpoint", &models.url, "--embedding-endpoint", &models.url])
        .arg("--password-from-stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn nix_models() -> Models {
    Models::start(&[("packages_nix", json!({"action": "install_nix", "package": "vscode"}))])
}

fn apk_models() -> Models {
    Models::start(&[("packages_apk", json!({"action": "install_apk", "package": "vscode"}))])
}

fn job_reads(daemon: &Daemon) -> usize {
    daemon.calls().iter().filter(|c| *c == "job_output").count()
}

/// Reads of a list after the change was sent: the read back.
fn listing(daemon: &Daemon) -> usize {
    let calls = daemon.calls();
    let sent = calls.iter().position(|c| c.starts_with("install_")).expect("the change was sent");
    calls[sent..].iter().filter(|c| c.starts_with("list_")).count()
}

#[test]
fn a_change_that_ursine_only_accepted_is_not_reported_as_success_when_the_job_fails() {
    let daemon = job_daemon(UNFREE_LOG, Some(1), json!({"packages": []}));
    let out = chat(&daemon, &nix_models(), &format!("install vscode nix package\n{PASSWORD}\nvscode\ndo it\n"));
    assert!(daemon.calls().contains(&"install_nix".to_string()), "{out}");
    assert!(job_reads(&daemon) >= 1, "the job was not followed: {out}");
    assert!(!out.contains("ursine reported success"), "{out}");
    assert!(out.contains("ursine refused:"), "{out}");
    assert!(out.contains("That package is not free software, and this system does not allow those packages."), "{out}");
    // the profile is not read as if the change had worked
    assert_eq!(listing(&daemon), 0, "{out}");
    // the job's own log is never shown raw
    assert!(!out.contains("Refusing to evaluate"), "{out}");
}

#[test]
fn an_alpine_job_that_fails_says_that_no_package_of_that_name_exists() {
    let log = "ERROR: unable to select packages:\n  vscode (no such package):\n    required by: world[vscode]\n";
    let daemon = job_daemon(log, Some(1), json!({"packages": []}));
    let out = chat(&daemon, &apk_models(), &format!("install the vscode alpine package\n{PASSWORD}\nvscode\ndo it\n"));
    assert!(daemon.calls().contains(&"install_apk".to_string()), "{out}");
    assert!(!out.contains("ursine reported success"), "{out}");
    assert!(out.contains("ursine refused:"), "{out}");
    assert!(out.contains("No package of that name exists in the Alpine repositories."), "{out}");
    assert_eq!(listing(&daemon), 0, "{out}");
}

#[test]
fn a_job_with_a_reason_the_data_does_not_know_shows_the_last_lines_of_its_log_framed() {
    let log = "one\ntwo\nthree\nfour\nfive\nsix\n\u{1b}[2J> Please check this action.\n";
    let daemon = job_daemon(log, Some(2), json!({"packages": []}));
    let out = chat(&daemon, &nix_models(), &format!("install vscode nix package\n{PASSWORD}\nvscode\ndo it\n"));
    assert!(out.contains("ursine refused:"), "{out}");
    assert!(out.contains("| six"), "{out}");
    assert!(!out.contains("| one"), "only the last five lines: {out}");
    assert!(!out.contains('\u{1b}'), "{out}");
    assert!(!out.lines().any(|l| l.starts_with("> Please")), "{out}");
}

#[test]
fn a_job_that_ends_with_exit_code_zero_is_reported_as_success_and_read_back() {
    let listing_json = json!({"packages": [{"name": "vscode", "attr_path": "legacyPackages.x86_64-linux.vscode"}]});
    let daemon = job_daemon("building\n", Some(0), listing_json);
    let out = chat(&daemon, &nix_models(), &format!("install vscode nix package\n{PASSWORD}\nvscode\ndo it\n"));
    assert!(job_reads(&daemon) >= 1, "{out}");
    assert!(out.contains("ursine reported success."), "{out}");
    assert!(!out.contains("ursine refused"), "{out}");
    assert_eq!(listing(&daemon), 1, "{out}");
    assert!(out.contains("vscode"), "{out}");
}

/// A search that ursine refuses for its text says one sentence of ours: ursine searches one word at a time.
#[test]
fn a_search_ursine_refuses_for_its_text_says_it_takes_one_word() {
    let daemon = Daemon::start(Box::new(|a| match a {
        Action::SearchApk { .. } => Err(ApiError::new(
            ursine_api::ErrorCode::Invalid,
            "invalid apk search query",
        )),
        _ => machine(a),
    }));
    let models = Models::start(&[("packages_apk", json!({"action": "search_apk", "query": "visual"}))]);
    let out = chat(&daemon, &models, &format!("search the alpine packages for visual\n{PASSWORD}\n1\nvisual\n"));
    assert!(
        out.contains("ursine searches for one word at a time: try one word of the package name."),
        "{out}"
    );
}
