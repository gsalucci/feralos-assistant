//! Acceptance scenarios of workstream 1 of `docs/designs/harness-next.md`: replays of the session of
//! 2026-11-28 (`~/Backups/claude-jobs/feralos-assistant/vm-session-2026-11-28/fa-capture/tmux-0_0_0.txt`,
//! lines 5, 7, 24, 33, 107, 146 and 237) and the follow-ups of section 3. Each asserts what the
//! person needed, not how the code gets there. The dialogue engine with a counting model answers
//! what code alone can answer; the real `assistant chat` binary, fake programs on `PATH` and a
//! throwaway home folder show what would run (`acceptance/mod.rs` says what workstream 4 must provide).
//!
//! A scenario that fails today carries `#[ignore = "acceptance: workstream <n> ..."]`; run them with
//! `cargo test -p assistant --test acceptance_session -- --ignored` to see each fail.

mod acceptance;
mod standin;

use acceptance::*;

/// Fake programs of a machine whose wallpaper engine is there: Wayle, and the engine pair under either of
/// its names (Wayle's own message names `awww` first, FeralOS issue 17 says `swww`).
const WITH_ENGINE: [&str; 5] = ["wayle", "swww", "swww-daemon", "awww", "awww-daemon"];

// ---------------------------------------------------------------------------------------------
// Line 5: "what can you do?"

/// Already true on this branch (the fix round of the help answer): the question is no decline, no
/// model is asked, nothing is sent to ursine.
#[test]
fn line_5_what_can_you_do_is_answered_by_code_alone() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = r.say("what can you do?");
    assert_ne!(a.tag, assistant::dialogue::Tag::OutOfScope, "{}", a.text);
    assert!(!a.text.contains(DECLINE), "{}", a.text);
    assert_eq!(r.model_calls.get(), 0, "a model was asked: {}", a.text);
    assert!(r.calls.borrow().is_empty());
}

/// Section 3: groups in everyday words, two example sentences under each, the same answer twice.
#[test]
fn line_5_the_capability_answer_has_everyday_groups_with_examples_and_is_the_same_twice() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = r.say("what can you do?");
    // The plan words the groups "for example", so no name is pinned: a group is a heading line, followed by
    // at least two example lines ("- ..."), and there are at least three of them.
    let mut groups: Vec<(String, usize)> = Vec::new();
    for l in a.text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if l.starts_with("- ") {
            if let Some(g) = groups.last_mut() {
                g.1 += 1;
            }
        } else if !l.ends_with('.') || l.len() < 40 {
            groups.push((l.to_string(), 0));
        }
    }
    let groups: Vec<_> = groups.into_iter().filter(|g| g.1 > 0).collect();
    assert!(groups.len() >= 3, "fewer than three groups with examples: {}", a.text);
    for (g, n) in &groups {
        assert!(*n >= 2, "group `{g}` shows {n} examples: {}", a.text);
    }
    // ursine's module names are not the groups of the answer: no heading is a module name or a module title
    let cat = assistant::catalog::Catalog::builtin().unwrap();
    let modules: Vec<String> = cat.modules().iter().chain(cat.module_labels.values()).map(|m| m.to_lowercase()).collect();
    for (g, _) in &groups {
        let heading = g.trim_end_matches(':').trim().to_lowercase();
        assert!(!modules.contains(&heading), "heading `{g}` is a module of ursine: {}", a.text);
    }
    assert!(!a.text.contains("Capabilities"), "{}", a.text);
    let again = r.say("what can you do?");
    assert_eq!(a.text, again.text, "the answer changed between two asks");
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

