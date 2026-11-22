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

const INTEGERS: [&str; 12] = [
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
];

/// `Option<T>`, `Vec<T>` and `Box<T>` looked through, down to the element type.
fn element_type(ty: &str) -> &str {
    let mut ty = ty;
    while let Some(inner) = ["Option<", "Vec<", "Box<"]
        .iter()
        .find_map(|p| ty.strip_prefix(p))
        .and_then(|rest| rest.strip_suffix('>'))
    {
        ty = inner;
    }
    ty
}

/// Kind of a parameter. `Option<T>`, `Vec<T>` and `Box<T>` are looked through: the kind is that
/// of the element. The type decides first (numbers, booleans), then the parameter name.
pub fn param_kind(param: &Param) -> ParamKind {
    let ty = element_type(&param.ty);
    if INTEGERS.contains(&ty) {
        ParamKind::Number
    } else if ty == "bool" {
        ParamKind::Bool
    } else {
        match param.name.as_str() {
            "name" | "package" | "service" | "zone" => ParamKind::Name,
            "path" | "file" | "target" | "device" => ParamKind::Path,
            _ => ParamKind::Text,
        }
    }
}

fn normalize_string(kind: ParamKind, s: &str) -> Value {
    let s = s.trim();
    match kind {
        ParamKind::Name => {
            let lower = s.to_lowercase();
            let stem = [".service", ".socket", ".timer"]
                .iter()
                .find_map(|suffix| lower.strip_suffix(suffix))
                .unwrap_or(&lower);
            Value::from(stem)
        }
        ParamKind::Path => {
            let absolute = s.starts_with('/');
            let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
            let joined = parts.join("/");
            Value::from(if absolute {
                format!("/{joined}")
            } else {
                joined
            })
        }
        ParamKind::Number => s
            .parse::<u64>()
            .map(Value::from)
            .or_else(|_| s.parse::<i64>().map(Value::from))
            .unwrap_or_else(|_| Value::from(s)),
        ParamKind::Bool | ParamKind::Text => Value::from(s),
    }
}

/// Normalize one value (arrays element by element; non-strings other than numbers in strings
/// are returned unchanged). Trims first.
pub fn normalize_value(kind: ParamKind, value: &Value) -> Value {
    match value {
        Value::String(s) => normalize_string(kind, s),
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| normalize_value(kind, v)).collect())
        }
        other => other.clone(),
    }
}

/// Lowercase, punctuation removed (every character that is neither alphanumeric nor whitespace
/// is deleted, not replaced by a space), whitespace runs collapsed to one space, trimmed.
pub fn normalize_request(request: &str) -> String {
    let kept: String = request
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `normalize_request` with the words joined by dashes.
pub fn request_slug(request: &str) -> String {
    normalize_request(request).replace(' ', "-")
}

/// Does the (already extracted) answer value satisfy the matcher, both sides normalized?
pub fn matches(matcher: &Matcher, kind: ParamKind, value: &Value) -> bool {
    let got = normalize_value(kind, value);
    let same = |want: &Value| normalize_value(kind, want) == got;
    match matcher {
        Matcher::Exact(want) => same(want),
        Matcher::AnyOf(wants) => wants.iter().any(same),
        Matcher::Free => match &got {
            Value::Null => false,
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            _ => true,
        },
        Matcher::Set(wants) => {
            let Value::Array(items) = &got else {
                return false;
            };
            let sorted = |v: &[Value]| {
                let mut keys: Vec<String> = v.iter().map(Value::to_string).collect();
                keys.sort();
                keys
            };
            let wants: Vec<Value> = wants.iter().map(|w| normalize_value(kind, w)).collect();
            sorted(items) == sorted(&wants)
        }
    }
}
