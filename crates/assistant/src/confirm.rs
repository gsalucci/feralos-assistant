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
    pub text: String,
    pub opened_at: u64,
    pub destructive: bool,
}

impl Confirmation {
    pub fn open(
        _cat: &Catalog,
        _call: &Call,
        _inputs: &ConfirmInputs<'_>,
        _now: u64,
    ) -> Confirmation {
        todo!()
    }

    /// Take the record: it is gone whatever the outcome.
    pub fn answer(
        self,
        _cat: &Catalog,
        _input: &str,
        _inputs: &ConfirmInputs<'_>,
        _now: u64,
    ) -> Verdict {
        todo!()
    }
}
