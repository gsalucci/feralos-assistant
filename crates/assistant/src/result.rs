//! A result of ursine as text a person can read, instead of the data format it came in: an object
//! as `key: value` lines, a list of objects as a table, a text with its line breaks as lines.
//! Nothing here knows an action: what differs from one read to another (the column that names an
//! entry, the fields that are a time or a size, the states a request can ask for, the entries
//! that are noise) is data, `data/templates/results.json`. What comes out is still untrusted
//! text; every line of it goes through `crate::sanitize::frame`. Never sent to a model.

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
    /// Texts of the log of a background job that failed, each with the plain sentence for it.
    pub known_job_failures: Vec<Known>,
    /// By action name.
    pub actions: BTreeMap<String, ActionHints>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    /// A part of the message of the daemon, as it writes it.
    pub holds: String,
    pub say: String,
}

/// What the data says about the result of one read.
#[derive(Deserialize, Default, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct ActionHints {
    /// The field that names an entry (a name, a path): the first column of its table, and never
    /// the column that leaves a table too wide for the screen. Without it: the first field.
    pub id: Option<String>,
    /// Fields that hold a time, in seconds since 1970: shown as a local date and time.
    pub times: Vec<String>,
    /// Fields that hold a size in bytes: shown with a binary unit.
    pub sizes: Vec<String>,
    /// Fields that hold a place in a file, in bytes: shown as the byte and its size.
    pub positions: Vec<String>,
    /// A word of a request that asks for a state, with the field and the value an entry in that
    /// state has (`"*"`: any value that is not empty).
    pub states: BTreeMap<String, (String, Value)>,
    /// Entries a person seldom asks for (a loop device of size 0, a boot target): they go last.
    /// Each rule is fields with the value they must have (`"*x"`: a text that ends with `x`).
    pub noise: Vec<BTreeMap<String, Value>>,
    /// The read that shows one entry of this list in full: a bare "show me the content" after the
    /// list was narrowed to one entry runs it.
    pub follow: Option<Follow>,
}

/// The read that follows a list: its action, the argument that takes the id of the entry, and
/// the other arguments it needs.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    pub action: String,
    pub arg: String,
    #[serde(default)]
    pub with: BTreeMap<String, Value>,
}

pub fn hints() -> &'static Hints {
    static READ: OnceLock<Hints> = OnceLock::new();
    READ.get_or_init(|| crate::catalog::read_data(HINTS).expect("data/templates/results.json"))
}

/// The plain sentence for a message of the daemon that the data file knows.
pub fn known_message(message: &str) -> Option<&'static str> {
    let known = hints().known_messages.iter();
    known
        .filter(|k| message.contains(&k.holds))
        .map(|k| k.say.as_str())
        .next()
}

/// Why a background job failed, in plain words: the sentence the data gives for its log, else the
/// last lines of the log (the caller frames them through the sanitizer); `None` for an empty log.
pub fn job_failure(log: &str) -> Option<String> {
    if let Some(k) = hints().known_job_failures.iter().find(|k| log.contains(&k.holds)) {
        return Some(k.say.clone());
    }
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail = &lines[lines.len().saturating_sub(JOB_LOG_LINES)..];
    (!tail.is_empty()).then(|| tail.join("\n"))
}

/// Lines of a job's log that are said when the data has no sentence for it.
const JOB_LOG_LINES: usize = 5;

/// Entries of a list that the first screen of a result shows.
pub const LIST_FIRST: usize = 10;

/// How a result is laid out, and for which question.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// The characters of a line of the screen; a table wider than this gives up columns.
    pub width: usize,
    pub hints: Option<&'a ActionHints>,
    /// The request the result answers: a state word in it puts the entries in that state first.
    pub request: &'a str,
    /// The local time, in seconds east of Greenwich.
    pub zone: i64,
}

impl View<'_> {
    /// No limit of width, nothing known about the action.
    pub const WHOLE: View<'static> = View {
        width: usize::MAX,
        hints: None,
        request: "",
        zone: 0,
    };
}

