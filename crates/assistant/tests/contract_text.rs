//! Round 1 review findings F001 to F008 of the plan: the sentences of
//! `docs/designs/interaction-contract.md` that close each gap stay in the document, and the sentences
//! they replaced do not come back.

fn doc() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/designs/interaction-contract.md"
    );
    std::fs::read_to_string(path)
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn has(d: &str, t: &str) -> bool {
    d.contains(&t.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[test]
fn review_round1_gaps_are_closed_in_the_plan() {
    let d = doc();
    for t in [
        "(b) **fails**: no candidate is certain", // F001
        "Certainty never stands on the word-overlap reading alone", // F001
        "A value of 0, or a value that is not a whole number, is refused at start", // F002
        "when the system's list cannot be read",  // F003
        "another embedding model file, another `embed_top`, `oos_floor` or `decline`", // F004
        "`data/paste-markers.json`; the hash of the embedding model's weights file", // F004
        "holds no action named in `data/runs-unconfirmed-ineligible.json`", // F005
        "at least 20 requests that no action serves", // F006
        "and **carried**",                        // F007
        "equal similarities are ordered by the action's position in the tool list", // F008
        "the cosine of the two vectors",          // F008
    ] {
        assert!(has(&d, t), "plan lacks: {t}");
    }
    for t in [
        "is not tested, and the figures of this document were measured with the",
        "embedding reading is not used (\"When is a candidate certain\", item 4)",
        "the list file holds none of the ten ineligible actions",
        "Each ends with its scenarios passing, reviewed before the next.",
    ] {
        assert!(!has(&d, t), "plan still says: {t}");
    }
}
