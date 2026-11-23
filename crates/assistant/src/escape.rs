//! Fencing and escaping of values: the only way a value reaches the person.
//!
//! The delimiters are U+2039 and U+203A. Inside a fence a character is written `\u{HEX}`
//! (uppercase, no padding) when it is a delimiter, a backslash, a control character, a format
//! character (the direction changers among them), a line or paragraph separator, or, as the mode
//! says, a non-ASCII character. The escape never holds a delimiter and a literal backslash is
//! always escaped, so an escape and a real character cannot look alike.

use std::collections::HashSet;

use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_script::{Script, UnicodeScript};

pub const OPEN: char = '\u{2039}';
pub const CLOSE: char = '\u{203A}';

/// Which non-ASCII characters a value shows as `\u{HEX}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonAscii {
    Never,
    Always,
    /// A character whose script is not this one (Common and Inherited excepted), and every
    /// non-ASCII character of a value that mixes two or more scripts.
    OutsideScript(Script),
}

fn always_escaped(c: char) -> bool {
    c == OPEN
        || c == CLOSE
        || c == '\\'
        || c.is_control()
        || (c != ' ' && invisible_or_unprintable(c))
}

/// Characters that show as nothing, or as a look-alike of another character, even though they
/// are not control characters: format characters, separators (no-break space and the other
/// spaces), combining marks (the combining grapheme joiner, variation selectors), unassigned and
/// private-use code points, and the blank fillers that carry no general category of their own.
fn invisible_or_unprintable(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::Format
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
            | GeneralCategory::SpaceSeparator
            | GeneralCategory::NonspacingMark
            | GeneralCategory::EnclosingMark
            | GeneralCategory::PrivateUse
            | GeneralCategory::Unassigned
            | GeneralCategory::Surrogate
    ) || matches!(
        c,
        '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}'
    )
}

fn is_neutral(s: Script) -> bool {
    matches!(s, Script::Common | Script::Inherited)
}

/// `escape`, and also the characters in `extra` (the separators of a list).
pub fn escape_with(value: &str, mode: NonAscii, extra: &[char]) -> String {
    let scripts: HashSet<Script> = value
        .chars()
        .map(|c| c.script())
        .filter(|s| !is_neutral(*s))
        .collect();
    let mixed = scripts.len() >= 2;
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        let non_ascii = !c.is_ascii()
            && match mode {
                NonAscii::Never => false,
                NonAscii::Always => true,
                NonAscii::OutsideScript(usual) => {
                    mixed || (!is_neutral(c.script()) && c.script() != usual)
                }
            };
        if always_escaped(c) || non_ascii || extra.contains(&c) {
            out.push_str(&format!("\\u{{{:X}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

pub fn escape(value: &str, mode: NonAscii) -> String {
    escape_with(value, mode, &[])
}

/// `‹` escaped value `›`.
pub fn fence(value: &str, mode: NonAscii) -> String {
    format!("{OPEN}{}{CLOSE}", escape(value, mode))
}

pub fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        if chars.next() != Some('u') || chars.next() != Some('{') {
            return Err("a backslash that starts no \\u{HEX} escape".into());
        }
        let mut hex = String::new();
        loop {
            match chars.next() {
                Some('}') => break,
                Some(h) if h.is_ascii_hexdigit() && hex.len() < 6 => hex.push(h),
                _ => return Err("a broken \\u{HEX} escape".into()),
            }
        }
        let cp = u32::from_str_radix(&hex, 16).map_err(|_| "an empty \\u{} escape".to_string())?;
        out.push(char::from_u32(cp).ok_or_else(|| format!("U+{cp:X} is no character"))?);
    }
    Ok(out)
}
