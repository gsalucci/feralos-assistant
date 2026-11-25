//! Router defect found by the adversarial review of the engine (finding F009).
//! The model's answers come from files, so no test needs a model, a clock or a network.

mod support;

use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

/// A request with no model answer at all: only the router speaks.
fn first(request: &str) -> support::Turn {
    ask(BIN, "", "{}", &format!("{request}\n")).remove(0)
}

/// F009: a hardware address says nothing alone: a network card has one as well as a Bluetooth
/// device. The first screen of a card that does not connect must show the network module.
#[test]
fn a_hardware_address_is_not_only_bluetooth() {
    for request in [
        "the mac AA:BB:CC:00:11:22 is not connecting",
        "the mac AA:BB:CC:00:11:22 is not connecting at all",
    ] {
        let t = first(request);
        assert!(
            t.text.contains("network") || t.text.contains("Wi-Fi"),
            "{request}: {}",
            t.text
        );
    }
}

/// A hardware address with a Bluetooth word is still Bluetooth.
#[test]
fn a_hardware_address_with_a_bluetooth_word_is_bluetooth() {
    let t = first("pair AA:BB:CC:00:11:22");
    assert!(t.text.contains("Bluetooth"), "{}", t.text);
}
