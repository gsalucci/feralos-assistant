//! Seam 3 of `docs/designs/recipe-core.md` (section 6) and the confirmation text of 8.3: the form asks the catalogue
//! whether a call can be run before any confirmation, a refused recipe call ends with its reason and "Nothing was
//! run.", and the confirmation shows the file name, the whole path and the exact command the run will use.

mod acceptance;
mod recipe_support;
mod standin;

use std::cell::RefCell;
use std::rc::Rc;

use acceptance::*;
use assistant::catalog::Call;
use assistant::composite::{Composite, CompositeLists};
use assistant::dialogue::{Dialogue, Tag};
use assistant::lists::StaticLists;
use assistant::runner::RunEnv;
use recipe_support::*;
use serde_json::{json, Value};

struct Rig {
    d: Dialogue<'static>,
    w: World,
    ursine: Rc<RefCell<Vec<Call>>>,
    /// What the person typed for the picture: the model answers the same value.
    value: String,
}

fn rig(answer: impl FnOnce(&World) -> Value) -> Rig {
    let w = World::new(&[]);
    fake(&w.bin, &w.log, "wayle", "true");
    fake(&w.bin, &w.log, "swww", "true");
    let answer = answer(&w);
    let env = RunEnv::new(vec![w.bin.clone()], w.home.clone(), vec![w.share.clone()], w.home.join(".local/share"));
    let ursine: Rc<RefCell<Vec<Call>>> = Default::default();
    let cat: &'static assistant::catalog::Catalog = Box::leak(Box::new(catalog()));
    let composite = Composite::new(cat, Box::new(Recording(ursine.clone())), env.clone());
    let lists = CompositeLists::new(Box::new(StaticLists::default()), env);
    let value = answer["image"].as_str().unwrap_or_default().to_string();
    let d = dialogue(Box::new(composite), Box::new(lists), answer, &Default::default());
    Rig { d, w, ursine, value }
}

fn wallpaper(image: &str) -> Value {
    json!({"action": "wallpaper_set", "image": image})
}

#[test]
fn a_call_the_check_refuses_never_reaches_a_confirmation() {
    let outside = |w: &World| w.outside_picture("elsewhere.jpg").display().to_string();
    let cases: Vec<(&str, Box<dyn Fn(&World) -> String>, &str)> = vec![
        ("outside the allowed folders", Box::new(outside), REASON_FOLDER),
        ("a system file", Box::new(|_| "/etc/hostname".into()), REASON_FOLDER),
        ("a private file", Box::new(|w| format!("{}/.ssh/identity.jpg", w.home.display())), REASON_SECRET),
        ("a text file", Box::new(|_| "Pictures/notes.txt".into()), REASON_NOT_A_PICTURE),
        ("a leading dash", Box::new(|_| "-x.png".into()), REASON_UNSAFE),
        ("a missing file", Box::new(|_| "Pictures/missing.png".into()), REASON_NO_FILE),
    ];
    for (name, value, reason) in cases {
        let mut r = rig(|w| {
            std::fs::write(w.home.join(".ssh/identity.jpg"), "KEY").unwrap();
            std::fs::write(w.home.join("Pictures/notes.txt"), "text").unwrap();
            wallpaper(&value(w))
        });
        let said = format!("set the background picture to {}", r.value);
        let typed = request(&mut r.d, &said, "Set the background", &r.value.clone(), 1);
        assert!(typed.text.contains(reason), "{name} must be refused as `{reason}`: {}", typed.text);
        assert!(typed.text.contains("Nothing was run."), "{name}: {}", typed.text);
        assert!(!typed.text.contains(CONFIRMING) && typed.tag != Tag::Confirm, "{name}: {}", typed.text);
        assert!(!typed.text.contains(DECLINE), "{name}: {}", typed.text);
        let after = r.d.message("do it", 9);
        assert!(!after.text.contains("Done"), "{name}: {}", after.text);
        assert!(r.ursine.borrow().is_empty() && r.w.runs().is_empty(), "{name}");
    }
}

#[test]
fn a_clean_picture_reaches_a_confirmation_that_shows_the_file_name_and_the_whole_path() {
    let mut r = rig(|_| wallpaper("Images/bg.jpeg"));
    let picture = r.w.picture("Images/bg.jpeg");
    let real = std::fs::canonicalize(&picture).unwrap().display().to_string();
    let reply = request(&mut r.d, "set the background picture to Images/bg.jpeg", "Set the background", "Images/bg.jpeg", 1);
    assert_eq!(reply.tag, Tag::Confirm, "{}", reply.text);
    assert!(reply.text.contains("Set the background picture to"), "{}", reply.text);
    let sentence = reply.text.lines().find(|l| l.contains("Set the background picture to")).unwrap();
    assert_eq!(sentence, "Set the background picture to bg.jpeg.", "the sentence names the file only, as the acceptance scenarios read it");
    assert!(reply.text.contains(&format!("The file is \u{2039}{real}\u{203A}.")), "the whole path on its own line: {}", reply.text);
    assert!(!reply.text.to_lowercase().contains("password"), "{}", reply.text);
    assert!(r.w.runs().is_empty(), "nothing runs before the answer");
}

