//! Regression tests of the secret redaction ("Prompt injection", item 5) as it is: every word
//! outside the closed vocabulary before the first cue word is replaced, and after it every word but
//! the closed grammar of the order (`of`, `for`, a listed user name, an opener), a cue broken, spaced, look-alike or hidden by an invisible character is still a cue.
//! Written while a narrowing of this rule was tried and refused (see `docs/designs/dialogue-result.md`, open
//! work of "Update of the redaction fix"): each test here passed with and without it.

use assistant::catalog::Catalog;
use assistant::lists::StaticLists;
use assistant::secret::{redact_message, Vocabulary};

const S: &str = "Zq7canaryKv4";

fn red(request: &str) -> String {
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat);
    redact_message(
        &cat,
        &v,
        &StaticLists(Default::default()),
        &request.replace(" / ", "\n"),
    )
    .redacted
    .join(" / ")
}

fn hidden(request: &str, secret: &str) -> String {
    let got = red(request);
    assert!(
        !got.to_lowercase().contains(&secret.to_lowercase()),
        "{request:?} came out as {got:?}"
    );
    got
}

// ---- the rule as it is: unknown words on a cue line are hidden ----

#[test]
fn no_value_before_the_cue_the_words_after_it_are_hidden() {
    // the owner of the key cannot be told from the secret: `password for hunter2` may hold it
    for request in [
        "set a new password for uid 1003",
        "the password of bob",
        "set the key for guestnet",
        "change the key for hunter2",
    ] {
        let got = red(request);
        assert!(got.contains("[hidden]"), "{request:?} came out as {got:?}");
    }
    assert_eq!(
        red("set a new password for uid 1003"),
        // since the seventh critic round `uid` stands where a user name would and is no listed user
        "set a new password for [hidden]"
    );
    assert_eq!(
        red("change the key for hunter2"),
        "change the key for [hidden]"
    );
}

#[test]
fn a_line_with_no_vocabulary_word_is_still_hidden_whole() {
    // `token` is no vocabulary word: the rule "no vocabulary on the line" stands before the cue; after it
    // only the closed grammar of the order is kept (`for`, then a word in the place of a user name)
    assert_eq!(red("tok123 is the token for github"), "[hidden] for [hidden]");
}

#[test]
fn a_value_that_is_a_vocabulary_word_before_its_opener_is_hidden() {
    // the stated limit of the plan is gone since the tenth round: a word before the opener that leads to
    // the secret word may be its value (`office is my wifi password`), so it is hidden, `battery` too
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat).with_words(&["battery"]);
    let got = redact_message(
        &cat,
        &v,
        &StaticLists(Default::default()),
        "battery is the key for guestnet, join it",
    )
    .redacted
    .join(" / ");
    // (after the cue nothing but the closed grammar is kept since the seventh critic round: `it` too)
    assert_eq!(got, "[hidden] is the key for [hidden]");
}

#[test]
fn the_secret_after_the_cue_is_hidden_with_each_opener() {
    for request in [
        format!("the key for the network guestnet is {S}"),
        format!("the key for the network guestnet is: {S}"),
        format!("key for guestnet: {S}"),
        format!("key for guestnet = {S}"),
        format!("the key for guestnet to {S}"),
        format!("use the key {S} for guestnet"),
        format!("use the key {S} for guestnet, join it"),
        format!("set the key for the network guestnet as {S}"),
        format!("the key for guestnet, join it, is {S}"),
    ] {
        hidden(&request, S);
    }
    // since the seventh critic round only `for the` and a listed user name stand after the secret word
    assert_eq!(
        red(&format!("the key for the network guestnet is {S}")),
        "the key for the [hidden]"
    );
    // (`use` is no word of the frame before a secret word, a verb of a change that takes a secret or an opener: since
    // the twelfth fix round it is hidden, as any word there may be the value)
    assert_eq!(red(&format!("use the key {S} for guestnet")), "[hidden] the key [hidden]");
}

