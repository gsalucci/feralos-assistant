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
}

/// Fixed lists, for tests and for the command line driver.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaticLists(pub BTreeMap<String, Vec<ListEntry>>);

impl SystemLists for StaticLists {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        self.0.get(key).cloned()
    }
}
