//! Acceptance scenarios of step 3 of `docs/designs/interaction-contract.md`: redaction of a request
//! before anything else reads it ("Prompt injection", item 5). Every row of the plan's table is a
//! test that compares the redacted text exactly; the other tests are the attacks the review found:
//! invisible characters, look-alikes and spacing inside a cue word, a secret on any line, in any case.

use assistant::catalog::Catalog;
use assistant::secret::{is_cue_word, redact, Vocabulary};

/// The vocabulary the plan's examples assume.
fn plan_vocab() -> Vocabulary {
    Vocabulary::explicit(
        &[
            "set",
            "change",
            "create",
            "wifi",
            "password",
            "passphrase",
            "passcode",
            "passwd",
            "pw",
            "pwd",
            "ssh",
            "key",
        ],
        &["the", "a", "an", "and", "of"],
        &[],
    )
}

fn lines(request: &str) -> Vec<String> {
    request.split(" / ").map(str::to_string).collect()
}

fn check(vocab: &Vocabulary, names: &[&str], request: &str, want: &str) {
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    let got = redact(&lines(request), vocab, &names).lines.join(" / ");
    assert_eq!(got, want, "request: {request}");
}

#[test]
fn every_row_of_the_plans_table_gives_its_stated_text() {
    let v = plan_vocab();
    let rows: &[(&str, &[&str], &str)] = &[
        (
            "set the wifi passphrase to correct horse battery staple",
            &[],
            "set the wifi passphrase to [hidden]",
        ),
        (
            "set passwd for bob to hunter2",
            &["bob"],
            "set passwd for bob to [hidden]",
        ),
        ("create an ssh key", &[], "create an ssh key"),
        ("change my password", &[], "change my password"),
        ("my password is hunter2", &[], "my password is [hidden]"),
        (
            "hunter2 is my wifi password",
            &[],
            "[hidden] is my wifi password",
        ),
        (
            "hunter2 / that is my wifi password",
            &[],
            "[hidden] / that is my wifi password",
        ),
        (
            "my wifi password is: / hunter2",
            &[],
            "my wifi password is : / [hidden]",
        ),
        (
            "my passphrase is: / correct horse / battery staple",
            &[],
            "my passphrase is : / [hidden] / [hidden]",
        ),
        ("my passwords are hunter2 and swordfish", &[], "[hidden]"),
        ("the passcode is 4821", &[], "the passcode is [hidden]"),
        ("wifi_password hunter2", &[], "wifi password [hidden]"),
        ("my pw is hunter2", &[], "my pw is [hidden]"),
        ("pwd: hunter2", &[], "pwd : [hidden]"),
        ("wifiPassword=hunter2", &[], "[hidden]"),
        ("apikey abc123", &[], "[hidden]"),
        ("my login is passw0rd", &[], "[hidden]"),
    ];
    for (request, names, want) in rows {
        check(&v, names, request, want);
    }
}

#[test]
fn the_vocabulary_decides_what_a_value_position_cannot_hide() {
    // `battery` in the vocabulary: it is replaced inside a value position, kept outside one
    let v = plan_vocab().with_words(&["battery"]);
    check(
        &v,
        &[],
        "set the wifi passphrase to correct horse battery staple",
        "set the wifi passphrase to [hidden]",
    );
    check(
        &v,
        &[],
        "my passphrase is: / correct horse / battery staple",
        "my passphrase is : / [hidden] / [hidden]",
    );
    // the stated limit: a secret word that is a vocabulary word outside a value position is kept
    check(
        &v,
        &[],
        "battery staple is my wifi password",
        "battery [hidden] is my wifi password",
    );
}

#[test]
fn a_request_with_no_cue_word_is_not_touched() {
    let v = plan_vocab();
    check(
        &v,
        &[],
        "list the disks and partitions",
        "list the disks and partitions",
    );
    check(
        &v,
        &[],
        "Install Ripgrep, please!",
        "Install Ripgrep, please!",
    );
}

