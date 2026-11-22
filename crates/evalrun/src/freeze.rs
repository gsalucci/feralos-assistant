//! The freeze rule of `test.jsonl`.

use crate::case::Case;

/// Lowercase hexadecimal SHA-256.
pub fn sha256_hex(_bytes: &[u8]) -> String {
    todo!("hash")
}

/// `test.sha256` holds the hash as its first whitespace separated token.
pub fn hash_matches(_file: &[u8], _recorded: &str) -> bool {
    todo!("compare")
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
pub fn decide(_cases_bytes: &[u8], _cases: &[Case], _test_text: &str, _recorded: &str) -> Decision {
    todo!("decide")
}
