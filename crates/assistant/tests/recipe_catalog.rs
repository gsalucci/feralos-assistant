//! Seams 2 and 5 of `docs/designs/recipe-core.md` (section 6) and the contract with workstream 3: a recipe is an
//! action of the catalogue, the ursine type still refuses it, the shipped program holds no recipe, and the
//! tool list keeps its bytes.

mod recipe_support;

use assistant::catalog::{builtin_tools, Call, Catalog, Kind, ReadbackSpec};
use assistant::recipe::Recipe;
use recipe_support::*;
use serde_json::json;

#[test]
fn the_shipped_program_has_no_recipe() {
    assert!(assistant::recipe::shipped().is_empty());
    let cat = Catalog::builtin().unwrap();
    assert!(cat.actions().iter().all(|a| !a.recipe));
    assert_eq!(builtin_tools().len(), 147);
    assert_eq!(cat.actions().len(), 147);
}

#[test]
fn the_tool_list_bytes_are_unchanged() {
    // the recipe marker is skipped when false, so writing the list back gives the file's own value
    let tools = builtin_tools();
    let written: serde_json::Value = serde_json::to_value(&tools).unwrap();
    let file: serde_json::Value = serde_json::from_str(TOOLS).unwrap();
    assert_eq!(written, file);
    assert!(!serde_json::to_string(&tools).unwrap().contains("\"recipe\""));
}

#[test]
fn a_recipe_is_an_action_of_the_catalogue() {
    let cat = catalog();
    assert_eq!(cat.actions().len(), 147 + 5);
    let w = cat.action("wallpaper_set").unwrap();
    assert!(w.recipe && !w.read_only && !w.destructive);
    assert_eq!(w.sentence, "Set the background picture to {image}.");
    assert!(cat.recipe("wallpaper_set").is_some() && cat.recipe("reboot").is_none());
    let image = w.arg("image").unwrap();
    assert!(image.required && matches!(image.kind, Kind::Text));
    assert_eq!(image.known.as_deref(), Some("recipe:pictures"));
    assert_eq!(w.readback, Some(ReadbackSpec::Status));
    let v = cat.action("volume_set").unwrap();
    assert!(matches!(v.arg("level").unwrap().kind, Kind::Number { min: 0, max: 100 }));
    match v.readback.as_ref().unwrap() {
        ReadbackSpec::Read(rb) => assert_eq!(rb.action, "volume_get"),
        other => panic!("{other:?}"),
    }
    let get = cat.action("volume_get").unwrap();
    assert!(get.read_only && get.readback.is_none());
    assert!(cat.modules().iter().any(|m| m == "desktop"));
}

#[test]
fn the_ursine_type_refuses_every_recipe_name() {
    for r in recipes() {
        let call = Call::new(&r.name);
        let why = call.to_action().expect_err(&r.name);
        assert!(why.contains("unknown variant"), "{}: {why}", r.name);
        assert!(catalog().to_action(&call).is_err());
    }
}

#[test]
fn check_call_agrees_with_to_action_for_every_ursine_action() {
    let cat = catalog();
    for a in cat.actions().iter().filter(|a| !a.recipe) {
        // the empty call, and the call with every argument from its example
        let mut full = Call::new(&a.name);
        for x in &a.args {
            full = full.with(&x.name, x.example.clone());
        }
        for call in [Call::new(&a.name), full] {
            assert_eq!(cat.check_call(&call).is_ok(), cat.to_action(&call).is_ok(), "{call:?}");
        }
    }
}

#[test]
fn a_recipe_call_with_an_unknown_slot_or_a_missing_required_slot_is_refused() {
    let cat = catalog();
    assert!(cat.check_call(&Call::new("wallpaper_set").with("image", json!("a.png"))).is_ok());
    assert!(cat.check_call(&Call::new("wallpaper_set")).unwrap_err().contains("needs image"));
    let extra = Call::new("wallpaper_set").with("image", json!("a.png")).with("program", json!("sh"));
    assert!(cat.check_call(&extra).unwrap_err().contains("takes no program"));
    assert!(cat.check_call(&Call::new("volume_get")).is_ok());
}