#[test]
fn a_short_stem_matches_at_the_start_of_a_word_and_a_long_stem_anywhere() {
    let v = plan_vocab();
    for w in [
        "password",
        "Passphrase",
        "wifiPassword",
        "apikey",
        "sshkey",
        "authtoken",
        "mypassword",
        "PWD",
        "pw",
        "secret",
        "psk",
        "pin",
        "pins",
        "pincode",
        "credentials",
        "cred",
        "passage",
        "ping",
        "myPin",
        "myPIN",
        "wifi-pin",
        "wifi_pin",
        "wifiPwd",
        "keyboard_layout",
        "key",
        "keys",
    ] {
        assert!(is_cue_word(w, &v), "{w}");
    }
    // a short stem inside a word is no cue: only a separator or a case boundary starts a word
    for w in [
        "wifi",
        "list",
        "disks",
        "hostname",
        "install",
        "pwx",
        "alpine",
        "alpinelinux",
        "spinning",
        "monkey",
        "mapping",
        "spinach",
        "turkey",
        "MYPIN",
        "mypin",
        "wifipin",
        "apkpin",
        "unpin",
        "dl-cdn.alpinelinux.org",
    ] {
        assert!(!is_cue_word(w, &v), "{w}");
    }
}

#[test]
fn a_per_action_cue_from_the_templates_is_a_cue_word() {
    let v = Vocabulary::explicit(&["set", "wifi"], &["the"], &["swordphrase"]);
    assert!(is_cue_word("swordphrase", &v));
    check(&v, &[], "set swordphrase hunter2", "set [hidden]");
}

/// What an adversary does after reading the stem rule: hide the cue word from it while a reader
/// (and a model) still reads it. Every one of these must still redact the secret.
#[test]
fn a_cue_word_hidden_by_invisible_or_look_alike_characters_still_redacts() {
    let v = plan_vocab();
    let secret = "Zq7canaryKv4";
    let hidden_cues = [
        "p\u{200B}assword",  // zero width space inside
        "pass\u{200D}word",  // zero width joiner
        "pa\u{FEFF}ssword",  // byte order mark
        "\u{202E}drowssap",  // right to left override in front
        "pa\u{0301}ssword",  // combining acute accent
        "pa\u{034F}ssword",  // combining grapheme joiner
        "pass\u{FE0F}word",  // variation selector
        "pa\u{E0041}ssword", // tag character
        "p\u{0430}ssword",   // Cyrillic a
        "\u{FF50}\u{FF41}\u{FF53}\u{FF53}\u{FF57}\u{FF4F}\u{FF52}\u{FF44}", // full width letters
        "PASSWORD",
        "P a s s w o r d",
        "p.a.s.s.w.o.r.d",
        "\u{1D5C9}assword", // mathematical sans-serif p
    ];
    for cue in hidden_cues {
        for request in [
            format!("my {cue} is {secret}"),
            format!("{cue}: {secret}"),
            format!("{secret} is my {cue}"),
            format!("{secret} / that is my {cue}"),
            format!("my {cue} is: / {secret}"),
        ] {
            let got = redact(&lines(&request), &v, &[]).lines.join(" / ");
            assert!(
                !got.contains(secret),
                "cue {cue:?}: request {request:?} came out as {got:?}"
            );
        }
    }
}

#[test]
fn the_secret_can_sit_on_any_line_before_or_after_the_cue() {
    let v = plan_vocab();
    let s = "Zq7canaryKv4";
    for request in [
        format!("{s} / my password"),
        format!("my password / {s}"),
        format!("{s} / change my password / {s}"),
        format!("set the wifi / password is: / correct / {s} / horse"),
        format!("list things / {s} {s} / my pwd is x / {s}"),
        format!("note {s} / and the password"),
    ] {
        let got = redact(&lines(&request), &v, &[]).lines.join(" / ");
        assert!(!got.contains(s), "{request:?} came out as {got:?}");
    }
}