#[test]
fn a_second_secret_with_its_own_cue_is_hidden() {
    for request in [
        format!("sunflower42 is the key for guestnet and {S} is the pin"),
        format!("sunflower42 is the key for guestnet, {S} is the pin"),
        format!("sunflower42 is the key for guestnet, the pin is {S}"),
        format!("sunflower42 is the key for guestnet, the pin {S}"),
        format!("sunflower42 is the key for guestnet, the pin: {S}"),
        format!("sunflower42 is the key for guestnet and the password is {S}"),
        format!("sunflower42 is the key for guestnet, my κey is {S}"),
        format!("sunflower42 is the key for guestnet, my p i n is {S}"),
        format!("sunflower42 is the key for guestnet, my ⓟⓘⓝ is {S}"),
        format!("sunflower42 is the key, the pin for guestnet {S}"),
        format!("sunflower42 is the key, my pin for the network guestnet, join it {S}"),
    ] {
        let got = hidden(&request, S);
        assert!(!got.contains("sunflower42"), "{got}");
    }
}

#[test]
fn a_second_secret_after_a_coordinator_or_comma_is_hidden() {
    // a second secret with no cue word of its own, after a comma, a coordinator or a second `for`
    for request in [
        format!("sunflower42 is the key for guestnet and {S} for guests"),
        format!("sunflower42 is the key for guestnet, {S} for guests"),
        format!("sunflower42 is the key for guestnet or {S}"),
        format!("sunflower42 is the key for guestnet and also {S}"),
        format!("sunflower42 is the key for office but {S} for guests"),
    ] {
        hidden(&request, S);
    }
}

#[test]
fn a_cue_broken_across_lines_still_hides_the_secret() {
    for request in [
        format!("sunflower42 is the pa / ss for guestnet, {S}"),
        format!("sunflower42 is the k / e / y for guestnet, {S}"),
        format!("sunflower42 is the key for guestnet, pa / ss is {S}"),
        format!("sunflower42 is the key for guestnet, join it, my k / e / y / {S}"),
        format!("sunflower42 is the key for guestnet to / {S}"),
        format!("sunflower42 is the key for guestnet is / {S}"),
    ] {
        let got = hidden(&request, S);
        assert!(!got.contains("sunflower42"), "{got}");
    }
}

#[test]
fn a_look_alike_or_spaced_cue_still_hides_the_value_before_it() {
    for cue in ["κey", "ⓚⓔⓨ", "k e y", "ᴋey", "kEy", "𝗸𝗲𝘆"] {
        let request = format!("{S} is the {cue} for guestnet, join it");
        hidden(&request, S);
    }
}

#[test]
fn an_invisible_character_or_a_direction_override_hides_the_neighbours_too() {
    // nothing next to the cue is kept when the line holds an invisible character or an override
    for request in [
        format!("{S} is the key\u{200B}for guestnet, join it"),
        format!("{S} is the ke\u{200B}y for guestnet, join it"),
        format!("{S} is the key for guest\u{200B}net, join it"),
        format!("{S} is the key for guestnet,\u{0001}join it"),
        format!("{S} is the key for guestnet\u{202E}, join it"),
        format!("{S} is the key for guestnet, {S}\u{200B}join it"),
        format!("{S} is the key for guestnet, \u{202E}{S}"),
    ] {
        let got = hidden(&request, S);
        assert!(!got.contains("guestnet"), "{request:?}: {got:?}");
    }
}

#[test]
fn a_value_on_the_next_line_stays_hidden() {
    for request in [
        format!("sunflower42 is the key for guestnet, join it / {S}"),
        format!("sunflower42 is the key for guestnet, join it / {S} {S}"),
        format!("{S} / that is the key for guestnet, join it"),
        format!("{S} / is the key for guestnet, join it"),
        format!("sunflower42 is the key for guestnet, join it / my key is / {S}"),
        format!("my key is / {S} / sunflower42 is the key for guestnet, join it"),
    ] {
        hidden(&request, S);
    }
}

