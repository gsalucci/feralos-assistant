//! Integrity checks of the test set (acceptance scenario 3) and the family computation.

use std::collections::BTreeMap;

use toolgen::ToolList;

use crate::case::Case;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ViolationKind {
    /// A line that is not a case, or a case with a wrong shape or matcher.
    Malformed,
    /// A module, action or parameter that is not in the tool list.
    UnknownName,
    /// The expected action (a representative instance of its matchers) does not deserialize
    /// into `ursine_api::Action`.
    NotDeserializable,
    /// Two cases with one `id` in one file.
    DuplicateId,
    /// The stored `family` differs from the computed one.
    StoredFamilyMismatch,
    FamilyInBothFiles,
    /// Same module, action and target template in both files.
    TemplateInBothFiles,
    /// Same module and action, template word sets with Jaccard similarity 0.8 or more.
    TemplateTooSimilar,
    /// The same normalized request (words sorted) in both files.
    RequestInBothFiles,
    /// Request word sets with Jaccard similarity 0.8 or more.
    RequestTooSimilar,
    /// Total, `act`, `none` or `ambiguous` count differs from the shares.
    WrongCount,
    /// A module has fewer `act` cases than its minimum.
    ActBelowMinimum,
    /// A module's `act` count differs from [`act_allocation`].
    ActAllocationMismatch,
    /// A module with a required-argument action has fewer `ambiguous` cases than the minimum.
    AmbiguousBelowMinimum,
    /// A module with a non-read-only action has no `act` case.
    ModuleWithoutAct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub kind: ViolationKind,
    pub detail: String,
}

/// The size rule of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shares {
    pub total: usize,
    pub act: usize,
    pub none: usize,
    pub ambiguous: usize,
    /// Minimum `act` cases per module (every module of the tool list); `None` for no minimum.
    pub min_act_per_module: Option<usize>,
    /// The `act` count of every module must equal [`act_allocation`] (needs a minimum).
    pub proportional: bool,
    /// Minimum `ambiguous` cases per module that has a required argument.
    pub min_ambiguous_per_module: usize,
}

/// `test.jsonl`: 500 cases, 350 act, 75 none, 75 ambiguous; at least 10 act per module, the rest
/// in proportion to the number of actions; at least 2 ambiguous per module with a required argument.
pub const TEST_SHARES: Shares = Shares {
    total: 500,
    act: 350,
    none: 75,
    ambiguous: 75,
    min_act_per_module: Some(10),
    proportional: true,
    min_ambiguous_per_module: 2,
};

/// `dev.jsonl`: 200 cases, 140 act, 30 none, 30 ambiguous; at least 1 ambiguous per module with a
/// required argument. No per-module `act` minimum beyond [`check_shares`]'s `ModuleWithoutAct`.
pub const DEV_SHARES: Shares = Shares {
    total: 200,
    act: 140,
    none: 30,
    ambiguous: 30,
    min_act_per_module: None,
    proportional: false,
    min_ambiguous_per_module: 1,
};

/// Parse and check a whole cases file against the tool list: every line parses, every matcher is
/// well formed, module, action and parameter names exist, the expected action (each `exact` value,
/// the first `any_of` value, `set` as the array, `free` as `"x"`) deserializes into
/// `ursine_api::Action`, an ask names a parameter of its module, and ids are unique in the file.
pub fn check_file(_text: &str, _tools: &ToolList) -> Vec<Violation> {
    todo!("check a cases file")
}

/// The family of every case, in order, computed over exactly these cases (union and find over the
/// shared spellings). Rules: "Split by family" of the plan.
pub fn compute_families(_cases: &[Case], _tools: &ToolList) -> Vec<String> {
    todo!("compute families")
}

/// The target template of every case, in order ("Split by family": normalize, replace the target
/// spellings of the case and of every case joined to it, longest first, whole words only, by
/// the word `<target>`).
pub fn compute_templates(_cases: &[Case], _tools: &ToolList) -> Vec<String> {
    todo!("compute templates")
}

/// One violation per case whose stored `family` differs from the computed one.
pub fn check_stored_families(_cases: &[Case], _tools: &ToolList) -> Vec<Violation> {
    todo!("compare stored and computed families")
}

/// Families, templates, template similarity, request words and request similarity between the
/// two files (the families are computed over the union of both).
pub fn check_split(_dev: &[Case], _test: &[Case], _tools: &ToolList) -> Vec<Violation> {
    todo!("check the split")
}

/// The `act` count of every module: `min` each, the rest in proportion to the number of actions
/// of the module in the tool list, by the largest remainder, ties to the module name that sorts
/// first. Sums to `total_act`.
pub fn act_allocation(
    _tools: &ToolList,
    _total_act: usize,
    _min: usize,
) -> BTreeMap<String, usize> {
    todo!("allocate act cases")
}

/// Counts, per-module minimums, the allocation and the coverage rules, for one file.
pub fn check_shares(_cases: &[Case], _tools: &ToolList, _shares: &Shares) -> Vec<Violation> {
    todo!("check the shares")
}
