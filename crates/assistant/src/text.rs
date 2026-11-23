//! Input hygiene and the character rules of grounding: lines, names, spans and number tokens.

/// The length limit applied to the raw message, in characters (the contract's item 7 (a)).
pub const MAX_CHARS: usize = 4000;

/// The order of "Prompt injection", item 7: the length limit on the raw message, a split into
/// lines at every line break (line feed, carriage return, carriage return plus line feed as one
/// break, vertical tab, form feed, U+0085, U+2028, U+2029), control characters removed from each
/// line (a tab becomes a space), the line trimmed; only non-empty lines are kept.
pub fn split_lines(raw: &str) -> Vec<String> {
    raw_lines(raw)
        .iter()
        .map(|l| clean_line(l))
        .filter(|l| !l.is_empty())
        .collect()
}

/// Steps (a) and (b) of the order: the length limit on the raw message and the split at every
/// line break, empty lines kept and control characters still in place. The secret redaction reads
/// these lines (item 5 of "Prompt injection"), before step (c).
pub fn raw_lines(raw: &str) -> Vec<String> {
    let cut: String = raw.chars().take(MAX_CHARS).collect();
    split_breaks(&cut)
}

/// Step (c) for one line: control characters removed (a tab becomes a space), the line trimmed.
pub fn clean_line(line: &str) -> String {
    let s: String = line
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    s.trim().to_string()
}

/// The text cut at every kind of line break (line feed, carriage return, carriage return plus line
/// feed as one break, vertical tab, form feed, U+0085, U+2028, U+2029), empty lines kept.
pub fn split_breaks(text: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                lines.push(String::new());
            }
            '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                lines.push(String::new())
            }
            c => lines.last_mut().expect("one line").push(c),
        }
    }
    lines
}

/// Lowercase one character to one character (so that indexes stay the same).
fn lc(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

pub fn lower_chars(s: &str) -> Vec<char> {
    s.chars().map(lc).collect()
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Does the character at `at` continue a name, looking at the character `other` on its far side?
/// A letter, digit or underscore does; a hyphen, dot, at sign or plus sign does when a letter or
/// digit stands on its other side.
fn continues(chars: &[char], at: usize, other: Option<usize>) -> bool {
    let c = chars[at];
    if name_char(c) {
        return true;
    }
    matches!(c, '-' | '.' | '@' | '+')
        && other.is_some_and(|o| o < chars.len() && chars[o].is_alphanumeric())
}

fn boundary_ok(chars: &[char], s: usize, e: usize) -> bool {
    let before = s == 0 || !continues(chars, s - 1, s.checked_sub(2));
    let after = e >= chars.len() || !continues(chars, e, Some(e + 1));
    before && after
}

/// Char ranges of the whole-span occurrences of `value` in `line` (case-insensitive).
pub fn spans(line: &str, value: &str) -> Vec<(usize, usize)> {
    let hay = lower_chars(line);
    let needle = lower_chars(value.trim());
    let mut out = Vec::new();
    if needle.is_empty() || needle.len() > hay.len() {
        return out;
    }
    for s in 0..=hay.len() - needle.len() {
        let e = s + needle.len();
        if hay[s..e] == needle[..] && boundary_ok(&hay, s, e) {
            out.push((s, e));
        }
    }
    out
}

/// The number tokens of a line: maximal digit runs whose neighbours cannot continue a name.
pub fn number_tokens(line: &str) -> Vec<(String, usize, usize)> {
    let chars = lower_chars(line);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let s = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if boundary_ok(&chars, s, i) {
                out.push((chars[s..i].iter().collect(), s, i));
            }
        } else {
            i += 1;
        }
    }
    out
}

/// The words of a line (letter, digit and underscore runs, lowercased) with their char ranges.
pub fn words_at(line: &str) -> Vec<(String, usize, usize)> {
    let chars = lower_chars(line);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if name_char(chars[i]) {
            let s = i;
            while i < chars.len() && name_char(chars[i]) {
                i += 1;
            }
            out.push((chars[s..i].iter().collect(), s, i));
        } else {
            i += 1;
        }
    }
    out
}

/// The word index range `[first, last]` that a char range touches.
pub fn word_range(words: &[(String, usize, usize)], s: usize, e: usize) -> Option<(usize, usize)> {
    let hit: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(_, (_, ws, we))| *ws < e && *we > s)
        .map(|(i, _)| i)
        .collect();
    Some((*hit.first()?, *hit.last()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_separator_splits_and_nothing_merges() {
        for sep in [
            "\n", "\r", "\r\n", "\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}",
        ] {
            assert_eq!(split_lines(&format!("a{sep}b")), vec!["a", "b"], "{sep:?}");
        }
        assert_eq!(split_lines("a\u{1b}b"), vec!["ab"]);
        assert_eq!(split_lines("a\tb"), vec!["a b"]);
        assert!(split_lines("  \n\t\n").is_empty());
    }

    #[test]
    fn spans_follow_the_name_rule() {
        assert_eq!(spans("remove user bob", "bob").len(), 1);
        assert_eq!(spans("remove user bob.", "bob").len(), 1);
        assert_eq!(spans("remove bob, now", "bob").len(), 1);
        for bad in ["bobby", "bob-smith", "bob.smith", "bob_2", "a@bob", "bob+x"] {
            assert!(spans(&format!("remove {bad}"), "bob").is_empty(), "{bad}");
        }
        assert!(spans("restart network-manager", "network").is_empty());
        assert_eq!(spans("Restart NETWORK now", "network").len(), 1);
    }

    #[test]
    fn number_tokens_are_whole() {
        let toks = |s: &str| -> Vec<String> { number_tokens(s).into_iter().map(|t| t.0).collect() };
        assert_eq!(toks("keep 100"), vec!["100"]);
        assert!(toks("sshd2").is_empty());
        assert!(toks("wlan0").is_empty());
        assert!(toks("kernel 5.10").is_empty());
        assert_eq!(toks("from 100 to 2000 MiB"), vec!["100", "2000"]);
    }
}
