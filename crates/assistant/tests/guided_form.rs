//! Step 1 of the interaction contract, "The guided form is always available": module, then
//! action, then one field at a time, from the tool list and the templates alone. A run of the
//! form never reaches ursine; `Outcome::WouldRun` is the call the test counts.

mod support;

use std::collections::BTreeMap;

use assistant::catalog::{Call, Kind};
use assistant::form::{Outcome, Prompt};
use assistant::lists::{ListEntry, StaticLists};
use serde_json::{json, Value};
use support::*;

fn same_variant(cat: &assistant::catalog::Catalog, call: &Call, ran: &Call) {
    let call = &cat.complete(call);
    let mut want = serde_json::Map::new();
    want.insert("action".into(), json!(call.action));
    for (k, v) in &call.args {
        want.insert(k.clone(), v.clone());
    }
    let expected: ursine_api::Action = serde_json::from_value(Value::Object(want))
        .unwrap_or_else(|e| panic!("{}: the test's own call is not an action: {e}", call.action));
    let got = ran
        .to_action()
        .unwrap_or_else(|e| panic!("{}: ursine refuses what the form built: {e}", ran.action));
    assert_eq!(got, expected, "{}", call.action);
}

#[test]
fn the_form_reaches_every_one_of_the_147_actions_with_no_model_and_no_network() {
    let c = cat();
    let mut reached = 0;
    for a in c.actions() {
        for all in [false, true] {
            let call = example_call(a, all);
            let mut form = new_form(&c, lists_for(a, &call));
            let (_, ran) = drive(&c, &mut form, &call);
            same_variant(&c, &call, &c.complete(&ran));
            assert_eq!(ran.action, a.name);
            reached += 1;
        }
    }
    assert_eq!(reached, 294);
}

#[test]
fn the_form_builds_what_the_person_chose_for_random_values_too() {
    let c = cat();
    let mut rng = Rng(42);
    for a in c.actions() {
        for _ in 0..5 {
            let mut call = support::shaped(a, random_call(&mut rng, a));
            // free text with a line break or a comma cannot be typed into a one-line field or a list
            let single_line = |s: &str| {
                !s.contains([
                    '\n', '\r', '\u{0B}', '\u{0C}', '\u{85}', '\u{2028}', '\u{2029}', ',',
                ]) && s.trim() == s
                    && !s.is_empty()
            };
            let typable = call.args.iter().all(|(k, v)| {
                let x = a.arg(k).unwrap();
                match (&x.kind, v) {
                    (Kind::Text, Value::String(s)) => {
                        single_line(s)
                            && !s.chars().any(char::is_control)
                            && !s.eq_ignore_ascii_case("cancel")
                            && !s.eq_ignore_ascii_case("leave it unset")
                            && !s.eq_ignore_ascii_case("guided form")
                    }
                    (Kind::TextList, Value::Array(v)) => v.iter().all(|s| {
                        single_line(s.as_str().unwrap())
                            && !s.as_str().unwrap().chars().any(char::is_control)
                    }),
                    (Kind::Json | Kind::Settings { .. }, _) => false,
                    _ => true,
                }
            });
            if !typable || a.args.iter().any(|x| x.list.is_some()) {
                call = example_call(a, true);
            }
            let mut form = new_form(&c, lists_for(a, &call));
            let (_, ran) = drive(&c, &mut form, &call);
            same_variant(&c, &call, &c.complete(&ran));
        }
    }
}

#[test]
fn nothing_runs_on_selecting_an_action_or_filling_its_last_field() {
    let c = cat();
    for a in c.actions().iter().filter(|a| !a.read_only) {
        let call = example_call(a, true);
        let mut form = new_form(&c, lists_for(a, &call));
        let mut screen = form.start();
        let mut steps = 0;
        // answer until the confirmation screen, never confirming
        while !matches!(screen.prompt, Prompt::Confirm | Prompt::Typed) {
            assert!(
                screen.outcome.is_none(),
                "{}: ran before the confirmation screen: {}",
                a.name,
                screen.text
            );
            let input = answer_for(&c, &screen, &call);
            screen = feed(&mut form, &input, steps);
            steps += 1;
            assert!(steps < 60);
        }
        assert!(screen.outcome.is_none());
        assert_eq!(
            matches!(screen.prompt, Prompt::Typed),
            a.destructive,
            "{}",
            a.name
        );
        assert!(
            screen
                .text
                .contains(&c.render(&c.complete(&call), &Default::default()))
                || a.args.iter().any(|x| x.secret),
            "{}: {}",
            a.name,
            screen.text
        );
    }
}

