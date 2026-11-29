//! Seam 4 of `docs/designs/recipe-core.md` (section 6): the list table. The key of a recipe list is no read of ursine:
//! the composite lists answer it from the file system, always (even empty), and answer every other key as ursine's
//! lists do. Every entry offered passes the picture check, so the list never offers what the check would refuse.

mod acceptance;
mod recipe_support;
mod standin;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use acceptance::World;
use assistant::catalog::Catalog;
use assistant::composite::{Composite, CompositeLists};
use assistant::dialogue::Tag;
use assistant::lists::{StaticLists, SystemLists};
use assistant::recipe::{Shown, Slot, SlotKind, RECIPE_LISTS};
use assistant::runner::RunEnv;
use assistant::slots;
use assistant::socket::{LiveLists, Session, SOURCES};
use recipe_support::*;
use serde_json::json;

fn env(w: &World) -> RunEnv {
    RunEnv::new(vec![w.bin.clone()], w.home.clone(), vec![w.share.clone()], w.home.join(".local/share"))
}

fn lists(w: &World) -> CompositeLists {
    CompositeLists::new(Box::new(StaticLists::default()), env(w))
}

fn names(l: &CompositeLists) -> Vec<String> {
    l.entries("recipe:pictures").expect("a recipe list is always had").into_iter().map(|e| e.name).collect()
}

#[test]
fn every_recipe_list_key_has_a_provider_and_every_provider_key_is_declared() {
    let cat: Catalog = catalog();
    // the keys the test catalogue's arguments read, beyond the rows of `SOURCES`, are the recipe lists and no other
    let rows: BTreeSet<String> = SOURCES.iter().map(|s| s.0.to_string()).collect();
    let used: BTreeSet<String> = cat.list_keys().into_iter().filter(|k| !rows.contains(k)).collect();
    let provided: BTreeSet<String> = RECIPE_LISTS.iter().map(|k| k.to_string()).collect();
    assert_eq!(used, provided);
    let w = World::new(&[]);
    let l = lists(&w);
    for key in RECIPE_LISTS {
        assert!(l.entries(key).is_some(), "{key} has no provider");
    }
    // a key of the recipe prefix that nothing provides cannot be had
    assert!(l.entries("recipe:other").is_none());
    // the key of a recipe list is declared in the structure file once a recipe uses it
    assert!(cat.list_sources.contains_key("recipe:pictures"));
}

fn picture_slot() -> Slot {
    Slot { name: "image".into(), kind: SlotKind::Picture, required: true, doc: String::new(), words: Vec::new(), shown: Shown::Value }
}

#[test]
fn every_entry_of_the_pictures_list_passes_the_picture_check() {
    let w = World::new(&[]);
    // pictures that may be offered
    w.picture("Pictures/a.png");
    w.picture("Pictures/B.JPG");
    w.picture("Pictures/trips/rome.webp");
    w.picture("Pictures/trips/2026/summer/too-deep.png");
    w.shipped_picture("sky.png");
    // what may not: a link into the private folder, a link outside, a text file, a picture too big, a folder named like one
    std::fs::write(w.home.join(".ssh/id.jpg"), "KEY").unwrap();
    std::os::unix::fs::symlink(w.home.join(".ssh/id.jpg"), w.home.join("Pictures/innocent.jpg")).unwrap();
    let outside = w.outside_picture("elsewhere.jpg");
    std::os::unix::fs::symlink(&outside, w.home.join("Pictures/out.jpg")).unwrap();
    std::fs::write(w.home.join("Pictures/notes.txt"), "text").unwrap();
    std::fs::File::create(w.home.join("Pictures/huge.png")).unwrap().set_len(slots::MAX_PICTURE_BYTES + 1).unwrap();
    std::fs::create_dir_all(w.home.join("Pictures/folder.png")).unwrap();

    let l = lists(&w);
    let entries = l.entries("recipe:pictures").unwrap();
    let listed: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(listed, ["B.JPG", "a.png", "sky.png", "trips/rome.webp"], "sorted by name, depth two at most");
    for e in &entries {
        let value = e.value.as_str().expect("a path");
        let checked = slots::check(&picture_slot(), &json!(value), &env(&w)).unwrap_or_else(|r| panic!("{}: {r:?}", e.name));
        assert_eq!(checked.argument, value, "the value is the canonical path the check gives back");
    }
}

