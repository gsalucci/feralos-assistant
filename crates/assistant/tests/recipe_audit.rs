//! Section 8 of `docs/designs/recipe-core.md`: a recipe run leaves nothing in ursine's own audit file, so the
//! assistant writes its own, and the line of a recipe holds the program, the arguments with every value hidden, the exit
//! status, the duration and the byte counts: never a value, never a word a program printed.

mod acceptance;
mod recipe_support;
mod standin;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use acceptance::World;
use assistant::catalog::Catalog;
use assistant::chat::audit_file;
use assistant::composite::{Composite, CompositeLists};
use assistant::dialogue::{Dialogue, Tag};
use assistant::lists::StaticLists;
use assistant::runner::RunEnv;
use recipe_support::*;
use serde_json::{json, Value};

const CANARY: &str = "CANARY-OUTPUT-71c2";

struct Rig {
    d: Dialogue<'static>,
    w: World,
    file: PathBuf,
}

fn rig(answer: Value, programs: &[(&str, &str)]) -> Rig {
    let w = World::new(&[]);
    for (name, body) in programs {
        fake(&w.bin, &w.log, name, body);
    }
    let env = RunEnv::new(vec![w.bin.clone()], w.home.clone(), vec![w.share.clone()], w.home.join(".local/share"));
    let cat: &'static Catalog = Box::leak(Box::new(catalog()));
    let composite = Composite::new(cat, Box::new(Recording(Default::default())), env.clone());
    let lists = CompositeLists::new(Box::new(StaticLists::default()), env);
    let mut d = dialogue(Box::new(composite), Box::new(lists), answer, &Default::default());
    let file = w.root.join("audit.jsonl");
    d.set_audit_file(&file);
    Rig { d, w, file }
}

