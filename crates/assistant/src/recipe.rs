//! The recipe format of `docs/designs/recipe-core.md`: a recipe is data that names one program of a
//! short allow list, a fixed argument list with typed slot places, a read-back and an undo. The
//! loader is pure: it never opens a file and never runs a program. `data/recipes.json` is compiled in
//! like `data/tools.json`; nothing reads a recipe from a folder a person can write.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{json, Value};

const RECIPES: &str = include_str!("../../../data/recipes.json");

/// The programs a recipe may run, bare names found through `PATH`. A change of this list is a
/// reviewed change of the program (the test `the_allow_list_is_exactly_these_programs` pins it).
pub const ALLOWED_PROGRAMS: &[&str] = &["wayle", "gtk-launch", "niri"];

/// Programs that give rights: refused as the program and in `requires`, even if one were ever
/// added to the allow list.
pub const PRIVILEGE_PROGRAMS: &[&str] = &[
    "sudo", "doas", "su", "pkexec", "run0", "sudoedit", "machinectl", "systemd-run", "runuser", "setpriv",
    "chroot", "newgrp", "sg",
];

/// Shells and programs that start another program from text.
pub const SHELL_PROGRAMS: &[&str] = &[
    "sh", "bash", "dash", "zsh", "fish", "ksh", "csh", "tcsh", "ash", "busybox", "env", "xargs", "nice", "nohup",
    "setsid", "timeout",
];

/// Fixed arguments that make a program run text.
const EXEC_FLAGS: &[&str] = &["-c", "--command", "-e", "--exec", "--eval"];

/// Programs whose first argument is a value and not a sub-command (`gtk-launch <desktop file name>`): for every
/// other program a slot may not be the first argument, because the first argument picks what the program does.
const VALUE_FIRST_PROGRAMS: &[&str] = &["gtk-launch"];

/// The key prefix of the lists the recipe runner provides in place of an ursine read, and the keys it provides.
pub const LIST_PREFIX: &str = "recipe:";
pub const RECIPE_LISTS: &[&str] = &["recipe:pictures"];

pub const DEFAULT_TIME_LIMIT_SECS: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotKind {
    Picture,
    Application,
    Level,
    Word,
}

