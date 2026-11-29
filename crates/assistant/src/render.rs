//! Rendering is code: action plus values to the sentence, and the sentence back to action and values.

use std::collections::BTreeSet;

use serde_json::{json, Value};
use unicode_script::Script;

use crate::catalog::{ArgInfo, Args, Call, Catalog, Consequence, Kind, Segment, Valid};
use crate::escape::{escape, escape_with, fence, unescape, NonAscii, CLOSE, OPEN};
use crate::lists::SystemLists;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderOptions {
    /// The script of the system's configured language.
    pub usual_script: Script,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            usual_script: Script::Latin,
        }
    }
}

/// What the parser read back.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub action: String,
    /// The arguments shown with a value (secret ones are never among them).
    pub args: Args,
    /// Secret arguments the sentence showed as `[hidden]`.
    pub hidden: BTreeSet<String>,
    /// Slots shown as `[name]`: no value.
    pub unset: BTreeSet<String>,
}

const LIST_SEP: &str = ", ";

/// How the characters of this argument's values are shown.
pub(crate) fn mode_for(arg: &ArgInfo, opts: &RenderOptions) -> NonAscii {
    if arg.list.is_some() {
        NonAscii::Always
    } else {
        NonAscii::OutsideScript(opts.usual_script)
    }
}

fn item(s: &str, mode: NonAscii, extra: &[char]) -> String {
    escape_with(s, mode, extra)
}

/// The escaped text of one value, without its fence; `Err` when the value is not of the kind.
fn value_text(arg: &ArgInfo, v: &Value, mode: NonAscii) -> Result<String, String> {
    let bad = || format!("{v} is not a valid value of {}", arg.name);
    Ok(match &arg.kind {
        Kind::Text => escape(v.as_str().ok_or_else(bad)?, mode),
        Kind::TextList => {
            let items = v.as_array().ok_or_else(bad)?;
            let mut out = Vec::new();
            for x in items {
                out.push(item(x.as_str().ok_or_else(bad)?, mode, &[',']));
            }
            out.join(LIST_SEP)
        }
        Kind::Number { .. } => v.as_u64().ok_or_else(bad)?.to_string(),
        Kind::NumberList { .. } => {
            let items = v.as_array().ok_or_else(bad)?;
            let mut out = Vec::new();
            for x in items {
                out.push(x.as_u64().ok_or_else(bad)?.to_string());
            }
            out.join(LIST_SEP)
        }
        Kind::Choice(cs) => escape(
            &cs.iter().find(|c| c.value == *v).ok_or_else(bad)?.label,
            NonAscii::Never,
        ),
        Kind::Settings { .. } => {
            let o = v.as_object().ok_or_else(bad)?;
            let mut entries: Vec<(&String, &Value)> = o.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let mut out = Vec::new();
            for (k, x) in entries {
                out.push(format!(
                    "{}={}",
                    item(k, mode, &[',', '=']),
                    item(x.as_str().ok_or_else(bad)?, mode, &[','])
                ));
            }
            out.join(LIST_SEP)
        }
        Kind::Json => escape(&serde_json::to_string(v).map_err(|_| bad())?, mode),
        Kind::Cursor => {
            let mode_name = v.get("mode").and_then(Value::as_str).ok_or_else(bad)?;
            match mode_name {
                "end" => "end".to_string(),
                "before" | "from" => format!(
                    "{mode_name} {}",
                    v.get("offset").and_then(Value::as_u64).ok_or_else(bad)?
                ),
                _ => return Err(bad()),
            }
        }
    })
}

fn split_list(s: &str) -> Vec<&str> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split(LIST_SEP).collect()
    }
}

fn canonical_number(s: &str) -> Result<u64, String> {
    let n: u64 = s.parse().map_err(|_| format!("{s:?} is no number"))?;
    if n.to_string() != s {
        return Err(format!("{s:?} is not written canonically"));
    }
    Ok(n)
}

