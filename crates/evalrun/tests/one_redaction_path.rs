//! F6 of the thirteenth critic round: the training set, the embedding record, the redaction census and the control of
//! the replays redacted a request with every system list, while the dialogue reads only the lists of the request's
//! modules (`assistant::dialogue::redact`): a listed name the dialogue hides stayed in the training data. Every
//! redaction of the evaluation tool goes through the dialogue's own function, one path.

#[test]
fn the_evaluation_tool_redacts_only_through_the_dialogue() {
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
