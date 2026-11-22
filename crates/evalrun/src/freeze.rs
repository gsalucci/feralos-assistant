//! The freeze rule of `test.jsonl`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::case::Case;
use crate::normalize::normalize_request;

/// Lowercase hexadecimal SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// `test.sha256` holds the hash as its first whitespace separated token.
pub fn hash_matches(file: &[u8], recorded: &str) -> bool {
    recorded
        .split_whitespace()
        .next()
        .is_some_and(|h| h.eq_ignore_ascii_case(&sha256_hex(file)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// No case of the file is in the test set: run, log nothing.
    Free,
    /// The bytes hash to the recorded value (whatever the file name): run, log a line.
    Frozen { hash: String },
    /// A case whose normalized request is in the test set, but the bytes differ: refuse.
    Refuse(String),
}

/// Decide by content: `cases_bytes` is the file to run, `cases` its parsed cases, `test_text` the
/// frozen `test.jsonl`, `recorded` the contents of `test.sha256`.
pub fn decide(cases_bytes: &[u8], cases: &[Case], test_text: &str, recorded: &str) -> Decision {
    if hash_matches(cases_bytes, recorded) {
        return Decision::Frozen {
            hash: sha256_hex(cases_bytes),
        };
    }
    let frozen: BTreeSet<String> = test_text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| v["request"].as_str().map(normalize_request))
        .collect();
    match cases
        .iter()
        .find(|c| frozen.contains(&normalize_request(&c.request)))
    {
        Some(c) => Decision::Refuse(format!(
            "case {} (`{}`) is in the frozen test set but this file is not the frozen file",
            c.id, c.request
        )),
        None => Decision::Free,
    }
}
