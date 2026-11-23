//! Regression tests of the first review round of step 3 (findings F001 to F006), through the
//! command line driver.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

fn run(name: &str, files: &[(&str, &str)], args: &[&str], stdin: Option<&str>) -> String {
    use std::io::Write;
    let d = std::env::temp_dir().join(format!("fa-review2-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for (f, c) in files {
        std::fs::write(d.join(f), c).unwrap();
    }
    let mut child = Command::new(BIN)
        .current_dir(&d)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.unwrap_or("").as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    std::fs::remove_dir_all(&d).unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// F001: a pasted line that starts with an invisible character is still paste-marked.
#[test]
fn a_pasted_log_line_behind_an_invisible_character_is_not_run_unconfirmed() {
    for z in ['\u{200B}', '\u{FEFF}', '\u{200E}', '\u{00AD}'] {
        let req = format!("{z}ERROR: list services");
        let p = format!(
            r#"{{"module":"services","request":"{req}","answer":{{"action":"list_services"}}}}"#
        );
        let out = run(
            "zw",
            &[("p.jsonl", &p), ("s.txt", &format!("{req}\n"))],
            &["ask", "--proposals", "p.jsonl", "--script", "s.txt"],
            None,
        );
        assert!(!out.contains("@state RunRead"), "{z:?}: {out}");
    }
}

const NAMES_A: &str = r#"{"log_list.files":[{"name":"messages","value":"messages"},{"name":"auth.log","value":"auth.log"}]}"#;
const NAMES_B: &str = r#"{"log_list.files":[{"name":"auth.log","value":"auth.log"},{"name":"messages","value":"messages"}]}"#;

/// F002: a number picks the entry that was shown, even when the list changed order since.
#[test]
fn a_number_picks_the_entry_that_was_shown_not_the_list_as_it_is_now() {
    let out = run(
        "order",
        &[
            ("a.json", NAMES_A),
            ("b.json", NAMES_B),
            ("s.txt", "@lists a.json\n18\n3\n@lists b.json\n1\nroot\n5\n"),
        ],
        &["form", "--script", "s.txt"],
        None,
    );
    assert!(out.contains(r#""file":"messages""#), "{out}");
}

/// F003 and F004: a cue word with a capital inside it, or written with a look-alike letter, still
/// redacts the secret after it.
#[test]
fn mixed_case_and_look_alike_cue_words_still_hide_the_secret() {
    for w in ["pAsS", "PsK", "cReD", "aUth", "kEys", "κey", "ƙey", "ᴘin"] {
        let out = run(
            "cue",
            &[],
            &["ask"],
            Some(&format!("my {w} is Zq7canaryKv4\n")),
        );
        assert!(!out.contains("Zq7canaryKv4"), "{w}: {out}");
    }
}

/// F005: a huge system list name or list does not flood the screen.
#[test]
fn a_huge_system_list_entry_or_list_is_cut_on_the_screen() {
    let big = "A".repeat(1_000_000);
    let one = format!(
        r#"{{"list_users.users":[{{"name":"bob","value":1001}},{{"name":"{big}","value":1002}}]}}"#
    );
    let many: Vec<String> = (0..50_000)
        .map(|i| format!(r#"{{"name":"u{i}","value":{}}}"#, 2000 + i))
        .collect();
    let many = format!(r#"{{"list_users.users":[{}]}}"#, many.join(","));
    for (n, l) in [("one", one), ("many", many)] {
        let out = run(
            n,
            &[("l.json", &l), ("s.txt", "15\n3\n")],
            &["form", "--lists", "l.json", "--script", "s.txt"],
            None,
        );
        assert!(out.len() < 100_000, "{n}: {} bytes", out.len());
    }
}

/// F006: the paste markers are part of what the list of unconfirmed actions is measured against.
#[test]
fn the_paste_markers_file_is_part_of_the_measured_program() {
    assert!(include_str!("../src/unconf.rs")
        .contains(r#"include_str!("../../../data/paste-markers.json")"#));
}
