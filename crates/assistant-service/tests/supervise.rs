//! The model server supervisor against stand-in servers (a shell that says what a llama-server
//! says). Every wait is for the next change the supervisor reports; none is for time.

use std::sync::mpsc::{channel, Receiver};

use assistant_service::supervise::{supervise, Change, Probe, Spec, Supervised, READY_MARKER};

fn spec(script: &str) -> Spec {
    Spec {
        name: "chat".into(),
        model: "chat.gguf".into(),
        program: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        ready_marker: READY_MARKER.into(),
        socket: None,
    }
}

fn watched(script: &str, probe: Probe) -> (Supervised, Receiver<Change>) {
    let (report, changes) = channel();
    let supervised = supervise(
        spec(script),
        probe,
        Box::new(move |change| {
            let _ = report.send(change);
        }),
    );
    (supervised, changes)
}

const STAYS: &str =
    "echo 'srv  server_on_li: listening on http://127.0.0.1:1'; exec tail -f /dev/null";

#[test]
fn a_server_is_ready_when_it_says_it_listens_and_its_health_address_answers() {
    let (mut server, changes) = watched(STAYS, Box::new(|| Ok(())));
    assert_eq!(changes.recv().unwrap(), Change::Starting);
    assert_eq!(changes.recv().unwrap(), Change::Ready);
    assert!(server.pid().is_some());
    server.stop();
    assert_eq!(changes.recv().unwrap(), Change::Stopped);
    assert_eq!(server.pid(), None);
    assert!(changes.recv().is_err(), "nothing follows the stop");
}

#[test]
fn a_server_that_ends_is_started_again_once_and_its_last_lines_say_why() {
    let script = "echo 'error: the model file cannot be read'; printf 'x\\033[2Jy\\n'; exit 3";
    let (_server, changes) = watched(script, Box::new(|| Ok(())));
    assert_eq!(changes.recv().unwrap(), Change::Starting);
    let Change::Restarting(first) = changes.recv().unwrap() else {
        panic!("not started again")
    };
    assert!(
        first.contains("the model file cannot be read") && first.contains("exit status: 3"),
        "{first}"
    );
    assert!(
        !first.contains('\u{1b}'),
        "the server's words are escaped: {first:?}"
    );
    assert!(matches!(changes.recv().unwrap(), Change::Failed(second) if second == first));
    assert!(changes.recv().is_err(), "nothing follows the second end");
}

#[test]
fn a_server_that_listens_but_whose_health_address_does_not_answer_counts_as_ended() {
    let (_server, changes) = watched(STAYS, Box::new(|| Err("connection refused".into())));
    assert_eq!(changes.recv().unwrap(), Change::Starting);
    assert!(
        matches!(changes.recv().unwrap(), Change::Restarting(why) if why.contains("connection refused"))
    );
    assert!(matches!(changes.recv().unwrap(), Change::Failed(_)));
}

#[test]
fn a_program_that_is_not_there_fails_with_its_name_and_a_stop_during_a_start_is_a_stop() {
    let (report, changes) = channel();
    let mut missing = spec("");
    missing.program = "/nonexistent/llama-server".into();
    let _server = supervise(
        missing,
        Box::new(|| Ok(())),
        Box::new(move |c| drop(report.send(c))),
    );
    assert_eq!(changes.recv().unwrap(), Change::Starting);
    assert!(
        matches!(changes.recv().unwrap(), Change::Restarting(why) if why.contains("/nonexistent/llama-server"))
    );
    assert!(matches!(changes.recv().unwrap(), Change::Failed(_)));
    // a server that never says it listens is stopped while it starts
    let (mut slow, changes) = watched("exec tail -f /dev/null", Box::new(|| Ok(())));
    assert_eq!(changes.recv().unwrap(), Change::Starting);
    slow.stop();
    assert_eq!(changes.recv().unwrap(), Change::Stopped);
}
