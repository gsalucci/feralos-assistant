//! Words of an action and the pairs of actions whose words overlap.

use std::collections::BTreeSet;

use crate::catalog::{ActionInfo, Catalog, Kind, Segment};

/// The Jaccard overlap at which two actions are a similar pair (frozen by the contract).
pub const SIMILAR_AT: f64 = 0.6;

fn words(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

/// Template words and cue words, lowercased, minus the stopwords.
pub fn action_words(cat: &Catalog, action: &ActionInfo) -> BTreeSet<String> {
    let mut all: BTreeSet<String> = BTreeSet::new();
    for s in action
        .segments
        .iter()
        .chain(action.alt.iter().flat_map(|(_, s)| s))
    {
        if let Segment::Text(t) = s {
            all.extend(words(t));
        }
    }
    for a in &action.args {
        all.extend(a.cues.iter().cloned());
        if let Kind::Choice(cs) = &a.kind {
            for c in cs {
                all.extend(c.cues.iter().cloned());
            }
        }
    }
    all.retain(|w| !cat.stopwords.contains(w));
    all
}

/// Pairs `(a, b)` of one module, in tool-list order, one per line of `data/templates/similar-pairs.txt`.
pub fn similar_pairs(cat: &Catalog) -> Vec<(String, String)> {
    let sets: Vec<BTreeSet<String>> = cat.actions().iter().map(|a| action_words(cat, a)).collect();
    let mut out = Vec::new();
    for i in 0..sets.len() {
        for j in i + 1..sets.len() {
            let both = sets[i].intersection(&sets[j]).count();
            let either = sets[i].union(&sets[j]).count();
            let same_module = cat.actions()[i].module == cat.actions()[j].module;
            if same_module && either > 0 && both as f64 / either as f64 >= SIMILAR_AT {
                out.push((cat.actions()[i].name.clone(), cat.actions()[j].name.clone()));
            }
        }
    }
    out
}

/// The text of the similar-pairs file.
pub fn similar_pairs_file(cat: &Catalog) -> String {
    let mut s = String::from(
        "# Pairs of actions whose template and cue words overlap by at least 0.6 (Jaccard), computed\n\
         # by code: `assistant similar-pairs`. A request that lands on either one is a choice between them.\n",
    );
    for (a, b) in similar_pairs(cat) {
        s.push_str(&format!("{a} {b}\n"));
    }
    s
}
