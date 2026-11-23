//! A keyword router: ranks the modules for a request by BM25 over each module's text, with no
//! model call. The text of a module is its description line (step one's prompt), its action names
//! and its parameter names; `Text::Full` adds the first sentence of every action description.

use std::collections::HashMap;

use rust_stemmers::{Algorithm, Stemmer};
use toolgen::ToolList;

use crate::grade::module_names;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    /// Description line, action names, parameter names.
    Names,
    /// `Names` plus the first sentence of each action description.
    Full,
}

/// Words that carry no module information: the standard English stop words (the Snowball list, less
/// its contractions) and the request fillers `show` and `please`. Measured against the 24-word list
/// this replaced, on the development cases: docs/designs/routed-strategy.md.
const STOP: [&str; 126] = [
    "the",
    "a",
    "an",
    "to",
    "of",
    "my",
    "me",
    "i",
    "is",
    "for",
    "and",
    "in",
    "on",
    "it",
    "what",
    "how",
    "please",
    "show",
    "can",
    "you",
    "this",
    "that",
    "with",
    "all",
    "myself",
    "we",
    "our",
    "ours",
    "ourselves",
    "your",
    "yours",
    "yourself",
    "yourselves",
    "he",
    "him",
    "his",
    "himself",
    "she",
    "her",
    "hers",
    "herself",
    "its",
    "itself",
    "they",
    "them",
    "their",
    "theirs",
    "themselves",
    "whom",
    "these",
    "those",
    "am",
    "are",
    "was",
    "were",
    "be",
    "been",
    "being",
    "have",
    "has",
    "had",
    "having",
    "do",
    "does",
    "did",
    "doing",
    "but",
    "if",
    "or",
    "because",
    "as",
    "until",
    "while",
    "about",
    "against",
    "between",
    "into",
    "through",
    "during",
    "before",
    "after",
    "above",
    "below",
    "from",
    "up",
    "down",
    "out",
    "off",
    "over",
    "under",
    "again",
    "further",
    "then",
    "once",
    "here",
    "there",
    "when",
    "where",
    "why",
    "both",
    "each",
    "few",
    "more",
    "most",
    "other",
    "some",
    "such",
    "no",
    "nor",
    "not",
    "only",
    "own",
    "same",
    "so",
    "than",
    "too",
    "very",
    "s",
    "t",
    "will",
    "just",
    "don",
    "should",
    "now",
    "by",
    "at",
];

/// Lowercase words of a text; underscores and punctuation split, words are stemmed with the Snowball
/// English stemmer, so a plural, a singular and an `ing` or `ed` form meet.
pub fn terms(text: &str) -> Vec<String> {
    let stemmer = Stemmer::create(Algorithm::English);
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(|w| {
            let stem = stemmer.stem(w);
            // Snowball drops the plural `s` of `alias` and `lens` (`alia`, `len`) but not of
            // `aliases` and `lenses` (`alias`, `lens`), so a stem that still ends in `s` loses it too.
            match stem.strip_suffix('s') {
                Some(rest) if rest.len() > 2 => rest.to_string(),
                _ => stem.into_owned(),
            }
        })
        .collect()
}

/// Words people use for a module that its description and action texts lack: lines
/// `module: word word`, one data file (`data/router-synonyms.txt`), compiled in.
const SYNONYMS: &str = include_str!("../../../data/router-synonyms.txt");

/// `(module, description line)` of step one's prompt: the lines `name: description` whose name is a
/// module (or `none`). A module's synonyms follow its description line.
pub fn descriptions(step1: &str, tools: &ToolList) -> Vec<(String, String)> {
    let mut names = module_names(tools);
    names.push("none".into());
    step1
        .lines()
        .filter_map(|l| l.split_once(": "))
        .filter(|(n, _)| names.iter().any(|m| m == n))
        .map(|(n, d)| (n.to_string(), format!("{d} {}", synonyms(n))))
        .collect()
}

