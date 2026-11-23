//! Fencing and escaping of values: the only way a value reaches the person.

use unicode_script::Script;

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

pub fn escape(_value: &str, _mode: NonAscii) -> String {
    todo!()
}

/// `‹` escaped value `›`.
pub fn fence(_value: &str, _mode: NonAscii) -> String {
    todo!()
}

pub fn unescape(_text: &str) -> Result<String, String> {
    todo!()
}
