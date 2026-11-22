//! Normalization, applied to both sides of every comparison.

use serde_json::Value;
use toolgen::Param;

use crate::case::Matcher;

/// What an argument is, for normalization (decided from the parameter name and type).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// Names (parameter named `name`, `package`, `service` or `zone`): lowercased, a trailing
    /// `.service`, `.socket` or `.timer` dropped.
    Name,
    /// Paths (parameter named `path`, `file`, `target` or `device`): never lowercased, repeated
    /// slashes collapsed, trailing slash dropped, a leading slash kept.
    Path,
    /// Integer types: a string of digits becomes a number.
    Number,
    Bool,
    /// Everything else: trimmed only.
    Text,
}

/// Kind of a parameter. `Option<T>`, `Vec<T>` and `Box<T>` are looked through: the kind is that
/// of the element.
pub fn param_kind(_param: &Param) -> ParamKind {
    todo!("classify a parameter")
}

/// Normalize one value (arrays element by element; non-strings other than numbers in strings
/// are returned unchanged). Trims first.
pub fn normalize_value(_kind: ParamKind, _value: &Value) -> Value {
    todo!("normalize one value")
}

/// Lowercase, punctuation removed (every character that is neither alphanumeric nor whitespace
/// is deleted, not replaced by a space), whitespace runs collapsed to one space, trimmed.
pub fn normalize_request(_request: &str) -> String {
    todo!("normalize a request")
}

/// `normalize_request` with the words joined by dashes.
pub fn request_slug(_request: &str) -> String {
    todo!("slug of a request")
}

/// Does the (already extracted) answer value satisfy the matcher, both sides normalized?
pub fn matches(_matcher: &Matcher, _kind: ParamKind, _value: &Value) -> bool {
    todo!("match one value")
}
