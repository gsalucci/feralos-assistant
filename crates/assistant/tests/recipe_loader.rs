//! The loader of `docs/designs/recipe-core.md`, section 3: every unsafe or incomplete recipe is refused
//! when the file loads. Each test builds a one-recipe file from a valid base, changes one thing, and
//! first asserts that the base itself loads, so a test cannot pass by failing for another reason.

use assistant::recipe::{self, load, Arg, Readback, Undo, ALLOWED_PROGRAMS};
use serde_json::{json, Value};

fn base() -> Value {
    json!({
        "name": "wallpaper_set",
        "module": "desktop",
        "description": "Set the background picture of the desktop.",
        "changes": true,
        "slots": [{"name": "image", "kind": "picture", "required": true, "doc": "The picture."}],
        "program": "wayle",
        "arguments": ["wallpaper", "set", {"slot": "image"}],
        "readback": {"status": true},
        "undo": {"none": "recipe_undo_none_wallpaper"}
    })
}

fn load_one(r: &Value) -> Result<Vec<recipe::Recipe>, Vec<String>> {
    load(&json!([r]).to_string())
}

/// Change the base with `f`; the base loads, the change is refused with a message that holds `why`.
fn refused(why: &str, f: impl FnOnce(&mut Value)) {
    assert!(load_one(&base()).is_ok(), "the valid base must load");
    let mut r = base();
    f(&mut r);
    let errors = load_one(&r).expect_err("the changed recipe must be refused");
    assert!(
        errors.iter().any(|e| e.contains(why)),
        "wanted a refusal that says {why:?}, got {errors:?}"
    );
}

#[test]
fn the_valid_base_loads_and_means_what_it_says() {
    let r = &load_one(&base()).unwrap()[0];
    assert_eq!(r.program, "wayle");
    assert_eq!(r.arguments, [Arg::Word("wallpaper".into()), Arg::Word("set".into()), Arg::Slot("image".into())]);
    assert_eq!(r.readback, Readback::Status);
    assert_eq!(r.undo, Undo::None("recipe_undo_none_wallpaper".into()));
    assert_eq!(r.time_limit_secs, 20);
}

#[test]
fn the_shipped_file_loads_and_is_empty() {
    assert!(recipe::shipped().is_empty());
}

#[test]
fn a_recipe_whose_program_is_a_privilege_tool_is_refused() {
    for p in assistant::recipe::PRIVILEGE_PROGRAMS {
        refused("privilege tool", |r| r["program"] = json!(p));
    }
}

#[test]
fn a_program_with_a_path_is_refused() {
    for p in ["/usr/bin/wayle", "../wayle", "bin\\wayle", ".wayle", "-wayle"] {
        refused("bare program name", |r| r["program"] = json!(p));
    }
}

#[test]
fn a_program_not_on_the_allow_list_is_refused() {
    refused("not on the allow list", |r| r["program"] = json!("curl"));
}

#[test]
fn the_allow_list_is_exactly_these_programs() {
    assert_eq!(ALLOWED_PROGRAMS, ["wayle", "gtk-launch", "niri"]);
}

#[test]
fn a_recipe_without_a_read_back_is_refused() {
    refused("no read-back", |r| {
        r.as_object_mut().unwrap().remove("readback");
    });
    refused("must be exactly", |r| r["readback"] = json!({"status": false}));
    refused("neither", |r| r["readback"] = json!("none"));
    refused("neither", |r| r["readback"] = json!({}));
}

fn with_read(r: &mut Value, change: impl FnOnce(&mut Value)) {
    let mut get = json!({
        "name": "wallpaper_get", "module": "desktop", "description": "Read the picture.",
        "changes": false, "program": "wayle", "arguments": ["wallpaper", "info"],
        "readback": {"status": true}, "undo": {"none": "recipe_undo_none_wallpaper"}
    });
    change(&mut get);
    r["readback"] = json!({"read": "wallpaper_get"});
    r["__read"] = get;
}

fn load_pair(r: &Value) -> Result<Vec<recipe::Recipe>, Vec<String>> {
    let mut main = r.clone();
    let get = main.as_object_mut().unwrap().remove("__read").unwrap();
    load(&json!([main, get]).to_string())
}

