//! Step 1 of the interaction contract: the templates data file and its fields. Each test is one
//! rule of the plan; a test that mutates the data proves the rule can fail.

mod support;

use std::collections::{BTreeMap, BTreeSet};

use assistant::catalog::{Catalog, Class, Consequence, ReadbackSpec};
use assistant::rules::{self, RULES};
use serde_json::Value;
use support::{cat, repo_file};

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

/// The language file and the structure file as JSON, to break them on purpose.
fn raw() -> (String, Value, Value) {
    let tools = repo_file("data/tools.json");
    let structure: Value =
        serde_json::from_str(&repo_file("data/templates/structure.json")).unwrap();
    let lang: Value = serde_json::from_str(&repo_file("data/templates/en.json")).unwrap();
    (tools, structure, lang)
}

fn build(tools: &str, structure: &Value, lang: &Value) -> Catalog {
    Catalog::from_json(tools, &structure.to_string(), &lang.to_string())
        .expect("mutated data still loads")
}

fn rule(name: &str) -> rules::Rule {
    RULES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no rule named {name}"))
        .1
}

#[test]
fn the_tool_list_has_147_actions_and_49_destructive() {
    let tools = toolgen::load_tools(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/tools.json"),
    )
    .unwrap();
    assert_eq!(tools.len(), 147);
    assert_eq!(tools.iter().filter(|t| t.destructive).count(), 49);
    let c = cat();
    assert_eq!(c.actions().len(), 147);
    // the destructive set: the 49 ursine marks and the two the owner added
    assert_eq!(c.actions().iter().filter(|a| a.destructive).count(), 51);
    assert_eq!(
        assistant::catalog::destructive_additions(),
        vec!["reload_firewall", "set_groups"]
    );
}