/// The value of one fenced text, by the kind of the argument.
fn parse_value(arg: &ArgInfo, raw: &str) -> Result<Value, String> {
    Ok(match &arg.kind {
        Kind::Text => json!(unescape(raw)?),
        Kind::TextList => {
            let mut out = Vec::new();
            for x in split_list(raw) {
                out.push(json!(unescape(x)?));
            }
            Value::Array(out)
        }
        Kind::Number { .. } => json!(canonical_number(raw)?),
        Kind::NumberList { .. } => {
            let mut out = Vec::new();
            for x in split_list(raw) {
                out.push(json!(canonical_number(x)?));
            }
            Value::Array(out)
        }
        Kind::Choice(cs) => {
            let label = unescape(raw)?;
            cs.iter()
                .find(|c| c.label == label)
                .ok_or_else(|| format!("{label:?} is no value of {}", arg.name))?
                .value
                .clone()
        }
        Kind::Settings { .. } => {
            let mut m = serde_json::Map::new();
            for x in split_list(raw) {
                let (k, v) = x.split_once('=').ok_or("a setting without =")?;
                m.insert(unescape(k)?, json!(unescape(v)?));
            }
            Value::Object(m)
        }
        Kind::Json => serde_json::from_str(&unescape(raw)?).map_err(|e| e.to_string())?,
        Kind::Cursor => {
            let text = unescape(raw)?;
            match text.split_once(' ') {
                None if text == "end" => json!({"mode": "end"}),
                Some((m @ ("before" | "from"), n)) => {
                    json!({"mode": m, "offset": canonical_number(n)?})
                }
                _ => return Err(format!("{text:?} is no position")),
            }
        }
    })
}

/// Does any text of `v` hold the user information of an address (`crate::shape::url_user_info`)?
pub fn holds_url_user_info(v: &Value) -> bool {
    match v {
        Value::String(t) => !crate::shape::url_user_info(t).is_empty(),
        Value::Array(vs) => vs.iter().any(holds_url_user_info),
        Value::Object(m) => m.iter().any(|(k, v)| !crate::shape::url_user_info(k).is_empty() || holds_url_user_info(v)),
        _ => false,
    }
}

/// Is `arg` an address answer (a shape `uri` or `url`): the one place a closed grammar, `shape::address_ok`, decides?
pub fn is_address_arg(arg: &ArgInfo) -> bool {
    matches!(&arg.valid, Some(Valid::Shape(s)) if s == "uri" || s == "url")
}

/// Is `v` an address of the closed grammar of the shape of `arg` (`uri`: `scheme://host/path`; `url`: that, or a reference
/// `scheme:path` such as `github:owner/repo`)?
pub fn address_of_shape(arg: &ArgInfo, v: &Value) -> bool {
    match (&arg.valid, v) {
        (Some(Valid::Shape(s)), Value::String(t)) => crate::shape::ok(s, t.trim()),
        _ => false,
    }
}

/// What a screen, a record or a reply may show of the value `v` of `arg`: a secret is `[hidden]`, an address answer is shown
/// only when it is an address of the closed grammar (otherwise `[hidden]`), any other text with the user information of an
/// address in it replaced by `[hidden]`.
pub fn mask_arg(arg: Option<&ArgInfo>, v: &Value) -> Value {
    match arg {
        Some(a) if a.secret => json!("[hidden]"),
        Some(a) if is_address_arg(a) => {
            if address_of_shape(a, v) {
                v.clone()
            } else {
                json!("[hidden]")
            }
        }
        _ => mask_url_user_info(v),
    }
}

/// `v` with the user information of every address in its texts replaced by `[hidden]`.
fn mask_url_user_info(v: &Value) -> Value {
    match v {
        Value::String(t) => {
            let mut t = t.clone();
            for r in crate::shape::url_user_info(&t).into_iter().rev() {
                t.replace_range(r, "[hidden]");
            }
            json!(t)
        }
        Value::Array(vs) => Value::Array(vs.iter().map(mask_url_user_info).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), mask_url_user_info(v))).collect()),
        v => v.clone(),
    }
}

impl Catalog {
    fn info(&self, call: &Call) -> Option<&crate::catalog::ActionInfo> {
        self.action(&call.action)
    }

    /// The sentence of the action with its values fenced, secrets as `[hidden]`, slots without a
    /// value as `[name]`.
    pub fn render(&self, call: &Call, opts: &RenderOptions) -> String {
        self.render_as(call, opts, false, None)
    }

    /// The sentence as a person reads it on a screen (an option of a choice, a confirmation, a
    /// title, a result): a slot without a value never shows the name of its argument. An
    /// argument still to be given reads as its plain-word slot ("a user"), an optional one that
    /// was not given as what the action then does ("every printer"), both from the language file
    /// and both in the place of the words that lead to the slot. Not read back by `parse`.
    pub fn render_shown(&self, call: &Call, opts: &RenderOptions) -> String {
        self.render_as(call, opts, true, None)
    }