/// The synonym words of `module`; empty when the file has no line for it.
fn synonyms(module: &str) -> &'static str {
    SYNONYMS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| {
            l.split_once(": ")
                .filter(|(m, _)| *m == module)
                .map(|(_, w)| w)
        })
        .unwrap_or("")
}

fn module_text(tools: &ToolList, descs: &[(String, String)], module: &str, text: Text) -> String {
    let mut out = descs
        .iter()
        .find(|(m, _)| m == module)
        .map(|(_, d)| d.clone())
        .unwrap_or_default();
    for t in tools.iter().filter(|t| t.module == module) {
        out.push(' ');
        out.push_str(&t.action);
        for p in &t.params {
            out.push(' ');
            out.push_str(&p.name);
        }
        if text == Text::Full {
            out.push(' ');
            out.push_str(
                t.description
                    .split_once(". ")
                    .map_or(&t.description, |h| h.0),
            );
        }
    }
    out
}

/// The modules (not `none`), best first, with their BM25 scores (k1 1.2, b 0.75). Equal scores
/// keep the module order of the tool list.
pub fn rank(
    tools: &ToolList,
    descs: &[(String, String)],
    request: &str,
    text: Text,
) -> Vec<(String, f64)> {
    let docs: Vec<(String, Vec<String>)> = module_names(tools)
        .into_iter()
        .map(|m| {
            let t = terms(&module_text(tools, descs, &m, text));
            (m, t)
        })
        .collect();
    let n = docs.len() as f64;
    let avg = docs.iter().map(|d| d.1.len()).sum::<usize>() as f64 / n;
    let mut df: HashMap<&str, f64> = HashMap::new();
    for (_, d) in &docs {
        let mut seen: Vec<&str> = d.iter().map(String::as_str).collect();
        seen.sort_unstable();
        seen.dedup();
        for t in seen {
            *df.entry(t).or_default() += 1.0;
        }
    }
    let query = terms(request);
    let mut scored: Vec<(String, f64)> = docs
        .iter()
        .map(|(m, d)| {
            let score = query
                .iter()
                .map(|q| {
                    let tf = d.iter().filter(|t| *t == q).count() as f64;
                    let df = df.get(q.as_str()).copied().unwrap_or(0.0);
                    let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                    idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * d.len() as f64 / avg))
                })
                .sum();
            (m.clone(), score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored
}

#[cfg(test)]
mod tests {
    use super::terms;

    /// A plural and its singular must give the same terms, because the router matches terms by
    /// equality: the hand stemmer this replaced split these (`themes` gave `them`, `theme` stayed).
    #[test]
    fn plural_and_singular_stem_alike() {
        for (a, b) in [
            ("themes", "theme"),
            ("packages", "package"),
            ("services", "service"),
            ("boxes", "box"),
            ("processes", "process"),
            ("settings", "setting"),
            ("files", "file"),
            ("policies", "policy"),
            ("entries", "entry"),
            ("aliases", "alias"),
            ("cookies", "cookie"),
            ("lenses", "lens"),
            ("statuses", "status"),
            ("causes", "cause"),
            ("uses", "use"),
            ("viruses", "virus"),
            ("printers", "printer"),
            ("passwords", "password"),
            ("batteries", "battery"),
            ("addresses", "address"),
            ("networks", "network"),
        ] {
            assert_eq!(terms(a), terms(b), "{a} vs {b}");
        }
    }

    #[test]
    fn inflected_forms_meet() {
        for (a, b) in [
            ("installing", "install"),
            ("installed", "install"),
            ("mounted", "mount"),
        ] {
            assert_eq!(terms(a), terms(b), "{a} vs {b}");
        }
    }

    #[test]
    fn stop_words_and_punctuation_are_dropped() {
        assert_eq!(terms("Show me the Wi-Fi_status!"), terms("wi fi status"));
    }
}