#[test]
fn a_read_still_ends_at_the_confirming_event_inside_the_form_without_a_second_screen() {
    // "a read runs" in the contract; in the form it ends as WouldRun with no confirmation screen
    let c = cat();
    for a in c.actions().iter().filter(|a| a.read_only) {
        let call = example_call(a, true);
        let mut form = new_form(&c, lists_for(a, &call));
        let (screens, ran) = drive(&c, &mut form, &call);
        assert!(
            screens
                .iter()
                .all(|s| !matches!(s.prompt, Prompt::Confirm | Prompt::Typed)),
            "{}",
            a.name
        );
        assert_eq!(ran.action, a.name);
    }
}

#[test]
fn a_destructive_action_gives_zero_calls_until_its_typed_string_is_given() {
    let c = cat();
    let mut n = 0;
    for a in c.actions().iter().filter(|a| a.destructive) {
        n += 1;
        let call = example_call(a, false);
        let want = c.expected_typed(&call).unwrap();
        let mut form = new_form(&c, lists_for(a, &call));
        let mut screen = form.start();
        let mut calls = 0;
        let mut steps = 0;
        while !matches!(screen.prompt, Prompt::Typed) {
            let input = answer_for(&c, &screen, &call);
            screen = feed(&mut form, &input, steps);
            steps += 1;
            assert!(steps < 60, "{}", a.name);
        }
        // plain words never confirm it
        for msg in ["do it", "yes", "y", "ok", "confirm", "1"] {
            let s = form.answer(msg, 70);
            calls += usize::from(matches!(s.outcome, Some(Outcome::WouldRun(_))));
            // the wrong string voids the screen; the form is back at its start
            assert!(
                matches!(s.prompt, Prompt::Module { .. }),
                "{}: {msg}: {:?}",
                a.name,
                s.prompt
            );
            // reopen at the typed screen
            let mut again = form.start();
            let mut k = 0;
            while !matches!(again.prompt, Prompt::Typed) {
                let input = answer_for(&c, &again, &call);
                again = feed(&mut form, &input, 80 + k);
                k += 1;
            }
        }
        assert_eq!(calls, 0, "{}", a.name);
        let s = form.answer(&want, 99);
        assert!(
            matches!(s.outcome, Some(Outcome::WouldRun(_))),
            "{}: {}",
            a.name,
            s.text
        );
    }
    assert_eq!(n, 51);
}

#[test]
fn cancel_ends_the_request_at_every_kind_of_prompt_and_is_never_a_value() {
    let c = cat();
    // module, action, a free-text field, a number field, a flag, a confirmation screen
    let probes: &[(&str, usize)] = &[
        ("install_apk", 0),
        ("install_apk", 1),
        ("install_apk", 2),
        ("prune_generations_nix", 3),
        ("prune_generations_nix", 4),
        ("set_wifi_enabled", 3),
        ("install_apk", 3),
    ];
    for (name, after) in probes {
        let a = c.action(name).unwrap();
        let call = example_call(a, true);
        let mut form = new_form(&c, lists_for(a, &call));
        let mut screen = form.start();
        for i in 0..*after {
            let input = answer_for(&c, &screen, &call);
            screen = feed(&mut form, &input, i as u64);
        }
        for word in ["cancel", "Cancel", "CANCEL"] {
            let mut f2 = new_form(&c, lists_for(a, &call));
            let mut s = f2.start();
            for i in 0..*after {
                let input = answer_for(&c, &s, &call);
                s = feed(&mut f2, &input, i as u64);
            }
            let end = f2.answer(word, 50);
            assert_eq!(
                end.outcome,
                Some(Outcome::Cancelled),
                "{name} after {after}: {}",
                end.text
            );
        }
    }
}

#[test]
fn cancel_is_not_taken_as_a_value_for_a_free_text_field() {
    let c = cat();
    let a = c.action("install_apk").unwrap();
    let call = example_call(a, true);
    let mut form = new_form(&c, lists_for(a, &call));
    let mut s = form.start();
    s = feed(&mut form, &answer_for(&c, &s, &call), 0);
    s = feed(&mut form, &answer_for(&c, &s, &call), 1);
    assert!(matches!(&s.prompt, Prompt::Field { arg, .. } if arg == "package"));
    let end = form.answer("cancel", 2);
    assert_eq!(end.outcome, Some(Outcome::Cancelled));
}