/// One line of a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    /// What the first screen shows in its place: a list that is cut, with its count.
    pub brief: Option<String>,
    /// Whether the first screen shows the line.
    pub first: bool,
    /// The list of the result (by its number) and the entry of it the line belongs to.
    pub entry: Option<(usize, usize)>,
    /// The line opens that list, or names its columns: said again above a later page of it.
    pub head: Option<usize>,
    /// The line names the columns of a table.
    pub columns: bool,
}

/// A result laid out: every line of it, and how many lists it holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    pub lines: Vec<Line>,
    pub lists: usize,
    /// The id (the field `id` of the hints) of the entries of the lists, as the daemon wrote it.
    pub ids: Vec<((usize, usize), String)>,
}

impl Doc {
    /// A text as it came, line by line.
    pub fn plain(text: &str) -> Doc {
        let mut out = Out::new(&View::WHOLE);
        split_breaks(text).into_iter().for_each(|l| out.push(l));
        out.doc()
    }

    /// The whole result as text.
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|l| l.text.as_str()).collect();
        lines.join("\n")
    }

    /// The id of the one entry that holds `word` (lowercase); `None` when no entry or several do.
    pub fn sole_id(&self, word: &str) -> Option<&str> {
        let mut hit = self.lines.iter().filter(|l| l.text.to_lowercase().contains(word)).filter_map(|l| l.entry);
        let first = hit.next()?;
        if hit.any(|e| e != first) {
            return None;
        }
        self.ids.iter().find(|(e, _)| *e == first).map(|(_, id)| id.as_str())
    }

    /// The lines of the entries that hold `word` (lowercase), each list under the names of its
    /// columns; of a result without entries, the lines that hold it.
    pub fn holding(&self, word: &str) -> Vec<&str> {
        let holds = |l: &&Line| l.text.to_lowercase().contains(word);
        let entries: Vec<(usize, usize)> = self
            .lines
            .iter()
            .filter(holds)
            .filter_map(|l| l.entry)
            .collect();
        if !self.lines.iter().any(|l| l.entry.is_some()) {
            return self.lines.iter().filter(holds).map(|l| &*l.text).collect();
        }
        let columns =
            |l: &Line| l.columns && l.head.is_some_and(|h| entries.iter().any(|e| e.0 == h));
        self.lines
            .iter()
            .filter(|l| l.entry.is_some_and(|e| entries.contains(&e)) || columns(l))
            .map(|l| &*l.text)
            .collect()
    }
}

/// The text of a result: read as JSON when it is an object or a list, else as it is.
pub fn readable(text: &str) -> String {
    document(text, &View::WHOLE).text()
}

/// A result laid out for a screen and a request. In an object the fields of one line come first
/// and the lists after them. A list of the result (a field of its object, or the result itself)
/// shows the entries in the state the request asks for first, noise last, and of a long list the
/// first screen shows the first entries only, under a line with the count. A table wider than the
/// screen gives up its widest column, again and again, never the one that names the entries; the
/// values of a column that left stand under each row with their field name.
pub fn document(text: &str, view: &View<'_>) -> Doc {
    let mut out = Out::new(view);
    match serde_json::from_str::<Value>(text) {
        Ok(mut v @ (Value::Object(_) | Value::Array(_))) => {
            if let Some(h) = view.hints {
                units(&mut v, h, view.zone);
            }
            match &v {
                Value::Array(items) if cell(&v).is_none() => out.list("", items, 0),
                _ => out.block(&v, 0, true),
            }
        }
        Ok(Value::String(s)) => split_breaks(&s).into_iter().for_each(|l| out.push(l)),
        _ => return Doc::plain(text),
    }
    out.doc()
}

/// What an empty list reads as.
const NONE: &str = "none";

/// A size in bytes with a binary unit and one decimal.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Seconds since 1970 as the date and time of a place `zone` seconds east of Greenwich.
pub fn time_text(seconds: u64, zone: i64) -> String {
    let local = seconds as i64 + zone;
    let (days, rest) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    // the civil calendar from a count of days (the proleptic Gregorian one, eras of 400 years)
    let z = days + 719_468;
    let (era, day_of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let m = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3_600,
        rest % 3_600 / 60
    )
}

