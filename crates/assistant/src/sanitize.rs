//! The one output sanitizer ("Output hygiene"): everything shown to the person that did not come
//! from the templates (results, error messages, names) goes through here. Control characters,
//! escape sequences, direction changers, zero-width and blank characters, line separators and the
//! fence delimiters become visible code points (`\u{HEX}`); a result is split at every kind of line
//! break and each line is printed behind a gutter the assistant's own screens never use, so a
//! result cannot share a line with a prompt or an option. Nothing here ever reaches a model.

use crate::escape::{escape, NonAscii};
use crate::text::split_breaks;

pub const GUTTER: &str = "| ";
/// Lines of one result that are shown; the rest is counted in one closing line.
pub const MAX_LINES: usize = 200;
/// Characters of one line that are shown.
pub const MAX_LINE_CHARS: usize = 400;

/// One line of untrusted text, safe inside a line of the assistant's own text: no line break, no
/// control character, nothing invisible. Letters of every script stay readable.
pub fn inline(s: &str) -> String {
    escape(s, NonAscii::Never)
}

fn one_line(line: &str) -> String {
    let total = line.chars().count();
    if total <= MAX_LINE_CHARS {
        return format!("{GUTTER}{}", inline(line));
    }
    let head: String = line.chars().take(MAX_LINE_CHARS).collect();
    format!(
        "{GUTTER}{} ... ({} more characters)",
        inline(&head),
        total - MAX_LINE_CHARS
    )
}

/// A multi-line result: every line behind the gutter, escaped, capped.
pub fn frame(text: &str) -> String {
    let mut lines = split_breaks(text);
    if lines.len() > 1 && lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let mut out: Vec<String> = lines.iter().take(MAX_LINES).map(|l| one_line(l)).collect();
    if lines.len() > MAX_LINES {
        out.push(format!(
            "{GUTTER}... ({} more lines)",
            lines.len() - MAX_LINES
        ));
    }
    out.join("\n")
}