#[test]
fn the_model_schema_of_a_recipe_module_allows_only_its_slots() {
    let mut tools = builtin_tools();
    tools.extend(assistant::recipe::tools(&recipes()));
    let schema = toolgen::module_schema(&tools, "desktop");
    let branches = schema["oneOf"].as_array().unwrap();
    let branch = |action: &str| {
        branches.iter().find(|b| b["properties"]["action"]["const"] == action || b["properties"]["action"]["enum"] == json!([action]))
    };
    let w = branch("wallpaper_set").unwrap_or_else(|| panic!("{schema}"));
    assert_eq!(w["additionalProperties"], json!(false));
    let props: Vec<&String> = w["properties"].as_object().unwrap().keys().collect();
    assert_eq!(props, ["action", "image"]);
    assert_eq!(w["required"], json!(["action", "image"]));
    let text = schema.to_string();
    for forbidden in ["\"program\"", "\"argv\"", "\"root\"", "\"sudo\""] {
        assert!(!text.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn data_rules_hold_for_the_test_catalogue() {
    let found = assistant::rules::check_all(&catalog());
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_recipe_with_no_sentence_in_the_language_file_is_refused() {
    let lang = language_with(|v| {
        v["actions"].as_object_mut().unwrap().remove("app_open");
    });
    let err = try_catalog(&recipes(), &lang).err().expect("refused");
    assert!(err.iter().any(|e| e.contains("app_open") && e.contains("no sentence")), "{err:?}");
}

#[test]
fn a_sentence_that_names_a_slot_the_recipe_lacks_is_refused() {
    let lang = language_with(|v| v["actions"]["app_open"]["sentence"] = json!("Open {thing}."));
    let err = try_catalog(&recipes(), &lang).err().expect("refused");
    assert!(err.iter().any(|e| e.contains("names thing")), "{err:?}");
}

#[test]
fn a_recipe_whose_say_or_undo_text_is_missing_is_refused() {
    let lang = language_with(|v| {
        v["ui"].as_object_mut().unwrap().remove("recipe_no_engine");
    });
    let err = try_catalog(&recipes(), &lang).err().expect("refused");
    assert!(err.iter().any(|e| e.contains("no text recipe_no_engine")), "{err:?}");
}

#[test]
fn a_changing_recipe_is_never_in_the_unconfirmed_list() {
    let rs = recipes();
    let list = std::collections::BTreeSet::from(["wallpaper_set".to_string(), "volume_get".to_string()]);
    let found = assistant::catalog::unconfirmed_changes(&rs, &list);
    assert_eq!(found.len(), 1, "{found:?}"); // the read may run unconfirmed, the change may not
    assert!(found[0].starts_with("wallpaper_set"));
    assert!(assistant::dialogue::runs_unconfirmed_list().iter().all(|a| !rs.iter().any(|r: &Recipe| &r.name == a && r.changes)));
}

#[test]
fn a_consequence_line_never_promises_an_undo_the_format_does_not_have() {
    let cat = catalog();
    for r in recipes().iter().filter(|r| matches!(r.undo, assistant::recipe::Undo::None(_))) {
        let a = cat.action(&r.name).unwrap();
        let text = format!("{:?}", a.consequence).to_lowercase();
        assert!(!text.contains("undo") && !text.contains("restore"), "{}: {text}", r.name);
    }
}

#[test]
fn a_recipe_module_with_no_help_group_fails_the_capability_contract() {
    // the first half of tests/capability_answer.rs: every module is in exactly one group
    let cat = catalog();
    let missing: Vec<&String> = cat.modules().iter().filter(|m| assistant::help::group_of(&cat, m).is_none()).collect();
    assert_eq!(missing, ["desktop"], "module desktop must be in exactly one help group");
    // the fixture adds it to "Your desktop" with two examples, and then the contract holds
    let lang = language_with(|v| {
        for g in v["help_groups"].as_array_mut().unwrap().iter_mut().filter(|g| g["heading"] == "Your desktop") {
            g["modules"].as_array_mut().unwrap().push(json!("desktop"));
        }
    });
    let cat = try_catalog(&recipes(), &lang).unwrap();
    assert!(cat.modules().iter().all(|m| assistant::help::group_of(&cat, m).is_some()));
    assert!(cat.help_groups.iter().all(|g| g.examples.len() == 2));
}

/// The recipe texts of the language file are output only. Their words must not become vocabulary the redaction
/// keeps: a word of the full training set (`missing`, `new`) would stop being hidden and change what the model sees.
#[test]
fn the_recipe_texts_add_no_word_to_the_redaction_vocabulary() {
    use assistant::secret::Vocabulary;
    let without: serde_json::Value = {
        let mut v: serde_json::Value = serde_json::from_str(ENGLISH).unwrap();
        v["ui"].as_object_mut().unwrap().retain(|k, _| !k.starts_with("recipe_"));
        v
    };
    let old = Vocabulary::of_catalog(&Catalog::from_json(TOOLS, STRUCTURE, &without.to_string()).unwrap());
    let new = Vocabulary::of_catalog(&Catalog::builtin().unwrap());
    let added: Vec<&String> = new.words.difference(&old.words).collect();
    assert!(added.is_empty(), "{added:?}");
}

#[test]
fn a_list_of_the_recipe_prefix_that_the_runner_does_not_provide_is_a_data_rule_finding() {
    let mut v: serde_json::Value = serde_json::from_str(&structure()).unwrap();
    v["actions"]["remove_nix_repository"]["args"]["name"]["list"] = json!("recipe:nothing");
    let cat = Catalog::from_parts(TOOLS, &recipes(), &v.to_string(), &language_with(|_| {})).unwrap();
    let found = assistant::rules::check_all(&cat);
    assert!(found.iter().any(|f| f.contains("recipe:nothing is no list the recipe runner provides")), "{found:#?}");
}

#[test]
fn the_shipped_program_reads_no_recipe_folder() {
    // the loader takes text, never a path, and no source file reads a file or folder for recipes
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let reads = ["read_to_string", "read_dir", "File::open", "fs::read("].iter().any(|f| code.contains(f));
            assert!(!(reads && code.to_lowercase().contains("recipe")), "{}:{}: {line}", path.display(), n + 1);
        }
    }
    let load: fn(&str) -> Result<Vec<Recipe>, Vec<String>> = assistant::recipe::load;
    assert!(load("[]").unwrap().is_empty());
    assert!(assistant::recipe::shipped().is_empty());
}
