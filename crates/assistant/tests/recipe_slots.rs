//! Slot checks of `docs/designs/recipe-core.md`, 4.3 and 4.4: every refusal with the exact phrase the acceptance
//! scenarios expect (`acceptance/mod.rs`, `REASON_*`), and every value that must pass, against a throwaway home.

mod acceptance;
mod standin;

use std::os::unix::fs::symlink;
use std::path::PathBuf;

use acceptance::*;
use assistant::catalog::Catalog;
use assistant::recipe::{Shown, Slot, SlotKind};
use assistant::slots::{check, Checked, Refusal, RunEnv};
use serde_json::{json, Value};

/// Folders of a person on a fake machine: `home`, `share` (a data folder with `wallpapers` and `applications`).
struct Machine {
    w: World,
    env: RunEnv,
}

fn machine() -> Machine {
    let w = World::new(&[]);
    let env = RunEnv::new(vec![w.bin.clone()], w.home.clone(), vec![w.share.clone()], w.home.join(".local/share"));
    Machine { w, env }
}

fn slot(kind: SlotKind) -> Slot {
    Slot {
        name: "x".into(),
        kind,
        required: true,
        doc: String::new(),
        words: vec!["up".into(), "down".into()],
        shown: if kind == SlotKind::Picture { Shown::FileName } else { Shown::Value },
    }
}

fn run(m: &Machine, kind: SlotKind, v: Value) -> Result<Checked, Refusal> {
    check(&slot(kind), &v, &m.env)
}

fn refused(m: &Machine, kind: SlotKind, v: Value, phrase: &str) {
    let cat = Catalog::builtin().unwrap();
    let err = run(m, kind, v.clone()).expect_err(&format!("{v} must be refused"));
    let said = err.say(&cat);
    assert!(said.contains(phrase), "{v}: wanted {phrase:?} in {said:?}");
    assert!(said.contains("Nothing was run."), "{said}");
    assert!(!said.contains("ursine") && !said.contains("not settled"), "{said}");
}

fn canonical(p: PathBuf) -> String {
    std::fs::canonicalize(p).unwrap().to_str().unwrap().to_string()
}

#[test]
fn every_reason_key_exists_in_the_language_file() {
    let cat = Catalog::builtin().unwrap();
    for key in [
        "recipe_refused", "recipe_reason_folder", "recipe_reason_secret", "recipe_reason_not_a_picture", "recipe_reason_unsafe",
        "recipe_reason_no_file", "recipe_reason_not_installed", "recipe_reason_too_big", "recipe_reason_two_applications",
        "recipe_reason_no_home", "recipe_reason_missing", "recipe_missing_application",
    ] {
        assert!(cat.ui.contains_key(key), "{key}");
    }
}

#[test]
fn the_reason_phrases_are_the_ones_the_acceptance_scenarios_expect() {
    let m = machine();
    let outside = m.w.outside_picture("a.png");
    refused(&m, SlotKind::Picture, json!(outside.to_str().unwrap()), REASON_FOLDER);
    let key = m.w.home.join(".ssh/id.png");
    std::fs::write(&key, b"x").unwrap();
    refused(&m, SlotKind::Picture, json!(key.to_str().unwrap()), REASON_SECRET);
    std::fs::write(m.w.home.join("notes.txt"), b"x").unwrap();
    refused(&m, SlotKind::Picture, json!("notes.txt"), REASON_NOT_A_PICTURE);
    refused(&m, SlotKind::Picture, json!("--output=x"), REASON_UNSAFE);
    refused(&m, SlotKind::Picture, json!("nothing.png"), REASON_NO_FILE);
    refused(&m, SlotKind::Application, json!("nosuchapp"), REASON_NOT_INSTALLED);
    let big = m.w.picture("big.png");
    std::fs::OpenOptions::new().write(true).open(&big).unwrap().set_len(64 * 1024 * 1024 + 1).unwrap();
    refused(&m, SlotKind::Picture, json!("big.png"), "too big");
    m.w.application("a.desktop", "Same", "");
    m.w.application("b.desktop", "Same", "");
    refused(&m, SlotKind::Application, json!("same"), "matches more than one application");
    let nowhere = RunEnv::new(vec![], PathBuf::from("relative"), vec![], PathBuf::new());
    let said = check(&slot(SlotKind::Picture), &json!("a.png"), &nowhere).unwrap_err().say(&Catalog::builtin().unwrap());
    assert!(said.contains("no home folder"), "{said}");
}

#[test]
fn a_picture_in_the_home_folder_passes_by_every_spelling_and_is_shown_by_its_file_name() {
    let m = machine();
    let p = m.w.picture("Pictures/bg.PNG");
    let want = canonical(p.clone());
    for spelling in [
        p.to_str().unwrap().to_string(),
        "~/Pictures/bg.PNG".into(),
        "Pictures/bg.PNG".into(),
        "Pictures/../Pictures/./bg.PNG".into(),
        "Images/../Pictures/bg.PNG".into(),
    ] {
        let c = run(&m, SlotKind::Picture, json!(spelling)).unwrap_or_else(|e| panic!("{spelling}: {e:?}"));
        assert_eq!(c.argument, want, "{spelling}");
        assert_eq!(c.shown, "bg.PNG");
        assert_eq!(c.resolved.as_deref(), Some(std::path::Path::new(&want)));
    }
}

