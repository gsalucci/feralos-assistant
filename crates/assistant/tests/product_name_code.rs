//! `code` is a secret cue word ("Prompt injection", item 5 of the contract), except as part of a product name:
//! directly after `studio` or `vs`, with no value after it. Replay of line 146 of the first session: `search alpine
//! packages for matches on "visual studio code"` opened the hidden prompt. The attack lines must still cue.

use assistant::catalog::Catalog;
use assistant::lists::StaticLists;
use assistant::secret::{redact_message, Vocabulary};

fn message(request: &str) -> assistant::secret::Message {
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat);
    redact_message(&cat, &v, &StaticLists(Default::default()), request)
}

#[test]
fn a_product_name_with_code_opens_no_hidden_prompt_and_hides_no_more_than_another_word_would() {
    for request in [
        "search alpine packages for matches on \"visual studio code\"",
        "install visual studio code",
        "install Visual Studio Code",
        "install VS Code",
        "install vs code",
        "install VSCode",
        "open vscode",
        "is visual studio code installed?",
        "search the flatpak apps for studio code now",
    ] {
        let m = message(request);
        assert!(m.prompt.is_none(), "{request:?} opened a prompt");
        // the line reads as it does with a plain word in the place of `code` (the redaction hides unknown words anyway)
        let plain = message(&request.replace("code", "editor").replace("Code", "Editor"));
        assert_eq!(m.redacted[0].matches("[hidden]").count(), plain.redacted[0].matches("[hidden]").count(), "{request:?} came out as {:?}", m.redacted[0]);
    }
}

#[test]
fn a_value_after_code_stays_a_secret_even_after_studio_or_vs() {
    for request in [
        "my code is 1234",
        "the code: 1234",
        "code 1234",
        "studio code is 1234",
        "vs code=1234",
        "VS Code: 1234",
        "vscode=1234",
        "visual studio code with 1234",
        "the wifi code is x",
        "otp code 123456",
        "the code is latte",
    ] {
        let m = message(request);
        let shown = m.redacted[0].to_lowercase();
        let value = request.rsplit(|c: char| " =:".contains(c)).next().unwrap().to_lowercase();
        assert!(
            m.prompt.is_some() || shown.contains("[hidden]") && !shown.contains(&value),
            "{request:?} came out as {:?}",
            m.redacted[0]
        );
    }
}

#[test]
fn code_that_is_not_part_of_a_product_name_is_still_a_cue_word() {
    for request in ["send the code", "what is the code", "enter the code please", "studio the code is x", "visual code is hunter2"] {
        let m = message(request);
        assert!(m.prompt.is_some() || m.redacted[0].contains("[hidden]"), "{request:?} came out as {:?}", m.redacted[0]);
    }
}

#[test]
fn the_word_code_alone_is_a_cue_word_still() {
    let v = Vocabulary::of_catalog(&Catalog::builtin().unwrap());
    assert!(assistant::secret::is_cue_word("code", &v));
    assert!(assistant::secret::is_cue_word("Code", &v));
}