#[test]
fn every_rule_of_the_data_passes_on_the_shipped_files() {
    let c = cat();
    let found = rules::check_all(&c);
    assert!(
        found.is_empty(),
        "{} problems:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn every_action_has_a_template_and_every_argument_a_slot() {
    let c = cat();
    for a in c.actions() {
        assert!(!a.sentence.trim().is_empty(), "{} has no sentence", a.name);
        // the slots of the main sentence and of the ones an argument chooses, one sentence at a time
        for segs in std::iter::once(&a.segments).chain(a.alt.iter().map(|(_, s)| s)) {
            let n: Vec<_> = segs
                .iter()
                .filter_map(|s| match s {
                    assistant::catalog::Segment::Slot(n) => Some(n),
                    _ => None,
                })
                .collect();
            let u: BTreeSet<_> = n.iter().collect();
            assert_eq!(n.len(), u.len(), "{}: a slot is used twice", a.name);
        }
        let slots: Vec<&str> = std::iter::once(&a.segments)
            .chain(a.alt.iter().map(|(_, s)| s))
            .flatten()
            .filter_map(|s| match s {
                assistant::catalog::Segment::Slot(n) => Some(n.as_str()),
                _ => None,
            })
            .collect();
        let want: BTreeSet<&str> = a
            .args
            .iter()
            .filter(|x| x.derived_from.is_none())
            .map(|x| x.name.as_str())
            .collect();
        let got: BTreeSet<&str> = slots.iter().copied().collect();
        assert_eq!(got, want, "{}: slots and arguments differ", a.name);
    }
}

#[test]
fn a_template_that_leaves_an_argument_out_is_caught() {
    let (tools, structure, mut lang) = raw();
    let sentence = lang["actions"]["remove_apk"]["sentence"]
        .as_str()
        .unwrap()
        .replace("{package}", "that package");
    lang["actions"]["remove_apk"]["sentence"] = Value::String(sentence);
    assert!(!rule("slots")(&build(&tools, &structure, &lang)).is_empty());
    let (tools, structure, mut lang) = raw();
    let sentence = format!(
        "{} {{nothing}}",
        lang["actions"]["remove_apk"]["sentence"].as_str().unwrap()
    );
    lang["actions"]["remove_apk"]["sentence"] = Value::String(sentence);
    assert!(
        !rule("slots")(&build(&tools, &structure, &lang)).is_empty(),
        "a slot without an argument"
    );
}

#[test]
fn the_147_skeletons_are_pairwise_different() {
    let c = cat();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for a in c.actions() {
        let sk = c.skeleton(&a.name);
        if let Some(other) = seen.insert(sk.clone(), a.name.clone()) {
            panic!("{} and {} share the skeleton {sk:?}", other, a.name);
        }
    }
    assert_eq!(seen.len(), 147);
}

#[test]
fn two_templates_with_one_skeleton_are_caught() {
    let (tools, structure, mut lang) = raw();
    let s = lang["actions"]["install_apk"]["sentence"].clone();
    lang["actions"]["remove_apk"]["sentence"] = s;
    assert!(!rule("skeletons")(&build(&tools, &structure, &lang)).is_empty());
}

#[test]
fn template_text_holds_no_bracket_delimiter_or_stray_brace_and_no_argument_is_named_hidden() {
    let c = cat();
    for a in c.actions() {
        let mut text = a
            .segments
            .iter()
            .chain(a.alt.iter().flat_map(|(_, s)| s))
            .filter_map(|s| match s {
                assistant::catalog::Segment::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if let Some(Consequence::Line(l)) = &a.consequence {
            text.push(l.clone());
        }
        if let Some(Consequence::ByValue { lines, .. }) = &a.consequence {
            text.extend(lines.iter().filter_map(|(_, l)| l.clone()));
        }
        text.extend(a.args.iter().filter_map(|x| x.default_effect.clone()));
        for t in text {
            for bad in ['[', ']', '\u{2039}', '\u{203A}', '{', '}'] {
                assert!(!t.contains(bad), "{}: {t:?} holds {bad:?}", a.name);
            }
            assert!(!t.contains('\n'), "{}: a line break in {t:?}", a.name);
        }
        assert!(
            a.args.iter().all(|x| x.name != "hidden"),
            "{}: an argument named hidden",
            a.name
        );
    }
}

#[test]
fn every_destructive_action_has_a_confirm_target_and_a_word_nobody_else_has() {
    let c = cat();
    let mut words_seen: BTreeMap<String, String> = BTreeMap::new();
    let mut n = 0;
    for a in c.actions().iter().filter(|a| a.destructive) {
        n += 1;
        let target = a
            .confirm_target
            .as_deref()
            .unwrap_or_else(|| panic!("{} has no confirm_target", a.name));
        assert!(
            target == "confirm_word" || a.arg(target).is_some(),
            "{}: confirm_target {target} is no argument",
            a.name
        );
        let w = a
            .confirm_word
            .as_deref()
            .unwrap_or_else(|| panic!("{} has no confirm_word", a.name));
        assert!(
            !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase()),
            "{}: {w:?} is not one plain word",
            a.name
        );
        if let Some(other) = words_seen.insert(w.to_string(), a.name.clone()) {
            panic!("{} and {} share the confirmation word {w}", other, a.name);
        }
    }
    assert_eq!(n, 51);
    for a in c.actions().iter().filter(|a| !a.destructive) {
        assert!(
            a.confirm_target.is_none(),
            "{} is not destructive but names a confirm_target",
            a.name
        );
    }
}

#[test]
fn a_destructive_action_without_its_target_or_word_is_caught() {
    let (tools, mut structure, lang) = raw();
    structure["actions"]["store_gc_nix"]
        .as_object_mut()
        .unwrap()
        .remove("confirm_target");
    assert!(!rule("destructive")(&build(&tools, &structure, &lang)).is_empty());
    let (tools, structure, mut lang) = raw();
    lang["actions"]["store_gc_nix"]
        .as_object_mut()
        .unwrap()
        .remove("confirm_word");
    assert!(!rule("destructive")(&build(&tools, &structure, &lang)).is_empty());
    let (tools, structure, mut lang) = raw();
    let w = lang["actions"]["store_gc_nix"]["confirm_word"].clone();
    lang["actions"]["rollback_nix"]["confirm_word"] = w;
    assert!(
        !rule("destructive")(&build(&tools, &structure, &lang)).is_empty(),
        "a shared word"
    );
}

#[test]
fn every_changing_action_has_a_consequence_line_or_none_and_flag_lines_cover_every_value() {
    let c = cat();
    for a in c.actions().iter().filter(|a| !a.read_only) {
        match a
            .consequence
            .as_ref()
            .unwrap_or_else(|| panic!("{} has neither a consequence line nor none", a.name))
        {
            Consequence::None => {}
            Consequence::Line(l) => assert!(!l.trim().is_empty(), "{}: empty consequence", a.name),
            Consequence::ByValue { arg, lines } => {
                let x = a
                    .arg(arg)
                    .unwrap_or_else(|| panic!("{}: consequence names {arg}", a.name));
                let assistant::catalog::Kind::Choice(cs) = &x.kind else {
                    panic!("{}: {arg} is no flag or list", a.name)
                };
                for ch in cs {
                    assert!(
                        lines.iter().any(|(v, _)| *v == ch.value),
                        "{}: no line for {arg}={}",
                        a.name,
                        ch.value
                    );
                }
                if !x.required {
                    assert!(
                        lines.iter().any(|(v, _)| v.is_null()),
                        "{}: no line for {arg} not set",
                        a.name
                    );
                }
            }
        }
    }
}

#[test]
fn a_changing_action_without_a_consequence_is_caught() {
    let (tools, structure, mut lang) = raw();
    lang["actions"]["install_apk"]
        .as_object_mut()
        .unwrap()
        .remove("consequence");
    assert!(!rule("consequences")(&build(&tools, &structure, &lang)).is_empty());
}

#[test]
fn every_readback_names_a_read_of_the_same_module_or_none_and_never_takes_a_secret() {
    let c = cat();
    let mut with_read = 0;
    for a in c.actions().iter().filter(|a| !a.read_only) {
        match a
            .readback
            .as_ref()
            .unwrap_or_else(|| panic!("{} has neither a readback nor none", a.name))
        {
            ReadbackSpec::None => {}
            ReadbackSpec::Status => {}
            ReadbackSpec::Read(rb) => {
                with_read += 1;
                let r = c
                    .action(&rb.action)
                    .unwrap_or_else(|| panic!("{}: readback {} does not exist", a.name, rb.action));
                assert!(
                    r.read_only,
                    "{}: readback {} is not read-only",
                    a.name, r.name
                );
                assert_eq!(
                    r.module, a.module,
                    "{}: readback {} is of another module",
                    a.name, r.name
                );
                for (read_arg, from) in &rb.args {
                    assert!(
                        r.arg(read_arg).is_some(),
                        "{}: {} has no argument {read_arg}",
                        a.name,
                        r.name
                    );
                    let src = a.arg(from).unwrap_or_else(|| {
                        panic!("{}: readback takes {from}, which the action lacks", a.name)
                    });
                    assert!(!src.secret, "{}: readback takes the secret {from}", a.name);
                }
                for r_arg in r.args.iter().filter(|x| x.required) {
                    assert!(
                        rb.args.contains_key(&r_arg.name),
                        "{}: required {} of {} is not taken from the action",
                        a.name,
                        r_arg.name,
                        r.name
                    );
                }
            }
        }
    }
    assert!(
        with_read >= 40,
        "only {with_read} changing actions have a readback"
    );
}

#[test]
fn a_readback_that_is_no_read_or_takes_a_secret_is_caught() {
    let (tools, mut structure, lang) = raw();
    structure["actions"]["install_apk"]["readback"] =
        serde_json::json!({"action": "remove_apk", "args": {}});
    assert!(!rule("readbacks")(&build(&tools, &structure, &lang)).is_empty());
    let (tools, mut structure, lang) = raw();
    structure["actions"]["set_password"]["readback"] =
        serde_json::json!({"action": "list_users", "args": {"x": "new_password"}});
    assert!(!rule("readbacks")(&build(&tools, &structure, &lang)).is_empty());
}

#[test]
fn every_argument_whose_name_holds_a_secret_cue_is_decided_once() {
    let c = cat();
    let mut secrets = BTreeSet::new();
    for a in c.actions() {
        for x in &a.args {
            let hit = words(&x.name)
                .iter()
                .any(|w| rules::stem_hit(std::slice::from_ref(w)));
            if hit {
                assert!(
                    x.secret != x.not_secret,
                    "{}.{} needs exactly one of secret or not_secret",
                    a.name,
                    x.name
                );
            }
            assert!(!(x.secret && x.not_secret), "{}.{}: both", a.name, x.name);
            if x.secret {
                secrets.insert(format!("{}.{}", a.name, x.name));
                assert!(
                    !x.cues.is_empty(),
                    "{}.{}: a secret argument lists the usual spellings of its name",
                    a.name,
                    x.name
                );
            }
        }
    }
    assert!(secrets.contains("connect_wifi.password"), "{secrets:?}");
    assert!(secrets.contains("set_password.new_password"), "{secrets:?}");
    assert_eq!(secrets.len(), 2, "{secrets:?}");
}

#[test]
fn an_undecided_secret_name_is_caught() {
    let (tools, mut structure, lang) = raw();
    structure["actions"]["booster_config_set"]["args"]["keys"]
        .as_object_mut()
        .unwrap()
        .remove("not_secret");
    assert!(!rule("secrets")(&build(&tools, &structure, &lang)).is_empty());
}

#[test]
fn every_optional_argument_of_a_changing_action_says_what_not_setting_it_does() {
    let c = cat();
    let placeholders = [
        "", "todo", "tbd", "default", "none", "n/a", "-", "unknown", "nothing",
    ];
    let mut n = 0;
    for a in c.actions().iter().filter(|a| !a.read_only) {
        for x in a
            .args
            .iter()
            .filter(|x| !x.required && x.derived_from.is_none())
        {
            n += 1;
            let d = x
                .default_effect
                .as_deref()
                .unwrap_or_else(|| panic!("{}.{} has no default_effect", a.name, x.name));
            assert!(
                d.split_whitespace().count() >= 3
                    && !placeholders.contains(&d.trim().to_lowercase().as_str()),
                "{}.{}: {d:?}",
                a.name,
                x.name
            );
        }
    }
    assert!(n > 20, "{n}");
}

#[test]
fn an_optional_argument_without_default_effect_is_caught() {
    let (tools, structure, mut lang) = raw();
    lang["actions"]["cancel_printer_jobs"]["args"]["printer"]
        .as_object_mut()
        .unwrap()
        .remove("default_effect");
    assert!(!rule("default_effects")(&build(&tools, &structure, &lang)).is_empty());
}

#[test]
fn every_flag_and_fixed_list_value_has_cue_words_and_the_two_values_of_a_flag_share_none() {
    let c = cat();
    for a in c.actions() {
        for x in &a.args {
            let assistant::catalog::Kind::Choice(cs) = &x.kind else {
                continue;
            };
            let flag = x.kind.is_flag();
            let mut all: BTreeMap<String, String> = BTreeMap::new();
            for ch in cs {
                let ws: BTreeSet<String> = ch.cues.iter().flat_map(|c| words(c)).collect();
                assert!(
                    !ws.is_empty(),
                    "{}.{}: value {} has no cue word",
                    a.name,
                    x.name,
                    ch.value
                );
                for w in ws.into_iter().filter(|_| flag) {
                    if let Some(prev) = all.insert(w.clone(), ch.value.to_string()) {
                        panic!(
                            "{}.{}: the cue word {w:?} selects both {prev} and {}",
                            a.name, x.name, ch.value
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn an_action_with_two_arguments_of_one_type_gives_each_its_position_cues() {
    let c = cat();
    let mut checked = 0;
    for a in c.actions() {
        let grounded: Vec<_> = a
            .args
            .iter()
            .filter(|x| x.derived_from.is_none() && !x.secret)
            .collect();
        for class in [Class::Text, Class::Number] {
            let same: Vec<_> = grounded
                .iter()
                .filter(|x| x.kind.class() == class)
                .collect();
            if same.len() >= 2 {
                checked += 1;
                for x in same {
                    assert!(
                        !x.cues.is_empty(),
                        "{}.{} shares its type with another argument and has no cue words",
                        a.name,
                        x.name
                    );
                }
            }
        }
    }
    assert!(checked >= 20, "{checked}");
    let start = c.action("partition_create").unwrap();
    assert!(start
        .arg("start_mib")
        .unwrap()
        .cues
        .iter()
        .any(|w| w == "from"));
    assert!(start.arg("end_mib").unwrap().cues.iter().any(|w| w == "to"));
}

#[test]
fn a_missing_position_cue_list_is_caught() {
    let (tools, structure, mut lang) = raw();
    lang["actions"]["partition_create"]["args"]["start_mib"]
        .as_object_mut()
        .unwrap()
        .remove("cues");
    assert!(!rule("positions")(&build(&tools, &structure, &lang)).is_empty());
}

#[test]
fn every_list_source_is_a_read_of_the_same_module() {
    let c = cat();
    let mut n = 0;
    for a in c.actions() {
        for x in &a.args {
            let Some(key) = &x.list else { continue };
            n += 1;
            let read = key.split('.').next().unwrap();
            let r = c
                .action(read)
                .unwrap_or_else(|| panic!("{}.{}: list {key} names no action", a.name, x.name));
            assert!(
                r.read_only && r.module == a.module,
                "{}.{}: {read} is no read of module {}",
                a.name,
                x.name,
                a.module
            );
            assert!(!x.secret, "{}.{}: a secret has no list", a.name, x.name);
        }
    }
    assert!(n >= 30, "{n}");
}

#[test]
fn the_similar_pairs_file_is_what_the_code_computes() {
    let c = cat();
    let file = repo_file("data/templates/similar-pairs.txt");
    assert_eq!(file, assistant::similar::similar_pairs_file(&c), "regenerate with: cargo run -p assistant -- similar-pairs > data/templates/similar-pairs.txt");
    let pairs = assistant::similar::similar_pairs(&c);
    assert!(!pairs.is_empty());
    for (a, b) in &pairs {
        let wa = assistant::similar::action_words(&c, c.action(a).unwrap());
        let wb = assistant::similar::action_words(&c, c.action(b).unwrap());
        let j = wa.intersection(&wb).count() as f64 / wa.union(&wb).count() as f64;
        assert!(j >= assistant::similar::SIMILAR_AT, "{a} {b} {j}");
    }
}

#[test]
fn the_stopword_list_and_the_module_labels_are_in_the_data() {
    let c = cat();
    assert!(c.stopwords.len() >= 10);
    for w in ["the", "a", "an", "and", "of"] {
        assert!(c.stopwords.contains(w), "{w}");
    }
    for m in c.modules() {
        assert!(
            c.module_labels.get(m).is_some_and(|l| !l.is_empty()),
            "no label for module {m}"
        );
    }
}

#[test]
fn the_language_file_is_separate_and_holds_every_word_a_person_reads() {
    let (_, structure, lang) = raw();
    // wording lives in the language file only: nothing of the structure file is a sentence
    let s = structure.to_string();
    for a in cat().actions() {
        assert!(
            !s.contains(&a.sentence),
            "{}: the structure file repeats the sentence",
            a.name
        );
    }
    assert_eq!(lang["language"], "en");
}

#[test]
fn every_parameter_of_the_147_actions_has_a_validity_decision() {
    use assistant::catalog::Valid;
    let c = cat();
    let mut decided = 0;
    for a in c.actions() {
        for x in &a.args {
            assert!(
                x.valid.is_some(),
                "{}.{} has no validity decision",
                a.name,
                x.name
            );
            if let Some(Valid::Shape(s)) = &x.valid {
                assert!(
                    assistant::shape::SHAPES.contains(&s.as_str()),
                    "{}.{}: {s}",
                    a.name,
                    x.name
                );
            }
            decided += 1;
        }
    }
    assert_eq!(decided, 188, "the 188 parameters of data/tools.json");
    // a listed argument is decided as list, and nothing else is
    for a in c.actions() {
        for x in &a.args {
            assert_eq!(
                x.list.is_some(),
                x.valid == Some(Valid::List),
                "{}.{}",
                a.name,
                x.name
            );
        }
    }
}

/// An alternative sentence that shares its skeleton with another action's sentence is reported.
#[test]
fn an_alternative_sentence_sharing_a_skeleton_is_reported() {
    let (tools, structure, mut lang) = raw();
    lang["actions"]["set_groups"]["sentence_by"]["uid"] =
        Value::String("Delete the user with the number {uid} {groups}".into());
    let c = build(&tools, &structure, &lang);
    let found = rule("skeletons")(&c);
    assert!(found.iter().any(|f| f.contains("skeleton")), "{found:?}");
    // and the shared sentence parses back to neither action
    let err = c
        .parse("Delete the user with the number \u{2039}5\u{203A} \u{2039}x\u{203A}")
        .unwrap_err();
    assert!(err.contains("more than one sentence"), "{err}");
}

/// A cue the language file lists for a flag value selects it, even when it is a stopword ("on"):
/// the stopword filter only thins the words taken from a label.
#[test]
fn every_listed_cue_of_a_flag_value_selects_it() {
    let (_, _, lang) = raw();
    let c = cat();
    let mut checked = 0;
    for (name, la) in lang["actions"].as_object().unwrap() {
        let Some(a) = c.action(name) else { continue };
        for (arg, lv) in la["args"].as_object().into_iter().flatten() {
            let Some(x) = a.args.iter().find(|x| x.name == *arg) else {
                continue;
            };
            let assistant::catalog::Kind::Choice(cs) = &x.kind else {
                continue;
            };
            for ch in cs.iter().filter(|ch| ch.value.is_boolean()) {
                let key = ch.value.to_string();
                for cue in lv["values"][&key]["cues"].as_array().into_iter().flatten() {
                    for w in words(cue.as_str().unwrap()) {
                        assert!(ch.cues.contains(&w), "{name}.{arg}={key}: cue {w} dropped");
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 20, "only {checked} cues checked");
}
