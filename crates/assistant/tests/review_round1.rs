//! Regression tests of the first review round of step 2 (findings F001 to F003), through the
//! command line driver's `ask` command.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");
const WIFI_OFF: &str = r#"{"module":"network","request":"disable the wifi radio","answer":{"action":"set_wifi_enabled","enabled":false}}"#;
// a pasted line is marked by a pattern (`WARN`, `Error:`) or by its length; a pattern word is a word nothing
// accounts for, so since the one accounting rule such a line is a choice before it is a paste: the line
// here is marked by its length (over 200 characters, most of them white space between two words, which the
// grammar of a certain request reads as one break; it was thirty `please`, of which the grammar takes one)
// and is otherwise fully understood
const READ: &str = r#"{"module":"network","request":"show                                                                                                                                                                                                        the network devices","answer":{"action":"get_network"}}"#;

/// The embedding reading cannot be switched off: the ranking puts each scripted answer first.
fn rankings_of(proposals: &[&str]) -> String {
    proposals
        .iter()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let action = v["answer"]["action"].as_str()?.to_string();
            Some(format!(
                "{}\n",
                serde_json::json!({"request": v["request"], "ranking": [action]})
            ))
        })
        .collect()
}

fn ask(name: &str, proposals: &[&str], script: &[&str], extra: &[&str]) -> String {
    let d = std::env::temp_dir().join(format!("fa-review1-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("p.jsonl"), proposals.join("\n") + "\n").unwrap();
    std::fs::write(d.join("r.jsonl"), rankings_of(proposals)).unwrap();
    std::fs::write(d.join("s.txt"), script.join("\n") + "\n").unwrap();
    let out = Command::new(BIN)
        .current_dir(&d)
        .args(["ask"])
        .args(extra)
        .args([
            "--proposals",
            "p.jsonl",
            "--rankings",
            "r.jsonl",
            "--script",
            "s.txt",
        ])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&d).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// F001: a read confirmed after a paste is not "another change": the repeat line stays.
#[test]
fn a_confirmed_read_between_two_identical_changes_keeps_the_repeat_line() {
    let out = ask(
        "repeat",
        &[WIFI_OFF, READ],
        &[
            "disable the wifi radio",
            "do it",
            "show                                                                                                                                                                                                        the network devices",
            "do it",
            "disable the wifi radio",
        ],
        &[],
    );
    let second = out.split("> disable the wifi radio").nth(2).expect(&out);
    assert!(
        second.contains("You ran this same change just before"),
        "{out}"
    );
}

/// F002: a change whose request needed a fill-in answer is not confirmed by that answer.
#[test]
fn a_fill_in_answer_does_not_stand_for_a_confirmation() {
    let out = ask(
        "fill",
        &[
            r#"{"module":"network","request":"switch the wifi radio","answer":{"action":"set_wifi_enabled"}}"#,
        ],
        &["switch the wifi radio", "off"],
        &["--unconfirmed", "all"],
    );
    assert!(!out.contains("@state Executed"), "{out}");
}

/// F002: the repeat check also holds for a change completed by a fill-in answer.
#[test]
fn a_repeated_change_completed_by_a_fill_in_answer_is_confirmed() {
    let out = ask(
        "fillrepeat",
        &[
            WIFI_OFF,
            r#"{"module":"network","request":"switch the wifi radio","answer":{"action":"set_wifi_enabled"}}"#,
        ],
        &[
            "disable the wifi radio",
            "do it",
            "switch the wifi radio",
            "off",
        ],
        &["--unconfirmed", "all"],
    );
    let last = out.split("> off").nth(1).expect(&out);
    assert!(
        last.contains("You ran this same change just before"),
        "{out}"
    );
}

/// F003: every source file of the program is part of the program hash of the list identity.
#[test]
fn the_program_hash_covers_every_source_file() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let unconf = std::fs::read_to_string(src.join("unconf.rs")).unwrap();
    for e in std::fs::read_dir(&src).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".rs") && name != "main.rs" && name != "lib.rs" {
            assert!(
                unconf.contains(&format!("include_str!(\"{name}\")")),
                "the program hash leaves out {name}"
            );
        }
    }
}
