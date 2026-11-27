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
    let got = redact(&lines(request), vocab, &names, &names).lines.join(" / ");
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
        // (since the tenth round every word before the opener that leads to the secret word is hidden:
        // the plan kept `that`)
        (
            "hunter2 / that is my wifi password",
            &[],
            "[hidden] / [hidden] is my wifi password",
        ),
        // (since the eleventh round a token none of whose words is hidden is kept as typed, its signs with
        // it: `is:`, `pwd:`)
        (
            "my wifi password is: / hunter2",
            &[],
            "my wifi password is: / [hidden]",
        ),
        (
            "my passphrase is: / correct horse / battery staple",
            &[],
            "my passphrase is: / [hidden] / [hidden]",
        ),
        // (since the seventh critic round the opener after the secret word is kept, content or not)
        ("my passwords are hunter2 and swordfish", &[], "[hidden] are [hidden]"),
        ("the passcode is 4821", &[], "the passcode is [hidden]"),
        // (since the twelfth fix round a token on a line of a secret word keeps only the signs the frame reads, `=` and
        // `:`: `wifi_password` reaches the model as its words)
        ("wifi_password hunter2", &[], "wifi password [hidden]"),
        ("my pw is hunter2", &[], "my pw is [hidden]"),
        ("pwd: hunter2", &[], "pwd: [hidden]"),
        // (since the eleventh round a token one word of which is hidden is hidden whole, its signs with it)
        ("wifiPassword=hunter2", &[], "[hidden]"),
        ("apikey abc123", &[], "[hidden]"),
        ("my login is passw0rd", &[], "[hidden] is [hidden]"),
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
        "my passphrase is: / [hidden] / [hidden]",
    );
    // the stated limit of the plan, gone since the tenth round: a vocabulary word before the opener that
    // leads to the secret word may be the value, so it is hidden (the plan kept `battery`)
    check(
        &v,
        &[],
        "battery staple is my wifi password",
        "[hidden] is my wifi password",
    );
}

/// Since the eleventh round every line is redacted, a secret word in it or not: a line of words of the
/// vocabulary stays as typed, and any other word is hidden (`Ripgrep`, no word of the data and no name of a
/// list here).
#[test]
fn a_request_of_vocabulary_words_is_not_touched_and_any_other_word_is_hidden() {
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat);
    check(&v, &[], "list the disks and partitions", "list the disks and partitions");
    check(&v, &[], "Install Ripgrep, please!", "Install [hidden] please!");
    // with the plan's small vocabulary, its words only
    check(&plan_vocab(), &[], "list the disks and partitions", "[hidden]");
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
        // the seventh critic round: `pw` starts a word (`pword`, `pwx`), `wpa`, the whole words `code` and
        // `login`, and misspellings one or two edits from a secret word
        "pword",
        "pwx",
        "wpa",
        "wpa2",
        "code",
        "myCode",
        "login",
        "pasword",
        "paswd",
        "psswd",
        "p4ssword",
        "passwrod",
    ] {
        assert!(is_cue_word(w, &v), "{w}");
    }
    // a short stem inside a word is no cue: only a separator or a case boundary starts a word
    for w in [
        "wifi",
        "list",
        "disks",
        "hostname",
        "install_nix",
        "alpine",
        "alpinelinux",
        "spinning",
        "monkey",
        "mapping",
        "spinach",
        "turkey",
        "codec",
        "logind",
        "barcode",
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
            let got = redact(&lines(&request), &v, &[], &[]).lines.join(" / ");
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
        let got = redact(&lines(&request), &v, &[], &[]).lines.join(" / ");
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
    // after the secret word only a listed user name is kept (the seventh critic round): a listed
    // network name of several words stands where the value may, and is hidden
    let got = redact(&lines("set the wifi password of home net to x"), &v, &["home net".to_string()], &[]);
    assert_eq!(got.lines.join(" / "), "set the wifi password of [hidden]");
}

