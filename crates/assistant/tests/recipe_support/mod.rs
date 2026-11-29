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
        "args": {"image": {"noun": "a picture", "ask": "Which picture?", "cues": ["picture", "wallpaper", "background"]}}
    });
    v["actions"]["app_open"] = json!({
        "sentence": "Open the application {app}.",
        "consequence": "The application starts and shows its window.",
        "args": {"app": {"noun": "an application", "ask": "Which application?", "cues": ["application", "app", "program"]}}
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
    v["object_words"]["wallpaper_set"] = json!(["wallpaper", "background"]);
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