    /// Is `v` a closed value of `arg`: a value of a choice, or names a trusted system list holds (the user `bob`
    /// of `delete_user`), each one. A free text, a number, an address, a name no trusted list holds is not.
    fn closed_value(&self, arg: &ArgInfo, v: &Value, lists: &dyn SystemLists) -> bool {
        if matches!(arg.kind, Kind::Choice(_)) {
            return true;
        }
        let Some(key) = &arg.list else { return false };
        let entries = lists.entries(key).unwrap_or_default();
        let one = |v: &Value| entries.iter().any(|e| (e.value == *v || v.as_str() == Some(e.name.as_str())) && self.entry_trusted(key, &e.name, lists));
        match v {
            Value::Array(vs) => !vs.is_empty() && vs.iter().all(one),
            v => one(v),
        }
    }

    /// The sentence the audit record, the logs and the state keep (the thirteenth critic round): only a closed value
    /// ([`Catalog::closed_value`]) is written, every other value, free text above all, is `[hidden]`, as a secret is.
    pub fn audit_line(&self, call: &Call, opts: &RenderOptions, lists: &dyn SystemLists) -> String {
        self.render_as(call, opts, false, Some(lists))
    }

    fn render_as(&self, call: &Call, opts: &RenderOptions, shown: bool, closed: Option<&dyn SystemLists>) -> String {
        let Some(a) = self.info(call) else {
            return format!("[unknown action {}]", call.action);
        };
        let mut out = String::new();
        for seg in a.segments_for(&call.args) {
            match seg {
                Segment::Text(t) => out.push_str(t),
                Segment::Slot(name) => {
                    let arg = a.arg(name);
                    match (arg, call.args.get(name)) {
                        (Some(arg), Some(_)) if arg.secret => out.push_str("[hidden]"),
                        (Some(arg), Some(v)) if closed.is_some_and(|l| !self.closed_value(arg, v, l)) => out.push_str("[hidden]"),
                        (Some(arg), Some(v)) => match value_text(arg, v, mode_for(arg, opts)) {
                            Ok(t) => {
                                // a screen shows the free text typed for this change, never the user information
                                // of an address in it (`ipp://[hidden]@printer/ipp`)
                                let t = mask_arg(Some(arg), &json!(t));
                                let t = t.as_str().unwrap_or_default();
                                out.push(OPEN);
                                out.push_str(t);
                                out.push(CLOSE);
                            }
                            // shown as it is, so that nothing wrong is hidden behind a blank
                            Err(_) => {
                                out.push_str(&fence(&format!("invalid: {v}"), NonAscii::Always))
                            }
                        },
                        (Some(arg), None) if shown => {
                            let asked = arg.required_with(&call.args) || !arg.one_of.is_empty();
                            let (first, second) = if asked {
                                (&arg.noun, &arg.unset)
                            } else {
                                (&arg.unset, &arg.noun)
                            };
                            match first.as_ref().or(second.as_ref()) {
                                Some(words) => {
                                    let lead = arg.lead.as_ref().map(|l| format!("{l} "));
                                    if let Some(l) = lead.filter(|l| out.ends_with(l.as_str())) {
                                        out.truncate(out.len() - l.len());
                                    }
                                    out.push_str(words);
                                }
                                // a gap of the language file, which the rule `slot_words` reports
                                None => out.push_str(&format!("[{name}]")),
                            }
                        }
                        _ => out.push_str(&format!("[{name}]")),
                    }
                }
            }
        }
        out
    }

    /// The one authored consequence line that applies to these values, if any.
    pub fn consequence_line(&self, call: &Call) -> Option<String> {
        let a = self.info(call)?;
        match a.consequence.as_ref()? {
            Consequence::None => None,
            Consequence::Line(l) => Some(l.clone()),
            Consequence::ByValue { arg, lines } => {
                let v = call.args.get(arg).cloned().unwrap_or(Value::Null);
                lines
                    .iter()
                    .find(|(k, _)| *k == v)
                    .and_then(|(_, l)| l.clone())
            }
        }
    }

    /// `Showing: ` and the sentence.
    pub fn showing_line(&self, call: &Call, opts: &RenderOptions) -> String {
        format!(
            "{} {}",
            self.say("showing", &[]),
            self.render_shown(call, opts)
        )
    }

    /// The title of a read that failed: the same sentence, said as not shown.
    pub fn not_shown_line(&self, call: &Call, opts: &RenderOptions) -> String {
        format!(
            "{} {}",
            self.say("not_shown", &[]),
            self.render_shown(call, opts)
        )
    }

