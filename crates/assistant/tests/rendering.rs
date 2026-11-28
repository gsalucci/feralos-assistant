//! Step 1 of the interaction contract, "Rendering is code": fencing, escaping, masking, the
//! consequence line, and the grammar that parses a sentence back to the one action and its values.

mod support;

use std::collections::BTreeSet;

use assistant::catalog::Call;
use assistant::escape::{escape, fence, unescape, NonAscii};
use assistant::lists::StaticLists;
use assistant::render::{ConfirmInputs, RenderOptions};
use serde_json::json;
use support::*;
use unicode_script::Script;

fn latin() -> RenderOptions {
    RenderOptions {
        usual_script: Script::Latin,
    }
}

#[test]
fn the_plans_two_escape_examples() {
    assert_eq!(
        fence("a\u{2039}b", NonAscii::Never),
        "\u{2039}a\\u{2039}b\u{203A}"
    );
    assert_eq!(
        fence("\\u{43E}", NonAscii::Never),
        "\u{2039}\\u{5C}u{43E}\u{203A}"
    );
    assert_eq!(unescape("a\\u{2039}b").unwrap(), "a\u{2039}b");
    assert_eq!(unescape("\\u{5C}u{43E}").unwrap(), "\\u{43E}");
}

#[test]
fn escapes_are_uppercase_hex_without_padding_and_cover_the_listed_classes() {
    assert_eq!(escape("\u{7}", NonAscii::Never), "\\u{7}");
    assert_eq!(escape("\u{1B}[2J", NonAscii::Never), "\\u{1B}[2J");
    assert_eq!(
        escape("a\nb\rc\u{B}\u{C}\u{85}\u{2028}\u{2029}", NonAscii::Never),
        "a\\u{A}b\\u{D}c\\u{B}\\u{C}\\u{85}\\u{2028}\\u{2029}"
    );
    assert_eq!(
        escape("\u{202E}x\u{2066}\u{200F}", NonAscii::Never),
        "\\u{202E}x\\u{2066}\\u{200F}"
    );
    assert_eq!(escape("\u{7F}", NonAscii::Never), "\\u{7F}");
    assert_eq!(escape("plain text, ok", NonAscii::Never), "plain text, ok");
    assert_eq!(escape("caf\u{E9}", NonAscii::Never), "caf\u{E9}");
    assert_eq!(escape("caf\u{E9}", NonAscii::Always), "caf\\u{E9}");
}

#[test]
fn invisible_characters_are_always_escaped_in_every_mode() {
    for (c, hex) in [
        ('\u{34F}', "34F"),
        ('\u{FE0F}', "FE0F"),
        ('\u{E0100}', "E0100"),
        ('\u{A0}', "A0"),
        ('\u{2003}', "2003"),
        ('\u{3000}', "3000"),
        ('\u{3164}', "3164"),
        ('\u{2800}', "2800"),
        ('\u{E000}', "E000"),
        ('\u{378}', "378"),
    ] {
        let v = format!("a{c}b");
        for mode in [NonAscii::Never, NonAscii::Always] {
            let e = escape(&v, mode);
            assert_eq!(e, format!("a\\u{{{hex}}}b"), "{hex} in {mode:?}");
            assert_ne!(e, "ab");
            assert_eq!(unescape(&e).unwrap(), v);
        }
    }
    assert_eq!(escape("a b", NonAscii::Never), "a b");
}

#[test]
fn unescape_inverts_escape_for_every_adversarial_value() {
    for v in ADVERSARIAL {
        for mode in [
            NonAscii::Never,
            NonAscii::Always,
            NonAscii::OutsideScript(Script::Latin),
        ] {
            let e = escape(v, mode);
            assert!(!e.contains('\u{2039}') && !e.contains('\u{203A}'), "{e:?}");
            assert_eq!(unescape(&e).unwrap(), *v);
        }
    }
    assert!(unescape("\\u{110000}").is_err());
    assert!(unescape("\\x").is_err());
    assert!(unescape("trailing\\").is_err());
}