#[test]
fn a_number_is_decimal_digits_without_leading_zeros_and_a_number_in_words_is_not() {
    let c = cat();
    let a = c.action("prune_generations_nix").unwrap();
    let call = Call::new("prune_generations_nix")
        .with("keep", json!(2))
        .with("dry_run", json!(true));
    let go_to_keep = || {
        let mut form = new_form(&c, StaticLists::default());
        let mut s = form.start();
        for i in 0..2 {
            s = feed(&mut form, &answer_for(&c, &s, &call), i);
        }
        assert!(
            matches!(&s.prompt, Prompt::Field { arg, .. } if arg == "keep"),
            "{:?}",
            s.prompt
        );
        (form, s)
    };
    // a plain digit is taken, 2 and 1 each
    for (answer, want) in [("2", 2), ("1", 1), ("40", 40)] {
        let (mut f, _) = go_to_keep();
        let s = f.answer(answer, 5);
        assert!(
            !matches!(&s.prompt, Prompt::Field { arg, .. } if arg == "keep"),
            "{answer}: {}",
            s.text
        );
        let _ = want;
    }
    // one unsuccessful round: the same question again, once, with one plain line
    for bad in [
        "twenty",
        "sure",
        "007",
        "-1",
        "2.5",
        "1e3",
        "",
        " ",
        "0x10",
        "99999999999999999999",
    ] {
        let (mut f, first) = go_to_keep();
        let s = f.answer(bad, 5);
        assert!(
            matches!(&s.prompt, Prompt::Field { arg, .. } if arg == "keep"),
            "{bad:?}: {:?}",
            s.prompt
        );
        assert!(
            s.text.contains(&first.text),
            "{bad:?}: the question is shown again\n{}",
            s.text
        );
        assert!(
            s.text.contains("not accepted") || s.text.contains("Not accepted"),
            "{bad:?}: {}",
            s.text
        );
        assert!(s.outcome.is_none());
    }
    let _ = a;
}

#[test]
fn two_unsuccessful_rounds_in_a_row_end_the_request_without_asking_a_third_time() {
    let c = cat();
    let call = Call::new("prune_generations_nix")
        .with("keep", json!(2))
        .with("dry_run", json!(true));
    let mut form = new_form(&c, StaticLists::default());
    let mut s = form.start();
    for i in 0..2 {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
    }
    let s1 = form.answer("twenty", 5);
    assert!(matches!(&s1.prompt, Prompt::Field { arg, .. } if arg == "keep"));
    let s2 = form.answer("sure", 6);
    assert_eq!(s2.outcome, Some(Outcome::NotUnderstood), "{}", s2.text);
    assert!(
        !matches!(&s2.prompt, Prompt::Field { arg, .. } if arg == "keep"),
        "keep is not asked a third time"
    );
    assert!(
        s2.text.to_lowercase().contains("nothing was run"),
        "{}",
        s2.text
    );
    // a good answer between the two bad ones starts the count again
    let mut form = new_form(&c, StaticLists::default());
    let mut s = form.start();
    for i in 0..2 {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
    }
    let _ = s;
    let _ = form.answer("twenty", 5);
    let ok = form.answer("2", 6);
    assert!(!matches!(&ok.prompt, Prompt::Field { arg, .. } if arg == "keep"));
}

