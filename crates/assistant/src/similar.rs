//! Words of an action and the pairs of actions whose words overlap.

use std::collections::BTreeSet;

use crate::catalog::{ActionInfo, Catalog};

/// The Jaccard overlap at which two actions are a similar pair (frozen by the contract).
pub const SIMILAR_AT: f64 = 0.6;

/// Template words and cue words, lowercased, minus the stopwords.
pub fn action_words(_cat: &Catalog, _action: &ActionInfo) -> BTreeSet<String> {
    todo!()
}

/// Pairs `(a, b)` in tool-list order, one per line of `data/templates/similar-pairs.txt`.
pub fn similar_pairs(_cat: &Catalog) -> Vec<(String, String)> {
    todo!()
}

/// The text of the similar-pairs file.
pub fn similar_pairs_file(_cat: &Catalog) -> String {
    todo!()
}
