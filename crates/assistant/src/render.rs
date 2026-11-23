//! Rendering is code: action plus values to the sentence, and the sentence back to action and values.

use std::collections::BTreeSet;

use serde_json::Value;
use unicode_script::Script;

use crate::catalog::{Args, Call, Catalog};
use crate::lists::SystemLists;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderOptions {
    /// The script of the system's configured language.
    pub usual_script: Script,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            usual_script: Script::Latin,
        }
    }
}

/// What the parser read back.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub action: String,
    /// The arguments shown with a value (secret ones are never among them).
    pub args: Args,
    /// Secret arguments the sentence showed as `[hidden]`.
    pub hidden: BTreeSet<String>,
    /// Slots shown as `[name]`: no value.
    pub unset: BTreeSet<String>,
}

impl Catalog {
    /// The sentence of the action with its values fenced, secrets as `[hidden]`, slots without a
    /// value as `[name]`.
    pub fn render(&self, _call: &Call, _opts: &RenderOptions) -> String {
        todo!()
    }

    /// The one authored consequence line that applies to these values, if any.
    pub fn consequence_line(&self, _call: &Call) -> Option<String> {
        todo!()
    }

    /// `Showing: ` and the sentence.
    pub fn showing_line(&self, _call: &Call, _opts: &RenderOptions) -> String {
        todo!()
    }

    /// The call with its secret and derived arguments removed: what a sentence can show.
    pub fn visible(&self, _call: &Call) -> Call {
        todo!()
    }

    /// Fill the arguments that copy another one (`confirm_device`).
    pub fn complete(&self, _call: &Call) -> Call {
        todo!()
    }

    /// One line for the audit log: the sentence, masked. Never holds a secret value.
    pub fn audit_line(&self, _call: &Call, _opts: &RenderOptions) -> String {
        todo!()
    }

    /// The typed action as JSON for display, secret values replaced by `[hidden]`.
    pub fn masked_json(&self, _call: &Call) -> Value {
        todo!()
    }

    /// Cut a rendered sentence at the delimiters and look its skeleton up.
    pub fn parse(&self, _sentence: &str) -> Result<Parsed, String> {
        todo!()
    }

    /// The skeleton of every action: its sentence with each slot replaced by `{}`.
    pub fn skeleton(&self, _action: &str) -> String {
        todo!()
    }
}

/// What a confirmation screen needs besides the call.
pub struct ConfirmInputs<'a> {
    pub opts: RenderOptions,
    pub lists: &'a dyn SystemLists,
    /// The same change, with the same values, was the last one executed.
    pub repeat: bool,
}

impl Catalog {
    /// Everything a confirmation is bound to: sentence, consequence, dropped arguments, list
    /// notes, repeat line, and for a destructive action the notice and what to type.
    pub fn confirmation_body(&self, _call: &Call, _inputs: &ConfirmInputs<'_>) -> String {
        todo!()
    }

    /// What must be typed to confirm a destructive action, by code point.
    pub fn expected_typed(&self, _call: &Call) -> Option<String> {
        todo!()
    }
}