#[test]
fn a_yes_no_or_fixed_list_field_takes_a_listed_value_by_number_or_word_only() {
    let c = cat();
    let a = c.action("set_wifi_enabled").unwrap();
    let call = Call::new("set_wifi_enabled").with("enabled", json!(true));
    let open = || {
        let mut form = new_form(&c, StaticLists::default());
        let mut s = form.start();
        for i in 0..2 {
            s = feed(&mut form, &answer_for(&c, &s, &call), i);
        }
        let Prompt::Field { options, .. } = &s.prompt else {
            panic!("{:?}", s.prompt)
        };
        assert_eq!(options.len(), 2);
        (form, options.clone())
    };
    let Kind::Choice(cs) = &a.args[0].kind else {
        panic!()
    };
    let on = cs.iter().find(|c| c.value == json!(true)).unwrap();
    for word in [on.label.clone(), on.label.to_uppercase()] {
        let (mut f, _) = open();
        let s = f.answer(&word, 5);
        assert!(matches!(s.prompt, Prompt::Confirm), "{word}: {}", s.text);
        assert!(
            s.text.contains(&format!("\u{2039}{}\u{203A}", on.label)),
            "{}",
            s.text
        );
    }
    let (mut f, opts) = open();
    let i = opts
        .iter()
        .position(|o| o.value == Some(json!(true)))
        .unwrap()
        + 1;
    assert!(matches!(
        f.answer(&i.to_string(), 5).prompt,
        Prompt::Confirm
    ));
    for bad in ["sure", "yes please", "3", "0", "01", "maybe"] {
        let (mut f, _) = open();
        let s = f.answer(bad, 5);
        assert!(
            matches!(s.prompt, Prompt::Field { .. }),
            "{bad:?}: {:?}",
            s.prompt
        );
    }
}

#[test]
fn an_optional_argument_is_left_unset_only_by_those_words_and_the_action_shows_it() {
    let c = cat();
    let call = Call::new("cancel_printer_jobs");
    let mut form = new_form(&c, StaticLists::default());
    let mut s = form.start();
    for i in 0..2 {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
    }
    let Prompt::Field { optional, .. } = &s.prompt else {
        panic!("{:?}", s.prompt)
    };
    assert!(optional);
    assert!(s.text.contains("leave it unset"), "{}", s.text);
    // the digit 1 is not "leave it unset": with no list it is the printer's name, and it is shown
    let one = form.answer("1", 3);
    assert!(matches!(one.prompt, Prompt::Typed), "{}", one.text);
    assert!(
        one.text.contains("\u{2039}1\u{203A}") && !one.text.contains("[printer]"),
        "{}",
        one.text
    );
    // the words leave it out, and the screen says what that does
    let mut form = new_form(&c, StaticLists::default());
    let mut s = form.start();
    for i in 0..2 {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
    }
    let unset = form.answer("Leave it unset", 3);
    assert!(
        !unset.text.contains("[printer]")
            && unset
                .text
                .contains("Cancel the queued print jobs of every printer\n")
            && !unset.text.contains("Not set"),
        "{}",
        unset.text
    );
}

#[test]
fn a_system_list_field_takes_a_listed_name_by_code_point_or_its_number_and_nothing_else() {
    let c = cat();
    let a = c.action("remove_apk").unwrap();
    let list_key = a
        .arg("package")
        .unwrap()
        .list
        .clone()
        .expect("remove_apk lists installed packages");
    let mut m = BTreeMap::new();
    m.insert(
        list_key.clone(),
        vec![
            ListEntry {
                name: "bash".into(),
                value: json!("bash"),
            },
            ListEntry {
                name: "vim".into(),
                value: json!("vim"),
            },
        ],
    );
    let lists = StaticLists(m);
    let call = Call::new("remove_apk").with("package", json!("bash"));
    let open = || {
        let mut form = new_form(&c, lists.clone());
        let mut s = form.start();
        for i in 0..2 {
            s = feed(&mut form, &answer_for(&c, &s, &call), i);
        }
        (form, s)
    };
    let (mut f, s) = open();
    assert!(
        s.text.contains("1. ") && s.text.contains("bash") && s.text.contains("vim"),
        "{}",
        s.text
    );
    let ok = f.answer("bash", 5);
    assert!(matches!(ok.prompt, Prompt::Typed), "{}", ok.text);
    let (mut f, _) = open();
    assert!(matches!(f.answer("2", 5).prompt, Prompt::Typed));
    // a name in another case is a part of a name: the entry that holds it is offered by its
    // number, and nothing is taken
    let (mut f, _) = open();
    let s = f.answer("BASH", 5);
    assert!(matches!(s.prompt, Prompt::Field { .. }), "{}", s.text);
    assert!(
        s.text.contains("1. ‹bash›") && !s.text.contains("vim"),
        "{}",
        s.text
    );
    assert!(matches!(f.answer("1", 6).prompt, Prompt::Typed));
    // not listed, look-alike, number out of range: an unsuccessful round, list shown again
    for bad in ["emacs", "b\u{430}sh", "3", "0", "bash vim"] {
        let (mut f, _) = open();
        let s = f.answer(bad, 5);
        assert!(
            matches!(s.prompt, Prompt::Field { .. }),
            "{bad:?}: {}",
            s.text
        );
        assert!(
            s.text.contains("bash") && s.text.contains("vim"),
            "the list is shown again: {}",
            s.text
        );
        assert!(!s.text.contains(bad) || bad.is_ascii(), "{}", s.text);
    }
    // the look-alike: the real name is offered with its non-ASCII characters escaped
    let mut m = BTreeMap::new();
    m.insert(
        list_key,
        vec![ListEntry {
            name: "b\u{430}sh".into(),
            value: json!("b\u{430}sh"),
        }],
    );
    let mut form = new_form(&c, StaticLists(m));
    let mut s = form.start();
    for i in 0..2 {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
    }
    assert!(
        s.text.contains("b\\u{430}sh"),
        "listed names show their code points: {}",
        s.text
    );
    let s = form.answer("bash", 5);
    assert!(
        matches!(s.prompt, Prompt::Field { .. }),
        "a look-alike never grounds"
    );
}

