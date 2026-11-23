//! The data rules of the contract, each a function of the catalog that returns what it finds wrong.

use crate::catalog::Catalog;

pub type Rule = fn(&Catalog) -> Vec<String>;

pub const RULES: &[(&str, Rule)] = &[];

pub fn check_all(cat: &Catalog) -> Vec<String> {
    RULES
        .iter()
        .flat_map(|(name, f)| f(cat).into_iter().map(move |m| format!("{name}: {m}")))
        .collect()
}
