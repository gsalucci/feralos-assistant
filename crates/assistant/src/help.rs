//! The capability answer (`assistant_help`; `docs/designs/harness-next.md`, section 3): what the assistant can
//! do, in groups of everyday words with two example requests each, and the follow-ups that narrow it to
//! one group. All code and data (`help_groups` of the language file), no model, the same text every time.
//! (ursine has a module called `capabilities`, so the answer is never named after it.)

use crate::catalog::{Catalog, HelpGroup};

/// What a line that opens like a help question asks for.
#[derive(Debug)]
pub enum Ask<'a> {
    /// Everything.
    Everything,
    /// Only these groups (at least one).
    Groups(Vec<&'a HelpGroup>),
}

/// Lowercase words joined by single spaces: `Wi-Fi?` is `wi fi`.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Does `topic` (already plain) hold `phrase` as whole words?
fn holds(topic: &str, phrase: &str) -> bool {
    !phrase.is_empty() && format!(" {topic} ").contains(&format!(" {phrase} "))
}

/// The groups a follow-up topic names: by a topic word of the group, a module name (or a part of one,
/// `packages_apk` is `packages` and `apk`) or a module title as a whole.
pub fn matching<'a>(cat: &'a Catalog, topic: &str) -> Vec<&'a HelpGroup> {
    let topic = plain(topic);
    cat.help_groups
        .iter()
        .filter(|g| {
            g.topics.iter().any(|t| holds(&topic, &plain(t)))
                || g.modules.iter().any(|m| {
                    holds(&topic, &plain(m))
                        || m.split('_').any(|part| part.len() > 2 && holds(&topic, part))
                        || cat.module_labels.get(m).is_some_and(|l| holds(&topic, &plain(l)))
                })
        })
        .collect()
}

/// The group a module is in.
pub fn group_of<'a>(cat: &'a Catalog, module: &str) -> Option<&'a HelpGroup> {
    cat.help_groups.iter().find(|g| g.modules.iter().any(|m| m == module))
}

// shortcut: English connecting words in the code, move to the language pack when it gets lists of words
const CONNECTORS: [&str; 5] = ["with", "about", "for", "on", "regarding"];

/// Is this line a question about what the assistant can do, whole or narrowed? `help_phrases` of the language
/// file open it; `what can you do with wifi` and `help with disks` name a topic. A topic that names no group
/// asks for everything after `what can you do ...`, but not after `help ...` (`help with installing firefox`
/// is a request, not a question about the assistant).
pub fn ask<'a>(cat: &'a Catalog, line: &str) -> Option<Ask<'a>> {
    let line = plain(line);
    if cat.help_phrases.contains(&line) {
        return Some(Ask::Everything);
    }
    for phrase in &cat.help_phrases {
        let Some(rest) = line.strip_prefix(phrase.as_str()).and_then(|r| r.strip_prefix(' ')) else {
            continue;
        };
        let Some((connector, topic)) = rest.split_once(' ') else { continue };
        if !CONNECTORS.contains(&connector) {
            continue;
        }
        let groups = matching(cat, topic);
        return match (groups.is_empty(), phrase.as_str()) {
            (false, _) => Some(Ask::Groups(groups)),
            (true, "help") => None,
            (true, _) => Some(Ask::Everything),
        };
    }
    None
}

/// The answer: the opening line, each group as a heading and its examples, the closing line.
pub fn answer(cat: &Catalog, groups: &[&HelpGroup], filtered: bool) -> String {
    let mut lines = vec![cat.say("help_opening", &[])];
    for g in groups {
        lines.push(g.heading.clone());
        lines.extend(g.examples.iter().map(|e| format!("- {e}")));
    }
    lines.push(cat.say(if filtered { "help_closing_filtered" } else { "help_closing" }, &[]));
    lines.join("\n")
}

/// The answer to a line [`ask`] read.
pub fn reply_text(cat: &Catalog, ask: &Ask<'_>) -> String {
    match ask {
        Ask::Everything => answer(cat, &cat.help_groups.iter().collect::<Vec<_>>(), false),
        Ask::Groups(g) => answer(cat, g, true),
    }
}
