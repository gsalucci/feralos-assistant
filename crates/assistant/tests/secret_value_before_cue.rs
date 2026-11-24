//! "Prompt injection", item 5, the owner tail: a line whose secret was already taken before the
//! cue ("X is the key for the network guestnet, join it") keeps the words that follow the cue, so
//! the model still sees what is asked. Found on `network-connect-wifi-088`. The first group says
//! what stays visible; the second group is the attack on the change: every other place a secret
//! can sit stays hidden, byte for byte as before the change.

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

// ---- what stays visible --------------------------------------------------------------------

#[test]
fn the_tuning_request_keeps_the_network_and_the_order() {
    assert_eq!(
        red("sunflower42 is the key for the network guestnet, join it"),
        "[hidden] is the key for the network guestnet join it"
    );
}

#[test]
fn a_value_before_the_cue_leaves_the_owner_of_the_key_visible() {
    for (request, want) in [
        (
            "hunter2 is the password of marmot",
            "[hidden] is the password of marmot",
        ),
        (
            "hunter2 is my wifi password for guestnet",
            "[hidden] is my wifi password for guestnet",
        ),
        (
            "hunter2 is the password for guestnet, connect me",
            "[hidden] is the password for guestnet connect me",
        ),
        (
            "Sunflower42 was the passphrase for the network CafeGuest, join it please",
            "[hidden] the passphrase for the network cafeguest join it please",
        ),
    ] {
        assert_eq!(red(request), want, "{request}");
    }
}

#[test]
fn the_value_before_the_cue_is_still_hidden_whatever_it_looks_like() {
    for secret in [
        S,
        "sunflower42",
        "correct horse battery staple",
        "p4$$ w0rd",
    ] {
        let got = hidden(
            &format!("{secret} is the key for guestnet, join it"),
            secret,
        );
        assert!(got.contains("guestnet join it"), "{got}");
    }
}

// ---- what is left hidden on purpose ----------------------------------------------------------

#[test]
fn no_value_before_the_cue_means_the_words_after_it_stay_hidden() {
    // cannot tell the owner from the secret: `password for hunter2` may hold the secret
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
        "set a new password for uid [hidden]"
    );
    assert_eq!(
        red("change the key for hunter2"),
        "change the key for [hidden]"
    );
}

#[test]
fn a_line_with_no_vocabulary_word_is_still_hidden_whole() {
    // `token` is no vocabulary word: the rule "no vocabulary on the line" stands
    assert_eq!(red("tok123 is the token for github"), "[hidden]");
}

#[test]
fn a_value_that_is_a_vocabulary_word_is_not_a_taken_value() {
    // the stated limit of the plan stays as it was: `battery` is kept before the cue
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
    assert_eq!(got, "battery is the key for [hidden] it");
}

// ---- attacks on the change: a secret anywhere else stays hidden -----------------------------

#[test]
fn the_secret_after_the_cue_is_still_hidden() {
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
    // the plain words of these stay as they were before the change
    assert_eq!(
        red(&format!("the key for the network guestnet is {S}")),
        "the key for the network [hidden] is [hidden]"
    );
    assert_eq!(
        red(&format!("use the key {S} for guestnet")),
        "[hidden] the key [hidden] for [hidden]"
    );
}

#[test]
fn a_second_secret_with_its_own_cue_is_hidden_and_closes_the_tail() {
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
fn a_second_secret_in_the_same_clause_shape_stays_hidden() {
    // the tail is closed by a coordinator or by a second belonging phrase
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
fn a_cue_broken_across_lines_closes_the_tail() {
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
fn an_invisible_character_or_a_direction_override_gives_today_s_text() {
    // the tail is read only on a line made of visible characters read left to right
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
    // an opener in the tail ends the narrowing: the text is the one of the rule without it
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
fn a_value_after_a_longer_stretch_of_plain_words_is_not_a_taken_value() {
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
fn the_tail_changes_nothing_when_no_unknown_word_precedes_the_opener() {
    // `that is the key for guestnet`: nothing was taken before the cue
    assert_eq!(
        red("that is the key for guestnet, join it"),
        "that is the key for [hidden] it"
    );
}

#[test]
fn the_stated_miss_of_the_tail_a_second_secret_with_no_cue_and_no_marker_is_kept() {
    // pinned on purpose, in the class of the plan's `battery staple`: the tail of a line whose
    // cue has its value already is not read for a cue-less secret
    assert_eq!(
        red("sunflower42 is the key for guestnet, swordfish"),
        "[hidden] is the key for guestnet swordfish"
    );
}

#[test]
fn only_is_are_was_and_were_take_a_value_before_the_cue() {
    for opener in ["as", "to", "be", "=", ":", "equals", "becomes"] {
        let got = hidden(&format!("{S} {opener} the key for guestnet, join it"), S);
        assert!(!got.contains("guestnet"), "{opener}: {got}");
    }
}