/// The numbers of the fields the data marks, as a person reads them.
fn units(v: &mut Value, h: &ActionHints, zone: i64) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(|x| units(x, h, zone)),
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                let Some(n) = x.as_u64() else {
                    units(x, h, zone);
                    continue;
                };
                if h.times.contains(k) {
                    *x = Value::String(time_text(n, zone));
                } else if h.sizes.contains(k) {
                    *x = Value::String(size_text(n));
                } else if h.positions.contains(k) {
                    *x = Value::String(format!("byte {n} ({})", size_text(n)));
                }
            }
        }
        _ => {}
    }
}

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

/// Does the entry have this value in this field? `"*"` asks for any value that is not empty, a
/// text that begins with `*` for a text that ends with the rest.
fn has(entry: &Value, field: &str, want: &Value) -> bool {
    let is = &entry[field];
    match want.as_str() {
        Some("*") => !matches!(is, Value::Null | Value::Bool(false)) && is.as_str() != Some(""),
        Some(end) if end.starts_with('*') => is.as_str().is_some_and(|s| s.ends_with(&end[1..])),
        _ => is == want,
    }
}

/// The lines of a result while they are made.
struct Out<'v> {
    view: &'v View<'v>,
    doc: Doc,
    /// The entry the lines now made belong to, and whether the first screen shows them.
    entry: Option<(usize, usize)>,
    first: bool,
}

