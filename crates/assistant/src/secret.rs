//! The secret path, redaction (item 5 of "Prompt injection"): skeleton for the acceptance tests.

use std::collections::BTreeSet;

use crate::catalog::Catalog;

/// The closed vocabulary a redacted request may keep.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    pub words: BTreeSet<String>,
    pub plain: BTreeSet<String>,
    pub cues: BTreeSet<String>,
}

impl Vocabulary {
    pub fn of_catalog(_cat: &Catalog) -> Vocabulary {
        Vocabulary::default()
    }
    pub fn explicit(_words: &[&str], _stopwords: &[&str], _cues: &[&str]) -> Vocabulary {
        Vocabulary::default()
    }
    pub fn with_words(self, _extra: &[&str]) -> Vocabulary {
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Redaction {
    pub lines: Vec<String>,
    pub cue_found: bool,
}

pub fn is_cue_word(_word: &str, _vocab: &Vocabulary) -> bool {
    false
}

pub fn redact(lines: &[String], _vocab: &Vocabulary, _names: &[String]) -> Redaction {
    Redaction {
        lines: lines.to_vec(),
        cue_found: false,
    }
}
