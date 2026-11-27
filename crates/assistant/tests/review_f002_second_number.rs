//! Finding F002 of the adversarial review of the engine: "delete partitions 1 and 2 on /dev/sda",
//! answered by the deletion of partition 1, was a certain destructive action: the stated-value rule
//! counts a number only with a unit. A number the request joins to one the answer carries, and the
//! answer leaves out, makes the candidate a choice (one rule with the names of F001).

mod support;

use support::{ask, ask_ranked};

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const LISTS: &str = r#"{"list_disks.devices": [{"name": "/dev/sda", "value": "/dev/sda"}]}"#;

fn delete(request: &str, number: u32) -> String {
    format!(
        "{}\n",
        serde_json::json!({"module": "disks", "request": request, "answer":
            {"action": "partition_delete", "device": "/dev/sda", "number": number, "confirm_device": "/dev/sda"}})
    )
}

/// The review's own repro and variant: the second number is not dropped by a certain change.
#[test]
fn two_partitions_and_one_answer_is_a_choice() {
    for (request, number) in [
        ("delete partitions 1 and 2 on /dev/sda", 1),
        ("delete partition 2 and 1 on /dev/sda", 2),
        ("delete partitions 1, 2 on /dev/sda", 1),
    ] {
        let rank = format!(
            "{}\n",
            serde_json::json!({"request": request, "ranking": ["partition_delete", "list_disks"]})
        );
        let t = ask_ranked(BIN, &delete(request, number), Some(&rank), LISTS, &format!("{request}\n"));
        assert_ne!(t[0].state, "Confirm", "{request}: {}", t[0].text);
        assert!(t.iter().all(|x| x.calls.is_empty()), "{request}");
        // and the same when the embedding reading agrees
        let t = ask(BIN, &delete(request, number), LISTS, &format!("{request}\n"));
        assert_ne!(t[0].state, "Confirm", "{request}: {}", t[0].text);
    }
}

/// One number the request states stays a certain destructive action, asked for its typed
/// confirmation as before.
#[test]
fn one_partition_stays_certain() {
    let request = "delete partition 2 on /dev/sda";
    // (since the eleventh round the number is hidden as every number is: it stands for the partition, which
    // is asked, and the number typed there is that word, so the confirmation says nothing more)
    let t = ask(BIN, &delete(request, 2), LISTS, &format!("{request}\n2\n"));
    assert_eq!(t[0].state, "FillIn", "{}", t[0].text);
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(!t[1].text.contains("A word you typed is not part of this action"), "{}", t[1].text);
}