impl<'v> Out<'v> {
    fn new(view: &'v View<'v>) -> Out<'v> {
        Out {
            view,
            doc: Doc::default(),
            entry: None,
            first: true,
        }
    }

    fn doc(self) -> Doc {
        self.doc
    }

    fn line(&mut self, text: String, brief: Option<String>, head: Option<usize>) {
        self.doc.lines.push(Line {
            text,
            brief,
            first: self.first,
            entry: self.entry,
            head,
            columns: false,
        });
    }

    fn push(&mut self, text: String) {
        self.line(text, None, None);
    }

    /// One field: on its line when its value fits there, else under its key, indented. A list
    /// that is a field of the result itself (`top`) is laid out as a list of the result.
    fn field(&mut self, key: &str, v: &Value, indent: usize, top: bool) {
        let pad = " ".repeat(indent);
        match (cell(v), v) {
            // a list of one line that is long: its first entries, with its count
            (Some(c), Value::Array(items)) if top && items.len() > LIST_FIRST => {
                let shown = cell(&Value::Array(items[..LIST_FIRST].to_vec())).unwrap_or_default();
                let n = items.len();
                let brief = format!("{pad}{n} {key}, the first {LIST_FIRST}: {shown}");
                self.line(format!("{pad}{key}: {c}"), Some(brief), None);
            }
            (Some(c), _) => self.push(format!("{pad}{key}: {c}")),
            (None, Value::String(s)) => {
                self.push(format!("{pad}{key}:"));
                for l in split_breaks(s) {
                    self.push(format!("{pad}  {l}"));
                }
            }
            (None, Value::Array(items)) if top => self.list(key, items, indent),
            (None, _) => {
                self.push(format!("{pad}{key}:"));
                self.block(v, indent + 2, false);
            }
        }
    }

    fn block(&mut self, v: &Value, indent: usize, top: bool) {
        let pad = " ".repeat(indent);
        match v {
            Value::Object(o) if o.is_empty() => self.push(format!("{pad}-")),
            Value::Object(o) => {
                // the fields of one line first, so that a short answer does not scroll away
                let (short, long): (Vec<_>, Vec<_>) = o.iter().partition(|(_, x)| {
                    cell(x).is_some() && x.as_array().is_none_or(Vec::is_empty)
                });
                for (k, x) in short.into_iter().chain(long) {
                    self.field(k, x, indent, top);
                }
            }
            Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_object) => {
                self.table(None, &items.iter().collect::<Vec<_>>(), 0, indent)
            }
            Value::Array(items) if cell(v).is_none() => {
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        self.push(format!("{pad}-"));
                    }
                    self.block(x, indent, false);
                }
            }
            Value::String(s) => {
                for l in split_breaks(s) {
                    self.push(format!("{pad}{l}"));
                }
            }
            other => self.push(format!("{pad}{}", cell(other).unwrap_or_default())),
        }
    }

    /// A list of the result, under the line that opens it (`key`; none for the result itself).
    /// The entries in the state the request asks for come first and are the ones the first
    /// screen shows, with their count; noise goes last; of a long list the first screen shows
    /// `LIST_FIRST` entries.
    fn list(&mut self, key: &str, items: &[Value], indent: usize) {
        let pad = " ".repeat(indent);
        let number = self.doc.lists;
        self.doc.lists += 1;
        let hints = self.view.hints;
        let said: Vec<String> = self
            .view
            .request
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_lowercase)
            .collect();
        let asked = hints.and_then(|h| {
            let states = h.states.iter().filter(|(word, _)| said.contains(word));
            states
                .map(|(word, (field, value))| (word, field, value))
                .find(|(_, field, _)| items.iter().any(|x| x.get(field.as_str()).is_some()))
        });
        let in_state = |x: &Value| asked.is_some_and(|(_, field, value)| has(x, field, value));
        let noise = |x: &Value| {
            let rules = hints.map_or(&[][..], |h| &h.noise);
            let all = |rule: &BTreeMap<String, Value>| rule.iter().all(|(f, want)| has(x, f, want));
            rules.iter().any(|r| !r.is_empty() && all(r))
        };
        let mut order: Vec<&Value> = items.iter().collect();
        order.sort_by_key(|x| (!in_state(x), noise(x)));
        let (n, found) = (items.len(), items.iter().filter(|x| in_state(x)).count());
        let label = if key.is_empty() {
            String::new()
        } else {
            format!("{key}: ")
        };
        let (shown, brief) = match asked {
            Some((word, ..)) if found == 0 => (0, Some(format!("{label}none of {n} is {word}"))),
            Some((word, ..)) if found > LIST_FIRST => (
                LIST_FIRST,
                Some(format!(
                    "{label}{found} of {n} are {word}, the first {LIST_FIRST}:"
                )),
            ),
            Some((word, ..)) => {
                let verb = if found == 1 { "is" } else { "are" };
                (found, Some(format!("{label}{found} of {n} {verb} {word}:")))
            }
            // the result itself is paged by the height of the screen, not cut
            None if n > LIST_FIRST && !key.is_empty() => (
                LIST_FIRST,
                Some(format!("{n} {key}, the first {LIST_FIRST}:")),
            ),
            None => (n, None),
        };
        let brief = brief.map(|b| format!("{pad}{b}"));
        if !key.is_empty() {
            self.line(format!("{pad}{key}:"), brief, Some(number));
        } else if brief.is_some() {
            self.line(format!("{pad}{n} entries:"), brief, Some(number));
        }
        let indent = if key.is_empty() { indent } else { indent + 2 };
        if !items.is_empty() && items.iter().all(Value::is_object) {
            self.table(Some(number), &order, shown, indent);
            return;
        }
        let pad = " ".repeat(indent);
        for (i, x) in order.iter().enumerate() {
            (self.entry, self.first) = (Some((number, i)), i < shown);
            if i > 0 {
                self.push(format!("{pad}-"));
            }
            self.block(x, indent, false);
        }
        (self.entry, self.first) = (None, true);
    }

    /// A list of objects: one row per entry under a row of field names, for the fields that fit
    /// on a line in every entry; any other field of an entry stands under its row. While the rows
    /// are wider than the screen, the widest column leaves the table and stands under each row
    /// too, never the column that names the entries. For a list of the result (`number`) the
    /// first `shown` entries are on the first screen.
    fn table(&mut self, number: Option<usize>, items: &[&Value], shown: usize, indent: usize) {
        let pad = " ".repeat(indent);
        let entries: Vec<&serde_json::Map<String, Value>> =
            items.iter().filter_map(|x| x.as_object()).collect();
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
        // the column that names the entries: the one the data marks, first; else the first one
        let marked = self.view.hints.and_then(|h| h.id.as_ref());
        if let Some(at) = marked.and_then(|id| columns.iter().position(|c| *c == id)) {
            let id = columns.remove(at);
            columns.insert(0, id);
        }
        let text = |e: &serde_json::Map<String, Value>, k: &String| {
            e.get(k).and_then(cell).unwrap_or_else(|| "-".into())
        };
        let width = |k: &String| {
            let cells = entries.iter().map(|e| text(e, k).chars().count());
            cells.chain([k.chars().count()]).max().unwrap_or(0)
        };
        let mut widths: Vec<usize> = columns.iter().map(|k| width(k)).collect();
        // the gutter of a result takes two characters of the line
        let room = self
            .view
            .width
            .saturating_sub(indent + crate::sanitize::GUTTER.len());
        while columns.len() > 1 && widths.iter().sum::<usize>() + 2 * (columns.len() - 1) > room {
            let widest = (1..widths.len())
                .max_by_key(|&i| (widths[i], i))
                .unwrap_or(1);
            columns.remove(widest);
            widths.remove(widest);
        }
        let line = |cells: Vec<String>| {
            let padded: Vec<String> = cells
                .iter()
                .zip(&widths)
                .map(|(c, w)| format!("{c}{}", " ".repeat(w - c.chars().count())))
                .collect();
            format!("{pad}{}", padded.join("  ").trim_end())
        };
        let whole = (self.entry, self.first);
        if !columns.is_empty() {
            self.first = whole.1 && (number.is_none() || shown > 0);
            let names = line(columns.iter().map(|c| c.to_string()).collect());
            self.line(names, None, number);
            if let Some(l) = self.doc.lines.last_mut() {
                l.columns = true;
            }
        }
        for (i, e) in entries.iter().enumerate() {
            if let Some(n) = number {
                (self.entry, self.first) = (Some((n, i)), i < shown);
                let id = self.view.hints.and_then(|h| h.id.as_ref()).and_then(|k| e.get(k)).and_then(Value::as_str);
                if let Some(id) = id {
                    self.doc.ids.push(((n, i), id.to_string()));
                }
            }
            if columns.is_empty() {
                self.push(format!("{pad}-"));
            } else {
                self.push(line(columns.iter().map(|k| text(e, k)).collect()));
            }
            for (k, x) in e.iter().filter(|(k, _)| !columns.contains(k)) {
                self.field(k, x, indent + 2, false);
            }
        }
        (self.entry, self.first) = whole;
    }
}