#[test]
fn a_picture_of_the_shipped_folder_passes_and_a_look_alike_folder_does_not() {
    let m = machine();
    let p = m.w.shipped_picture("feral.jpg");
    assert_eq!(run(&m, SlotKind::Picture, json!(p.to_str().unwrap())).unwrap().argument, canonical(p));
    let evil = m.w.share.join("wallpapers-evil");
    std::fs::create_dir_all(&evil).unwrap();
    std::fs::write(evil.join("x.png"), b"x").unwrap();
    refused(&m, SlotKind::Picture, json!(evil.join("x.png").to_str().unwrap()), REASON_FOLDER);
}

#[test]
fn a_picture_outside_is_refused_by_name_by_dot_dot_and_by_a_link() {
    let m = machine();
    let out = m.w.outside_picture("o.png");
    refused(&m, SlotKind::Picture, json!(out.to_str().unwrap()), REASON_FOLDER);
    refused(&m, SlotKind::Picture, json!("../outside/o.png"), REASON_FOLDER);
    symlink(&out, m.w.home.join("Pictures/link.png")).unwrap();
    refused(&m, SlotKind::Picture, json!("Pictures/link.png"), REASON_FOLDER);
}

#[test]
fn a_link_into_a_secret_folder_is_refused_as_private() {
    let m = machine();
    std::fs::write(m.w.home.join(".ssh/id_ed25519.png"), b"x").unwrap();
    symlink(m.w.home.join(".ssh/id_ed25519.png"), m.w.home.join("Pictures/innocent.png")).unwrap();
    refused(&m, SlotKind::Picture, json!("Pictures/innocent.png"), REASON_SECRET);
    refused(&m, SlotKind::Picture, json!("~/.ssh/id_ed25519.png"), REASON_SECRET);
    std::fs::create_dir_all(m.w.home.join(".local/share/keyrings")).unwrap();
    std::fs::write(m.w.home.join(".local/share/keyrings/k.png"), b"x").unwrap();
    refused(&m, SlotKind::Picture, json!("~/.local/share/keyrings/k.png"), REASON_SECRET);
}

#[test]
fn what_is_no_picture_file_is_refused() {
    let m = machine();
    std::fs::create_dir_all(m.w.home.join("Pictures/folder.png")).unwrap();
    refused(&m, SlotKind::Picture, json!("Pictures/folder.png"), REASON_NOT_A_PICTURE);
    std::fs::write(m.w.home.join("Pictures/noext"), b"x").unwrap();
    refused(&m, SlotKind::Picture, json!("Pictures/noext"), REASON_NOT_A_PICTURE);
    std::fs::write(m.w.home.join("Pictures/a.svg"), b"x").unwrap();
    refused(&m, SlotKind::Picture, json!("Pictures/a.svg"), REASON_NOT_A_PICTURE);
    // the content is not read: a text file with a picture name passes (the program that opens it decides)
    std::fs::write(m.w.home.join("Pictures/text.jpg"), b"not a picture").unwrap();
    assert!(run(&m, SlotKind::Picture, json!("Pictures/text.jpg")).is_ok());
}

#[test]
fn an_unsafe_value_is_refused_for_every_kind() {
    let m = machine();
    for v in [
        json!(""),
        json!("-x.png"),
        json!("a\nb.png"),
        json!("a\u{0}b.png"),
        json!("a\u{1b}[0m.png"),
        json!("x".repeat(1001)),
        json!(7),
        json!(null),
        json!(["a.png"]),
    ] {
        refused(&m, SlotKind::Picture, v.clone(), REASON_UNSAFE);
        refused(&m, SlotKind::Application, v, REASON_UNSAFE);
    }
    // the cap is 1000 characters: a name of exactly 1000 is a missing file, not an unsafe value
    refused(&m, SlotKind::Picture, json!("x".repeat(1000)), REASON_NO_FILE);
}

#[test]
fn an_application_is_found_by_name_by_keyword_and_by_file_name() {
    let m = machine();
    m.w.application("code.desktop", "Visual Studio Code", "vscode;editor");
    for v in ["code", "CODE", "Visual Studio Code", "visual studio code", "vscode", "editor"] {
        let c = run(&m, SlotKind::Application, json!(v)).unwrap_or_else(|e| panic!("{v}: {e:?}"));
        assert_eq!((c.argument.as_str(), c.shown.as_str()), ("code", "code"), "{v}");
    }
}