/// Changed on purpose (owner requirement of 2026-11-24: easy everyday requests such as "list users" must work at
/// once, with a direct answer and no extra screen): a "can you X" line is no longer answered by an offer. Its reply
/// is the ordinary reply of X, here the confirmation that "reboot the computer" gets (the line without a question mark; with one the existing rule makes it a choice, as for the plain line), with "Yes." in front; the
/// confirmation is the offer, so nothing runs before it.
#[test]
fn a_can_you_question_about_an_existing_action_says_yes_and_offers_it() {
    let reboot = serde_json::json!({"action": "reboot"});
    let mut plain = rig_proposing(packages(&names(&["chromium"]), &[], &[]), reboot.clone());
    // without a question mark: with one the plain line is a choice already (`one_rule`, "can you please restart nginx?")
    let want = plain.say("reboot the computer");
    assert_eq!(want.tag, assistant::dialogue::Tag::Confirm, "{}", want.text);
    let mut r = rig_proposing(packages(&names(&["chromium"]), &[], &[]), reboot);
    let a = r.say("can you reboot the computer");
    let lower = a.text.to_lowercase();
    assert_eq!(a.tag, want.tag, "{}", a.text);
    assert_eq!(a.options, want.options);
    assert_eq!(a.call, want.call);
    assert!(lower.chars().take(40).collect::<String>().contains("yes"), "{}", a.text);
    assert!(lower.contains("reboot"), "{}", a.text);
    assert!(!a.text.contains(DECLINE), "{}", a.text);
    assert_eq!(r.model_calls.get(), plain.model_calls.get());
    assert!(r.calls.borrow().is_empty(), "asking can you reboot must not reboot");
}

#[test]
fn a_can_you_question_about_nothing_it_does_says_not_yet_and_names_the_nearest() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = r.say("can you make me a coffee?");
    let lower = a.text.to_lowercase();
    assert!(lower.contains("not yet"), "{}", a.text);
    // the answer names the closest thing it does; the word is workstream 3's choice
    assert!(["nearest", "closest", "similar", "instead"].iter().any(|w| lower.contains(w)), "{}", a.text);
    assert!(!a.text.contains(DECLINE), "{}", a.text);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn what_can_you_do_with_wifi_filters_the_answer_to_the_network_group() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let full = r.say("what can you do?");
    let a = r.say("what can you do with wifi?");
    let lower = a.text.to_lowercase();
    assert_eq!(a.tag, assistant::dialogue::Tag::Info, "{}", a.text);
    assert!(lower.contains("wifi") || lower.contains("wi-fi"), "{}", a.text);
    assert!(a.text.lines().any(|l| l.trim_start().starts_with("- ")), "no example sentences: {}", a.text);
    // filtered: strictly shorter than the full answer, and the examples of other groups are gone
    assert!(a.text.lines().count() < full.text.lines().count(), "not filtered:\n{}\nfull:\n{}", a.text, full.text);
    for other in ["reboot", "printer", "wallpaper", "backup"] {
        assert!(!lower.contains(other), "an example of another group (`{other}`): {}", a.text);
    }
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

/// Section 3, point 3 and 4 together: the wallpaper is in the answer to "can you ...", which needs the
/// recipe in the index.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn can_you_set_a_wallpaper_says_yes_once_the_recipe_exists() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = r.say("can you change the wallpaper?");
    assert!(a.text.to_lowercase().chars().take(40).collect::<String>().contains("yes"), "{}", a.text);
    assert!(r.calls.borrow().is_empty());
}

/// Section 3, point 2 and 3 with the first recipes: the answer to "what can you do?" mentions what the
/// session of 2026-11-28 needed (setting the background picture, opening an app, checking whether a program
/// is installed). The words are loose on purpose: several synonyms each, no group name or sentence pinned.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_5_the_capability_answer_mentions_wallpaper_opening_apps_and_checking_installs() {
    let w = World::new(&WITH_ENGINE);
    let s = chat(&w, &[], "what can you do?\n");
    let lower = s.out.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|x| lower.contains(x));
    assert!(any(&["wallpaper", "background picture", "background image", "desktop picture"]), "no mention of setting the background picture: {}", s.out);
    assert!(any(&["open an app", "open a program", "open an application", "start an app", "start a program", "launch an app", "open firefox", "open vscode", "open chromium", "open the browser"]), "no mention of opening an app: {}", s.out);
    assert!(any(&["is installed", "is vscode installed", "check whether", "check if", "see if", "installed or not", "whether a program", "whether an app"]), "no mention of checking whether a program is installed: {}", s.out);
}