#[test]
fn no_cue_word_in_any_kind_of_text_leaves_the_secret_of_a_value_position() {
    let v = plan_vocab();
    let s = "Zq7canaryKv4";
    for sep in ["is", "are", "to", "=", ":", "is:", "is =", "are:"] {
        let got = redact(&[format!("my password {sep} {s}")], &v, &[], &[])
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
    // a stem inside a longer word is no secret word: no hidden prompt, and since the eleventh round the
    // words are hidden only as words of no vocabulary (every line is redacted)
    for text in [
        "install the Alpine package ripgrep",
        "add https://dl-cdn.alpinelinux.org/alpine/edge/testing as an apk source",
        "stop the spinning wallpaper",
        "my monkey likes turkey",
    ] {
        let got = redact(&lines(text), &v, &[], &[]);
        assert!(got.prompt.is_none(), "{text}");
        for w in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
            assert!(!is_cue_word(w, &v), "{text}: {w}");
        }
    }
    for (text, secret) in [
        ("my myPin is 4821x", "4821x"),
        ("wifi-pin 4821x", "4821x"),
        ("wifi_pin 4821x", "4821x"),
        ("wifiPin 4821x", "4821x"),
        ("pincode 4821x", "4821x"),
        ("the apikey abc123x", "abc123x"),
    ] {
        let got = redact(&lines(text), &v, &[], &[]);
        assert!(
            got.cue_found && !got.lines.join(" ").contains(secret),
            "{text}: {:?}",
            got.lines
        );
    }
    // one word with no separator and no case boundary has no word start inside it
    // (since the eleventh round every line is redacted: no secret word means no hidden prompt)
    assert!(redact(&lines("mypin 4821x"), &v, &[], &[]).prompt.is_none() && !is_cue_word("mypin", &v));
    assert!(redact(&lines("MYPIN 4821x"), &v, &[], &[]).prompt.is_none() && !is_cue_word("MYPIN", &v));
}

#[test]
fn a_cue_word_broken_by_a_line_break_hides_the_secret_after_it() {
    let v = plan_vocab();
    for broken in [
        vec!["my wifi pa", "ss is Zq7canaryKv4"],
        vec!["my k", "e", "y is Zq7canaryKv4"],
    ] {
        let lines: Vec<String> = broken.iter().map(|s| s.to_string()).collect();
        let got = redact(&lines, &v, &[], &[]);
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
        let got = redact(&[format!("my {word} is Zq7canaryKv4")], &v, &[], &[]);
        assert!(got.cue_found, "{word}");
        assert!(
            !got.lines[0].contains("zq7canarykv4"),
            "{word}: {:?}",
            got.lines
        );
    }
}

// ---- the amended rules of item 5 (gap 7): invisible characters separate, the folding order,
// cue words broken across lines, the words that open a value position

const S: &str = "Zq7canaryKv4";

fn red_text(v: &Vocabulary, request: &str) -> String {
    redact(&lines(request), v, &[], &[]).lines.join(" / ")
}

fn assert_hidden(v: &Vocabulary, request: &str) {
    let got = red_text(v, request);
    assert!(
        !got.contains(S) && !got.contains("4821"),
        "{request:?} came out as {got:?}"
    );
}

#[test]
fn control_characters_are_read_before_hygiene_so_a_cue_word_broken_by_one_is_found() {
    let v = plan_vocab();
    // the plan's named tests: the redaction reads the raw lines, a control becomes a space
    assert_hidden(&v, "set my\u{1b}pin to 4821");
    assert_hidden(&v, "my\u{1}pin is 4821");
    // and reading (5) removes it instead: `pa<U+0001>ss` is the cue `pass`
    assert_hidden(&v, &format!("pa\u{1}ss is {S}"));
    assert_hidden(&v, &format!("pa\u{7}ss is {S}"));
}

#[test]
fn an_invisible_character_is_a_word_break_and_is_not_removed() {
    let v = plan_vocab();
    // a zero width space between `wifi` and `pin` makes `pin` a word of its own: it starts a word
    assert_hidden(&v, "wifi\u{200B}pin is 4821");
    assert_hidden(&v, "wifi\u{200D}pin is 4821");
    assert_hidden(&v, "wifi\u{FEFF}key is 4821");
    // the break makes `pin` a word of its own; since the eleventh round a token one word of which is hidden
    // is hidden whole, `wifi` with it
    assert_eq!(
        red_text(&v, "set wifi\u{200B}pin is 4821"),
        "set [hidden] is [hidden]"
    );
    // a cue word broken inside by an invisible character is found by reading (5)
    assert_hidden(&v, "pa\u{00AD}ss is 4821");
    assert_hidden(&v, "pa\u{200B}ss\u{200B}word is 4821");
    assert_hidden(&v, "pa\u{E0041}ssword is 4821");
}

