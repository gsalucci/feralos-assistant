//! F6 of the thirteenth critic round: the training set, the embedding record, the redaction census and the control of
//! the replays redacted a request with every system list, while the dialogue reads only the lists of the request's
//! modules (`assistant::dialogue::redact`): a listed name the dialogue hides stayed in the training data. Every
//! redaction the evaluation tool does itself goes through the dialogue's own function, one path.
//!
//! What this test checks, and no more: no source file of the evaluation tool holds the text `redact_message` (the
//! redaction with every list). It does NOT check that every request sent to a model or written to a record file
//! was redacted: `run.rs` and `dialoguecmd.rs` send and write the case requests of the data sets as they are (synthetic
//! requests, written by the project; a real person's text never enters them). Redacting them would change what the
//! recorded answers mean, so it is a decision for a new recording, not for this test.

#[test]
fn the_evaluation_tool_never_calls_the_redaction_with_every_list() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut wrong = Vec::new();
    let mut stack = vec![src];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                if text.contains("redact_message") {
                    wrong.push(p.display().to_string());
                }
            }
        }
    }
    assert!(wrong.is_empty(), "redacts with every list, not through assistant::dialogue::redact: {wrong:?}");
}
