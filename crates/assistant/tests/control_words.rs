//! The words that stop what is open (cancel, stop, never mind, back) are read as control in every
//! state of the dialogue. A tester typed "cancel" after "Say it another way." and got a choice
//! that opened with "Cancel the queued print jobs of every printer": that state read the word as
//! a new request.

mod support;
use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const PROPOSALS: &str = r#"{"module":"packages_apk","request":"apk install ripgrep","answer":{"action":"install_apk","package":"ripgrep"}}
{"module":"packages_apk","request":"remove the alpine package","answer":{"action":"remove_apk","package":"sshd"}}
{"module":"disks","request":"create a partition on sda","answer":{"action":"partition_create","device":"sda"}}
{"module":"services","request":"do something with the sshd service","answer":{"action":"service_action","ask":"op","name":"sshd"}}
"#;

const LISTS: &str = r#"{
 "list_disks.devices": [{"name": "sda", "value": "sda"}],
 "list_services.services": [{"name": "sshd", "value": "sshd"}]
}"#;

/// What is open before the word is typed: the messages that lead there and the state they end in.
const STATES: [(&str, &str); 6] = [
    ("", "idle"),
    ("remove the alpine package\n", "Choose"),
    ("remove the alpine package\nnone of these\n", "Info"),
    ("create a partition on sda\n", "FillIn"),
    // (since the eleventh round `ripgrep`, a name no list holds, is hidden from the model and asked at the
    // question for the package, then confirmed)
    ("apk install ripgrep\nripgrep\n", "Confirm"),
    ("guided form\n", "GuidedForm"),
];

#[test]
fn a_word_that_stops_is_control_in_every_state() {
    for word in ["cancel", "stop", "never mind", "back", "Cancel", " STOP "] {
        for (lead, state) in STATES {
            let t = ask(BIN, PROPOSALS, LISTS, &format!("{lead}{word}\n"));
            let last = t.last().unwrap();
            if let Some(before) = t.len().checked_sub(2).map(|i| &t[i]) {
                assert_eq!(before.state, state, "{lead:?}: {}", before.text);
            }
            assert!(
                last.text.contains("Cancelled. Nothing was run."),
                "{word:?} after {lead:?} ({state}): {} {}",
                last.state,
                last.text
            );
            assert!(t.iter().all(|x| x.calls.is_empty()), "{word:?} {lead:?}");
        }
    }
}

/// After the word nothing is open: the next message is a new request.
#[test]
fn after_the_word_the_next_message_is_a_new_request() {
    let script = "remove the alpine package\nnone of these\ncancel\napk install ripgrep\nripgrep\n";
    let t = ask(BIN, PROPOSALS, LISTS, script);
    // a new request: the question for the package it names (hidden from the model), then its confirmation
    assert_eq!(t[3].state, "FillIn", "{}", t[3].text);
    assert_eq!(t[4].state, "Confirm", "{}", t[4].text);
}

/// Where the question offers the word as a choice it is the answer: "stop" is what should
/// happen to the service, not the end of the question. (The request names the services module,
/// so since the easy case of the router it opened with the question, without a pick before it; since
/// 2026-11-26 a change is certain only as an order, and `do something` orders no verb of the family, so
/// the question comes after the pick.)
#[test]
fn a_word_the_question_offers_is_an_answer() {
    // since the thirteenth fix round `do something` gives no frame, so `sshd` after `with` is hidden and the service is
    // asked first; the question for the operation comes after it
    let t = ask(BIN, PROPOSALS, LISTS, "do something with the sshd service\n1\nsshd\nstop\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert_eq!(t[2].state, "FillIn", "{}", t[2].text);
    assert!(t[2].text.contains("stop"), "{}", t[2].text);
    assert_eq!(t[3].state, "Confirm", "{}", t[3].text);
    assert!(t[3].text.contains("Stop"), "{}", t[3].text);
}