#[test]
fn two_listed_names_with_one_skeleton_are_chosen_by_number_with_their_code_points() {
    let c = cat();
    let a = c.action("remove_apk").unwrap();
    let key = a.arg("package").unwrap().list.clone().unwrap();
    let mut m = BTreeMap::new();
    m.insert(
        key,
        vec![
            ListEntry {
                name: "bob".into(),
                value: json!("bob"),
            },
            ListEntry {
                name: "b\u{43E}b".into(),
                value: json!("b\u{43E}b"),
            },
        ],
    );
    let call = Call::new("remove_apk").with("package", json!("bob"));
    let mut form = new_form(&c, StaticLists(m));
    let mut s = form.start();
    for i in 0..2 {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
    }
    assert!(s.text.contains("b\\u{43E}b"), "{}", s.text);
    // even the exact name is not taken as text: the state is always a choice by number
    let typed = form.answer("bob", 5);
    assert!(
        matches!(typed.prompt, Prompt::Field { .. }),
        "{}",
        typed.text
    );
    let picked = form.answer("2", 6);
    assert!(matches!(picked.prompt, Prompt::Typed));
    // the typed string of the destructive action is the chosen name, by code point
    let s = form.answer("bob", 7);
    assert!(
        s.outcome.is_none(),
        "the other name's string does not confirm: {}",
        s.text
    );
}

#[test]
fn when_a_list_cannot_be_had_the_typed_name_is_taken_and_the_screen_says_it_was_not_checked() {
    let c = cat();
    let call = Call::new("remove_apk").with("package", json!("bash"));
    let mut form = new_form(&c, StaticLists::default());
    let (screens, _) = drive(&c, &mut form, &call);
    let typed = screens
        .iter()
        .find(|s| matches!(s.prompt, Prompt::Typed))
        .expect("destructive");
    assert!(typed.text.contains("not checked"), "{}", typed.text);
}

#[test]
fn a_secret_is_asked_in_a_hidden_prompt_and_never_shown() {
    let c = cat();
    let secret = "Zx9-hunter2-Qq";
    for (name, arg) in [
        ("connect_wifi", "password"),
        ("set_password", "new_password"),
    ] {
        let a = c.action(name).unwrap();
        let mut call = example_call(a, true);
        call.args.insert(arg.into(), json!(secret));
        let mut form = new_form(&c, lists_for(a, &call));
        let (screens, ran) = drive(&c, &mut form, &call);
        let hidden: Vec<_> = screens
            .iter()
            .filter(|s| matches!(&s.prompt, Prompt::Field { arg: x, hidden: true, .. } if x == arg))
            .collect();
        assert_eq!(hidden.len(), 1, "{name}: exactly one hidden prompt");
        for s in &screens {
            assert!(!s.text.contains("hunter2"), "{name}: {}", s.text);
            if let Some(o) = &s.outcome {
                let shown = format!(
                    "{:?}",
                    c.masked_json(match o {
                        Outcome::WouldRun(c) => c,
                        _ => unreachable!(),
                    })
                );
                assert!(!shown.contains("hunter2"));
            }
        }
        assert_eq!(
            ran.args[arg],
            json!(secret),
            "the value goes to the call, and only there"
        );
    }
}