    /// The call with its secret and derived arguments removed: what a sentence can show.
    pub fn visible(&self, call: &Call) -> Call {
        let mut out = Call::new(&call.action);
        if let Some(a) = self.info(call) {
            for (k, v) in &call.args {
                if a.arg(k)
                    .is_some_and(|x| !x.secret && x.derived_from.is_none())
                {
                    // what a screen shows of it: an address outside the closed grammar is `[hidden]` there
                    out.args.insert(k.clone(), mask_arg(a.arg(k), v));
                }
            }
        }
        out
    }

    /// Fill the arguments that copy another one (`confirm_device`).
    pub fn complete(&self, call: &Call) -> Call {
        let mut out = call.clone();
        if let Some(a) = self.info(call) {
            for x in &a.args {
                if let Some(from) = &x.derived_from {
                    if let Some(v) = call.args.get(from) {
                        out.args.insert(x.name.clone(), v.clone());
                    }
                }
            }
        }
        out
    }

    /// The typed action as JSON for display, secret values replaced by `[hidden]`, and the user information of an
    /// address in any value too.
    pub fn masked_json(&self, call: &Call) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("action".into(), json!(call.action));
        let a = self.info(call);
        for (k, v) in &call.args {
            o.insert(k.clone(), mask_arg(a.and_then(|a| a.arg(k)), v));
        }
        Value::Object(o)
    }

    /// Cut a rendered sentence at the delimiters and look its skeleton up.
    pub fn parse(&self, sentence: &str) -> Result<Parsed, String> {
        enum Tok {
            Value(String),
            Hidden,
            Unset(String),
        }
        let mut skeleton = String::new();
        let mut toks = Vec::new();
        let mut chars = sentence.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                OPEN => {
                    let mut inner = String::new();
                    loop {
                        match chars.next() {
                            Some(CLOSE) => break,
                            Some(OPEN) | None => return Err("a fence that does not close".into()),
                            Some(x) => inner.push(x),
                        }
                    }
                    toks.push(Tok::Value(inner));
                    skeleton.push_str("{}");
                }
                CLOSE => return Err("a closing delimiter outside a fence".into()),
                '[' => {
                    let mut name = String::new();
                    loop {
                        match chars.next() {
                            Some(']') => break,
                            Some(x) if x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_' => {
                                name.push(x)
                            }
                            _ => return Err("a bracket that is no slot marker".into()),
                        }
                    }
                    if name.is_empty() {
                        return Err("an empty slot marker".into());
                    }
                    toks.push(if name == "hidden" {
                        Tok::Hidden
                    } else {
                        Tok::Unset(name)
                    });
                    skeleton.push_str("{}");
                }
                other => skeleton.push(other),
            }
        }
        let (idx, variant) = self
            .skeletons
            .get(&skeleton)
            .copied()
            .ok_or_else(|| format!("no action has the skeleton {skeleton:?}"))?
            .ok_or_else(|| format!("more than one sentence has the skeleton {skeleton:?}"))?;
        let a = &self.actions[idx];
        let slots: Vec<&String> = variant
            .checked_sub(1)
            .map_or(&a.segments, |n| &a.alt[n].1)
            .iter()
            .filter_map(|s| match s {
                Segment::Slot(n) => Some(n),
                Segment::Text(_) => None,
            })
            .collect();
        if slots.len() != toks.len() {
            return Err("the number of slots differs".into());
        }
        let mut parsed = Parsed {
            action: a.name.clone(),
            args: Args::new(),
            hidden: BTreeSet::new(),
            unset: BTreeSet::new(),
        };
        for (name, tok) in slots.into_iter().zip(toks) {
            let arg = a.arg(name).ok_or("a slot without an argument")?;
            match tok {
                Tok::Value(raw) => {
                    if arg.secret {
                        return Err(format!("{name} is secret and cannot show a value"));
                    }
                    parsed.args.insert(name.clone(), parse_value(arg, &raw)?);
                }
                Tok::Hidden if arg.secret => {
                    parsed.hidden.insert(name.clone());
                }
                Tok::Hidden => return Err(format!("{name} is not secret")),
                Tok::Unset(n) if n == *name => {
                    parsed.unset.insert(n);
                }
                Tok::Unset(n) => return Err(format!("[{n}] stands where {name} belongs")),
            }
        }
        Ok(parsed)
    }

    /// The skeleton of an action: its sentence with each slot replaced by `{}`.
    pub fn skeleton(&self, action: &str) -> String {
        self.action(action)
            .map(|a| crate::catalog::skeleton_of(&a.segments))
            .unwrap_or_default()
    }
}

