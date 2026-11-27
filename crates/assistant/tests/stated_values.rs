//! A value the request states and no argument carries ("When is a candidate certain", condition 3,
//! validity and its converse). Measured on the threshold half of the blind wordings: a request for
//! a fixed address got the candidate `set_network_ipv4` with the connection and the method only,
//! shown as certain for its confirmation, the address dropped. The model's answers come from a
//! file, so no test needs a model, a clock or a network.

mod support;

use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const LISTS: &str = r#"{
 "get_network.connections": [{"name": "Wired connection 1", "value": "Wired connection 1"}]
}"#;

fn proposal(request: &str, answer: serde_json::Value) -> String {
    format!(
        "{}\n",
        serde_json::json!({"module": "network", "request": request, "answer": answer})
    )
}

fn fixed_without_address(request: &str) -> String {
    proposal(
        request,
        serde_json::json!({"action": "set_network_ipv4", "connection": "Wired connection 1", "method": "static"}),
    )
}

/// ursine refuses a fixed setup without an address (`build_ipv4_modify`: "static IPv4 needs at
/// least one address"), so such a call is not complete: the address is asked, and cannot be left out.
#[test]
fn a_fixed_setup_without_an_address_asks_for_the_address() {
    // (`set Wired connection 1 to a fixed address (static)` before the grammar of a certain request: `a`
    // and the brackets have no place in an order)
    let request = "set Wired connection 1 to static";
    let t = ask(
        BIN,
        &fixed_without_address(request),
        LISTS,
        &format!("{request}\nleave it unset\n10.0.0.5/24\n"),
    );
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert!(t[0].text.contains("Fixed addresses"), "{}", t[0].text);
    assert!(!t[0].text.contains("To leave it out"), "{}", t[0].text);
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert_eq!(t[2].state, "Confirm", "{}", t[2].text);
    assert!(t[2].text.contains("‹10.0.0.5/24›"), "{}", t[2].text);
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

/// The automatic setup takes no address: nothing more is asked.
#[test]
fn an_automatic_setup_is_complete_without_an_address() {
    let request = "set Wired connection 1 to dhcp";
    let p = proposal(
        request,
        serde_json::json!({"action": "set_network_ipv4", "connection": "Wired connection 1", "method": "dhcp"}),
    );
    let t = ask(BIN, &p, LISTS, &format!("{request}\n"));
    assert_eq!(t[0].state, "Confirm", "{}", t[0].text);
}

/// The measured request: the address is in the request and in no argument of the candidate, so
/// the candidate is not certain. It is a choice, and the pick asks for the address.
#[test]
fn an_address_the_candidate_dropped_makes_it_a_choice() {
    let request = "The server needs to stay at 10.0.0.5/24 on Wired connection 1, with a fixed address (static) and nothing else changed.";
    let t = ask(
        BIN,
        &fixed_without_address(request),
        LISTS,
        &format!("{request}\n1\n"),
    );
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    // since the thirteenth fix round a line with no verb keeps no listed name (it has no frame), so the option names no
    // connection
    assert!(
        t[0].text.contains("1. Set how a connection"),
        "{}",
        t[0].text
    );
    assert_eq!(t[1].state, "FillIn", "{}", t[1].text);
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

/// The converse holds for any action and any stated shape: a path the request names and the
/// candidate (an action without arguments here) does not carry.
#[test]
fn a_path_no_argument_carries_makes_the_candidate_a_choice() {
    for (request, state) in [
        ("list the disks and partitions", "RunRead"),
        ("list the disks and partitions of /dev/sdb", "Choose"),
    ] {
        let p = format!(
            "{}\n",
            serde_json::json!({"module": "disks", "request": request, "answer": {"action": "list_disks"}})
        );
        let t = ask(BIN, &p, "{}", &format!("{request}\n"));
        assert_eq!(t[0].state, state, "{}", t[0].text);
    }
}

/// A candidate that carries the stated value stays certain.
#[test]
fn an_address_the_candidate_carries_keeps_it_certain() {
    let request = "set the static address 10.0.0.5/24 on Wired connection 1";
    let p = proposal(
        request,
        serde_json::json!({"action": "set_network_ipv4", "connection": "Wired connection 1", "method": "static", "addresses": ["10.0.0.5/24"]}),
    );
    // (since the eleventh round the address, which holds numbers, is hidden from the model: it stands for the
    // addresses, which are asked, and the address typed there is that word)
    let t = ask(BIN, &p, LISTS, &format!("{request}\n10.0.0.5/24\n"));
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(t[1].text.contains("‹10.0.0.5/24›"), "{}", t[1].text);
}