#[test]
fn the_same_change_twice_in_a_row_gets_the_repeat_line() {
    let c = cat();
    let a = c.action("install_apk").unwrap();
    let call = example_call(a, true);
    let mut form = new_form(&c, lists_for(a, &call));
    let (first, _) = drive(&c, &mut form, &call);
    assert!(!first
        .iter()
        .any(|s| s.text.contains("You ran this same change just before")));
    let (second, _) = drive(&c, &mut form, &call);
    let confirm = second
        .iter()
        .find(|s| matches!(s.prompt, Prompt::Confirm))
        .unwrap();
    assert!(
        confirm
            .text
            .contains("You ran this same change just before; run it again?"),
        "{}",
        confirm.text
    );
    // another change in between: no repeat line
    let other = example_call(c.action("remove_flatpak_orphans").unwrap(), true);
    let _ = drive(&c, &mut form, &other);
    let (third, _) = drive(&c, &mut form, &call);
    assert!(!third
        .iter()
        .any(|s| s.text.contains("You ran this same change just before")));
}

#[test]
fn two_do_its_in_a_row_give_one_call_and_a_do_it_after_another_message_gives_none() {
    let c = cat();
    let a = c.action("install_apk").unwrap();
    let call = example_call(a, true);
    let mut calls = 0;
    let mut form = new_form(&c, lists_for(a, &call));
    let mut s = form.start();
    let mut i = 0;
    while !matches!(s.prompt, Prompt::Confirm) {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
        i += 1;
    }
    for t in 0..2 {
        let r = form.answer("do it", 100 + t);
        calls += usize::from(matches!(r.outcome, Some(Outcome::WouldRun(_))));
    }
    assert_eq!(calls, 1);
    // another message in between voids the record
    let mut form = new_form(&c, lists_for(a, &call));
    let mut s = form.start();
    let mut i = 0;
    while !matches!(s.prompt, Prompt::Confirm) {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
        i += 1;
    }
    let other = form.answer("something else", 200);
    assert!(other.outcome.is_none());
    let late = form.answer("do it", 201);
    assert!(late.outcome.is_none(), "{}", late.text);
    // after 120 seconds
    let mut form = new_form(&c, lists_for(a, &call));
    let mut s = form.start();
    let mut i = 0;
    while !matches!(s.prompt, Prompt::Confirm) {
        s = feed(&mut form, &answer_for(&c, &s, &call), i);
        i += 1;
    }
    let opened = i;
    assert!(form.answer("do it", opened + 120).outcome.is_none());
}

#[test]
fn not_this_and_rephrase_in_the_form_run_nothing() {
    let c = cat();
    let a = c.action("install_apk").unwrap();
    let call = example_call(a, true);
    for word in ["not this", "rephrase"] {
        let mut form = new_form(&c, lists_for(a, &call));
        let mut s = form.start();
        let mut i = 0;
        while !matches!(s.prompt, Prompt::Confirm) {
            s = feed(&mut form, &answer_for(&c, &s, &call), i);
            i += 1;
        }
        let r = form.answer(word, 50);
        assert!(!matches!(r.outcome, Some(Outcome::WouldRun(_))), "{word}");
        let after = form.answer("do it", 51);
        assert!(
            !matches!(after.outcome, Some(Outcome::WouldRun(_))),
            "a do it after {word}"
        );
    }
}

#[test]
fn the_module_and_action_menus_come_from_the_tool_list() {
    let c = cat();
    let mut form = new_form(&c, StaticLists::default());
    let s = form.start();
    let Prompt::Module { names } = &s.prompt else {
        panic!()
    };
    assert_eq!(names, c.modules());
    assert_eq!(names.len(), 21);
    for (i, m) in names.iter().enumerate() {
        assert!(s.text.contains(&format!("{}. ", i + 1)), "{}", s.text);
        let label = c.module_labels.get(m).unwrap();
        assert!(s.text.contains(label.as_str()), "{label} not in {}", s.text);
    }
    let s = form.answer("firewall", 1);
    let Prompt::Action { names, .. } = &s.prompt else {
        panic!("{}", s.text)
    };
    let want: Vec<&str> = c
        .actions()
        .iter()
        .filter(|a| a.module == "firewall")
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names.iter().map(String::as_str).collect::<Vec<_>>(), want);
    // each action is shown as its sentence with every slot in plain words
    for n in names {
        let sentence = c.render_shown(&Call::new(n), &Default::default());
        assert!(
            s.text.contains(&sentence),
            "{n}: {sentence} not in {}",
            s.text
        );
    }
}