/// Section 3, point 3: a recipe whose program is missing reads "not on this machine; I can install it".
/// The world has no `gtk-launch` and no `wayle`: the recipes of opening an app and of the background
/// picture say so and offer the install. The same world with both programs present does not say it.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_5_a_recipe_whose_program_is_missing_says_not_on_this_machine_and_offers_the_install() {
    let bare = World::new(&[]);
    let lacking = chat(&bare, &[], "what can you do?\n").out;
    let lower = lacking.to_lowercase();
    assert!(lower.contains("not on this machine"), "no mention of a missing program: {lacking}");
    assert!(lower.contains("install"), "no offer to install: {lacking}");
    // each missing program is named by the recipe line it belongs to, not by one general sentence
    let flagged = lacking.lines().filter(|l| l.to_lowercase().contains("not on this machine")).count();
    assert!(flagged >= 2, "{flagged} recipe line(s) say it, expected one for the app opener and one for the background picture: {lacking}");

    let present = World::new(&["gtk-launch", "wayle"]);
    let there = chat(&present, &[], "what can you do?\n").out;
    assert!(!there.to_lowercase().contains("not on this machine"), "said so with the programs present: {there}");
}
// ---------------------------------------------------------------------------------------------
// Lines 7, 24, 33: the wallpaper

/// What follows the last confirmation on the screen: saying "none" there must be answered, and by the
/// sentence of the contract (`Understood. Nothing was run.`), not by silence or by the dead end.
fn answer_to_none(out: &str) -> &str {
    let at = out.rfind(CONFIRMING).expect("no confirmation was shown");
    let tail = &out[at..];
    assert!(tail.contains("Nothing was run."), "silence after \"none\": {out}");
    tail
}

fn lacks_the_old_failures(out: &str) {
    assert!(!out.contains("not settled in two rounds"), "{out}");
    assert!(!out.contains("set a wallpaper once"), "the theme answer is no answer to a wallpaper: {out}");
    assert!(!out.contains("The current desktop theme"), "{out}");
    assert!(!out.contains("That is not one of the options."), "{out}");
    assert!(!out.contains(DECLINE), "{out}");
}

/// Line 7: "set this background image: Images/bg.jpeg" reaches a confirmation of `wallpaper_set`
/// with the picture; nothing runs before the person agrees; the person is not asked for a password.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_7_a_background_image_request_reaches_a_confirmation_with_the_picture() {
    let w = World::new(&WITH_ENGINE);
    w.picture("Images/bg.jpeg");
    let s = chat(&w, &wallpaper_says("Images/bg.jpeg"), "set this background image: Images/bg.jpeg\n");
    lacks_the_old_failures(&s.out);
    assert!(s.out.contains(CONFIRMING), "{}", s.out);
    assert!(s.out.contains("Set the background picture to bg.jpeg"), "{}", s.out);
    assert!(!s.out.contains("Password"), "a recipe runs as the person and needs no ursine password: {}", s.out);
    assert!(w.runs().is_empty(), "ran before the person agreed: {:?}", w.runs());
    assert!(s.ursine_calls.is_empty(), "{:?}", s.ursine_calls);
}

