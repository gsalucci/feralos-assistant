//! The one output sanitizer: skeleton for the acceptance tests.

pub const GUTTER: &str = "| ";
pub const MAX_LINES: usize = 200;
pub const MAX_LINE_CHARS: usize = 400;

/// One line of untrusted text, safe to put inside a line of the assistant's own text.
pub fn inline(s: &str) -> String {
    s.to_string()
}

/// A multi-line result: every line behind the gutter, nothing interpretable, capped.
pub fn frame(text: &str) -> String {
    text.to_string()
}
