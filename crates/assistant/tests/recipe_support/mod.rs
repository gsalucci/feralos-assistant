//! The test recipes of `docs/designs/recipe-core.md`, section 7: two recipes the acceptance scenarios name
//! (`wallpaper_set`, `app_open`) and a read with the change that uses it (`volume_get`, `volume_set`). They live
//! only here, as text, with a language file patch merged in memory; no file under `src/` or `data/` has them.

#![allow(dead_code)]

use assistant::catalog::Catalog;
use assistant::recipe::{self, Recipe};
use serde_json::{json, Value};

pub const TOOLS: &str = include_str!("../../../../data/tools.json");
pub const STRUCTURE: &str = include_str!("../../../../data/templates/structure.json");
pub const ENGLISH: &str = include_str!("../../../../data/templates/en.json");

pub const RECIPES: &str = r#"[
  {
    "name": "wallpaper_set", "module": "desktop",
    "description": "Set the background picture of the desktop.",
    "changes": true,
    "slots": [{"name": "image", "kind": "picture", "required": true, "doc": "The picture file.", "shown": "file_name"}],
    "program": "wayle", "arguments": ["wallpaper", "set", {"slot": "image"}],
    "requires": [{"any_of": ["swww", "awww"], "say": "recipe_no_engine"}],
    "install": {"package": "wayle"},
    "readback": {"status": true},
    "undo": {"none": "recipe_undo_none_wallpaper"}
  },
  {
    "name": "app_open", "module": "desktop",
    "description": "Open an installed application.",
    "changes": true,
    "slots": [{"name": "app", "kind": "application", "required": true, "doc": "The application."}],
    "program": "gtk-launch", "arguments": [{"slot": "app"}],
    "readback": {"status": true},
    "undo": {"none": "recipe_undo_none_app"}
  },
  {
    "name": "volume_get", "module": "desktop",
    "description": "Read the sound volume.",
    "changes": false,
    "program": "wayle", "arguments": ["audio", "status"],
    "readback": {"status": true},
    "undo": {"none": "recipe_undo_none_volume"}
  },
  {
    "name": "volume_set", "module": "desktop",
    "description": "Set the sound volume.",
    "changes": true,
    "slots": [{"name": "level", "kind": "level", "required": true, "doc": "The volume, 0 to 100."}],
    "program": "wayle", "arguments": ["audio", "output-volume", {"slot": "level"}],
    "readback": {"read": "volume_get"},
    "undo": {"none": "recipe_undo_none_volume"}
  },
  {
    "name": "screen_wait", "module": "desktop",
    "description": "Wait for the screen; a recipe whose program outlasts its limit.",
    "changes": true,
    "program": "niri", "arguments": ["msg", "wait"],
    "readback": {"status": true},
    "undo": {"none": "recipe_undo_none_volume"},
    "time_limit_secs": 1
  }
]"#;

pub fn recipes() -> Vec<Recipe> {
    recipe::load(RECIPES).expect("the test recipes load")
}

/// The language file with the words of the test recipes merged in.
pub fn language_with(patch: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(ENGLISH).unwrap();
    v["modules"]["desktop"] = json!("Desktop settings");
    for (k, t) in [
        ("recipe_no_engine", "FeralOS lacks the wallpaper engine."),
        ("recipe_undo_none_wallpaper", "There is no undo for this."),
        ("recipe_undo_none_app", "An opened application is closed by you."),
        ("recipe_undo_none_volume", "Set the volume again to change it back."),
    ] {
        v["ui"][k] = json!(t);
    }
    v["actions"]["wallpaper_set"] = json!({
        "sentence": "Set the background picture to {image}.",
        "consequence": "The desktop shows the picture at once.",
        "args": {"image": {"noun": "a picture", "ask": "Which picture?", "cues": ["picture", "wallpaper", "background", "to"]}}
    });
    v["actions"]["app_open"] = json!({
        "sentence": "Open the application {app}.",
        "consequence": "The application starts and shows its window.",
        "args": {"app": {"noun": "an application", "ask": "Which application?", "cues": ["application", "app", "program", "open"]}}
    });
    v["actions"]["volume_get"] = json!({"sentence": "Show the sound volume.", "args": {}});
    v["actions"]["volume_set"] = json!({
        "sentence": "Set the sound volume to {level} percent.",
        "consequence": "The sound is louder or quieter at once.",
        "args": {"level": {"noun": "a level", "ask": "How loud, from 0 to 100?", "cues": ["volume", "loud", "level"]}}
    });
    v["actions"]["screen_wait"] = json!({"sentence": "Wait for the screen.", "consequence": "The program waits.", "args": {}});
    v["verb_families"]["screen_wait"] = json!(["wait"]);
    v["object_words"]["screen_wait"] = json!(["screen"]);
    v["verb_families"]["wallpaper_set"] = json!(["set", "change", "apply"]);
    v["verb_families"]["app_open"] = json!(["open", "launch", "start"]);
    v["verb_families"]["volume_set"] = json!(["set", "turn", "change"]);
    v["object_words"]["wallpaper_set"] = json!(["wallpaper", "background picture", "background"]);
    v["object_words"]["app_open"] = json!(["application", "app"]);
    v["object_words"]["volume_set"] = json!(["volume"]);
    v["object_words"]["volume_get"] = json!(["volume"]);
    patch(&mut v);
    v.to_string()
}