#[test]
fn the_pictures_folder_is_the_one_the_person_names_and_the_list_is_capped() {
    let w = World::new(&[]);
    std::fs::create_dir_all(w.home.join(".config")).unwrap();
    std::fs::write(w.home.join(".config/user-dirs.dirs"), "# comment\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\n").unwrap();
    w.picture("Pictures/english.png");
    for i in 0..230 {
        w.picture(&format!("Bilder/p{i:03}.png"));
    }
    let l = lists(&w);
    let got = names(&l);
    assert_eq!(got.len(), 200, "at most 200 entries");
    assert_eq!(got[0], "p000.png");
    assert!(!got.contains(&"english.png".to_string()), "the localized folder replaces the default one");
    // a folder named outside the home folder is no pictures folder: the default one is read
    std::fs::write(w.home.join(".config/user-dirs.dirs"), "XDG_PICTURES_DIR=\"/etc\"\n").unwrap();
    assert_eq!(names(&l), ["english.png"]);
}

#[test]
fn a_list_is_empty_and_had_when_nothing_is_there_or_there_is_no_home() {
    let w = World::new(&[]);
    assert_eq!(names(&lists(&w)), Vec::<String>::new());
    let nowhere = RunEnv::new(Vec::new(), "relative".into(), Vec::new(), "/nonexistent".into());
    let l = CompositeLists::new(Box::new(StaticLists::default()), nowhere);
    assert_eq!(l.entries("recipe:pictures"), Some(Vec::new()));
}

#[test]
fn the_ursine_lists_are_unchanged_by_the_composite() {
    let daemon = standin::Daemon::start(Box::new(|a| standin::machine(a)));
    let session = Rc::new(RefCell::new(Session::new(&daemon.path, "skea999", Box::new(|_| Some(standin::PASSWORD.into())))));
    let w = World::new(&[]);
    let composite = CompositeLists::new(Box::new(LiveLists(session.clone())), env(&w));
    let live = LiveLists(session);
    let mut had = 0;
    for key in SOURCES.iter().map(|s| s.0).collect::<BTreeSet<_>>() {
        let (a, b) = (composite.entries(key), live.entries(key));
        assert_eq!(a, b, "{key}");
        had += usize::from(a.is_some());
    }
    assert!(had > 0, "the stand-in daemon answered no list, the comparison proves nothing");
    // readiness and the world a recipe runs in are the composite's two answers of its own
    assert_eq!(composite.ready(), live.ready());
    assert!(composite.run_env().is_some() && live.run_env().is_none());
}

#[test]
fn the_form_offers_the_pictures_and_a_number_picks_one() {
    let w = World::new(&[]);
    fake(&w.bin, &w.log, "wayle", "true");
    fake(&w.bin, &w.log, "swww", "true");
    let picture = w.picture("Pictures/lake.png");
    w.picture("Pictures/hill.png");
    let cat: &'static Catalog = Box::leak(Box::new(catalog()));
    let composite = Composite::new(cat, Box::new(Recording(Default::default())), env(&w));
    let mut d = dialogue(Box::new(composite), Box::new(lists(&w)), json!({"action": "wallpaper_set"}), &Default::default());
    let ask = d.message("set the background picture", 1);
    assert_eq!(ask.tag, Tag::FillIn, "{}", ask.text);
    assert!(ask.text.contains("1. ‹hill.png›") && ask.text.contains("2. ‹lake.png›"), "{}", ask.text);
    let picked = d.message("2", 2);
    assert_eq!(picked.tag, Tag::Confirm, "{}", picked.text);
    let real = std::fs::canonicalize(&picture).unwrap().display().to_string();
    assert!(picked.text.contains(&format!("wayle wallpaper set {real}")), "{}", picked.text);
    let done = d.message("do it", 3);
    assert_eq!(done.tag, Tag::Executed, "{}", done.text);
    assert_eq!(w.runs(), [format!("wayle\twallpaper\tset\t{real}")]);
}
