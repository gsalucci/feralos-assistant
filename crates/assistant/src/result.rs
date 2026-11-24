//! A result of ursine as text a person can read, instead of the data format it came in: an object
//! as `key: value` lines, a list of objects as a table, a text with its line breaks as lines.
//! Generic: nothing here knows an action. What comes out is still untrusted text; every line of
//! it goes through `crate::sanitize::frame` exactly as the raw result did. Never sent to a model.

use serde_json::Value;

use crate::text::split_breaks;

/// The text of a result: read as JSON when it is an object or a list, else as it is.
pub fn readable(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(v @ (Value::Object(_) | Value::Array(_))) => {
            let mut out = Vec::new();
            block(&v, 0, &mut out);
            out.join("\n")
        }
        Ok(Value::String(s)) => s,
        _ => text.to_string(),
    }
}

/// A value that fits on one line: a number, a flag, nothing, a text of one line, or a list of
/// those; `None` for anything that needs lines of its own.
fn cell(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some("-".into()),
        Value::Bool(_) | Value::Number(_) => Some(v.to_string()),
        Value::String(s) => (split_breaks(s).len() <= 1).then(|| s.clone()),
        Value::Array(items) if items.is_empty() => Some("-".into()),
        Value::Array(items) => items
            .iter()
            .map(|x| cell(x).filter(|_| !x.is_array()))
            .collect::<Option<Vec<_>>>()
            .map(|c| c.join(", ")),
        Value::Object(_) => None,
    }
}

/// One field: on its line when its value fits there, else under its key, indented.
fn field(key: &str, v: &Value, indent: usize, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match (cell(v), v) {
        (Some(c), _) => out.push(format!("{pad}{key}: {c}")),
        (None, Value::String(s)) => {
            out.push(format!("{pad}{key}:"));
            out.extend(split_breaks(s).into_iter().map(|l| format!("{pad}  {l}")));
        }
        (None, _) => {
            out.push(format!("{pad}{key}:"));
            block(v, indent + 2, out);
        }
    }
}

fn block(v: &Value, indent: usize, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match v {
        Value::Object(o) if o.is_empty() => out.push(format!("{pad}-")),
        Value::Object(o) => o.iter().for_each(|(k, x)| field(k, x, indent, out)),
        Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_object) => {
            table(items, indent, out)
        }
        Value::Array(items) if cell(v).is_none() => {
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push(format!("{pad}-"));
                }
                block(x, indent, out);
            }
        }
        Value::String(s) => out.extend(split_breaks(s).into_iter().map(|l| format!("{pad}{l}"))),
        other => out.push(format!("{pad}{}", cell(other).unwrap_or_default())),
    }
}

/// A list of objects: one row per entry under a row of field names, for the fields that fit on a
/// line in every entry; any other field of an entry stands under its row.
fn table(items: &[Value], indent: usize, out: &mut Vec<String>) {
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
    let columns: Vec<&String> = keys.iter().copied().filter(fits).collect();
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|e| {
            let text = |k: &&String| e.get(*k).and_then(cell).unwrap_or_else(|| "-".into());
            columns.iter().map(text).collect()
        })
        .collect();
    let width = |i: usize| {
        let cells = rows.iter().map(|r| r[i].chars().count());
        cells.chain([columns[i].chars().count()]).max().unwrap_or(0)
    };
    let widths: Vec<usize> = (0..columns.len()).map(width).collect();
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
            field(k, x, indent + 2, out);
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
            "users:\n  uid   name     fullname  groups\n  1000  skea999            lp, wheel\n  1001  fatest1  Fa Test   -"
        );
        let config = r#"{"path": "/etc/niri.kdl", "text": "input {\n    keyboard\n}", "ok": true, "none": null}"#;
        assert_eq!(
            readable(config),
            "path: /etc/niri.kdl\ntext:\n  input {\n      keyboard\n  }\nok: true\nnone: -"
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
}