pub fn catalog() -> Catalog {
    try_catalog(&recipes(), &language_with(|_| {})).expect("the test catalogue builds")
}

/// The structure file with the list of the pictures declared, as workstream 5 does in the commit of its first recipe.
pub fn structure() -> String {
    let mut v: Value = serde_json::from_str(STRUCTURE).unwrap();
    v["list_sources"]["recipe:pictures"] = json!({"source": "trusted"});
    v.to_string()
}

pub fn try_catalog(recipes: &[Recipe], language: &str) -> Result<Catalog, Vec<String>> {
    Catalog::from_parts(TOOLS, recipes, &structure(), language)
}

// ---------------------------------------------------------------------------------------------
// The dialogue rig of the seam tests (recipe core, commits 6 and later)

use std::cell::RefCell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call};
use assistant::dialogue::{Dialogue, Params, Proposal, Proposer, Ranker, Ursine};
use assistant::lists::SystemLists;

/// Every text a model was given: the module and the request line of each proposal, and the request of each ranking.
pub type Seen = Rc<RefCell<Vec<String>>>;

/// A model whose answer is the attack (or the plain request) the test names.
pub struct Model(pub Seen, pub Value);

impl Proposer for Model {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        self.0.borrow_mut().push(format!("{module}: {request}"));
        Proposal::from_value(&catalog(), module, &self.1)
    }
}

pub struct Rank(pub Seen, pub Vec<String>);

impl Ranker for Rank {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0.borrow_mut().push(format!("rank: {request}"));
        Some(self.1.clone())
    }
}

/// The tools the model is given: the ursine tools and the test recipes, as `builtin_tools` does for shipped ones.
pub fn tools() -> toolgen::ToolList {
    let mut t = builtin_tools();
    t.extend(recipe::tools(&recipes()));
    t
}

/// The prompt of step one with the line of the test module: the shipped prompt has no `desktop` line until workstream 5
/// adds it with the router words.
pub fn step1() -> String {
    format!(
        "{}\ndesktop: set the wallpaper, the background picture of the desktop, open an application, the sound volume, wait for the screen\n",
        assistant::router::STEP1
    )
}

/// A dialogue over the test catalogue whose model answers `answer` for every module.
pub fn dialogue(ursine: Box<dyn Ursine + 'static>, lists: Box<dyn SystemLists>, answer: Value, seen: &Seen) -> Dialogue<'static> {
    let cat: &'static Catalog = Box::leak(Box::new(catalog()));
    let ranking = answer["action"].as_str().map(|a| vec![a.to_string()]).unwrap_or_default();
    let mut d = Dialogue::new(
        cat,
        tools(),
        &step1(),
        Box::new(Model(seen.clone(), answer)),
        ursine,
        lists,
        Params::default(),
    )
    .expect("the dialogue builds");
    d.set_ranker(Box::new(Rank(seen.clone(), ranking)));
    d.set_login_user("skea999");
    d
}

/// ursine's side, recording every call it is given.
pub struct Recording(pub Rc<RefCell<Vec<Call>>>);

impl Ursine for Recording {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ursine said ok".into())
    }
}

/// Say `text`, as a person does. When the dialogue offers a choice (the test module has no router data of its own: the
/// two readings of a request may differ, so it is offered, as it would be in the product), pick the option that starts
/// with `sentence`. When it asks for the value (a path with a slash is never carried from the request: the redaction drops
/// its signs), answer with `value`. What follows is the form and the confirmation, the path the person takes.
pub fn request(d: &mut Dialogue<'_>, text: &str, sentence: &str, value: &str, now: u64) -> assistant::dialogue::Reply {
    use assistant::dialogue::Tag;
    let mut reply = d.message(text, now);
    if reply.tag == Tag::Choose {
        let number = reply
            .text
            .lines()
            .find_map(|l| l.split_once(". ").filter(|(n, rest)| n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(sentence)))
            .unwrap_or_else(|| panic!("no option starts with `{sentence}`: {}", reply.text))
            .0
            .to_string();
        reply = d.message(&number, now + 1);
    }
    if reply.tag == Tag::FillIn {
        reply = d.message(value, now + 2);
    }
    reply
}

/// A fake program in the world's folder of programs: it logs one line (its name, then each argument, tab separated, as
/// the fakes of `World::new` do) to the world's run log, whatever the environment of the test process is, and then runs
/// `body`. A test never sets a process-wide variable: the log path is written into the script.
pub fn fake(bin: &std::path::Path, log: &std::path::Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let p = bin.join(name);
    let script = format!(
        "#!/bin/sh\n{{ printf '%s' \"${{0##*/}}\"; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; }} >> '{}'\n{body}\n",
        log.display()
    );
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}