fn lines(r: &Rig) -> Vec<Value> {
    std::fs::read_to_string(&r.file).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn wallpaper(r: &mut Rig, path: &str) -> assistant::dialogue::Reply {
    request(&mut r.d, &format!("set the background picture to {path}"), "Set the background", path, 1)
}

#[test]
fn a_recipe_run_writes_one_audit_line_with_the_hidden_arguments_and_the_exit_status() {
    let mut r = rig(json!({"action": "wallpaper_set", "image": "Images/bg.jpeg"}), &[("wayle", "echo abc"), ("swww", "true")]);
    r.w.picture("Images/bg.jpeg");
    assert_eq!(wallpaper(&mut r, "Images/bg.jpeg").tag, Tag::Confirm);
    let before = lines(&r).len();
    let done = r.d.message("do it", 9);
    assert_eq!(done.tag, Tag::Executed, "{}", done.text);
    let all = lines(&r);
    let line = all.last().unwrap();
    assert_eq!(all.len(), before + 1, "one line for the run");
    assert_eq!(line["how"], "do it");
    assert_eq!(line["outcome"], "ok");
    let ran = line["ran"].as_str().expect("a recipe line holds `ran`");
    let parts: Vec<&str> = ran.split(" | ").collect();
    assert_eq!(parts.len(), 5, "{ran}");
    assert_eq!(parts[0], "wayle wallpaper set [hidden]");
    assert_eq!(parts[1], "exit 0");
    assert!(parts[2].ends_with(" ms") && parts[2][..parts[2].len() - 3].chars().all(|c| c.is_ascii_digit()), "{ran}");
    assert_eq!((parts[3], parts[4]), ("out 4", "err 0"), "{ran}");
    // the in-memory entry is the file's line
    let kept = r.d.audit().last().unwrap();
    assert_eq!((kept.ran.as_str(), kept.outcome.as_str()), (ran, "ok"));
}

#[test]
fn a_refused_recipe_writes_no_line_and_a_missing_program_writes_not_run() {
    // a value the checks refuse ends before any confirmation: no entry, as for a form that is not filled
    let mut r = rig(json!({"action": "wallpaper_set", "image": "/etc/hostname"}), &[("wayle", "true"), ("swww", "true")]);
    let reply = wallpaper(&mut r, "/etc/hostname");
    assert!(reply.text.contains("Nothing was run."), "{}", reply.text);
    assert!(lines(&r).iter().all(|l| l.get("ran").is_none()), "{:?}", lines(&r));
    // a program that is gone after the confirmation: the line says nothing ran
    let mut r = rig(json!({"action": "wallpaper_set", "image": "bg.jpeg"}), &[("swww", "true")]);
    r.w.picture("bg.jpeg");
    assert_eq!(wallpaper(&mut r, "bg.jpeg").tag, Tag::Confirm);
    let done = r.d.message("do it", 9);
    assert!(done.text.contains("wayle is not on this machine"), "{}", done.text);
    let all = lines(&r);
    let line = all.last().unwrap();
    assert_eq!(line["outcome"], "not run");
    assert_eq!(line["ran"].as_str().map(|s| s.split(" | ").nth(1)), Some(Some("not started")));
}

#[test]
fn a_program_that_fails_is_refused_and_one_that_is_stopped_is_unknown() {
    let mut r = rig(json!({"action": "wallpaper_set", "image": "bg.jpeg"}), &[("wayle", "echo nope >&2; exit 3"), ("swww", "true")]);
    r.w.picture("bg.jpeg");
    wallpaper(&mut r, "bg.jpeg");
    let done = r.d.message("do it", 9);
    assert!(done.text.contains("Not applied:") && done.text.contains("nope"), "{}", done.text);
    let all = lines(&r);
    let line = all.last().unwrap();
    assert_eq!(line["outcome"], "refused");
    assert!(line["ran"].as_str().unwrap().contains(" | exit 3 | "), "{line}");

    let mut r = rig(json!({"action": "screen_wait"}), &[("niri", "exec sleep 300")]);
    let reply = r.d.message("wait for the screen", 1);
    let reply = if reply.tag == Tag::Choose { r.d.message("1", 2) } else { reply };
    let reply = if reply.tag == Tag::Confirm { r.d.message("do it", 3) } else { reply };
    assert!(reply.text.contains("did not finish in 1 seconds"), "{}", reply.text);
    let all = lines(&r);
    assert_eq!(all.last().unwrap()["outcome"], "unknown");
    assert!(all.last().unwrap()["ran"].as_str().unwrap().contains(" | timeout | "));
}

#[test]
fn no_path_and_no_program_output_is_in_the_audit_file() {
    let name = "private picture name.jpeg";
    let mut r = rig(json!({"action": "wallpaper_set", "image": name}), &[("wayle", &format!("echo {CANARY}; echo {CANARY} >&2")), ("swww", "true")]);
    let picture = r.w.picture(name);
    wallpaper(&mut r, name);
    r.d.message("do it", 9);
    let text = std::fs::read_to_string(&r.file).unwrap();
    assert!(text.contains("wayle wallpaper set [hidden]"), "{text}");
    assert!(!text.contains(CANARY), "program output is in the audit file:\n{text}");
    assert!(!text.contains("private picture"), "a value is in the audit file:\n{text}");
    assert!(!text.contains(&picture.display().to_string()) && !text.contains(&r.w.home.display().to_string()), "{text}");
}

#[test]
fn an_ursine_action_writes_the_line_it_wrote_before() {
    let mut r = rig(json!({"action": "list_users"}), &[]);
    let reply = request(&mut r.d, "list the users", "List", "", 1);
    assert_eq!(reply.tag, Tag::RunRead, "{}", reply.text);
    let all = lines(&r);
    let line = all.last().unwrap();
    assert!(line.get("ran").is_none(), "{line}");
    let kept = r.d.audit().last().unwrap();
    assert_eq!(kept.ran, "");
    assert_eq!(
        *line,
        json!({"id": kept.id, "request": kept.request, "sentence": kept.sentence, "how": kept.how, "outcome": kept.outcome, "readback_ran": kept.readback_ran})
    );
}

#[test]
fn the_product_audit_file_is_private_and_needs_a_place() {
    let root = std::env::temp_dir().join(format!("assistant-audit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // the state folder of the environment first, else the home folder's .local/state
    let file = audit_file(Some(root.join("state").into()), Some(root.join("home").into())).unwrap();
    assert_eq!(file, root.join("state/feralos-assistant/audit.jsonl"));
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(file.parent().unwrap()), mode(&file)), (0o700, 0o600));
    std::fs::create_dir_all(root.join("home")).unwrap();
    let file = audit_file(None, Some(root.join("home").into())).unwrap();
    assert_eq!(file, root.join("home/.local/state/feralos-assistant/audit.jsonl"));
    // nowhere to put it: no file, never a path relative to the working folder
    assert_eq!(audit_file(None, None), None);
    assert_eq!(audit_file(Some("relative".into()), None), None);
    let _ = std::fs::remove_dir_all(&root);
}