#[test]
fn the_case_boundary_is_marked_before_any_letter_is_lowercased() {
    let v = plan_vocab();
    // a capital after a lower case letter starts a part; a break by an invisible character too
    assert_hidden(&v, "myPin is 4821");
    assert_hidden(&v, "my\u{200B}Pin is 4821");
    // no lower case letter before the capital: one word, no part, so no short stem inside it
    assert!(!is_cue_word("MYPIN", &v));
    // a combining mark is removed first (step b), so it neither breaks nor splits a word
    assert_hidden(&v, "pa\u{0301}ss\u{0301}word is 4821");
    assert_hidden(&v, "p\u{0301}in is 4821");
}

#[test]
fn a_cue_word_broken_across_lines_is_found_with_lines_between_that_hold_no_letter_or_digit() {
    let v = plan_vocab();
    let cases: &[&str] = &[
        "pa / ss is Zq7canaryKv4",
        "pa / / ss is Zq7canaryKv4",
        "pa / \u{200B} / ss is Zq7canaryKv4",
        "pa / \u{1} / ss is Zq7canaryKv4",
        "pa / \u{0301} / ss is Zq7canaryKv4",
        "pa /   / ss is Zq7canaryKv4",
        "pa / \u{200B}\u{1}\u{0301}  \u{200E} / ss is Zq7canaryKv4",
        "k / e / y is Zq7canaryKv4",
        "k / \u{200B} / e / \u{1} / y is Zq7canaryKv4",
        "my p\u{200B}a / ss is Zq7canaryKv4",
        "my p\u{200B}a / \u{200B} / ss is Zq7canaryKv4",
        "pa\u{1} / ss is Zq7canaryKv4",
        "my pa / ss is Zq7canaryKv4",
    ];
    for r in cases {
        assert_hidden(&v, r);
    }
}

#[test]
fn every_opener_of_the_plan_opens_the_value_position() {
    let v = plan_vocab().with_words(&["network", "update"]);
    for opener in [
        "is", "are", "was", "were", "be", "as", "to", "equals", "becomes", "=", ":",
    ] {
        // the opener itself stays only when it is a vocabulary word; the value never does
        let got = red_text(
            &v,
            &format!("set the wifi password {opener} network update"),
        );
        assert!(
            got.starts_with("set the wifi password") && got.ends_with("[hidden]"),
            "{opener}: {got}"
        );
        assert!(
            !got.contains("network") && !got.contains("update"),
            "{opener}: {got}"
        );
    }
    // the plan's two named tests
    for r in [
        "set the wifi password as network update",
        "set the wifi password be network update",
    ] {
        let got = red_text(&v, r);
        assert!(
            !got.contains("network") && !got.contains("update"),
            "{r}: {got}"
        );
    }
    // directly after the first opener, more openers open once
    assert_eq!(
        red_text(&v, "my password is: network update"),
        "my password is: [hidden]"
    );
    // any other word does not open it, and since the seventh critic round it is hidden with every word
    // after it (it was a stated miss: `network update` reached the model)
    assert_eq!(
        red_text(&v, "set the wifi password means network update"),
        "set the wifi password [hidden]"
    );
}

#[test]
fn a_per_action_cue_is_compared_whole_not_as_a_part_of_a_longer_word() {
    let v = Vocabulary::explicit(&["set", "wifi"], &["the"], &["swordphrase"]);
    assert!(is_cue_word("swordphrase", &v));
    assert!(is_cue_word("SWORDPHRASE", &v));
    assert!(is_cue_word("sw\u{200B}ordphrase", &v));
    assert!(!is_cue_word("theSwordphraseBook", &v));
}

/// A5 of the tenth critic round: a word of the vocabulary that holds a secret stem (`authentication`,
/// `passwords`) stays a secret word. The ninth round read `authentication` as no secret word, and its value
/// was then kept whenever it was a word of the vocabulary (`my wifi authentication is office`); the
/// closed redaction of the tenth round hides any other value anyway, so only this one needed the word.
#[test]
fn a_vocabulary_word_that_holds_a_secret_stem_stays_a_secret_word() {
    let v = Vocabulary::explicit(&["passwords", "authentication", "show", "office", "wifi"], &["my", "are", "the", "is"], &[]);
    assert_eq!(redact(&lines("my passwords are hunter2"), &v, &[], &[]).lines.join(" / "), "my passwords are [hidden]");
    assert_eq!(redact(&lines("my wifi authentication is office"), &v, &[], &[]).lines.join(" / "), "my wifi authentication is [hidden]");
    assert_eq!(redact(&lines("show the authentication hunter2"), &v, &[], &[]).lines.join(" / "), "show the authentication [hidden]");
}