/// What a sentence shows of a slot value: the value, or for a picture its file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    #[default]
    Value,
    FileName,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub name: String,
    pub kind: SlotKind,
    pub required: bool,
    pub doc: String,
    pub words: Vec<String>,
    pub shown: Shown,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Word(String),
    Slot(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Requires {
    pub any_of: Vec<String>,
    pub say: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Readback {
    /// The exit status alone: no read shows the new state.
    Status,
    /// A read recipe of the same module; its slots are taken from this recipe's (`args`: read slot to own slot).
    Read { read: String, args: BTreeMap<String, String> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    /// The key of the sentence that says why there is no undo.
    None(String),
    Recipe { recipe: String, from_read: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub name: String,
    pub module: String,
    pub description: String,
    pub changes: bool,
    pub slots: Vec<Slot>,
    pub program: String,
    pub arguments: Vec<Arg>,
    pub requires: Vec<Requires>,
    pub install: Option<String>,
    pub readback: Readback,
    pub undo: Undo,
    pub time_limit_secs: u64,
}

impl Recipe {
    pub fn slot(&self, name: &str) -> Option<&Slot> {
        self.slots.iter().find(|s| s.name == name)
    }

    /// The argument list of a run: fixed words as written, each slot place replaced by its value.
    /// One function builds the confirmation text and the run, so the text cannot differ from the run.
    /// shortcut: an optional slot that is absent is dropped together with a directly preceding fixed
    /// word that starts with `-` (its flag); upgrade when a recipe needs a different pairing.
    pub fn command_line(&self, values: &BTreeMap<String, String>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut flag: Option<usize> = None;
        for a in &self.arguments {
            match a {
                Arg::Word(w) => {
                    flag = w.starts_with('-').then_some(out.len());
                    out.push(w.clone());
                }
                Arg::Slot(s) => {
                    match values.get(s) {
                        Some(v) => out.push(v.clone()),
                        None => {
                            if let Some(i) = flag {
                                out.truncate(i);
                            }
                        }
                    }
                    flag = None;
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// The file format

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSlot {
    name: String,
    kind: SlotKind,
    required: bool,
    doc: String,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    shown: Shown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRequires {
    any_of: Vec<String>,
    say: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawInstall {
    package: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecipe {
    name: String,
    module: String,
    description: String,
    changes: bool,
    #[serde(default)]
    slots: Vec<RawSlot>,
    program: Value,
    arguments: Vec<Value>,
    #[serde(default)]
    requires: Vec<RawRequires>,
    install: Option<RawInstall>,
    readback: Option<Value>,
    undo: Option<Value>,
    time_limit_secs: Option<u64>,
}

fn ident(s: &str) -> bool {
    !s.is_empty()
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A bare program name: no path, no space, no leading dot or dash.
fn bare(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['.', '-'])
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '.'))
}

/// Why a program name is refused as the program or in `requires`, or `None`.
fn refuse_program(p: &str) -> Option<String> {
    if PRIVILEGE_PROGRAMS.contains(&p) {
        return Some(format!("{p} is a privilege tool, and no recipe may give rights"));
    }
    if SHELL_PROGRAMS.contains(&p) {
        return Some(format!("{p} is a shell or starts another program, and no recipe may run one"));
    }
    if !bare(p) {
        return Some(format!("{p:?} is not a bare program name (a path or an odd character)"));
    }
    None
}

fn fixed_word_error(w: &str) -> Option<String> {
    if w.is_empty() {
        return Some("a fixed argument is empty".into());
    }
    if EXEC_FLAGS.contains(&w) {
        return Some(format!("the fixed argument {w:?} makes a program run text"));
    }
    if w.chars().any(|c| c.is_control() || c == '{' || c == '}') {
        return Some(format!("the fixed argument {w:?} holds a control character or a brace"));
    }
    None
}

fn parse_readback(v: &Value) -> Result<Readback, String> {
    let Some(o) = v.as_object() else {
        return Err("the read-back is neither {\"status\": true} nor a read".into());
    };
    match (o.get("status"), o.get("read")) {
        (Some(Value::Bool(true)), None) if o.len() == 1 => Ok(Readback::Status),
        (Some(_), _) => Err("the read-back {\"status\": ...} must be exactly {\"status\": true}".into()),
        (None, Some(Value::String(read))) => {
            let mut args = BTreeMap::new();
            if let Some(a) = o.get("args") {
                for (k, v) in a.as_object().ok_or("the read-back `args` is a map")? {
                    args.insert(k.clone(), v.as_str().ok_or("the read-back `args` values are slot names")?.to_string());
                }
            }
            if o.keys().any(|k| k != "read" && k != "args") {
                return Err("the read-back has a field the format does not know".into());
            }
            Ok(Readback::Read { read: read.clone(), args })
        }
        _ => Err("the read-back is neither {\"status\": true} nor a read".into()),
    }
}

fn parse_undo(v: &Value) -> Result<Undo, String> {
    let o = v.as_object().ok_or("the undo is neither {\"none\": key} nor a recipe")?;
    match (o.get("none"), o.get("recipe"), o.get("from_read")) {
        (Some(Value::String(k)), None, None) if o.len() == 1 && ident(k) => Ok(Undo::None(k.clone())),
        (None, Some(Value::String(r)), Some(Value::String(f))) if o.len() == 2 => {
            Ok(Undo::Recipe { recipe: r.clone(), from_read: f.clone() })
        }
        _ => Err("the undo is neither {\"none\": key} nor {\"recipe\": name, \"from_read\": name}".into()),
    }
}

/// Names of the ursine actions, their older names and the ursine modules: a recipe takes none of them.
fn ursine_names() -> (BTreeSet<String>, BTreeSet<String>) {
    let tools = crate::catalog::ursine_tools();
    let actions = tools
        .iter()
        .map(|t| t.action.clone())
        .chain(tools.iter().flat_map(|t| t.aliases.clone()))
        .collect();
    (actions, tools.iter().map(|t| t.module.clone()).collect())
}

/// Parse and check a recipe file. Every error found is returned; the first group refuses the file.
pub fn load(text: &str) -> Result<Vec<Recipe>, Vec<String>> {
    let raw: Vec<RawRecipe> = crate::catalog::read_data(text).map_err(|e| vec![format!("recipes.json: {e}")])?;
    let (ursine_actions, ursine_modules) = ursine_names();
    let mut errors: Vec<String> = Vec::new();
    let mut out: Vec<Recipe> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for r in &raw {
        let at = &r.name;
        let mut err = |m: String| errors.push(format!("{at}: {m}"));
        if !ident(&r.name) {
            err("the name is lowercase letters, digits and underscores".into());
        }
        if !seen.insert(&r.name) {
            err("another recipe has this name".into());
        }
        if ursine_actions.contains(&r.name) || toolgen::canonical(&r.name) != r.name {
            err("the name is the name of an ursine action".into());
        }
        if !ident(&r.module) || ursine_modules.contains(&r.module) {
            err(format!("the module {:?} is no new module name (an ursine module or an odd name)", r.module));
        }
        if r.description.trim().is_empty() {
            err("no description".into());
        }
        // slots
        let mut slots = Vec::new();
        let mut names = BTreeSet::new();
        for s in &r.slots {
            if !ident(&s.name) {
                err(format!("the slot {:?} has an odd name", s.name));
            }
            if !names.insert(s.name.as_str()) {
                err(format!("the slot {} is declared twice", s.name));
            }
            if s.doc.trim().is_empty() {
                err(format!("the slot {} has no doc", s.name));
            }
            if s.kind == SlotKind::Word {
                if s.words.is_empty() {
                    err(format!("the word slot {} lists no words", s.name));
                }
                let mut once = BTreeSet::new();
                for w in &s.words {
                    if w.is_empty() || w.starts_with('-') || w.chars().any(char::is_control) || w.chars().count() > 40 {
                        err(format!("the word {w:?} of the slot {} is empty, starts with a dash, holds a control character or is over 40 characters", s.name));
                    }
                    if !once.insert(w) {
                        err(format!("the word {w:?} of the slot {} is listed twice", s.name));
                    }
                }
            } else if !s.words.is_empty() {
                err(format!("the slot {} lists words but is no word slot", s.name));
            }
            if s.shown == Shown::FileName && s.kind != SlotKind::Picture {
                err(format!("the slot {} shows a file name but is no picture", s.name));
            }
            slots.push(Slot {
                name: s.name.clone(),
                kind: s.kind,
                required: s.required,
                doc: s.doc.clone(),
                words: s.words.clone(),
                shown: s.shown,
            });
        }
        // program
        let program = match &r.program {
            Value::String(p) if p.contains(['{', '}', '$', '`', ' ']) || names.contains(p.as_str()) => {
                err("a slot is used as the program".into());
                String::new()
            }
            Value::String(p) => {
                if let Some(why) = refuse_program(p) {
                    err(why);
                } else if !ALLOWED_PROGRAMS.contains(&p.as_str()) {
                    err(format!("the program {p} is not on the allow list"));
                }
                p.clone()
            }
            _ => {
                err("a slot is used as the program".into());
                String::new()
            }
        };
        // arguments
        let mut arguments = Vec::new();
        let mut placed: Vec<&str> = Vec::new();
        for (i, a) in r.arguments.iter().enumerate() {
            match a {
                Value::String(w) => {
                    if let Some(why) = fixed_word_error(w) {
                        err(why);
                    }
                    arguments.push(Arg::Word(w.clone()));
                }
                Value::Object(o) if o.len() == 1 && o.get("slot").is_some_and(Value::is_string) => {
                    let s = o["slot"].as_str().unwrap_or_default();
                    if i == 0 && !VALUE_FIRST_PROGRAMS.contains(&program.as_str()) {
                        err("a slot is the first argument, and the sub-command must be a fixed word".into());
                    }
                    if !names.contains(s) {
                        err(format!("the slot place {s} names no slot of the recipe"));
                    }
                    placed.push(s);
                    arguments.push(Arg::Slot(s.to_string()));
                }
                _ => err("an argument is neither a fixed word nor {\"slot\": name}".into()),
            }
        }
        for n in &names {
            match placed.iter().filter(|p| *p == n).count() {
                1 => {}
                0 => err(format!("the slot {n} is never placed in the arguments")),
                _ => err(format!("the slot {n} is placed twice in the arguments")),
            }
        }
        // requires, install
        let mut requires = Vec::new();
        for q in &r.requires {
            if q.any_of.is_empty() || !ident(&q.say) {
                err("a `requires` names no program or has an odd `say` key".into());
            }
            for p in &q.any_of {
                if let Some(why) = refuse_program(p) {
                    err(format!("in `requires`: {why}"));
                }
            }
            requires.push(Requires { any_of: q.any_of.clone(), say: q.say.clone() });
        }
        if let Some(i) = &r.install {
            if !bare(&i.package) {
                err(format!("the package {:?} is not a bare name", i.package));
            }
        }
        let limit = r.time_limit_secs.unwrap_or(DEFAULT_TIME_LIMIT_SECS);
        if !(1..=60).contains(&limit) {
            err("time_limit_secs is 1 to 60".into());
        }
        let readback = match r.readback.as_ref().map(parse_readback) {
            None => {
                err("no read-back".into());
                Readback::Status
            }
            Some(Err(e)) => {
                err(e);
                Readback::Status
            }
            Some(Ok(rb)) => rb,
        };
        if !r.changes && readback != Readback::Status {
            err("a read needs {\"status\": true} as its read-back".into());
        }
        let undo = match r.undo.as_ref().map(parse_undo) {
            None => {
                err("no undo".into());
                Undo::None(String::new())
            }
            Some(Err(e)) => {
                err(e);
                Undo::None(String::new())
            }
            Some(Ok(u)) => u,
        };
        out.push(Recipe {
            name: r.name.clone(),
            module: r.module.clone(),
            description: r.description.clone(),
            changes: r.changes,
            slots,
            program,
            arguments,
            requires,
            install: r.install.as_ref().map(|i| i.package.clone()),
            readback,
            undo,
            time_limit_secs: limit,
        });
    }
    // references between recipes
    for r in &out {
        let at = &r.name;
        let find = |n: &str| out.iter().find(|o| o.name == n);
        if let Readback::Read { read, args } = &r.readback {
            match find(read) {
                None => errors.push(format!("{at}: the read-back {read} is no recipe")),
                Some(x) => {
                    if x.changes || read == at {
                        errors.push(format!("{at}: the read-back {read} changes the machine"));
                    }
                    if x.module != r.module {
                        errors.push(format!("{at}: the read-back {read} is of the module {}", x.module));
                    }
                    for (k, v) in args {
                        if x.slot(k).is_none() {
                            errors.push(format!("{at}: the read-back {read} has no slot {k}"));
                        }
                        if r.slot(v).is_none() {
                            errors.push(format!("{at}: the read-back takes the slot {v}, which the recipe lacks"));
                        }
                    }
                    for s in x.slots.iter().filter(|s| s.required && !args.contains_key(&s.name)) {
                        errors.push(format!("{at}: the required slot {} of {read} is not taken from the recipe", s.name));
                    }
                }
            }
        }
        if let Undo::Recipe { recipe, from_read } = &r.undo {
            match find(recipe) {
                Some(u) if u.module == r.module && u.changes => {}
                _ => errors.push(format!("{at}: the undo {recipe} is no changing recipe of the same module")),
            }
            match find(from_read) {
                Some(x) if x.module == r.module && !x.changes => {}
                _ => errors.push(format!("{at}: the undo reads with {from_read}, which is no read recipe of the same module")),
            }
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// The recipes compiled into the program.
pub fn shipped() -> Vec<Recipe> {
    load(RECIPES).expect("data/recipes.json is a recipe list")
}

/// One tool entry per recipe, so the model, the router and the form see a recipe as an action.
pub fn tools(recipes: &[Recipe]) -> Vec<toolgen::Tool> {
    recipes.iter().map(tool).collect()
}

fn tool(r: &Recipe) -> toolgen::Tool {
    let params: Vec<toolgen::Param> = r
        .slots
        .iter()
        .map(|s| {
            let (ty, schema, example) = match s.kind {
                SlotKind::Picture => (
                    "String",
                    json!({"type": "string", "minLength": 1, "maxLength": 1000}),
                    json!("~/Pictures/background.jpg"),
                ),
                SlotKind::Application => (
                    "String",
                    json!({"type": "string", "minLength": 1, "maxLength": 100}),
                    json!("firefox"),
                ),
                SlotKind::Level => ("u32", json!({"type": "integer", "minimum": 0, "maximum": 100}), json!(50)),
                SlotKind::Word => ("String", json!({"enum": s.words}), json!(s.words[0])),
            };
            toolgen::Param {
                name: s.name.clone(),
                ty: ty.into(),
                required: s.required,
                doc: s.doc.clone(),
                example,
                schema,
            }
        })
        .collect();
    toolgen::Tool {
        module: r.module.clone(),
        action: r.name.clone(),
        description: r.description.clone(),
        identifying: r.slots.iter().find(|s| s.required).map(|s| s.name.clone()),
        params,
        destructive: false,
        read_only: !r.changes,
        exactly_one: Vec::new(),
        aliases: Vec::new(),
        writes_when: Vec::new(),
        recipe: true,
    }
}