/// The rows of a screen `width` characters wide that a framed text takes: a line longer than the
/// screen takes several.
pub fn rows_of(framed: &str, width: usize) -> usize {
    let rows = |l: &str| l.chars().count().max(1).div_ceil(width.max(1));
    framed.lines().map(rows).sum::<usize>().max(1)
}

/// A result shown page by page: which of its lines were shown.
#[derive(Debug, Clone)]
pub struct Pager {
    doc: Doc,
    shown: Vec<bool>,
    started: bool,
}

impl Pager {
    pub fn new(doc: Doc) -> Pager {
        Pager {
            shown: vec![false; doc.lines.len()],
            doc,
            started: false,
        }
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    /// The next page, for `rows` rows of a screen `width` characters wide: the lines not shown
    /// yet, in order, each behind the gutter and through the sanitizer, as many as fit when a
    /// line longer than the screen counts for the rows it takes (at least one line). The first
    /// page holds the lines of the first screen; a later page says again, above the entries of a
    /// list, the line that opens the list and the names of its columns. When lines are left, the
    /// last line says how many: entries when only entries of lists are left, else lines. Returns
    /// the page and whether anything is left.
    pub fn page(&mut self, rows: usize, width: usize) -> (String, bool) {
        let first = !self.started;
        self.started = true;
        let lines = &self.doc.lines;
        let wanted: Vec<usize> = (0..lines.len())
            .filter(|&i| !self.shown[i] && (!first || lines[i].first))
            .collect();
        let unshown = self.shown.iter().filter(|s| !**s).count();
        let fill = |budget: usize| {
            let (mut texts, mut took, mut used) = (Vec::new(), Vec::new(), 0);
            let mut list: Option<usize> = None;
            for &i in &wanted {
                let line = &lines[i];
                let mut add: Vec<String> = Vec::new();
                let of = line.entry.map(|e| e.0);
                if let (false, Some(l)) = (first || of == list, of) {
                    let heads = lines.iter().filter(|x| x.head == Some(l));
                    add.extend(heads.map(|x| crate::sanitize::frame(&x.text)));
                }
                let text = line.brief.as_ref().filter(|_| first).unwrap_or(&line.text);
                add.push(crate::sanitize::frame(text));
                let need: usize = add.iter().map(|t| rows_of(t, width)).sum();
                if used + need > budget && !took.is_empty() {
                    break;
                }
                used += need;
                texts.extend(add);
                took.push(i);
                list = of.or(line.head).or(list);
            }
            (texts, took)
        };
        // everything that is left on this page when it fits; else one row is for the last line
        let (mut texts, mut took) = fill(rows);
        // a list shown cut on the first screen is shown whole later: it stays to be shown
        let stays = |i: usize| first && lines[i].brief.is_some() && lines[i].head.is_none();
        let done = |took: &[usize]| took.iter().filter(|&&i| !stays(i)).count();
        if done(&took) < unshown {
            (texts, took) = fill(rows.saturating_sub(1).max(1));
        }
        for &i in took.iter().filter(|&&i| !stays(i)) {
            self.shown[i] = true;
        }
        let left: Vec<&Line> = (0..lines.len())
            .filter(|&i| !self.shown[i])
            .map(|i| &lines[i])
            .collect();
        if !left.is_empty() {
            let mut entries: Vec<(usize, usize)> = left.iter().filter_map(|l| l.entry).collect();
            entries.dedup();
            let count = match (left.iter().all(|l| l.entry.is_some()), entries.len()) {
                (true, 1) => "1 more entry".to_string(),
                (true, n) => format!("{n} more entries"),
                (false, _) if left.len() == 1 => "1 more line".to_string(),
                (false, _) => format!("{} more lines", left.len()),
            };
            texts.push(format!("{}... ({count})", crate::sanitize::GUTTER));
        }
        (texts.join("\n"), !left.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid_out(text: &str, width: usize) -> Doc {
        let view = View {
            width,
            ..View::WHOLE
        };
        document(text, &view)
    }

    /// The first screen of a result, without a limit of height.
    fn first_screen(doc: &Doc) -> Vec<String> {
        let shown = doc.lines.iter().filter(|l| l.first);
        shown
            .map(|l| l.brief.clone().unwrap_or_else(|| l.text.clone()))
            .collect()
    }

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
        let doc = laid_out(&state.to_string(), 80);
        let lines = first_screen(&doc);
        assert_eq!(
            lines[..4],
            [
                "enabled: true",
                "mounted: true",
                "scanners: none",
                "148 profiles, the first 10:"
            ]
        );
        // the columns are as wide as the whole list needs: a later page stands under the same
        assert_eq!(lines[4..6], ["  name        mode", "  profile1    enforce"]);
        assert_eq!(
            lines[14..],
            [
                "  profile10   enforce",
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
        let text = laid_out(&rows.to_string(), 60).text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[..2], ["time   unit", "10:01  sshd"]);
        assert_eq!(lines[2], format!("  line: {}", "x".repeat(300)));
        assert_eq!(lines[3..], ["10:02  cron", "  line: short"]);
        // the same rows on a screen that is wide enough stay one table
        assert_eq!(readable(&rows.to_string()).lines().count(), 3);
    }

    #[test]
    fn the_column_that_names_the_entries_never_leaves_a_narrow_table() {
        // the profiles of the fourth round at 60 columns: the names are the widest column
        let long = "/usr/lib/apache2/mpm-prefork/apache2//HANDLING_UNTRUSTED_INPUT";
        let rows = serde_json::json!({"profiles": [
            {"name": long, "mode": "enforce"}, {"name": "Xorg", "mode": "complain"}]});
        let text = laid_out(&rows.to_string(), 60).text();
        assert_eq!(
            text,
            format!("profiles:\n  name\n  {long}\n    mode: enforce\n  Xorg\n    mode: complain")
        );
        // the data marks the column when it is not the first: it comes first and stays
        let hints = ActionHints {
            id: Some("path".into()),
            ..ActionHints::default()
        };
        let view = View {
            width: 40,
            hints: Some(&hints),
            ..View::WHOLE
        };
        let disks = serde_json::json!([
            {"kind": "disk", "label": "a label that is long", "path": "/dev/mapper/a-long-name"}]);
        let text = document(&disks.to_string(), &view).text();
        assert_eq!(
            text,
            "path                     kind\n/dev/mapper/a-long-name  disk\n  label: a label that is long"
        );
    }

    #[test]
    fn a_time_and_a_size_read_as_a_person_writes_them() {
        assert_eq!(time_text(1_795_534_827, 0), "2026-11-24 15:40");
        assert_eq!(time_text(1_795_534_827, 3_600), "2026-11-24 16:40");
        assert_eq!(time_text(0, -3_600), "1969-12-31 23:00");
        assert_eq!(time_text(951_782_400, 0), "2000-02-29 00:00");
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(1_023), "1023 B");
        assert_eq!(size_text(60_532), "59.1 KiB");
        assert_eq!(size_text(57_710_666), "55.0 MiB");
        assert_eq!(size_text(31 * 1024 * 1024 * 1024), "31.0 GiB");
        let hints = ActionHints {
            times: vec!["modified".into()],
            sizes: vec!["size".into()],
            positions: vec!["start".into()],
            ..ActionHints::default()
        };
        let view = View {
            hints: Some(&hints),
            zone: 3_600,
            ..View::WHOLE
        };
        let files = r#"{"start": 56877137, "files": [{"path": "messages", "size": 57710666, "modified": 1795534826, "other": 7}]}"#;
        assert_eq!(
            document(files, &view).text(),
            "start: byte 56877137 (54.2 MiB)\nfiles:\n  path      size      modified          other\n  messages  55.0 MiB  2026-11-24 16:40  7"
        );
    }

    fn services() -> String {
        let service = |name: &str, state: &str| serde_json::json!({"name": name, "state": state});
        let mut all: Vec<Value> = (1..=20)
            .map(|i| service(&format!("early{i}.target"), "started"))
            .collect();
        all.push(service("sshd", "started"));
        all.push(service("cupsd", "failed"));
        all.push(service("chronyd", "stopped"));
        serde_json::json!({ "services": all }).to_string()
    }

    fn service_hints() -> ActionHints {
        serde_json::from_value(serde_json::json!({
            "id": "name",
            "states": {"running": ["state", "started"], "failed": ["state", "failed"],
                "masked": ["state", "masked"], "paired": ["paired", true]},
            "noise": [{"name": "*.target"}]
        }))
        .unwrap()
    }

    #[test]
    fn the_entries_in_the_state_asked_for_come_first_with_their_count_and_noise_goes_last() {
        let hints = service_hints();
        let view = |request: &'static str| View {
            hints: Some(&hints),
            request,
            ..View::WHOLE
        };
        // no state asked: the boot targets are behind the services a person asks about
        let doc = document(&services(), &view("show the services"));
        assert_eq!(
            first_screen(&doc)[..5],
            [
                "23 services, the first 10:",
                "  name            state",
                "  sshd            started",
                "  cupsd           failed",
                "  chronyd         stopped"
            ]
        );
        let doc = document(&services(), &view("what services failed?"));
        assert_eq!(
            first_screen(&doc),
            [
                "services: 1 of 23 is failed:",
                "  name            state",
                "  cupsd           failed"
            ]
        );
        // every entry is still in the result, the others after the ones asked for
        assert_eq!(doc.lines.len(), 2 + 23);
        assert_eq!(doc.lines[3].text, "  sshd            started");
        let doc = document(&services(), &view("running services"));
        assert_eq!(
            first_screen(&doc)[..3],
            [
                "services: 21 of 23 are running, the first 10:",
                "  name            state",
                "  sshd            started"
            ]
        );
        assert_eq!(first_screen(&doc).len(), 2 + 10);
        // a state no entry is in is said, and no entry is on the first screen
        let doc = document(&services(), &view("masked services"));
        assert_eq!(first_screen(&doc), ["services: none of 23 is masked"]);
        // a state word of a column the result does not have asks for nothing
        let doc = document(&services(), &view("paired services"));
        assert_eq!(first_screen(&doc)[0], "23 services, the first 10:");
    }

    #[test]
    fn a_page_counts_the_rows_a_long_line_takes_and_more_goes_on_after_the_last_line_shown() {
        let hints = service_hints();
        let view = View {
            hints: Some(&hints),
            request: "running services",
            width: 30,
            zone: 0,
        };
        let mut pager = Pager::new(document(&services(), &view));
        // the line that opens the list is 45 characters with its gutter: two rows of 30
        let (page, left) = pager.page(6, 30);
        assert_eq!(
            page,
            "| services: 21 of 23 are running, the first 10:\n|   name            state\n|   sshd            started\n|   early1.target   started\n| ... (21 more entries)"
        );
        assert!(left);
        // the next page goes on after the last entry shown, under the names of the columns
        let (page, left) = pager.page(6, 30);
        assert_eq!(
            page,
            "| services:\n|   name            state\n|   early2.target   started\n|   early3.target   started\n|   early4.target   started\n| ... (18 more entries)"
        );
        assert!(left);
        // to the end: every entry was shown once, and the last page has no line about more
        let mut seen = 5;
        loop {
            let (page, left) = pager.page(12, 30);
            seen += page
                .lines()
                .filter(|l| l.contains("started") || l.contains("failed") || l.contains("stopped"))
                .count();
            if !left {
                assert!(!page.contains("more"), "{page}");
                break;
            }
        }
        assert_eq!(seen, 23);
    }

    #[test]
    fn a_result_without_lists_counts_lines_and_a_cut_list_of_one_line_is_shown_whole_later() {
        let text = (1..=30).map(|i| format!("line {i}")).collect::<Vec<_>>();
        let mut pager = Pager::new(Doc::plain(&text.join("\n")));
        let (page, left) = pager.page(5, 80);
        assert_eq!(
            page,
            "| line 1\n| line 2\n| line 3\n| line 4\n| ... (26 more lines)"
        );
        assert!(left);
        let names = serde_json::json!({"ok": true, "names": (1..=12).map(|i| format!("n{i}")).collect::<Vec<_>>()});
        let mut pager = Pager::new(laid_out(&names.to_string(), 80));
        let (page, left) = pager.page(10, 80);
        assert_eq!(
            page,
            "| ok: true\n| 12 names, the first 10: n1, n2, n3, n4, n5, n6, n7, n8, n9, n10\n| ... (1 more line)"
        );
        assert!(left);
        let (page, left) = pager.page(10, 80);
        assert_eq!(
            page,
            "| names: n1, n2, n3, n4, n5, n6, n7, n8, n9, n10, n11, n12"
        );
        assert!(!left);
    }

    #[test]
    fn the_lines_of_the_entries_that_hold_a_word_stand_under_their_columns() {
        let disks = serde_json::json!({"format_enabled": false, "disks": [
            {"kind": "loop", "name": "loop3", "path": "/dev/loop3", "note": "two\nlines"},
            {"kind": "disk", "name": "sda", "path": "/dev/sda", "note": "x"}]});
        let doc = laid_out(&disks.to_string(), 80);
        assert_eq!(
            doc.holding("loop3"),
            [
                "  kind  name   path",
                "  loop  loop3  /dev/loop3",
                "    note:",
                "      two",
                "      lines"
            ]
        );
        // a word of the line that opens the list, or of a field, is no entry
        assert!(doc.holding("disks").is_empty());
        assert!(doc.holding("format_enabled").is_empty());
        assert_eq!(
            Doc::plain("a\nthe cups line\nb").holding("cups"),
            ["the cups line"]
        );
    }

    #[test]
    fn the_data_file_names_actions_of_the_tool_list_only() {
        let cat = crate::catalog::Catalog::builtin().unwrap();
        for (name, h) in &hints().actions {
            let action = cat
                .action(name)
                .unwrap_or_else(|| panic!("{name} is no action"));
            assert!(action.read_only, "{name} is no read");
            for word in h.states.keys() {
                let plain = word.chars().all(|c| c.is_ascii_lowercase());
                assert!(
                    plain,
                    "{name}: the state word {word:?} is not one plain word"
                );
            }
        }
        for k in hints().known_messages.iter().chain(&hints().known_job_failures) {
            assert!(!k.holds.is_empty() && !k.say.is_empty());
        }
    }
}
