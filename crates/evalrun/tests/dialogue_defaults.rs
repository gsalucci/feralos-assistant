//! The measurement command must measure the shipped build: its default for a declined request is
//! the engine's own default, and a missing fixture is an error that names the file.

use std::path::{Path, PathBuf};
use std::process::Command;

use assistant::dialogue::{Decline, Params};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sim(extra: &[&str], feralos_root: Option<&Path>) -> (bool, String) {
    let answers = root().join("results/dialogue/q06-answers.jsonl");
    let mut c = Command::new(env!("CARGO_BIN_EXE_evalrun"));
    c.args(["dialogue", "sim", "--set", "dev", "--json", "--answers"])
        .arg(answers)
        .args(extra);
    if let Some(r) = feralos_root {
        c.env("FERALOS_ROOT", r);
    }
    let o = c.output().unwrap();
    let text = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    (o.status.success(), text)
}

fn flag(d: Decline) -> &'static str {
    match d {
        Decline::OutOfScope => "out",
        Decline::Choose => "choose",
    }
}

#[test]
fn the_default_for_a_declined_request_is_the_shipped_default() {
    let shipped = Params::default().decline;
    let other = match shipped {
        Decline::OutOfScope => Decline::Choose,
        Decline::Choose => Decline::OutOfScope,
    };
    let (ok, by_default) = sim(&[], None);
    let (_, explicit_shipped) = sim(&["--decline", flag(shipped)], None);
    let (_, explicit_other) = sim(&["--decline", flag(other)], None);
    assert!(ok, "{by_default}");
    // the control: the two settings must differ on this set, or the comparison proves nothing
    assert_ne!(
        explicit_shipped, explicit_other,
        "the decline setting changes nothing here"
    );
    assert_eq!(
        by_default, explicit_shipped,
        "no --decline must mean the shipped default"
    );
}

/// A folder holding the dev cases only, so the default lists and embedding files are missing.
fn bare_root(name: &str, with_embed: bool, with_lists: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fa-defaults-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let real = root().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::create_dir_all(dir.join("results/dialogue")).unwrap();
    let link = |from: PathBuf, to: PathBuf| std::os::unix::fs::symlink(from, to).unwrap();
    link(real.join("data/cases"), dir.join("data/cases"));
    link(real.join("data/unseen"), dir.join("data/unseen"));
    if with_embed {
        link(
            real.join("results/dialogue/embed-ranks.jsonl"),
            dir.join("results/dialogue/embed-ranks.jsonl"),
        );
    }
    if with_lists {
        link(real.join("data/fixtures"), dir.join("data/fixtures"));
    }
    dir
}

#[test]
fn a_missing_system_lists_fixture_is_an_error_naming_the_file() {
    let dir = bare_root("lists", true, false);
    let (ok, text) = sim(&[], Some(&dir));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ok, "ran with no lists fixture: {text}");
    assert!(text.contains("feralos-lists.json"), "{text}");
}

#[test]
fn a_missing_embedding_ranking_is_an_error_naming_the_file() {
    let dir = bare_root("embed", false, true);
    let (ok, text) = sim(&[], Some(&dir));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ok, "ran with no embedding ranking: {text}");
    assert!(text.contains("embed-ranks.jsonl"), "{text}");
}