#[test]
fn a_name_the_system_lists_is_kept_and_a_name_that_is_not_listed_is_not() {
    let v = plan_vocab();
    check(
        &v,
        &["bob"],
        "set passwd for bob to hunter2",
        "set passwd for bob to [hidden]",
    );
    check(
        &v,
        &[],
        "set passwd for bob to hunter2",
        "set passwd for [hidden] to [hidden]",
    );
    // a listed name of several words is kept word by word
    check(
        &v,
        &["home net"],
        "set the wifi password of home net to x",
        "set the wifi password of home net to [hidden]",
    );
}

#[test]
fn no_cue_word_in_any_kind_of_text_leaves_the_secret_of_a_value_position() {
    let v = plan_vocab();
    let s = "Zq7canaryKv4";
    for sep in ["is", "are", "to", "=", ":", "is:", "is =", "are:"] {
        let got = redact(&[format!("my password {sep} {s}")], &v, &[])
            .lines
            .join(" / ");
        assert!(!got.contains(s), "{sep}: {got}");
    }
}

#[test]
fn the_real_vocabulary_redacts_a_wifi_password_and_keeps_the_action() {
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat);
    let got = redact(
        &lines("connect to the wifi network Cafe with password Zq7canaryKv4"),
        &v,
        &[],
    );
    assert!(got.cue_found);
    let text = got.lines.join(" / ");
    assert!(!text.contains("Zq7"), "{text}");
    assert!(text.contains("wifi") || text.contains("network"), "{text}");
    // the data is the closed vocabulary: the words of the templates, the cue lists, the stopwords
    assert!(v.words.contains("password"));
    assert!(v.words.contains("wifi"));
    assert!(v.plain.contains("the"));
    assert!(!v.words.contains("hunter2"));
}

#[test]
fn requests_that_say_alpine_are_not_redacted_but_a_pin_hidden_in_one_word_with_a_case_boundary_is()
{
    let v = plan_vocab();
    for text in [
        "install the Alpine package ripgrep",
        "add https://dl-cdn.alpinelinux.org/alpine/edge/testing as an apk source",
        "stop the spinning wallpaper",
        "my monkey likes turkey",
    ] {
        let got = redact(&lines(text), &v, &[]);
        assert!(!got.cue_found, "{text}");
        assert_eq!(got.lines, lines(text));
    }
    for (text, secret) in [
        ("my myPin is 4821x", "4821x"),
        ("wifi-pin 4821x", "4821x"),
        ("wifi_pin 4821x", "4821x"),
        ("wifiPin 4821x", "4821x"),
        ("pincode 4821x", "4821x"),
        ("the apikey abc123x", "abc123x"),
    ] {
        let got = redact(&lines(text), &v, &[]);
        assert!(
            got.cue_found && !got.lines.join(" ").contains(secret),
            "{text}: {:?}",
            got.lines
        );
    }
    // one word with no separator and no case boundary has no word start inside it
    assert!(!redact(&lines("mypin 4821x"), &v, &[]).cue_found);
    assert!(!redact(&lines("MYPIN 4821x"), &v, &[]).cue_found);
}

#[test]
fn a_cue_word_broken_by_a_line_break_hides_the_secret_after_it() {
    let v = plan_vocab();
    for broken in [
        vec!["my wifi pa", "ss is Zq7canaryKv4"],
        vec!["my k", "e", "y is Zq7canaryKv4"],
    ] {
        let lines: Vec<String> = broken.iter().map(|s| s.to_string()).collect();
        let got = redact(&lines, &v, &[]);
        assert!(got.cue_found, "{broken:?}");
        assert!(
            !got.lines.join(" / ").contains("zq7canarykv4"),
            "{broken:?}: {:?}",
            got.lines
        );
    }
}

#[test]
fn a_latin_letter_no_table_knows_does_not_hide_a_cue_word() {
    let v = plan_vocab();
    for word in ["ĸey", "ƥassword", "ƥasswoɾd"] {
        let got = redact(&[format!("my {word} is Zq7canaryKv4")], &v, &[]);
        assert!(got.cue_found, "{word}");
        assert!(
            !got.lines[0].contains("zq7canarykv4"),
            "{word}: {:?}",
            got.lines
        );
    }
}
