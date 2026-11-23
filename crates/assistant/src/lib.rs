//! The assistant for ursine, step 1 of `docs/designs/interaction-contract.md`: the templates, their
//! rendering and parsing back, and the guided form. No model, no network, no clock of its own.

pub mod catalog;
pub mod choose;
pub mod cli;
pub mod confirm;
pub mod dialogue;
pub mod escape;
pub mod form;
pub mod ground;
pub mod lists;
pub mod render;
pub mod router;
pub mod rules;
pub mod sanitize;
pub mod secret;
pub mod shape;
pub mod similar;
pub mod text;
pub mod unconf;
