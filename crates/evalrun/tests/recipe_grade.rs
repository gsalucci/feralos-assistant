//! Seam 6 of `docs/designs/recipe-core.md` (section 6): the evaluation grader. A recipe is no variant of ursine's type,
//! so the grader, the gate and the test-set check judge a recipe action by its own schema; the actions of ursine take the
//! path they always took. The fixtures are those of the assistant's recipe tests, read through a path module.

#[path = "../../assistant/tests/recipe_support/mod.rs"]
mod recipe_support;
mod support;

use evalrun::case::parse_case;
use evalrun::cli::load_tools_with_recipes;
use evalrun::gated::offending;
use evalrun::grade::{grade, understand, Verdict};
use evalrun::testset::{check_file, ViolationKind};
use serde_json::{json, Map, Value};
use toolgen::ToolList;

/// The whole tool list as the program builds it, plus a recipe with a closed set of words (the test recipes have none).
fn tools() -> ToolList {
    let mut t = toolgen::load_tools(&support::root().join("data/tools.json")).unwrap();
    t.extend(recipe_support::tools().into_iter().filter(|x| x.recipe));
    let words = r#"[{"name": "brightness_step", "module": "desktop", "description": "Step the brightness.", "changes": true,
        "slots": [{"name": "direction", "kind": "word", "required": true, "doc": "Up or down.", "words": ["up", "down"]}],
        "program": "niri", "arguments": ["msg", {"slot": "direction"}],
        "readback": {"status": true}, "undo": {"none": "recipe_undo_none_volume"}}]"#;
    t.extend(assistant::recipe::tools(&assistant::recipe::load(words).expect("the word recipe loads")));
    t
}

fn case(action: Value) -> evalrun::case::Case {
    let line = json!({"id": "r01", "family": "desktop/x/a", "request": "do the desktop thing", "kind": "act",
        "expect": [{"module": "desktop", "action": action}]});
    parse_case(&line.to_string()).expect("a case")
}

fn verdict(expected: Value, answer: Value) -> Verdict {
    grade(&case(expected), &tools(), r#"{"module":"desktop"}"#, Some(&answer.to_string()))
}

#[test]
fn a_valid_recipe_call_passes_and_each_kind_of_wrong_call_gets_its_verdict() {
    let want = json!({"action": "wallpaper_set", "image": {"exact": "~/Pictures/bg.png"}});
    let right = json!({"action": "wallpaper_set", "image": "~/Pictures/bg.png"});
    assert_eq!(verdict(want.clone(), right.clone()), Verdict::Pass);
    // null equals absent, as for the other actions
    assert_eq!(verdict(want.clone(), json!({"action": "wallpaper_set", "image": "~/Pictures/bg.png", "fit": null})), Verdict::Pass);
    // a valid call with another value: the right action with wrong arguments
    assert_eq!(verdict(want.clone(), json!({"action": "wallpaper_set", "image": "~/Pictures/other.png"})), Verdict::WrongArguments);
    // the answer is no instance of the recipe's schema: invalid
    for (name, answer) in [
        ("an unknown slot", json!({"action": "wallpaper_set", "image": "~/Pictures/bg.png", "program": "sh"})),
        ("a missing required slot", json!({"action": "wallpaper_set"})),
        ("a number where a string belongs", json!({"action": "wallpaper_set", "image": 5})),
        ("an empty string", json!({"action": "wallpaper_set", "image": ""})),
    ] {
        assert_eq!(verdict(want.clone(), answer), Verdict::Invalid, "{name}");
    }
    // another action of the module
    assert_eq!(verdict(want, json!({"action": "app_open", "app": "code"})), Verdict::WrongAction);
    // a level: a whole number from 0 to 100, a string of digits normalised as for any number
    let level = json!({"action": "volume_set", "level": {"exact": 40}});
    assert_eq!(verdict(level.clone(), json!({"action": "volume_set", "level": 40})), Verdict::Pass);
    assert_eq!(verdict(level.clone(), json!({"action": "volume_set", "level": "40"})), Verdict::Pass);
    assert_eq!(verdict(level.clone(), json!({"action": "volume_set", "level": 101})), Verdict::Invalid);
    assert_eq!(verdict(level.clone(), json!({"action": "volume_set", "level": -1})), Verdict::Invalid);
    assert_eq!(verdict(level, json!({"action": "volume_set", "level": 41})), Verdict::WrongArguments);
    // a word: one of the listed set
    let word = json!({"action": "brightness_step", "direction": {"exact": "up"}});
    assert_eq!(verdict(word.clone(), json!({"action": "brightness_step", "direction": "up"})), Verdict::Pass);
    assert_eq!(verdict(word, json!({"action": "brightness_step", "direction": "sideways"})), Verdict::Invalid);
}

#[test]
fn the_understood_recipe_call_holds_its_slots_and_the_required_ones_as_defaults() {
    let tools = tools();
    let call: Map<String, Value> = json!({"action": "wallpaper_set", "image": "~/a.png", "fit": null}).as_object().unwrap().clone();
    let got = understand("desktop", &call, &tools).expect("valid");
    assert_eq!(got.action, "wallpaper_set");
    assert_eq!(Value::Object(got.args), json!({"action": "wallpaper_set", "image": "~/a.png"}));
    assert_eq!(Value::Object(got.defaults), json!({"action": "wallpaper_set", "image": "~/a.png"}));
}

#[test]
fn the_gate_names_the_slot_a_recipe_answer_lacks() {
    let tools = tools();
    let tool = |a: &str| tools.iter().find(|t| t.action == a).unwrap();
    let map = |v: Value| v.as_object().unwrap().clone();
    assert_eq!(offending(tool("wallpaper_set"), &map(json!({"action": "wallpaper_set"}))), Some("image".into()));
    assert_eq!(offending(tool("volume_set"), &map(json!({"action": "volume_set", "level": 101}))), Some("level".into()));
    assert_eq!(offending(tool("volume_set"), &map(json!({"action": "volume_set", "level": 40}))), None);
}

#[test]
fn an_ursine_case_is_graded_as_before() {
    // every recorded answer of the grader table keeps its recorded verdict, with the recipes in the tool list too
    let mut with = support::tools();
    with.extend(tools().into_iter().filter(|t| t.recipe));
    let table = support::read_fixture("grader/answers.jsonl");
    let mut n = 0;
    for line in table.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let c = parse_case(&v["case"].to_string()).unwrap();
        let recorded: Verdict = serde_json::from_value(v["verdict"].clone()).unwrap();
        let got = grade(&c, &with, v["step1"].as_str().unwrap(), v["step2"].as_str());
        assert_eq!(got, recorded, "{}", v["name"]);
        n += 1;
    }
    assert!(n > 20, "the table is read: {n} lines");
    // a call of ursine's own type still takes the round trip: defaults filled in, unknown keys gone
    let call = json!({"action": "service_action", "name": "sshd", "op": "restart", "bogus": 1}).as_object().unwrap().clone();
    let got = understand("services", &call, &support::tools()).expect("valid");
    assert!(got.args.get("bogus").is_none() && got.args["op"] == "restart");
}