#[test]
fn the_usual_script_decides_which_non_ascii_shows_escaped() {
    let cyr_a = "b\u{430}sh";
    assert_eq!(
        fence(cyr_a, NonAscii::OutsideScript(Script::Latin)),
        "\u{2039}b\\u{430}sh\u{203A}"
    );
    // a Cyrillic system: a wholly Cyrillic value shows plain, a mixed one is escaped
    assert_eq!(
        fence(
            "\u{431}\u{430}\u{448}",
            NonAscii::OutsideScript(Script::Cyrillic)
        ),
        "\u{2039}\u{431}\u{430}\u{448}\u{203A}"
    );
    assert_eq!(
        fence(cyr_a, NonAscii::OutsideScript(Script::Cyrillic)),
        "\u{2039}b\\u{430}sh\u{203A}"
    );
    // a Latin system, a wholly Cyrillic value: its script is not the usual one
    assert_eq!(
        fence(
            "\u{431}\u{430}\u{448}",
            NonAscii::OutsideScript(Script::Latin)
        ),
        "\u{2039}\\u{431}\\u{430}\\u{448}\u{203A}"
    );
    // Common and Inherited characters are not scripts of their own
    assert_eq!(
        fence(
            "caf\u{E9} \u{2013} 5",
            NonAscii::OutsideScript(Script::Latin)
        ),
        "\u{2039}caf\u{E9} \u{2013} 5\u{203A}"
    );
}

#[test]
fn the_plans_own_example_sentences_render_exactly() {
    let c = cat();
    let call = Call::new("remove_apk").with("package", json!("vim"));
    assert_eq!(
        c.render(&call, &latin()),
        "Remove the Alpine package \u{2039}vim\u{203A}"
    );
    let call = Call::new("format_disk")
        .with("device", json!("/dev/sdb1"))
        .with("fstype", json!("ext4"));
    assert_eq!(
        c.render(&call, &latin()),
        "Format \u{2039}/dev/sdb1\u{203A} as \u{2039}ext4\u{203A}. Everything on it is lost."
    );
}

#[test]
fn a_slot_without_a_value_renders_as_its_name_in_square_brackets_outside_the_fences() {
    let c = cat();
    assert_eq!(
        c.render(&Call::new("remove_apk"), &latin()),
        "Remove the Alpine package [package]"
    );
    let p = c.parse("Remove the Alpine package [package]").unwrap();
    assert_eq!(p.action, "remove_apk");
    assert!(p.args.is_empty() && p.unset.contains("package"));
}

#[test]
fn a_secret_slot_renders_as_hidden_and_the_value_is_nowhere() {
    let c = cat();
    let secret = "S3cr3t-Pa55 correct horse";
    let call = Call::new("connect_wifi")
        .with("ssid", json!("Cafe"))
        .with("password", json!(secret));
    let sentence = c.render(&call, &latin());
    assert!(
        sentence.contains("[hidden]") && sentence.contains("\u{2039}Cafe\u{203A}"),
        "{sentence}"
    );
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    let all = [
        sentence,
        c.showing_line(&call, &latin()),
        c.confirmation_body(&call, &inputs),
        c.audit_line(&call, &latin(), &lists),
        c.masked_json(&call).to_string(),
    ];
    for text in all {
        assert!(
            !text.contains("S3cr3t") && !text.contains("horse"),
            "secret leaked: {text}"
        );
    }
    // the same for the other secret
    let call = Call::new("set_password")
        .with("uid", json!(1001))
        .with("new_password", json!(secret));
    for text in [
        c.render(&call, &latin()),
        c.confirmation_body(&call, &inputs),
        c.audit_line(&call, &latin(), &lists),
    ] {
        assert!(
            !text.contains("S3cr3t") && !text.contains("horse"),
            "secret leaked: {text}"
        );
    }
}

#[test]
fn no_rendered_text_of_any_action_holds_a_secret_value() {
    let c = cat();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    for a in c.actions() {
        let names = secret_names(a);
        if names.is_empty() {
            continue;
        }
        let mut call = example_call(a, true);
        for n in &names {
            call.args.insert((*n).to_string(), json!("Zx9-hunter2-Qq"));
        }
        let texts = [
            c.render(&call, &latin()),
            c.showing_line(&call, &latin()),
            c.confirmation_body(&call, &inputs),
            c.audit_line(&call, &latin(), &lists),
            c.masked_json(&call).to_string(),
        ];
        for t in texts {
            assert!(!t.contains("hunter2"), "{}: {t}", a.name);
        }
    }
}