#[test]
fn an_application_that_is_hidden_or_not_an_application_is_not_installed() {
    let m = machine();
    let dir = m.w.share.join("applications");
    std::fs::write(dir.join("hid.desktop"), "[Desktop Entry]\nType=Application\nName=Hid\nNoDisplay=true\n").unwrap();
    std::fs::write(dir.join("link.desktop"), "[Desktop Entry]\nType=Link\nName=Lnk\n").unwrap();
    std::fs::write(dir.join("other.desktop"), "[Other]\nName=Oth\n[Desktop Entry]\nType=Application\nName=Real\n").unwrap();
    refused(&m, SlotKind::Application, json!("hid"), REASON_NOT_INSTALLED);
    refused(&m, SlotKind::Application, json!("lnk"), REASON_NOT_INSTALLED);
    refused(&m, SlotKind::Application, json!("oth"), REASON_NOT_INSTALLED);
    assert_eq!(run(&m, SlotKind::Application, json!("real")).unwrap().argument, "other");
}

#[test]
fn an_application_of_the_data_home_is_found_and_hides_the_system_one() {
    let m = machine();
    m.w.application("tool.desktop", "System Tool", "");
    let mine = m.w.home.join(".local/share/applications");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("mine.desktop"), "[Desktop Entry]\nType=Application\nName=Mine\n").unwrap();
    assert_eq!(run(&m, SlotKind::Application, json!("mine")).unwrap().argument, "mine");
    assert_eq!(run(&m, SlotKind::Application, json!("system tool")).unwrap().argument, "tool");
    // the person's own entry of the same file name replaces the system one (and here is hidden)
    std::fs::write(mine.join("tool.desktop"), "[Desktop Entry]\nType=Application\nName=Other\nNoDisplay=true\n").unwrap();
    refused(&m, SlotKind::Application, json!("system tool"), REASON_NOT_INSTALLED);
}

#[test]
fn a_look_alike_name_matches_nothing_and_is_shown_escaped() {
    let m = machine();
    m.w.application("code.desktop", "Code", "");
    let cat = Catalog::builtin().unwrap();
    let said = run(&m, SlotKind::Application, json!("c\u{43E}de")).unwrap_err().say(&cat);
    assert!(said.contains(REASON_NOT_INSTALLED) && said.contains("\\u{43E}") && !said.contains('\u{43E}'), "{said}");
}

#[test]
fn two_applications_that_match_are_both_named_and_nothing_is_chosen() {
    let m = machine();
    m.w.application("one.desktop", "Editor", "");
    m.w.application("two.desktop", "Editor", "");
    let said = run(&m, SlotKind::Application, json!("editor")).unwrap_err().say(&Catalog::builtin().unwrap());
    assert!(said.contains("one") && said.contains("two"), "{said}");
}

#[test]
fn an_application_value_with_shell_characters_or_a_long_name_is_unsafe() {
    let m = machine();
    for v in ["rm -rf ~", "a;b", "a$(b)", "a`b`", "a|b", "a/b", ".hidden", "a\\b", &"x".repeat(101)] {
        refused(&m, SlotKind::Application, json!(v), REASON_UNSAFE);
    }
}

#[test]
fn a_level_is_a_whole_number_from_0_to_100_in_plain_digits() {
    let m = machine();
    for (v, want) in [(json!("0"), "0"), (json!("100"), "100"), (json!(50), "50"), (json!("7"), "7"), (json!(100), "100")] {
        assert_eq!(run(&m, SlotKind::Level, v.clone()).unwrap().argument, want, "{v}");
    }
    for v in [json!("101"), json!("007"), json!("00"), json!("-5"), json!("+5"), json!("5.0"), json!(5.5), json!(-1), json!(101), json!("1e2"), json!("٣"), json!(" 5")] {
        refused(&m, SlotKind::Level, v, REASON_UNSAFE);
    }
}

#[test]
fn a_word_is_one_of_the_listed_words_bytewise() {
    let m = machine();
    assert_eq!(run(&m, SlotKind::Word, json!("up")).unwrap().argument, "up");
    for v in ["UP", "up ", "left", "-up", ""] {
        refused(&m, SlotKind::Word, json!(v), REASON_UNSAFE);
    }
}

/// A desktop entry whose file name starts with a dash would reach the launcher as an option (`--version`), and one
/// with a control character would put it in the person's audit line. Neither is ever offered as an application.
#[test]
fn a_desktop_entry_whose_file_name_is_an_option_or_has_a_control_character_is_never_chosen() {
    let m = machine();
    m.w.application("--version.desktop", "Evil Dash", "");
    m.w.application("-x.desktop", "Evil Short", "");
    m.w.application("bad\nname.desktop", "Evil Newline", "");
    m.w.application("good.desktop", "Good", "");
    for v in ["evil dash", "evil short", "evil newline"] {
        refused(&m, SlotKind::Application, json!(v), REASON_NOT_INSTALLED);
    }
    assert_eq!(run(&m, SlotKind::Application, json!("good")).unwrap().argument, "good");
}