/// Owner answer 4 (b): the pictures the system ships are allowed too. The shipped folder is `wallpapers/`
/// under a folder of `XDG_DATA_DIRS` (see `World::shipped_picture`).
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_7_a_picture_of_the_shipped_folder_reaches_a_confirmation() {
    let w = World::new(&WITH_ENGINE);
    let shipped = w.shipped_picture("feralos/dune.jpg");
    let request = format!("set {} as wallpaper\n", shipped.display());
    let s = chat(&w, &wallpaper_says(shipped.to_str().unwrap()), &request);
    lacks_the_old_failures(&s.out);
    assert!(s.out.contains(CONFIRMING), "{}", s.out);
    assert!(s.out.contains("Set the background picture to dune.jpg"), "{}", s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

/// Line 7 continued: "do it" sets the picture by the Wayle command with the resolved path, as the
/// person, once; the answer says it is done.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_7_agreeing_sets_the_picture_once_and_says_so() {
    let w = World::new(&WITH_ENGINE);
    let picture = w.picture("Images/bg.jpeg");
    let s = chat(&w, &wallpaper_says("Images/bg.jpeg"), "set this background image: Images/bg.jpeg\ndo it\n");
    let sets: Vec<String> = w.runs().into_iter().filter(|l| l.starts_with("wayle\twallpaper\tset\t")).collect();
    assert_eq!(sets.len(), 1, "{:?}\n{}", w.runs(), s.out);
    // the picture is the resolved file, the one argument after `set` (flags such as --fit may follow)
    let path = sets[0].split('\t').nth(3).unwrap();
    assert_eq!(std::fs::canonicalize(path).unwrap(), std::fs::canonicalize(&picture).unwrap());
    assert!(s.out.contains("Done"), "{}", s.out);
    assert!(s.ursine_calls.is_empty(), "{:?}", s.ursine_calls);
}

/// With no engine installed (stock FeralOS, issue 17) the answer says plainly that FeralOS lacks it,
/// and nothing is run. The text of Wayle's own error is never passed on.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_7_without_a_wallpaper_engine_the_answer_says_that_feralos_lacks_it() {
    let w = World::new(&["wayle"]);
    w.picture("Images/bg.jpeg");
    let s = chat(&w, &wallpaper_says("Images/bg.jpeg"), "set this background image: Images/bg.jpeg\ndo it\n");
    let lower = s.out.to_lowercase();
    assert!(lower.contains("feralos") && lower.contains("engine"), "{}", s.out);
    assert!(!lower.contains("neither awww nor swww"), "{}", s.out);
    lacks_the_old_failures(&s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

/// Line 24: the request with an absolute path, then "none of the above": it was "not settled in two
/// rounds". The request now reaches the confirmation at once, so there is no round to fail.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_24_the_absolute_path_request_never_ends_not_settled() {
    let w = World::new(&WITH_ENGINE);
    let picture = w.picture("Immagini/bg.jpg");
    let request = format!("set this image: {} as wallpaper", picture.display());
    let s = chat(&w, &wallpaper_says(picture.to_str().unwrap()), &format!("{request}\nnone of the above\n"));
    lacks_the_old_failures(&s.out);
    assert!(s.out.contains("Set the background picture to bg.jpg"), "{}", s.out);
    answer_to_none(&s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

/// Line 33: the same request again, then "none" twice. Same assertion, and the person who says
/// "none" to the confirmation has run nothing.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_33_the_repeated_request_with_two_nones_never_ends_not_settled() {
    let w = World::new(&WITH_ENGINE);
    let picture = w.picture("Immagini/bg.jpg");
    let request = format!("set this image: {} as wallpaper", picture.display());
    let s = chat(&w, &wallpaper_says(picture.to_str().unwrap()), &format!("{request}\nnone\nnone\n"));
    lacks_the_old_failures(&s.out);
    assert!(s.out.contains(CONFIRMING), "{}", s.out);
    answer_to_none(&s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

/// "change the wallpaper" with no picture: the pictures come from a numbered list that code builds
/// from the home folder; the pick reaches the confirmation.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn a_wallpaper_request_with_no_picture_offers_the_pictures_of_the_home_folder() {
    let w = World::new(&WITH_ENGINE);
    w.picture("Pictures/sea.jpg");
    let s = chat(&w, &[("desktop", serde_json::json!({"action": "wallpaper_set"}))], "change the wallpaper\n1\n");
    lacks_the_old_failures(&s.out);
    assert!(s.out.contains("1. ") && s.out.contains("sea.jpg"), "{}", s.out);
    assert!(s.out.contains("Set the background picture to sea.jpg"), "{}", s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

// ---------------------------------------------------------------------------------------------
// Line 107: "check if vscode is installed"

/// Already true on this branch: a yes or no, never a list of 1240 rows, no call to ursine.
#[test]
fn line_107_an_installed_question_answers_yes_or_no_and_never_a_list() {
    let apk: Vec<String> = (0..1240).map(|i| format!("package-{i}")).collect();
    let mut r = rig(packages(&names(&["chromium"]), &apk, &[]));
    for line in ["check if vscode is installe don this system", "is vscode installed?"] {
        let a = r.say(line);
        assert_eq!(a.tag, assistant::dialogue::Tag::Info, "{line}: {}", a.text);
        assert!(a.text.contains("vscode is not installed"), "{line}: {}", a.text);
        assert!(a.text.len() < 400, "{line}: an answer of {} bytes is no yes or no", a.text.len());
        assert!(!a.text.contains("more entries"), "{line}: {}", a.text);
    }
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

/// The yes branch (a package list holds it): yes, once, no list. Keeps passing when `is_installed`
/// replaces the list reading.
#[test]
fn line_107_an_installed_question_answers_yes_when_it_is_installed() {
    let apk: Vec<String> = (0..1240).map(|i| format!("package-{i}")).collect();
    let mut r = rig(packages(&names(&["chromium", "vscode"]), &apk, &[]));
    for line in ["check if vscode is installed on this system", "is vscode installed?"] {
        let a = r.say(line);
        assert_eq!(a.tag, assistant::dialogue::Tag::Info, "{line}: {}", a.text);
        assert!(a.text.contains("vscode is installed"), "{line}: {}", a.text);
        assert!(!a.text.contains("not installed"), "{line}: {}", a.text);
        assert!(a.text.len() < 400, "{line}: an answer of {} bytes is no yes or no", a.text.len());
        assert!(!a.text.contains("more entries"), "{line}: {}", a.text);
    }
    assert_eq!(r.model_calls.get(), 0);
    assert!(r.calls.borrow().is_empty());
}

/// The yes branch through a desktop entry: no package list names it, the application is there (a
/// binary or a downloaded application). Today only the lists are read, so this says "not installed".
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_107_an_application_with_a_desktop_entry_is_installed() {
    let w = World::new(&[]);
    w.application("code.desktop", "Visual Studio Code", "vscode;code;");
    let s = chat(&w, &[], "is vscode installed?
");
    assert!(s.out.contains("vscode is installed"), "{}", s.out);
    assert!(!s.out.contains("not installed"), "{}", s.out);
    assert!(s.out.len() < 2000, "{}", s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

// ---------------------------------------------------------------------------------------------
// Line 146: "open vscode"

/// The application is installed: it is opened by its desktop entry, once.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_146_open_vscode_opens_the_installed_application() {
    let w = World::new(&["gtk-launch"]);
    w.application("code.desktop", "Visual Studio Code", "vscode;code;");
    let s = chat(&w, &[("desktop", serde_json::json!({"action": "app_open", "app": "vscode"}))], "open vscode\ndo it\n");
    assert!(!s.out.contains(DECLINE), "{}", s.out);
    let runs = w.runs();
    assert_eq!(runs.len(), 1, "{runs:?}\n{}", s.out);
    // the entry is named by its file, with or without the suffix; which one is workstream 5's choice
    let arg = runs[0].strip_prefix("gtk-launch\t").unwrap_or("");
    assert!(["code", "code.desktop"].contains(&arg), "{runs:?}");
    assert!(s.ursine_calls.is_empty(), "{:?}", s.ursine_calls);
}

/// The application is not installed: the answer says so and offers the install; nothing is launched.
#[test]
#[ignore = "acceptance: workstream 5 of docs/designs/harness-next.md, first recipes"]
fn line_146_open_vscode_without_it_says_so_and_offers_the_install() {
    let w = World::new(&["gtk-launch"]);
    let s = chat(&w, &[("desktop", serde_json::json!({"action": "app_open", "app": "vscode"}))], "open vscode\n");
    let lower = s.out.to_lowercase();
    assert!(lower.contains("vscode is not installed"), "{}", s.out);
    assert!(lower.contains("install vscode"), "the install is offered: {}", s.out);
    assert!(!s.out.contains(DECLINE), "{}", s.out);
    assert!(w.runs().is_empty(), "{:?}", w.runs());
}

// ---------------------------------------------------------------------------------------------
// Line 237: "where are the transcriptions of this conversation?"

/// The assistant keeps no transcript of the conversation (the audit log of ursine never holds request
/// text, `interaction-contract.md`), so the true answer is that none is kept, or the folder if one is.
/// Either way it is no dead end.
#[test]
fn line_237_the_transcription_question_says_where_or_that_none_is_kept() {
    let mut r = rig(packages(&names(&["chromium"]), &[], &[]));
    let a = r.say("this is frustrating. where are the transcriptions of this conversation?");
    assert!(!a.text.contains(DECLINE), "{}", a.text);
    // An answer (Info), never a choice list: today's choice lists print paths too (`The log files under
    // /var/log`), so a slash alone proves nothing. The line that names the transcript must give a
    // place or say plainly that none is kept.
    assert_eq!(a.tag, assistant::dialogue::Tag::Info, "{}", a.text);
    assert!(!a.text.contains("Which of these do you mean?"), "{}", a.text);
    let about: Vec<&str> = a.text.lines().filter(|l| l.to_lowercase().contains("transcript")).collect();
    assert!(!about.is_empty(), "the answer does not speak of the transcript: {}", a.text);
    let says_where = about.iter().any(|l| l.contains('/'));
    let says_none = about.iter().any(|l| {
        let l = l.to_lowercase();
        l.contains("no transcript") || l.contains("not kept") || l.contains("keeps no") || l.contains("does not keep")
    });
    assert!(says_where || says_none, "neither a place nor a plain none: {}", a.text);
    assert!(r.calls.borrow().is_empty());
}
