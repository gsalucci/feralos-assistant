//! The assistant for ursine, step 1 of `docs/designs/interaction-contract.md`: the templates, their
//! rendering and parsing back, and the guided form; then the dialogue (step 2), the secret path and
//! the output sanitizer (step 3), and the real parts of step 4: ursine's socket (`socket`), the
//! model servers (`model`) and the terminal command (`chat`).

pub mod catalog;
pub mod chat;
pub mod choose;
pub mod composite;
pub mod cli;
pub mod confirm;
pub mod dialogue;
pub mod engine;
pub mod escape;
pub mod form;
pub mod ground;
pub mod help;
pub mod lists;
pub mod order;
pub mod model;
pub mod render;
pub mod result;
pub mod router;
pub mod runner;
pub mod recipe;
pub mod rules;
pub mod sanitize;
pub mod secret;
pub mod shape;
pub mod slots;
pub mod similar;
pub mod socket;
pub mod text;
pub mod unconf;