/// What a confirmation screen needs besides the call.
pub struct ConfirmInputs<'a> {
    pub opts: RenderOptions,
    pub lists: &'a dyn SystemLists,
    /// The same change, with the same values, was the last one executed.
    pub repeat: bool,
}

impl Catalog {
    /// Everything a confirmation is bound to: sentence, consequence, dropped arguments, list
    /// notes, repeat line, and for a destructive action the notice and what to type.
    pub fn confirmation_body(&self, call: &Call, inputs: &ConfirmInputs<'_>) -> String {
        self.body(call, inputs, true)
    }

    /// The same text for a change that already ran: without the instruction to confirm it.
    pub fn ran_body(&self, call: &Call, inputs: &ConfirmInputs<'_>) -> String {
        self.body(call, inputs, false)
    }

    fn body(&self, call: &Call, inputs: &ConfirmInputs<'_>, ask: bool) -> String {
        let Some(a) = self.info(call) else {
            return String::new();
        };
        // a recipe's values are resolved against the machine as the runner will resolve them: the sentence shows the
        // file or the entry that was found, never the words as typed
        let resolved = self.recipe_resolved(call, inputs);
        let mut lines = vec![match &resolved {
            Some((shown, _, _, names)) => {
                // the sentence reads `Set the background picture to bg.jpeg.`: the file or the entry that was found, escaped but
                // not fenced (the whole path is on its own line below, fenced)
                // shortcut: a file name with a space or a full stop can blur the end of the sentence; the next lines say the whole path
                let mut line = self.render_shown(shown, &inputs.opts);
                for n in names {
                    let fenced = format!("{OPEN}{}{CLOSE}", escape(n, NonAscii::OutsideScript(inputs.opts.usual_script)));
                    line = line.replacen(&fenced, &escape(n, NonAscii::Always), 1);
                }
                line
            }
            None => self.render_shown(call, &inputs.opts),
        }];
        lines.extend(self.consequence_line(call));
        // what an optional argument that was not given does, once: not for the members of a group
        // of which a call names one, and not when the consequence line just said it
        let said = match &a.consequence {
            Some(Consequence::ByValue { arg, .. }) if lines.len() > 1 => Some(arg),
            _ => None,
        };
        for x in a.args.iter().filter(|x| {
            !x.required
                && x.derived_from.is_none()
                && x.one_of.is_empty()
                && !call.args.contains_key(&x.name)
                && said != Some(&x.name)
        }) {
            lines.extend(x.default_effect.clone());
        }
        for x in &a.args {
            let (Some(key), Some(v)) = (&x.list, call.args.get(&x.name)) else {
                continue;
            };
            // the value as the person reads it, never the name of its argument
            let given: Vec<String> = match v {
                Value::Array(items) => items.iter().collect(),
                one => vec![one],
            }
            .into_iter()
            .map(|w| {
                fence(
                    &w.as_str().map_or(w.to_string(), String::from),
                    NonAscii::Always,
                )
            })
            .collect();
            let given = given.join(LIST_SEP);
            lines.push(match inputs.lists.entries(key) {
                None => {
                    let mut l = self.say("list_unchecked", &[("names", &given)]);
                    // a number given for a user was taken as a number, never as a login name
                    if !x.one_of.is_empty() && matches!(x.kind, Kind::Number { .. }) {
                        l.push('\n');
                        l.push_str(&self.say(
                            "number_taken_unchecked",
                            &[("value", &fence(&v.to_string(), NonAscii::Always))],
                        ));
                    }
                    l
                }
                Some(entries) => {
                    let wanted: Vec<&Value> = match v {
                        Value::Array(items) => items.iter().collect(),
                        one => vec![one],
                    };
                    let names: Option<Vec<String>> = wanted
                        .iter()
                        .map(|w| {
                            entries
                                .iter()
                                .find(|e| e.value == **w)
                                .map(|e| fence(&e.name, NonAscii::Always))
                        })
                        .collect();
                    match names {
                        // a number the user can be named by: the system's name goes beside the
                        // sentence, as information read from the system
                        Some(n) if !x.one_of.is_empty() => {
                            let note = self.say("list_name_note", &[("names", &n.join(LIST_SEP))]);
                            lines[0].push(' ');
                            lines[0].push_str(&note);
                            continue;
                        }
                        Some(n) => self.say("list_found", &[("names", &n.join(LIST_SEP))]),
                        None => self.say("list_missing", &[("names", &given)]),
                    }
                }
            });
        }
        // what a real run deletes besides its target, as the system's own dry run names it now
        let dry = call.clone().with("dry_run", json!(true));
        if let Some(field) = a.preview.as_ref().filter(|_| dry != *call) {
            let named = inputs.lists.preview(&dry).and_then(|v| {
                let items = v.get(field)?.as_array()?;
                items
                    .iter()
                    .map(|i| i.as_str().map(|s| fence(s, NonAscii::Always)))
                    .collect::<Option<Vec<String>>>()
            });
            lines.push(match named {
                None => self.say("preview_unread", &[]),
                Some(n) if n.is_empty() => self.say("preview_deletes_nothing", &[]),
                Some(n) => self.say("preview_deletes", &[("names", &n.join(LIST_SEP))]),
            });
        }
        if inputs.repeat {
            lines.push(self.say("repeat_line", &[]));
        }
        // what a recipe will do, written by code from the very values the runner is given: the whole path of a
        // picture, then the program with its arguments (one function, `Recipe::command_line`, builds this and the run)
        if let (true, Some((_, paths, command, _))) = (ask, &resolved) {
            lines.extend(paths.iter().map(|p| self.say("recipe_resolved", &[("path", &fence(p, NonAscii::Always))])));
            let program = self.recipe(&call.action).map(|r| r.program.as_str()).unwrap_or_default();
            lines.push(self.say("recipe_runs", &[("program", program), ("arguments", &escape(&command.join(" "), NonAscii::Always))]));
        }
        if a.destructive {
            lines.push(self.say("destructive_notice", &[]));
            if let Some(t) = self.expected_typed(call).filter(|_| ask) {
                lines.push(self.say(
                    "type_to_confirm",
                    &[("value", &fence(&t, NonAscii::Always))],
                ));
            }
        }
        lines.join("\n")
    }