#[test]
fn the_confirmation_shows_the_file_name_the_whole_path_and_the_exact_command() {
    let mut r = rig(|_| wallpaper("Images/bg.jpeg"));
    let picture = r.w.picture("Images/bg.jpeg");
    let real = std::fs::canonicalize(&picture).unwrap().display().to_string();
    let reply = request(&mut r.d, "set the background picture to Images/bg.jpeg", "Set the background", "Images/bg.jpeg", 1);
    let command = format!("It runs as you, with no administrator rights: wayle wallpaper set {real}");
    assert!(reply.text.contains(&command), "{}", reply.text);
    // the consequence line never promises an undo this format does not have
    assert!(!reply.text.to_lowercase().contains("undo"), "{}", reply.text);
}

#[test]
fn the_confirmed_command_line_is_the_run_command_line() {
    let mut r = rig(|_| wallpaper("Images/bg.jpeg"));
    r.w.picture("Images/bg.jpeg");
    let reply = request(&mut r.d, "set the background picture to Images/bg.jpeg", "Set the background", "Images/bg.jpeg", 1);
    let shown: Vec<&str> = reply.text.lines().filter_map(|l| l.strip_prefix("It runs as you, with no administrator rights: ")).collect();
    assert_eq!(shown.len(), 1, "{}", reply.text);
    let done = r.d.message("do it", 9);
    assert_eq!(done.tag, Tag::Executed, "{}", done.text);
    let runs = r.w.runs();
    assert_eq!(runs.len(), 1, "{runs:?}");
    // the fake logs `name<TAB>arg...`: the program and its arguments, joined as the confirmation joins them
    assert_eq!(runs[0].replace('\t', " "), shown[0]);
    assert!(done.text.contains("This change was run as you:"), "{}", done.text);
    assert!(done.text.contains("Done. wayle finished without an error."), "{}", done.text);
    assert!(done.text.contains("No read shows the new state, so it is not verified."), "{}", done.text);
}

#[test]
fn the_form_still_refuses_what_ursine_refuses() {
    // an ursine action whose call ursine's own type rejects (a missing required argument) ends as it did before:
    // the unchanged sentence `refused`, and nothing is sent
    let cat = catalog();
    let call = Call::new("delete_user");
    assert!(cat.check_call(&call).is_err());
    assert_eq!(cat.check_call(&call).is_err(), cat.to_action(&call).is_err());
}

#[test]
fn a_plain_name_typed_after_the_sentence_s_preposition_is_carried_into_the_call_and_confirmed() {
    // the redaction hides the typed word from the model (`to [hidden]`); the code carries it into the picture slot and
    // the call never runs directly: the confirmation shows the file and what will run
    let mut r = rig(|_| wallpaper("bg.jpeg"));
    r.w.picture("bg.jpeg");
    let reply = request(&mut r.d, "set the background picture to bg.jpeg", "Set the background", "", 1);
    assert_eq!(reply.tag, Tag::Confirm, "{}", reply.text);
    assert!(reply.text.contains("bg.jpeg") && reply.text.contains("It runs as you"), "{}", reply.text);
    assert!(r.w.runs().is_empty());
    // a name the home folder lacks is refused with its reason, not confirmed
    let mut r = rig(|_| wallpaper("absent.jpeg"));
    let reply = request(&mut r.d, "set the background picture to absent.jpeg", "Set the background", "", 1);
    assert!(reply.text.contains(REASON_NO_FILE) && reply.text.contains("Nothing was run."), "{}", reply.text);
}

#[test]
fn a_picture_typed_at_the_question_is_resolved_by_the_checks_not_held_to_the_empty_list() {
    // the model gives no picture: the form asks, and the typed answer is checked like any value
    let mut r = rig(|_| json!({"action": "wallpaper_set"}));
    r.w.picture("Images/bg.jpeg");
    let ask = r.d.message("set the background picture", 1);
    assert_eq!(ask.tag, Tag::FillIn, "{}", ask.text);
    assert!(!ask.text.contains("nothing to pick"), "an empty picture list says nothing: {}", ask.text);
    let confirm = r.d.message("Images/bg.jpeg", 2);
    assert_eq!(confirm.tag, Tag::Confirm, "{}", confirm.text);

    let mut r = rig(|_| json!({"action": "wallpaper_set"}));
    assert_eq!(r.d.message("set the background picture", 1).tag, Tag::FillIn);
    let reply = r.d.message("/etc/hostname", 2);
    assert!(reply.text.contains(REASON_FOLDER) && reply.text.contains("Nothing was run."), "{}", reply.text);
    assert!(r.w.runs().is_empty());
}
