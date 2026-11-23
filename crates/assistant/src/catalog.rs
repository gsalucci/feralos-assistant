//! The templates data: `data/tools.json` (what each action takes), `data/templates/structure.json`
//! (what does not depend on a language) and `data/templates/<language>.json` (every word a person
//! reads). Loaded into one [`Catalog`]. Loading never judges the content; `rules` does.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Argument values by name: only the arguments that are sent.
pub type Args = BTreeMap<String, Value>;

/// One typed action: the wire name and the arguments that are sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub action: String,
    pub args: Args,
}

/// One value of a fixed list or flag, with the words that select it.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: Value,
    pub label: String,
    pub cues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    TextList,
    Number {
        min: u64,
        max: u64,
    },
    NumberList {
        min: u64,
        max: u64,
    },
    /// A fixed list; a yes/no flag is a choice of `true` and `false`.
    Choice(Vec<Choice>),
    /// A set of `key=value` entries; `keys` are the keys ursine knows.
    Settings {
        keys: Vec<String>,
    },
    Json,
    /// `end`, `before <offset>` or `from <offset>`.
    Cursor,
}

/// How an argument is grounded: the position rule only applies to `Text` and `Number`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Text,
    Number,
    Choice,
    Other,
}

impl Kind {
    pub fn class(&self) -> Class {
        todo!()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArgInfo {
    pub name: String,
    pub rust_type: String,
    pub required: bool,
    pub kind: Kind,
    pub secret: bool,
    pub not_secret: bool,
    /// Words that point at this argument: its usual spellings (secret arguments) or its position cues.
    pub cues: Vec<String>,
    /// What happens when the argument is not set (changing actions, optional arguments).
    pub default_effect: Option<String>,
    /// `<read action>.<what>`: the read that lists the values of this argument.
    pub list: Option<String>,
    /// The argument whose value this one copies (`confirm_device` copies `device`); it has no slot.
    pub derived_from: Option<String>,
    pub allow_empty: bool,
    /// The question the guided form asks.
    pub ask: String,
    /// A value that deserializes, from the tool list.
    pub example: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Text(String),
    Slot(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Consequence {
    /// Decided once by a person: there is nothing to add.
    None,
    Line(String),
    /// One line per value of a flag or fixed list; `None` is no line for that value; the key
    /// `Value::Null` is the line for "not set" of an optional argument.
    ByValue {
        arg: String,
        lines: Vec<(Value, Option<String>)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Readback {
    pub action: String,
    /// Argument of the read action to argument of the confirmed action.
    pub args: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReadbackSpec {
    None,
    Read(Readback),
}

#[derive(Debug, Clone)]
pub struct ActionInfo {
    pub module: String,
    pub name: String,
    pub description: String,
    pub destructive: bool,
    pub read_only: bool,
    pub sentence: String,
    pub segments: Vec<Segment>,
    pub args: Vec<ArgInfo>,
    /// `None` is "missing", which the rules reject for a changing action.
    pub consequence: Option<Consequence>,
    pub readback: Option<ReadbackSpec>,
    /// An argument name or `confirm_word`; destructive actions only.
    pub confirm_target: Option<String>,
    pub confirm_word: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub language: String,
    pub stopwords: BTreeSet<String>,
    pub module_labels: BTreeMap<String, String>,
    pub(crate) actions: Vec<ActionInfo>,
    pub(crate) modules: Vec<String>,
}

impl Catalog {
    /// The data files compiled into the program.
    pub fn builtin() -> Result<Catalog, Vec<String>> {
        todo!()
    }

    /// From the text of the three files. An error means a file is not readable data; whether the
    /// data satisfies the contract is for `rules`.
    pub fn from_json(
        _tools: &str,
        _structure: &str,
        _language: &str,
    ) -> Result<Catalog, Vec<String>> {
        todo!()
    }

    pub fn actions(&self) -> &[ActionInfo] {
        &self.actions
    }

    pub fn action(&self, name: &str) -> Option<&ActionInfo> {
        self.actions.iter().find(|a| a.name == name)
    }

    /// Module names in tool-list order.
    pub fn modules(&self) -> &[String] {
        &self.modules
    }
}

impl ActionInfo {
    pub fn arg(&self, name: &str) -> Option<&ArgInfo> {
        self.args.iter().find(|a| a.name == name)
    }
}

impl Call {
    pub fn new(action: &str) -> Call {
        Call {
            action: action.to_string(),
            args: Args::new(),
        }
    }

    pub fn with(mut self, name: &str, value: Value) -> Call {
        self.args.insert(name.to_string(), value);
        self
    }

    /// The typed action as ursine's own type, or why ursine's type refuses it.
    pub fn to_action(&self) -> Result<ursine_api::Action, String> {
        todo!()
    }
}
