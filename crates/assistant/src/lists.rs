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

    /// What is read after this must come from the system as it is during this message, not from
    /// a copy kept from an earlier one: asked before a destructive confirmation is shown and at
    /// every confirming event. Lists that keep nothing have nothing to do.
    fn fresh(&self) {}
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
/// there are any, else the ones whose name holds one of the words, a name that begins with a
/// word first, then the shorter name.
pub fn matching(entries: &[ListEntry], words: &[String]) -> Vec<ListEntry> {
    let has = |e: &&ListEntry, test: fn(&str, &str) -> bool| {
        let name = e.name.to_lowercase();
        words.iter().any(|w| !w.is_empty() && test(&name, w))
    };
    let exact: Vec<ListEntry> = entries
        .iter()
        .filter(|e| has(e, |n, w| n == w))
        .cloned()
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let mut found: Vec<&ListEntry> = entries
        .iter()
        .filter(|e| has(e, |n, w| n.contains(w)))
        .collect();
    found.sort_by_key(|e| (!has(e, |n, w| n.starts_with(w)), e.name.chars().count()));
    found.into_iter().cloned().collect()
}