    /// For a recipe call whose values pass the checks: the call with each picture and application shown as the file or
    /// entry that was found, the whole paths of the pictures, and the command line the runner will start. `None` for any
    /// other call, and for a recipe call in a world that runs no recipe or whose value is refused (the form refuses
    /// those before a confirmation; the screen then shows the call as it is).
    fn recipe_resolved(&self, call: &Call, inputs: &ConfirmInputs<'_>) -> Option<(Call, Vec<String>, Vec<String>, Vec<String>)> {
        let r = self.recipe(&call.action)?;
        let world = inputs.lists.run_env()?;
        let checked = crate::slots::check_all(r, &call.args, &world).ok()?;
        let mut shown = call.clone();
        let (mut paths, mut names) = (Vec::new(), Vec::new());
        for s in &r.slots {
            let Some(c) = checked.get(&s.name) else { continue };
            if let Some(p) = &c.resolved {
                paths.push(p.display().to_string());
            }
            if matches!(s.kind, crate::recipe::SlotKind::Picture | crate::recipe::SlotKind::Application) {
                shown.args.insert(s.name.clone(), Value::String(c.shown.clone()));
                names.push(c.shown.clone());
            }
        }
        Some((shown, paths, r.command_line(&crate::slots::arguments(&checked)), names))
    }

    /// What must be typed to confirm a destructive action, by code point.
    pub fn expected_typed(&self, call: &Call) -> Option<String> {
        let a = self.info(call)?;
        if !a.destructive {
            return None;
        }
        let word = a.confirm_word.clone();
        let target = a.confirm_target.as_deref()?;
        if target == "confirm_word" {
            return word;
        }
        let arg = a.arg(target)?;
        let Some(v) = call.args.get(target) else {
            return word;
        };
        match (&arg.kind, v) {
            (Kind::Text, Value::String(s)) if !s.is_empty() => Some(s.clone()),
            (Kind::Number { .. }, v) => v.as_u64().map(|n| n.to_string()),
            (Kind::Choice(cs), v) => cs.iter().find(|c| c.value == *v).map(|c| c.label.clone()),
            _ => word,
        }
    }
}

impl Catalog {
    /// The call with every secret value replaced by `[hidden]`: what memory of earlier changes and
    /// what any reply may hold (the call that goes to ursine is never this one).
    pub fn masked_call(&self, call: &Call) -> Call {
        let mut out = call.clone();
        if let Some(a) = self.info(call) {
            for (k, v) in out.args.iter_mut() {
                *v = mask_arg(a.arg(k), v);
            }
        }
        out
    }
}