#[test]
fn the_test_set_check_accepts_a_recipe_case_and_refuses_a_malformed_one() {
    let tools = tools();
    let line = |action: Value| json!({"id": "r01", "family": "desktop/x/a", "request": "set the background picture to bg", "kind": "act",
        "expect": [{"module": "desktop", "action": action}]}).to_string();
    let good = line(json!({"action": "wallpaper_set", "image": {"exact": "~/Pictures/bg.png"}}));
    assert_eq!(check_file(&good, &tools), []);
    // a value the schema refuses is a case no model answer could ever pass
    let bad_level = line(json!({"action": "volume_set", "level": {"exact": 101}}));
    assert!(check_file(&bad_level, &tools).iter().any(|v| v.kind == ViolationKind::NotDeserializable), "{:?}", check_file(&bad_level, &tools));
    let unknown_slot = line(json!({"action": "wallpaper_set", "image": {"exact": "x"}, "program": {"exact": "sh"}}));
    assert!(check_file(&unknown_slot, &tools).iter().any(|v| v.kind == ViolationKind::UnknownName));
    let missing = line(json!({"action": "wallpaper_set"}));
    assert!(check_file(&missing, &tools).iter().any(|v| v.kind == ViolationKind::Malformed));
}

#[test]
fn the_tool_list_of_the_evaluation_commands_holds_the_recipes_of_the_data_folder() {
    let dir = std::env::temp_dir().join(format!("evalrun-recipes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(support::root().join("data/tools.json"), dir.join("tools.json")).unwrap();
    let plain = load_tools_with_recipes(&dir).unwrap();
    assert!(plain.iter().all(|t| !t.recipe), "no recipes file, no recipe");
    std::fs::write(dir.join("recipes.json"), recipe_support::RECIPES).unwrap();
    let with = load_tools_with_recipes(&dir).unwrap();
    assert_eq!(with.len(), plain.len() + 5);
    assert!(with[..plain.len()] == plain[..], "the ursine tools keep their place and bytes");
    assert!(with[plain.len()..].iter().all(|t| t.recipe));
    std::fs::write(dir.join("recipes.json"), r#"[{"name": "x", "root": true}]"#).unwrap();
    assert!(load_tools_with_recipes(&dir).is_err(), "a bad recipe file is an error, not an empty list");
    let _ = std::fs::remove_dir_all(&dir);
}
