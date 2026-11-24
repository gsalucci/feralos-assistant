//! A result of ursine as text a person can read, instead of the data format it came in: an object
//! as `key: value` lines, a list of objects as a table, a text with its line breaks as lines.
//! Generic: nothing here knows an action. What comes out is still untrusted text; every line of
//! it goes through `crate::sanitize::frame` exactly as the raw result did. Never sent to a model.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::text::split_breaks;

const HINTS: &str = include_str!("../../../data/templates/results.json");

/// What `data/templates/results.json` says about results: data, read once.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hints {
    #[allow(dead_code)]
    version: u32,
    /// Answers of the daemon that only mean "nothing there", each with the plain sentence shown
    /// in its place.
    pub known_messages: Vec<Known>,
    /// By action name.
    pub actions: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    /// A part of the message of the daemon, as it writes it.
    pub holds: String,
    pub say: String,
}

pub fn hints() -> &'static Hints {
    static READ: OnceLock<Hints> = OnceLock::new();
    READ.get_or_init(|| serde_json::from_str(HINTS).expect("data/templates/results.json"))
}

/// The plain sentence for a message of the daemon that the data file knows.
pub fn known_message(message: &str) -> Option<&'static str> {
    let known = hints().known_messages.iter();
    known
        .filter(|k| message.contains(&k.holds))
        .map(|k| k.say.as_str())
        .next()
}

/// How a result is laid out for one screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The characters of a line of the screen; a table wider than this gives up columns.
    pub width: usize,
    /// The entries shown of a list that stands inside an object; `None`: all of them.
    pub first: Option<usize>,
}

/// Entries of a list inside a result that the first screen of the result shows.
pub const LIST_FIRST: usize = 10;

impl Layout {
    /// Every entry, no limit of width.
    pub const WHOLE: Layout = Layout {
        width: usize::MAX,
        first: None,
    };
}

/// The text of a result: read as JSON when it is an object or a list, else as it is.
pub fn readable(text: &str) -> String {
    laid_out(text, Layout::WHOLE)
}

/// As `readable`, for a screen: in an object the fields of one line come first and the lists
/// after them; a list inside an object is cut to its first entries under a line with its count
/// (`first`); a table wider than the screen gives up its widest column, again and again, and the
/// values of that column stand under each row with their field name.
pub fn laid_out(text: &str, layout: Layout) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(v @ (Value::Object(_) | Value::Array(_))) => {
            let mut out = Vec::new();
            block(&v, 0, layout, &mut out);
            out.join("\n")
        }
        Ok(Value::String(s)) => s,
        _ => text.to_string(),
    }
}

/// What an empty list reads as.
const NONE: &str = "none";

/// A value that fits on one line: a number, a flag, nothing, a text of one line, or a list of
/// those; `None` for anything that needs lines of its own.
fn cell(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some("-".into()),
        Value::Bool(_) | Value::Number(_) => Some(v.to_string()),
        Value::String(s) => (split_breaks(s).len() <= 1).then(|| s.clone()),
        Value::Array(items) if items.is_empty() => Some(NONE.into()),
        Value::Array(items) => items
            .iter()
            .map(|x| cell(x).filter(|_| !x.is_array()))
            .collect::<Option<Vec<_>>>()
            .map(|c| c.join(", ")),
        Value::Object(_) => None,
    }
}

/// One field: on its line when its value fits there, else under its key, indented. A list
/// longer than `layout.first` shows that many entries under a line with its count.
fn field(key: &str, v: &Value, indent: usize, layout: Layout, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    let cut = match (v, layout.first) {
        (Value::Array(items), Some(first)) if items.len() > first => Some((items, first)),
        _ => None,
    };
    if let Some((items, first)) = cut {
        let head = format!("{pad}{} {key}, the first {first}:", items.len());
        let shown = Value::Array(items[..first].to_vec());
        match cell(&shown) {
            Some(c) => out.push(format!("{head} {c}")),
            None => {
                out.push(head);
                block(&shown, indent + 2, layout, out);
            }
        }
        return;
    }
    match (cell(v), v) {
        (Some(c), _) => out.push(format!("{pad}{key}: {c}")),
        (None, Value::String(s)) => {
            out.push(format!("{pad}{key}:"));
            out.extend(split_breaks(s).into_iter().map(|l| format!("{pad}  {l}")));
        }
        (None, _) => {
            out.push(format!("{pad}{key}:"));
            block(v, indent + 2, layout, out);
        }
    }
}

fn block(v: &Value, indent: usize, layout: Layout, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match v {
        Value::Object(o) if o.is_empty() => out.push(format!("{pad}-")),
        Value::Object(o) => {
            // the fields of one line first, so that a short answer does not scroll away
            let (short, long): (Vec<_>, Vec<_>) = o
                .iter()
                .partition(|(_, x)| cell(x).is_some() && x.as_array().is_none_or(Vec::is_empty));
            let fields = short.into_iter().chain(long);
            fields.for_each(|(k, x)| field(k, x, indent, layout, out))
        }
        Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_object) => {
            table(items, indent, layout, out)
        }
        Value::Array(items) if cell(v).is_none() => {
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push(format!("{pad}-"));
                }
                block(x, indent, layout, out);
            }
        }
        Value::String(s) => out.extend(split_breaks(s).into_iter().map(|l| format!("{pad}{l}"))),
        other => out.push(format!("{pad}{}", cell(other).unwrap_or_default())),
    }
}

