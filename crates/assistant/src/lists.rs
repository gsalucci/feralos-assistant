//! Values the system can list (users, services, zones, printers): what the guided form offers.

use std::collections::BTreeMap;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct ListEntry {
    /// What the person sees and types.
    pub name: String,
    /// What goes into the action (the user's number for a user's name).
    pub value: Value,
}

pub trait SystemLists {
    /// The entries of the list `key` (`list_users.users`); `None` when the list cannot be had.
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>>;

    /// Reading a list now costs the person nothing: no login is still to be made (a password still to be asked), so a read
    /// does not interrupt. The redaction reads the lists only when this is true (`secret::redact_message`): it
    /// understands the request first and hides a word it cannot check, instead of asking the password for the check.
    fn ready(&self) -> bool {
        true
    }

    /// The system's own answer to a dry run of `call` (the call with `dry_run` true, which
    /// changes nothing); `None` when it cannot be had.
    fn preview(&self, _call: &crate::catalog::Call) -> Option<serde_json::Value> {
        None
    }

    /// What is read after this must come from the system as it is during this message, not from
    /// a copy kept from an earlier one: asked before a destructive confirmation is shown and at
    /// every confirming event. Lists that keep nothing have nothing to do.
    fn fresh(&self) {}

    /// What a recipe reads of the machine (programs, home folder, data folders), when this world runs recipes: the
    /// confirmation and the form's check resolve a recipe's values against it, the way the runner does.
    fn run_env(&self) -> Option<crate::slots::RunEnv> {
        None
    }
}

/// Fixed lists, for tests and for the command line driver.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaticLists(pub BTreeMap<String, Vec<ListEntry>>);

impl SystemLists for StaticLists {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        self.0.get(key).cloned()
    }
}

/// The entries these lowercase words point at: the entries named exactly by one of them when
/// there are any, else the ones whose name begins with a word or, for a word that is not marked
/// "beginning only", holds it; a name that begins with a word first, then the shorter name.
pub fn matching(entries: &[ListEntry], words: &[(String, bool)]) -> Vec<ListEntry> {
    let has = |e: &&ListEntry, test: fn(&str, &str, bool) -> bool| {
        let name = e.name.to_lowercase();
        words
            .iter()
            .any(|(w, begins)| !w.is_empty() && test(&name, w, *begins))
    };
    let exact = entries.iter().filter(|e| has(e, |n, w, _| n == w));
    let exact: Vec<ListEntry> = exact.cloned().collect();
    if !exact.is_empty() {
        return exact;
    }
    let begins = |n: &str, w: &str, _: bool| n.starts_with(w);
    let holds = |n: &str, w: &str, begins: bool| n.starts_with(w) || (!begins && n.contains(w));
    let mut found: Vec<&ListEntry> = entries.iter().filter(|e| has(e, holds)).collect();
    found.sort_by_key(|e| (!has(e, begins), e.name.chars().count()));
    found.into_iter().cloned().collect()
}
