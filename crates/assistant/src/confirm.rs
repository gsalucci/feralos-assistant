//! A bound confirmation: one record, used once, void on anything else.

use crate::catalog::{Call, Catalog};
use crate::render::ConfirmInputs;

/// The seconds after which an open confirmation is void (set by the owner only).
pub const CONFIRM_SECONDS: u64 = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Void {
    OtherMessage,
    Expired,
    TextChanged,
    WrongString,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The confirming event: the call to run (ursine's socket is the caller's business).
    Run(Call),
    NotThis,
    Rephrase,
    Void(Void),
}

#[derive(Debug, Clone)]
pub struct Confirmation {
    pub call: Call,
    /// The exact text the confirmation is bound to.
    pub text: String,
    pub opened_at: u64,
    pub destructive: bool,
}

impl Confirmation {
    pub fn open(cat: &Catalog, call: &Call, inputs: &ConfirmInputs<'_>, now: u64) -> Confirmation {
        Confirmation {
            call: call.clone(),
            text: cat.confirmation_body(call, inputs),
            opened_at: now,
            destructive: cat.action(&call.action).is_some_and(|a| a.destructive),
        }
    }

    /// Take the record: it is gone whatever the outcome. In order: the time, the text as the
    /// lists read now render it, then the message.
    pub fn answer(
        self,
        cat: &Catalog,
        input: &str,
        inputs: &ConfirmInputs<'_>,
        now: u64,
    ) -> Verdict {
        if now.saturating_sub(self.opened_at) >= CONFIRM_SECONDS {
            return Verdict::Void(Void::Expired);
        }
        if cat.confirmation_body(&self.call, inputs) != self.text {
            return Verdict::Void(Void::TextChanged);
        }
        let word = |key: &str| input.trim().to_lowercase() == cat.say(key, &[]);
        if self.destructive {
            // by code point, nothing trimmed and no case folding
            if cat.expected_typed(&self.call).is_some_and(|t| t == input) {
                return Verdict::Run(self.call);
            }
            return if word("word_not_this") {
                Verdict::NotThis
            } else if word("word_rephrase") {
                Verdict::Rephrase
            } else {
                Verdict::Void(Void::WrongString)
            };
        }
        if word("word_do_it") {
            Verdict::Run(self.call)
        } else if word("word_not_this") {
            Verdict::NotThis
        } else if word("word_rephrase") {
            Verdict::Rephrase
        } else {
            Verdict::Void(Void::OtherMessage)
        }
    }
}
