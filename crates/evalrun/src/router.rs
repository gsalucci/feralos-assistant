//! A keyword router: ranks the modules for a request by BM25 over each module's text, with no
//! model call. The text of a module is its description line (step one's prompt), its action names
//! and its parameter names; `Text::Full` adds the first sentence of every action description.

use std::collections::HashMap;

use toolgen::ToolList;

use crate::grade::module_names;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    /// Description line, action names, parameter names.
    Names,
    /// `Names` plus the first sentence of each action description.
    Full,
}

const STOP: [&str; 24] = [
    "the", "a", "an", "to", "of", "my", "me", "i", "is", "for", "and", "in", "on", "it", "what",
    "how", "please", "show", "can", "you", "this", "that", "with", "all",
];

/// One word to its stem, so that a plural, a singular and an `ing` or `ed` form meet: the plural
/// ending goes first (`es` only after `ss`, `x`, `ch`, `sh`, `z`; else `s`, but not `ss`), then `ing`
/// or `ed`, then a final `e` (`themes` and `theme` both give `them`).
fn stem(w: &str) -> String {
    let mut w = w;
    if w.len() > 4 && w.ends_with("ies") {
        return format!("{}y", &w[..w.len() - 3]);
    }
    if w.len() > 3 {
        // `uses` and `ises` only on longer words, so `statuses` meets `status` (kept whole below)
        // and `causes` meets `cause`, while `uses` still meets `use`.
        if ["sses", "xes", "ches", "shes", "zes"]
            .iter()
            .any(|e| w.ends_with(e))
            || (w.len() > 5 && (w.ends_with("uses") || w.ends_with("ises")))
        {
            w = &w[..w.len() - 2];
        } else if w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is")
        {
            w = &w[..w.len() - 1];
        }
    }
    for e in ["ing", "ed"] {
        if w.len() > e.len() + 2 && w.ends_with(e) {
            w = &w[..w.len() - e.len()];
            break;
        }
    }
    if w.len() > 3 && w.ends_with('e') {
        w = &w[..w.len() - 1];
    }
    w.to_string()
}

/// Lowercase words of a text; underscores and punctuation split, words are stemmed.
pub fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(stem)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::terms;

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
            ("statuses", "status"),
            ("causes", "cause"),
            ("uses", "use"),
            ("viruses", "virus"),
        ] {
            assert_eq!(terms(a), terms(b), "{a} vs {b}");
        }
    }
}

/// `(module, description line)` of step one's prompt: the lines `name: description` whose name is a
/// module (or `none`).
pub fn descriptions(step1: &str, tools: &ToolList) -> Vec<(String, String)> {
    let mut names = module_names(tools);
    names.push("none".into());
    step1
        .lines()
        .filter_map(|l| l.split_once(": "))
        .filter(|(n, _)| names.iter().any(|m| m == n))
        .map(|(n, d)| (n.to_string(), d.to_string()))
        .collect()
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