/// A list of objects: one row per entry under a row of field names, for the fields that fit on a
/// line in every entry; any other field of an entry stands under its row. While the rows are
/// wider than the screen, the widest column leaves the table and stands under each row too.
fn table(items: &[Value], indent: usize, layout: Layout, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    let entries: Vec<&serde_json::Map<String, Value>> =
        items.iter().filter_map(Value::as_object).collect();
    let mut keys: Vec<&String> = Vec::new();
    for k in entries.iter().flat_map(|e| e.keys()) {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let fits = |k: &&String| {
        entries
            .iter()
            .all(|e| e.get(*k).is_none_or(|x| cell(x).is_some()))
    };
    let mut columns: Vec<&String> = keys.iter().copied().filter(fits).collect();
    let text = |e: &serde_json::Map<String, Value>, k: &String| {
        e.get(k).and_then(cell).unwrap_or_else(|| "-".into())
    };
    let width = |k: &String| {
        let cells = entries.iter().map(|e| text(e, k).chars().count());
        cells.chain([k.chars().count()]).max().unwrap_or(0)
    };
    let mut widths: Vec<usize> = columns.iter().map(|k| width(k)).collect();
    // the gutter of a result takes two characters of the line
    let room = layout
        .width
        .saturating_sub(indent + crate::sanitize::GUTTER.len());
    while columns.len() > 1 && widths.iter().sum::<usize>() + 2 * (columns.len() - 1) > room {
        let widest = (0..widths.len())
            .max_by_key(|&i| (widths[i], i))
            .unwrap_or(0);
        columns.remove(widest);
        widths.remove(widest);
    }
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|e| columns.iter().map(|k| text(e, k)).collect())
        .collect();
    let line = |cells: Vec<&str>| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c}{}", " ".repeat(w - c.chars().count())))
            .collect();
        format!("{pad}{}", padded.join("  ").trim_end())
    };
    if !columns.is_empty() {
        out.push(line(columns.iter().map(|c| c.as_str()).collect()));
    }
    for (e, row) in entries.iter().zip(&rows) {
        if columns.is_empty() {
            out.push(format!("{pad}-"));
        } else {
            out.push(line(row.iter().map(String::as_str).collect()));
        }
        for (k, x) in e.iter().filter(|(k, _)| !columns.contains(k)) {
            field(k, x, indent + 2, layout, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_is_lines_a_list_of_objects_a_table_and_a_text_keeps_its_lines() {
        let users = r#"{"users": [
            {"uid": 1000, "name": "skea999", "fullname": "", "groups": ["lp", "wheel"]},
            {"uid": 1001, "name": "fatest1", "fullname": "Fa Test", "groups": []}]}"#;
        assert_eq!(
            readable(users),
            "users:\n  uid   name     fullname  groups\n  1000  skea999            lp, wheel\n  1001  fatest1  Fa Test   none"
        );
        let config = r#"{"path": "/etc/niri.kdl", "text": "input {\n    keyboard\n}", "ok": true, "none": null}"#;
        assert_eq!(
            readable(config),
            "path: /etc/niri.kdl\nok: true\nnone: -\ntext:\n  input {\n      keyboard\n  }"
        );
        // a field that needs lines of its own stands under its row; an entry of another kind too
        let nested = r#"[{"name": "a", "zone": {"ports": [1, 2]}}, {"name": "b", "zone": {}}]"#;
        assert_eq!(
            readable(nested),
            "name\na\n  zone:\n    ports: 1, 2\nb\n  zone:\n    -"
        );
        assert_eq!(readable(r#"[[1, 2], "x"]"#), "1, 2\n-\nx");
        // what is no object and no list is shown as it came
        assert_eq!(
            readable("lpstat: No destinations added."),
            "lpstat: No destinations added."
        );
        assert_eq!(readable("12"), "12");
        assert_eq!(readable(r#""two\nlines""#), "two\nlines");
    }

    #[test]
    fn short_fields_come_first_lists_are_cut_with_their_count_and_an_empty_list_reads_none() {
        let profiles: Vec<Value> = (1..=148)
            .map(|i| serde_json::json!({"name": format!("profile{i}"), "mode": "enforce"}))
            .collect();
        let state = serde_json::json!({"profiles": profiles, "enabled": true, "mounted": true,
            "names": (1..=12).map(|i| format!("n{i}")).collect::<Vec<_>>(), "scanners": []});
        let layout = Layout {
            width: 80,
            first: Some(LIST_FIRST),
        };
        let text = laid_out(&state.to_string(), layout);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[..4],
            [
                "enabled: true",
                "mounted: true",
                "scanners: none",
                "148 profiles, the first 10:"
            ]
        );
        assert_eq!(lines[4..6], ["  name       mode", "  profile1   enforce"]);
        assert_eq!(
            lines[14..],
            [
                "  profile10  enforce",
                "12 names, the first 10: n1, n2, n3, n4, n5, n6, n7, n8, n9, n10"
            ]
        );
        // the whole result holds every entry
        assert_eq!(
            readable(&state.to_string()).lines().count(),
            2 + 1 + 1 + 1 + 148 + 1
        );
    }

    #[test]
    fn a_table_wider_than_the_screen_puts_its_widest_columns_under_each_row() {
        let rows = serde_json::json!([
            {"time": "10:01", "unit": "sshd", "line": "x".repeat(300)},
            {"time": "10:02", "unit": "cron", "line": "short"}]);
        let layout = Layout {
            width: 60,
            first: None,
        };
        let text = laid_out(&rows.to_string(), layout);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[..2], ["time   unit", "10:01  sshd"]);
        assert_eq!(lines[2], format!("  line: {}", "x".repeat(300)));
        assert_eq!(lines[3..], ["10:02  cron", "  line: short"]);
        // the same rows on a screen that is wide enough stay one table
        assert_eq!(readable(&rows.to_string()).lines().count(), 3);
    }
}