#[test]
fn rendering_is_stable_same_input_same_bytes() {
    let c = cat();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    for a in c.actions() {
        for all in [false, true] {
            let call = example_call(a, all);
            assert_eq!(c.render(&call, &latin()), c.render(&call, &latin()));
            assert_eq!(
                c.confirmation_body(&call, &inputs),
                c.confirmation_body(&call, &inputs)
            );
            // argument order of insertion does not matter
            let mut rev = Call::new(&call.action);
            for (k, v) in call.args.iter().rev() {
                rev.args.insert(k.clone(), v.clone());
            }
            assert_eq!(c.render(&call, &latin()), c.render(&rev, &latin()));
        }
    }
    let again = cat();
    for a in c.actions() {
        assert_eq!(c.skeleton(&a.name), again.skeleton(&a.name));
    }
}

/// The property of the plan: random valid values, adversarial ones among them, parse back to
/// exactly the same one action and the same values.
#[test]
fn rendered_sentences_parse_back_to_the_same_action_and_values() {
    let c = cat();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut cases = 0;
    for a in c.actions() {
        for _ in 0..150 {
            let call = random_call(&mut rng, a);
            for opts in [
                latin(),
                RenderOptions {
                    usual_script: Script::Cyrillic,
                },
            ] {
                let sentence = c.render(&call, &opts);
                let p = c
                    .parse(&sentence)
                    .unwrap_or_else(|e| panic!("{}: {e}\n{sentence}\n{call:?}", a.name));
                let want = c.visible(&call);
                assert_eq!(p.action, a.name, "{sentence}");
                assert_eq!(p.args, want.args, "{}: {sentence}", a.name);
                let hidden: BTreeSet<String> = secret_names(a)
                    .into_iter()
                    .filter(|n| call.args.contains_key(*n))
                    .map(String::from)
                    .collect();
                assert_eq!(p.hidden, hidden, "{sentence}");
                let unset: BTreeSet<String> = a
                    .shown_slots(&call.args)
                    .into_iter()
                    .filter(|n| !call.args.contains_key(n))
                    .collect();
                assert_eq!(p.unset, unset, "{sentence}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 147 * 150 * 2);
}

#[test]
fn a_value_that_holds_other_sentences_and_delimiters_cannot_change_the_parsed_action() {
    let c = cat();
    let call =
        Call::new("install_apk").with("package", json!("vim and Remove the Alpine package bash"));
    let p = c.parse(&c.render(&call, &latin())).unwrap();
    assert_eq!(p.action, "install_apk");
    assert_eq!(
        p.args["package"],
        json!("vim and Remove the Alpine package bash")
    );
    let call = Call::new("remove_apk").with("package", json!("a\u{2039}b"));
    assert_eq!(
        c.parse(&c.render(&call, &latin())).unwrap().args["package"],
        json!("a\u{2039}b")
    );
    let call = Call::new("remove_apk").with("package", json!("\\u{43E}"));
    assert_eq!(
        c.parse(&c.render(&call, &latin())).unwrap().args["package"],
        json!("\\u{43E}")
    );
    // every adversarial value in a text slot of every action that has one
    for a in c.actions() {
        let shown = a.shown_slots(&example_call(a, false).args);
        let Some(x) = a.args.iter().find(|x| {
            x.kind == assistant::catalog::Kind::Text
                && x.derived_from.is_none()
                && !x.secret
                // an address answer has a closed grammar (the fourteenth critic round): a value outside it is refused at its question and shown as [hidden]
                && !assistant::render::is_address_arg(x)
                && shown.contains(&x.name)
        }) else {
            continue;
        };
        for v in ADVERSARIAL {
            let mut call = example_call(a, false);
            call.args.insert(x.name.clone(), json!(v));
            let p = c.parse(&c.render(&call, &latin())).unwrap();
            assert_eq!(
                (p.action.as_str(), &p.args[&x.name]),
                (a.name.as_str(), &json!(v)),
                "{}",
                a.name
            );
        }
    }
}

#[test]
fn the_parser_refuses_text_that_is_not_one_rendered_sentence() {
    let c = cat();
    assert!(
        c.parse("Remove the Alpine package vim").is_err(),
        "a value outside the fences"
    );
    assert!(
        c.parse("Remove the Alpine package \u{2039}vim").is_err(),
        "an open fence"
    );
    assert!(
        c.parse("Remove the Alpine package \u{2039}a\u{2039}b\u{203A}\u{203A}")
            .is_err(),
        "a nested fence"
    );
    assert!(
        c.parse("Delete the Alpine package \u{2039}vim\u{203A}")
            .is_err(),
        "an unknown skeleton"
    );
    assert!(
        c.parse("Remove the Alpine package \u{2039}vim\u{203A} and more")
            .is_err(),
        "extra words"
    );
    assert!(
        c.parse("Remove the Alpine package [hidden]").is_err(),
        "hidden where no secret is"
    );
    assert!(
        c.parse("Remove the Alpine package [nonsense]").is_err(),
        "a name that is no slot here"
    );
    assert!(c.parse("").is_err());
}

#[test]
fn a_loose_check_on_the_action_name_alone_would_not_pass_this() {
    // two calls of one action with different values give different sentences and different parses
    let c = cat();
    let a = Call::new("remove_apk").with("package", json!("one"));
    let b = Call::new("remove_apk").with("package", json!("two"));
    assert_ne!(c.render(&a, &latin()), c.render(&b, &latin()));
    assert_ne!(
        c.parse(&c.render(&a, &latin())).unwrap().args,
        c.parse(&c.render(&b, &latin())).unwrap().args
    );
}

#[test]
fn flags_and_fixed_lists_render_their_label_and_parse_back_to_the_value() {
    let c = cat();
    for on in [true, false] {
        let call = Call::new("set_wifi_enabled").with("enabled", json!(on));
        let s = c.render(&call, &latin());
        assert_eq!(c.parse(&s).unwrap().args["enabled"], json!(on), "{s}");
    }
    let s = c.render(
        &Call::new("set_module_switch")
            .with("module", json!("firewall"))
            .with("value", json!("auto")),
        &latin(),
    );
    let p = c.parse(&s).unwrap();
    assert_eq!(
        (p.args["module"].clone(), p.args["value"].clone()),
        (json!("firewall"), json!("auto")),
        "{s}"
    );
}

#[test]
fn a_list_value_with_commas_and_a_settings_value_survive() {
    let c = cat();
    let call = Call::new("set_groups")
        .with("uid", json!(1000))
        .with("groups", json!(["a, b", "c"]));
    assert_eq!(
        c.parse(&c.render(&call, &latin())).unwrap().args["groups"],
        json!(["a, b", "c"])
    );
    let call =
        Call::new("set_btrbk_config").with("settings", json!({"snapshot_preserve": "14d 4w, x=y"}));
    assert_eq!(
        c.parse(&c.render(&call, &latin())).unwrap().args["settings"],
        json!({"snapshot_preserve": "14d 4w, x=y"})
    );
}

#[test]
fn a_system_list_value_shows_every_non_ascii_character_escaped() {
    let c = cat();
    let call = Call::new("remove_apk").with("package", json!("b\u{430}sh"));
    assert!(c.render(&call, &latin()).contains("\\u{430}"));
    // a Cyrillic system still escapes the mixed value; a package name is a system-list value
    let call = Call::new("mount_disk").with("device", json!("\u{431}\u{430}\u{448}"));
    let s = c.render(
        &call,
        &RenderOptions {
            usual_script: Script::Cyrillic,
        },
    );
    assert!(s.contains("\\u{431}"), "{s}");
}

#[test]
fn the_consequence_line_is_picked_by_code_from_the_typed_value() {
    let c = cat();
    let a = c.action("set_module_switch").unwrap();
    assert!(matches!(
        a.consequence,
        Some(assistant::catalog::Consequence::ByValue { .. })
    ));
    let on = c.consequence_line(
        &Call::new("set_module_switch")
            .with("module", json!("firewall"))
            .with("value", json!(true)),
    );
    let off = c.consequence_line(
        &Call::new("set_module_switch")
            .with("module", json!("firewall"))
            .with("value", json!(false)),
    );
    assert!(on.is_some() && off.is_some() && on != off, "{on:?} {off:?}");
    // an action whose sentence says it all carries none
    assert_eq!(
        c.consequence_line(
            &Call::new("format_disk")
                .with("device", json!("/dev/sdb1"))
                .with("fstype", json!("ext4"))
        ),
        None
    );
}

#[test]
fn the_confirmation_shows_the_consequence_verbatim_after_the_sentence_and_binds_to_it() {
    let c = cat();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    let mut with_line = 0;
    for a in c.actions().iter().filter(|a| !a.read_only) {
        let call = example_call(a, false);
        let body = c.confirmation_body(&call, &inputs);
        let sentence = c.render_shown(&call, &latin());
        assert!(
            body.starts_with(&sentence),
            "{}: the body starts with the sentence\n{body}",
            a.name
        );
        if let Some(line) = c.consequence_line(&call) {
            with_line += 1;
            let rest = &body[sentence.len()..];
            assert!(
                rest.starts_with(&format!("\n{line}")),
                "{}: the line follows the sentence\n{body}",
                a.name
            );
        }
    }
    assert!(with_line > 60, "{with_line}");
}

#[test]
fn changing_the_consequence_line_changes_the_stored_text() {
    let tools = repo_file("data/tools.json");
    let structure = repo_file("data/templates/structure.json");
    let mut lang: serde_json::Value =
        serde_json::from_str(&repo_file("data/templates/en.json")).unwrap();
    let before =
        assistant::catalog::Catalog::from_json(&tools, &structure, &lang.to_string()).unwrap();
    lang["actions"]["upgrade_apk"]["consequence"] = json!("A different line.");
    let after =
        assistant::catalog::Catalog::from_json(&tools, &structure, &lang.to_string()).unwrap();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    let call = Call::new("upgrade_apk");
    assert_ne!(
        before.confirmation_body(&call, &inputs),
        after.confirmation_body(&call, &inputs)
    );
}

#[test]
fn dropped_optional_arguments_are_listed_with_what_the_default_does() {
    let c = cat();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    let call = Call::new("cancel_printer_jobs");
    let body = c.confirmation_body(&call, &inputs);
    let effect = c
        .action("cancel_printer_jobs")
        .unwrap()
        .arg("printer")
        .unwrap()
        .default_effect
        .clone()
        .unwrap();
    assert!(!body.contains("[printer]"), "{body}");
    assert!(
        body.contains("of every printer\n") && body.matches(effect.as_str()).count() == 1,
        "{body}"
    );
    assert!(!body.contains("Not set"), "{body}");
    // sent: no such line
    let sent = c.confirmation_body(
        &Call::new("cancel_printer_jobs").with("printer", json!("office")),
        &inputs,
    );
    assert!(!sent.contains(&effect), "{sent}");
    // every changing action: every optional argument not sent is on the screen with its default
    for a in c.actions().iter().filter(|a| !a.read_only) {
        let call = example_call(a, false);
        let body = c.confirmation_body(&call, &inputs);
        for x in a
            .args
            .iter()
            .filter(|x| !x.required && x.derived_from.is_none() && !call.args.contains_key(&x.name))
        {
            // said once, in plain words: by the consequence line of that argument when there is
            // one, never for the members of a group of which the call names one
            let by_consequence = matches!(&a.consequence,
                Some(assistant::catalog::Consequence::ByValue { arg, .. }) if *arg == x.name)
                && c.consequence_line(&call).is_some();
            let eff = x.default_effect.as_ref().unwrap();
            assert_eq!(
                body.matches(eff.as_str()).count(),
                usize::from(x.one_of.is_empty() && !by_consequence),
                "{}: {body}",
                a.name
            );
        }
    }
}

#[test]
fn a_repeated_change_carries_the_repeat_line_and_it_is_part_of_the_text() {
    let c = cat();
    let lists = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    let plain = c.confirmation_body(
        &call,
        &ConfirmInputs {
            opts: latin(),
            lists: &lists,
            repeat: false,
        },
    );
    let again = c.confirmation_body(
        &call,
        &ConfirmInputs {
            opts: latin(),
            lists: &lists,
            repeat: true,
        },
    );
    assert!(!plain.contains("You ran this same change just before"));
    assert!(
        again.contains("You ran this same change just before; run it again?"),
        "{again}"
    );
}

#[test]
fn the_destructive_screen_says_it_cannot_be_undone_and_shows_what_to_type() {
    let c = cat();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    let word = c
        .action("rollback_nix")
        .unwrap()
        .confirm_word
        .clone()
        .unwrap();
    let body = c.confirmation_body(&Call::new("rollback_nix"), &inputs);
    assert!(body.contains("cannot be undone"), "{body}");
    assert!(
        body.contains(&format!("Type \u{2039}{word}\u{203A} to confirm")),
        "{body}"
    );
    assert_eq!(c.expected_typed(&Call::new("rollback_nix")), Some(word));
    // an argument names what is destroyed: its value is what must be typed
    let call = Call::new("remove_apk").with("package", json!("vim"));
    assert_eq!(c.expected_typed(&call), Some("vim".to_string()));
    assert!(c
        .confirmation_body(&call, &inputs)
        .contains("Type \u{2039}vim\u{203A} to confirm"));
    // a dropped optional target falls back to the word
    let call = Call::new("cancel_printer_jobs");
    let w = c
        .action("cancel_printer_jobs")
        .unwrap()
        .confirm_word
        .clone()
        .unwrap();
    assert_eq!(c.expected_typed(&call), Some(w.clone()));
    assert!(c
        .confirmation_body(&call, &inputs)
        .contains(&format!("Type \u{2039}{w}\u{203A} to confirm")));
    // a change that is not destructive has nothing to type
    assert_eq!(
        c.expected_typed(&Call::new("install_apk").with("package", json!("vim"))),
        None
    );
}

#[test]
fn every_destructive_confirmation_screen_shows_what_to_type() {
    let c = cat();
    let lists = StaticLists::default();
    let inputs = ConfirmInputs {
        opts: latin(),
        lists: &lists,
        repeat: false,
    };
    for a in c.actions().iter().filter(|a| a.destructive) {
        for all in [false, true] {
            let call = example_call(a, all);
            let want = c
                .expected_typed(&call)
                .unwrap_or_else(|| panic!("{}: nothing to type", a.name));
            let body = c.confirmation_body(&call, &inputs);
            assert!(
                body.contains(&format!(
                    "Type {} to confirm",
                    fence(&want, NonAscii::Always)
                )),
                "{}: {body}",
                a.name
            );
            assert!(body.contains("cannot be undone"), "{}: {body}", a.name);
        }
    }
}

/// The plan's named test: a free-text value with a Cyrillic а shows escaped on a Latin-language
/// system, and plain on a Cyrillic-language one only when the whole value is Cyrillic.
#[test]
fn a_free_text_value_with_a_cyrillic_letter_shows_escaped_on_a_latin_system() {
    let c = cat();
    let call = Call::new("install_apk").with("package", json!("b\u{430}sh"));
    assert_eq!(
        c.render(&call, &latin()),
        "Install the Alpine package \u{2039}b\\u{430}sh\u{203A}"
    );
    // the free-text argument of an action that has no list: the usual-script rule decides
    let call = Call::new("create_user")
        .with("name", json!("bob"))
        .with("fullname", json!("\u{411}\u{43E}\u{431}"))
        .with("admin", json!(false));
    let cyr = RenderOptions {
        usual_script: Script::Cyrillic,
    };
    assert!(
        c.render(&call, &cyr)
            .contains("\u{2039}\u{411}\u{43E}\u{431}\u{203A}"),
        "{}",
        c.render(&call, &cyr)
    );
    assert!(
        c.render(&call, &latin())
            .contains("\\u{411}\\u{43E}\\u{431}"),
        "{}",
        c.render(&call, &latin())
    );
    let mixed = Call::new("create_user")
        .with("name", json!("bob"))
        .with("fullname", json!("B\u{43E}b"))
        .with("admin", json!(false));
    assert!(
        c.render(&mixed, &cyr).contains("B\\u{43E}b"),
        "{}",
        c.render(&mixed, &cyr)
    );
}

/// Options with unfilled slots: any subset of the arguments, required ones included, parses back
/// to the filled values and the names of the unfilled slots.
#[test]
fn a_sentence_with_unfilled_slots_parses_back_to_the_filled_values_and_the_unfilled_names() {
    let c = cat();
    let mut rng = Rng(7);
    for a in c.actions() {
        for _ in 0..60 {
            let full = random_call(&mut rng, a);
            let mut call = Call::new(&a.name);
            for (k, v) in &full.args {
                if rng.below(2) == 0 {
                    call.args.insert(k.clone(), v.clone());
                }
            }
            let s = c.render(&call, &latin());
            let p = c
                .parse(&s)
                .unwrap_or_else(|e| panic!("{}: {e}\n{s}", a.name));
            assert_eq!(p.args, c.visible(&call).args, "{s}");
            let shown: BTreeSet<String> = p
                .args
                .keys()
                .cloned()
                .chain(p.hidden.iter().cloned())
                .chain(p.unset.iter().cloned())
                .collect();
            assert_eq!(shown, a.shown_slots(&call.args), "{s}");
            for name in &p.unset {
                assert!(!call.args.contains_key(name), "{s}");
            }
        }
    }
}

#[test]
fn the_showing_line_is_the_sentence_after_the_word() {
    let c = cat();
    let call = Call::new("list_disks");
    assert_eq!(
        c.showing_line(&call, &latin()),
        format!("Showing: {}", c.render(&call, &latin()))
    );
}
