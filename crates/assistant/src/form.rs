//! The guided form: module, then action, then one field at a time. No model, no network.

use serde_json::Value;

use crate::catalog::{Call, Catalog};
use crate::lists::SystemLists;
use crate::render::RenderOptions;

#[derive(Debug, Clone, PartialEq)]
pub struct FieldOption {
    pub label: String,
    pub value: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// Numbered modules; `names` are the module ids in order.
    Module { names: Vec<String> },
    /// Numbered actions of one module; `names` are the action names in order.
    Action { module: String, names: Vec<String> },
    /// One field. `part` is set for the second question of a compound field (`cursor`, `settings`).
    Field {
        action: String,
        arg: String,
        part: Option<String>,
        options: Vec<FieldOption>,
        optional: bool,
        hidden: bool,
    },
    /// The confirmation screen of a change.
    Confirm,
    /// The confirmation screen of a destructive change: a string must be typed.
    Typed,
    /// The request ended; the next answer starts the form again.
    Ended,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The confirming event happened: this is the call ursine would receive.
    WouldRun(Call),
    Cancelled,
    NotUnderstood,
    NotThis,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub text: String,
    pub prompt: Prompt,
    pub outcome: Option<Outcome>,
}

pub struct Form<'a> {
    _cat: &'a Catalog,
}

impl<'a> Form<'a> {
    pub fn new(_cat: &'a Catalog, _lists: Box<dyn SystemLists>, _opts: RenderOptions) -> Form<'a> {
        todo!()
    }

    pub fn set_lists(&mut self, _lists: Box<dyn SystemLists>) {
        todo!()
    }

    pub fn start(&mut self) -> Screen {
        todo!()
    }

    /// One message of the person; `now` is seconds on a clock the caller owns.
    pub fn answer(&mut self, _input: &str, _now: u64) -> Screen {
        todo!()
    }
}