#[test]
fn a_read_back_that_names_a_read_recipe_loads() {
    let mut r = base();
    with_read(&mut r, |_| {});
    assert_eq!(load_pair(&r).unwrap().len(), 2);
}

#[test]
fn a_read_back_that_changes_the_machine_is_refused() {
    let mut r = base();
    with_read(&mut r, |g| g["changes"] = json!(true));
    assert!(load_pair(&r).unwrap_err().iter().any(|e| e.contains("changes the machine")));
}

#[test]
fn a_read_back_of_another_module_is_refused() {
    let mut r = base();
    with_read(&mut r, |g| g["module"] = json!("audio"));
    assert!(load_pair(&r).unwrap_err().iter().any(|e| e.contains("of the module")));
}

#[test]
fn a_read_back_that_names_no_recipe_or_a_slot_the_change_lacks_is_refused() {
    refused("is no recipe", |r| r["readback"] = json!({"read": "nothing"}));
    let mut r = base();
    with_read(&mut r, |_| {});
    r["readback"] = json!({"read": "wallpaper_get", "args": {"x": "nothing"}});
    assert!(load_pair(&r).unwrap_err().iter().any(|e| e.contains("lacks")));
}

#[test]
fn a_read_with_a_read_back_that_is_not_the_status_is_refused() {
    refused("a read needs", |r| {
        r["changes"] = json!(false);
        r["readback"] = json!({"read": "wallpaper_set"});
    });
}

#[test]
fn a_slot_in_the_program_position_is_refused() {
    refused("a slot is used as the program", |r| r["program"] = json!({"slot": "image"}));
    refused("a slot is used as the program", |r| r["program"] = json!("{image}"));
    refused("a slot is used as the program", |r| r["program"] = json!("image"));
    refused("a slot is used as the program", |r| r["program"] = json!("$image"));
}

#[test]
fn a_slot_place_outside_the_arguments_is_refused() {
    refused("", |r| r["requires"] = json!([{"any_of": [{"slot": "image"}], "say": "x"}]));
    refused("", |r| r["install"] = json!({"package": {"slot": "image"}}));
}

#[test]
fn a_slot_as_the_first_argument_is_refused() {
    refused("first argument", |r| r["arguments"] = json!([{"slot": "image"}, "set"]));
}

#[test]
fn a_shell_is_refused_as_the_program() {
    for p in assistant::recipe::SHELL_PROGRAMS {
        refused("shell", |r| r["program"] = json!(p));
    }
}

#[test]
fn a_dash_c_argument_is_refused() {
    for w in ["-c", "--command", "-e", "--exec", "--eval"] {
        refused("run text", |r| r["arguments"] = json!(["wallpaper", w, {"slot": "image"}]));
    }
}

#[test]
fn a_fixed_argument_with_a_control_character_is_refused() {
    for w in ["a\nb", "a\u{7}b", "a{b", "a}b"] {
        refused("control character or a brace", |r| r["arguments"] = json!(["wallpaper", w, {"slot": "image"}]));
    }
    refused("is empty", |r| r["arguments"] = json!(["wallpaper", "", {"slot": "image"}]));
}

#[test]
fn no_root_option_exists_in_the_format() {
    for field in ["root", "sudo", "as_root", "env", "cwd", "shell", "destructive", "as_user"] {
        refused(&format!("unknown field `{field}`"), |r| r[field] = json!(true));
    }
}

#[test]
fn a_name_that_collides_is_refused() {
    refused("ursine action", |r| r["name"] = json!("reboot"));
    refused("ursine action", |r| r["name"] = json!("search")); // an older name of search_nix
    refused("odd name", |r| r["module"] = json!("Desk top"));
    refused("no new module name", |r| r["module"] = json!("packages_nix"));
    let twice = json!([base(), base()]).to_string();
    assert!(load(&twice).unwrap_err().iter().any(|e| e.contains("another recipe has this name")));
}