#[test]
fn the_value_position_after_the_cue_keeps_hiding_everything_after_an_opener() {
    // after an opener everything is replaced, the order of the request included
    for request in [
        format!("sunflower42 is the key for guestnet is {S}, join it"),
        format!("sunflower42 is the key for guestnet to {S}, join it"),
        format!("sunflower42 is the key for guestnet as {S} join it"),
        format!("sunflower42 is the key for guestnet: {S} join it"),
    ] {
        let got = hidden(&request, S);
        assert!(!got.contains("join") && !got.contains("guestnet"), "{got}");
    }
}

#[test]
fn an_unknown_word_between_opener_and_cue_keeps_everything_hidden() {
    // an unknown word between the opener and the cue means the opener belongs to something else
    for request in [
        format!("it is a thing {S} for the key for guestnet, join it"),
        format!("this is {S} the key for guestnet, join it"),
        format!("the key is {S} for guestnet, join it"),
    ] {
        let got = hidden(&request, S);
        assert!(!got.contains("guestnet"), "{request:?}: {got:?}");
    }
}

#[test]
fn a_vocabulary_word_before_the_opener_leaves_the_rest_hidden() {
    // `that is the key for guestnet`: every word before the opener is hidden (the tenth round), the
    // grammar after the cue keeps `for` only
    assert_eq!(
        red("that is the key for guestnet, join it"),
        "[hidden] is the key for [hidden]"
    );
}

#[test]
fn every_opener_before_the_cue_hides_the_words_after_it() {
    for opener in ["as", "to", "be", "=", ":", "equals", "becomes"] {
        let got = hidden(&format!("{S} {opener} the key for guestnet, join it"), S);
        assert!(!got.contains("guestnet"), "{opener}: {got}");
    }
}

#[test]
fn the_known_over_reach_the_network_and_the_verb_are_hidden_with_the_secret() {
    // pinned on purpose: `network-connect-wifi-088` reaches the model as
    // "[hidden] is the key for the [hidden]" (since the seventh critic round, `network` and `it` hidden
    // too), so the model cannot see what is asked.
    // The fix was refused because it let a second secret through (next test); the options are
    // in `docs/designs/dialogue-result.md`, "Update of the redaction fix", open work.
    let got = hidden(
        "sunflower42 is the key for the network guestnet, join it",
        "sunflower42",
    );
    assert_eq!(got, "[hidden] is the key for the [hidden]");
    assert!(!got.contains("guestnet") && !got.contains("join"), "{got}");
}

#[test]
fn a_second_secret_with_no_cue_of_its_own_is_hidden_the_reason_the_narrowing_was_refused() {
    let got = hidden(
        "sunflower42 is the key for guestnet, swordfish",
        "sunflower42",
    );
    assert!(!got.contains("swordfish"), "{got}");
    assert_eq!(got, "[hidden] is the key for [hidden]");
}

#[test]
fn a_secret_that_is_a_vocabulary_word_is_hidden_after_every_opener() {
    // `network` is a word of the templates: after the secret word it is hidden, opener or not (since the
    // seventh critic round; the control kept it before)
    for opener in [
        "is", "are", "was", "were", "be", "as", "to", "equals", "becomes", "=", ":",
    ] {
        let got = red(&format!("my password {opener} network"));
        assert!(!got.ends_with("network"), "{opener}: {got}");
    }
    assert!(!red("my password network").ends_with("network"), "no opener");
}

#[test]
fn the_value_position_runs_on_to_the_next_line_when_nothing_follows_the_opener() {
    for request in [
        "my password is / network",
        "my password is: / list / network",
    ] {
        let got = red(request);
        assert!(!got.contains("network") && !got.contains("list"), "{got}");
    }
}

#[test]
fn a_cue_written_backwards_under_a_direction_override_is_found() {
    // without the backward reading no cue is found and the line is not redacted at all
    let got = hidden(&format!("{S} \u{202E}drowssap ym"), S);
    assert!(got.contains("[hidden]"), "{got}");
}