#[test]
fn slots_must_be_declared_once_and_placed_once() {
    let extra = json!({"name": "level", "kind": "level", "required": true, "doc": "A level."});
    refused("never placed", |r| r["slots"].as_array_mut().unwrap().push(extra.clone()));
    refused("declared twice", |r| {
        let s = r["slots"][0].clone();
        r["slots"].as_array_mut().unwrap().push(s);
    });
    refused("placed twice", |r| r["arguments"] = json!(["wallpaper", {"slot": "image"}, {"slot": "image"}]));
    refused("names no slot", |r| r["arguments"] = json!(["wallpaper", {"slot": "nothing"}, {"slot": "image"}]));
}

#[test]
fn word_slots_hold_safe_words() {
    let word = |words: Value| json!({"name": "image", "kind": "word", "required": true, "doc": "d", "words": words});
    assert!(load_one(&{ let mut r = base(); r["slots"] = json!([word(json!(["up", "down"]))]); r }).is_ok());
    refused("lists no words", |r| r["slots"] = json!([word(json!([]))]));
    refused("starts with a dash", |r| r["slots"] = json!([word(json!(["-x"]))]));
    refused("control character", |r| r["slots"] = json!([word(json!(["a\nb"]))]));
    refused("over 40", |r| r["slots"] = json!([word(json!(["x".repeat(41)]))]));
    refused("no word slot", |r| r["slots"][0]["words"] = json!(["a"]));
}

#[test]
fn a_level_has_one_range_only() {
    refused("unknown field `max`", |r| {
        r["slots"] = json!([{"name": "image", "kind": "level", "required": true, "doc": "d", "max": 200}]);
    });
}

#[test]
fn the_time_limit_is_one_to_sixty_seconds() {
    for secs in [0, 61] {
        refused("1 to 60", |r| r["time_limit_secs"] = json!(secs));
    }
    for secs in [1, 60] {
        let mut r = base();
        r["time_limit_secs"] = json!(secs);
        assert_eq!(load_one(&r).unwrap()[0].time_limit_secs, secs);
    }
}

#[test]
fn requires_never_names_a_shell_or_a_privilege_program() {
    refused("privilege", |r| r["requires"] = json!([{"any_of": ["sudo"], "say": "x"}]));
    refused("shell", |r| r["requires"] = json!([{"any_of": ["sh"], "say": "x"}]));
    let mut r = base();
    r["requires"] = json!([{"any_of": ["swww", "awww"], "say": "recipe_no_engine"}]);
    assert_eq!(load_one(&r).unwrap()[0].requires[0].any_of, ["swww", "awww"]);
}

#[test]
fn the_undo_is_required_and_names_real_recipes() {
    refused("no undo", |r| {
        r.as_object_mut().unwrap().remove("undo");
    });
    refused("neither", |r| r["undo"] = json!({"none": "Not A Key"}));
    refused("no changing recipe", |r| r["undo"] = json!({"recipe": "nothing", "from_read": "nothing"}));
}

#[test]
fn a_file_with_two_equal_keys_is_refused() {
    let text = r#"[{"name": "a", "name": "b"}]"#;
    assert!(load(text).unwrap_err()[0].contains("written twice"));
}

#[test]
fn the_command_line_drops_an_absent_optional_slot_with_its_flag() {
    let mut r = base();
    r["slots"].as_array_mut().unwrap().push(json!({"name": "fit", "kind": "word", "required": false, "doc": "d", "words": ["fill", "tile"]}));
    r["arguments"] = json!(["wallpaper", "set", {"slot": "image"}, "--fit", {"slot": "fit"}]);
    let r = &load_one(&r).unwrap()[0];
    let mut v = std::collections::BTreeMap::new();
    v.insert("image".to_string(), "/a b.png".to_string());
    assert_eq!(r.command_line(&v), ["wallpaper", "set", "/a b.png"]);
    v.insert("fit".to_string(), "tile".to_string());
    assert_eq!(r.command_line(&v), ["wallpaper", "set", "/a b.png", "--fit", "tile"]);
}

#[test]
fn a_program_that_takes_a_value_first_may_have_a_slot_first() {
    // the plan refuses a slot first for every sub-command program, but `gtk-launch <app>` has no sub-command
    let mut r = base();
    r["program"] = json!("gtk-launch");
    r["arguments"] = json!([{"slot": "image"}]);
    assert!(load_one(&r).is_ok());
    r["program"] = json!("niri");
    assert!(load_one(&r).unwrap_err().iter().any(|e| e.contains("first argument")));
}
