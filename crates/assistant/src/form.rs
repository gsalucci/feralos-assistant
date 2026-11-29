//! The guided form: module, then action, then one field at a time. No model, no network.
//!
//! It is a way to find an action, not a way around the states of the contract: what is chosen and
//! typed builds a typed action, a read ends at "would run", a change goes to its bound
//! confirmation, a destructive change to the typed string. Nothing runs on selecting an action or
//! on filling its last field. The form never calls ursine; `Outcome::WouldRun` is the call the
//! caller would send.

use serde_json::{json, Value};
use unicode_security::confusable_detection::skeleton;

use crate::catalog::{ActionInfo, ArgInfo, Args, Call, Catalog, Kind, Valid};
use crate::confirm::{Confirmation, Verdict, Void};
use crate::escape::{fence, NonAscii};
use crate::lists::{ListEntry, SystemLists};
use crate::render::{ConfirmInputs, RenderOptions};

#[derive(Debug, Clone, PartialEq)]
pub struct FieldOption {
    pub label: String,
    pub value: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// Numbered modules; `names` are the module ids in order.
    Module { names: Vec<String> },
    /// Numbered actions of one module; `names` are the action names in order.
    Action { module: String, names: Vec<String> },
    /// One field. `part` is set for a step of a compound field (`cursor`, `settings`, lines).
    Field {
        action: String,
        arg: String,
        part: Option<String>,
        options: Vec<FieldOption>,
        optional: bool,
        hidden: bool,
    },
    /// The confirmation screen of a change.
    Confirm,
    /// The confirmation screen of a destructive change: a string must be typed.
    Typed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The confirming event happened (or a read was complete): this is the call ursine would receive.
    WouldRun(Call),
    Cancelled,
    NotUnderstood,
    NotThis,
    Rephrase,
    /// ursine's own type refuses what was built.
    Refused,
    /// A list of the system shows that the change would do nothing: it is said, nothing runs.
    NoEffect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub text: String,
    pub prompt: Prompt,
    pub outcome: Option<Outcome>,
}

/// Why an answer was not accepted: the text key and its fills.
struct Reject(&'static str, Vec<(&'static str, String)>);

fn reject(key: &'static str) -> Reject {
    Reject(key, Vec::new())
}

/// The step of a field that is being asked.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Whole,
    CursorMode,
    CursorOffset(String),
    SettingsKey,
    SettingsValue(String),
    Lines(Vec<String>),
    /// A user said as digits that are an account number and a login name: which is meant.
    Which(String),
}

/// What a field screen shows of a system list.
#[derive(Debug, Clone, PartialEq)]
enum View {
    /// The whole list when it is short, else the entries the request points at, else none yet.
    Start,
    /// The entries that match what the person typed, and how many match in all.
    Matches(Vec<ListEntry>, usize),
    /// The list in pages: the entries from the first place to the second are on the screen, and
    /// every entry before the second can be picked by its number.
    Pages(usize, usize),
}

/// The list of the field screen last drawn, for one argument.
struct Shown {
    action: String,
    arg: String,
    /// The entries a number picks, in order.
    numbered: Vec<ListEntry>,
    /// The whole list as it was read for that screen: what a typed name is read against.
    all: Vec<ListEntry>,
}

#[derive(Debug, Clone)]
struct Fill {
    action: String,
    /// Names of the arguments that are asked, in order.
    asked: Vec<String>,
    idx: usize,
    args: Args,
    part: Part,
    view: View,
}

enum State {
    Module,
    Action(String),
    Fill(Fill),
    Confirm(Confirmation),
}

/// One answer, read.
enum Read {
    Value(Value),
    /// A value for another argument than the asked one (the one of a group the answer fits).
    Named(String, Value),
    Skip,
    Next(Part),
    /// Another part of the list of the same question.
    View(View),
    Again,
}

/// Which actions run without a confirmation once complete.
pub type DirectFn = std::rc::Rc<dyn Fn(&ActionInfo) -> bool>;

pub struct Form<'a> {
    cat: &'a Catalog,
    lists: Box<dyn SystemLists>,
    opts: RenderOptions,
    state: State,
    last_executed: Option<Call>,
    /// Whether the last `WouldRun` came from the confirmation (true) or ran directly (false).
    confirmed: bool,
    bad: u32,
    /// A read that is complete goes to the confirmation screen like a change (a read found in a
    /// multi-line paste).
    confirm_reads: bool,
    /// Which actions run without a confirmation when they are complete (reads; with the policy
    /// `destructive_only` some changes too). A multi-line paste still confirms them.
    direct: Option<DirectFn>,
    /// The list entries of the field screen last built, by action and argument: a number is read
    /// against what was shown, not against the list as it is when the answer comes.
    shown: std::cell::RefCell<Option<Shown>>,
    /// The characters of long names the field screen last drawn left out.
    chars_cut: std::cell::Cell<usize>,
    /// The place of the first option the field screen last drawn prints, and its line about the
    /// part of the list it does not print.
    first_shown: std::cell::Cell<usize>,
    list_note: std::cell::RefCell<Option<String>>,
    /// Lines of a list one screen shows (`set_page`), with two rows for the line that names the action.
    page: usize,
    /// Characters of a row of the screen (`set_page`): an action line longer than two rows takes its
    /// extra rows from the list.
    width: usize,
    /// The entries of a system list the words of the request point at, by asked argument
    /// (`crate::ground::near_listed`): the first screen of that question offers these only.
    near: std::collections::BTreeMap<String, Vec<ListEntry>>,
    /// A value of the call was matched to the request by code, not said whole and not picked: a
    /// change with it never runs directly, its confirmation shows the value.
    guessed: bool,
    /// A name the person picked was shown cut (or is longer than the screen shows): the action
    /// never runs directly, it goes to the confirmation, which shows the name whole.
    cut_pick: bool,
    /// Digits the next question for a user asks about (see `Part::Which`).
    pending_which: Option<String>,
    /// Set while one answer is read: the name it picked was cut.
    read_cut: std::cell::Cell<bool>,
    /// Answers offered as numbered options for a typed text argument, by argument name
    /// (`crate::ground::suggestions`); any other answer is still typed.
    suggested: std::collections::BTreeMap<String, Vec<String>>,
    /// The words the redaction hid that stand for an asked argument, by argument
    /// (`crate::order::Reading::stood_for`), in memory only: the call stays certain only when its value
    /// is that word; otherwise it goes to the confirmation, which says a word was not used.
    stood_for: Vec<(String, crate::secret::RawWord)>,
    /// The confirmation that opens next says a word of the request was not used.
    unused_word: bool,
}

/// The longest system list a question prints whole, and the most matches it prints; a longer list
/// is asked for by a name or a part of one, and shown in pages on the word `list`.
pub const MAX_INLINE: usize = 12;
/// Lines of a list or of a result on one screen when the height of the terminal is not known.
pub const PAGE_LINES: usize = 20;
/// The characters of a name on the screen.
pub const MAX_NAME_CHARS: usize = 100;
/// The longest name a confirmation shows whole; a longer one is refused (starting value, awaiting
/// the owner).
pub const MAX_CONFIRM_NAME_CHARS: usize = 1000;

/// A typed value has the shape its parameter has, as a value the model proposed must
/// (`ground_one`): one that ursine would refuse later is asked again now.
fn shaped(arg: &ArgInfo, v: &str) -> Result<(), Reject> {
    match &arg.valid {
        Some(Valid::Shape(s)) if !crate::shape::ok(s, v) => Err(reject("reason_shape")),
        _ => Ok(()),
    }
}

fn canonical_number(s: &str) -> Option<u64> {
    let n: u64 = s.parse().ok()?;
    (n.to_string() == s).then_some(n)
}

fn is_word(cat: &Catalog, input: &str, key: &str) -> bool {
    input.trim().to_lowercase() == cat.say(key, &[])
}

fn skel(s: &str) -> String {
    skeleton(s).collect()
}

impl<'a> Form<'a> {
    pub fn new(cat: &'a Catalog, lists: Box<dyn SystemLists>, opts: RenderOptions) -> Form<'a> {
        Form {
            cat,
            lists,
            opts,
            state: State::Module,
            last_executed: None,
            confirmed: false,
            bad: 0,
            confirm_reads: false,
            direct: None,
            shown: Default::default(),
            chars_cut: Default::default(),
            first_shown: Default::default(),
            list_note: Default::default(),
            page: PAGE_LINES,
            width: usize::MAX,
            near: Default::default(),
            guessed: false,
            cut_pick: false,
            pending_which: None,
            read_cut: Default::default(),
            suggested: Default::default(),
            stood_for: Vec::new(),
            unused_word: false,
        }
    }

    /// The hidden words that stand for the arguments the next `begin` asks.
    pub fn set_stood_for(&mut self, s: Vec<(String, crate::secret::RawWord)>) {
        self.stood_for = s;
    }

    /// A hidden word stood for an argument whose value in the call is not that word letter for letter (another
    /// value was picked or typed, or none): the word was dropped. (A name of a list said whole is never hidden,
    /// so the value's text is what the word is compared with.)
    fn word_unused(&self, call: &Call) -> bool {
        self.stood_for.iter().any(|(name, word)| {
            let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
            !call.args.get(name).is_some_and(|v| word.is(&text(v)))
        })
    }

    /// The answers to offer for the arguments the next `begin` asks.
    pub fn set_suggested(&mut self, s: std::collections::BTreeMap<String, Vec<String>>) {
        self.suggested = s;
    }

    /// The entries the request points at for the arguments the next `begin` asks, and whether
    /// a value of its call was matched by code.
    pub fn set_near(
        &mut self,
        near: std::collections::BTreeMap<String, Vec<ListEntry>>,
        guessed: bool,
    ) {
        self.near = near;
        self.guessed = guessed;
    }

    /// Lines of a list one screen shows, two rows of `width` characters left for the line that names
    /// the action.
    pub fn set_page(&mut self, lines: usize, width: usize) {
        self.page = lines.max(1);
        self.width = width.max(1);
    }

    /// The lines of a list of `fill` one screen shows: [`Form::set_page`], less the rows its action
    /// line takes beyond two (a long sentence on a narrow terminal).
    fn page_of(&self, fill: &Fill) -> usize {
        let Some(a) = self.cat.action(&fill.action) else { return self.page };
        let call = Call { action: a.name.clone(), args: fill.args.clone() };
        let line = self.cat.say("fill_action", &[("sentence", &self.cat.render_shown(&call, &self.opts))]);
        let rows = line.chars().count().max(1).div_ceil(self.width);
        self.page.saturating_sub(rows.saturating_sub(2)).max(1)
    }

    pub fn set_direct(&mut self, f: DirectFn) {
        self.direct = Some(f);
    }

    /// Unsuccessful rounds in a row, as the form counts them.
    pub fn bad(&self) -> u32 {
        self.bad
    }

    pub fn set_bad(&mut self, n: u32) {
        self.bad = n;
    }

    /// The call that is being filled or confirmed, with the arguments it holds so far.
    pub fn current_call(&self) -> Option<Call> {
        match &self.state {
            State::Fill(f) => Some(Call {
                action: f.action.clone(),
                args: f.args.clone(),
            }),
            State::Confirm(c) => Some(c.call.clone()),
            _ => None,
        }
    }

    /// Ask for the arguments `asked` of a typed action that already holds its grounded ones: what
    /// the dialogue does for "Fill in". With nothing to ask, the action goes straight on (a read
    /// to "would run", a change to its bound confirmation).
    pub fn begin(
        &mut self,
        call: Call,
        asked: Vec<String>,
        which: Option<String>,
        confirm_reads: bool,
        now: u64,
    ) -> Screen {
        self.confirm_reads = confirm_reads;
        self.pending_which = which;
        self.cut_pick = false;
        let fill = Fill {
            action: call.action,
            asked,
            idx: 0,
            args: call.args,
            part: Part::Whole,
            view: View::Start,
        };
        self.advance(fill, now)
    }

    pub fn set_lists(&mut self, lists: Box<dyn SystemLists>) {
        self.lists = lists;
    }

    pub fn start(&mut self) -> Screen {
        self.near.clear();
        self.stood_for.clear();
        self.guessed = false;
        self.confirm_reads = false;
        self.cut_pick = false;
        self.state = State::Module;
        self.bad = 0;
        self.module_screen(None)
    }

    // ---- screens

    fn module_screen(&self, note: Option<String>) -> Screen {
        let mut lines: Vec<String> = note.into_iter().collect();
        lines.push(self.cat.say("form_module_prompt", &[]));
        for (i, m) in self.cat.modules().iter().enumerate() {
            let label = self
                .cat
                .module_labels
                .get(m)
                .map_or(m.as_str(), String::as_str);
            lines.push(format!("{}. {label} ({m})", i + 1));
        }
        Screen {
            text: lines.join("\n"),
            prompt: Prompt::Module {
                names: self.cat.modules().to_vec(),
            },
            outcome: None,
        }
    }

    fn actions_of(&self, module: &str) -> Vec<&ActionInfo> {
        self.cat
            .actions()
            .iter()
            .filter(|a| a.module == module)
            .collect()
    }

    fn action_screen(&self, module: &str, note: Option<String>) -> Screen {
        let mut lines: Vec<String> = note.into_iter().collect();
        lines.push(self.cat.say("form_action_prompt", &[("module", module)]));
        let acts = self.actions_of(module);
        for (i, a) in acts.iter().enumerate() {
            lines.push(format!(
                "{}. {}",
                i + 1,
                self.cat.render_shown(&Call::new(&a.name), &self.opts)
            ));
        }
        Screen {
            text: lines.join("\n"),
            prompt: Prompt::Action {
                module: module.to_string(),
                names: acts.iter().map(|a| a.name.clone()).collect(),
            },
            outcome: None,
        }
    }

    fn ended(&mut self, outcome: Outcome, key: &str) -> Screen {
        self.cut_pick = false;
        self.state = State::Module;
        self.bad = 0;
        let mut s = self.module_screen(Some(self.cat.say(key, &[])));
        s.outcome = Some(outcome);
        s
    }

    /// The list of an argument whole, as the system gives it now.
    fn entries_all(&self, arg: &ArgInfo) -> Option<Vec<ListEntry>> {
        self.lists.entries(arg.list.as_deref()?)
    }

    /// The entries an answer is read against: the ones a number picks and the whole list, both
    /// as the screen last drawn for this argument had them.
    fn entries(&self, fill: &Fill, arg: &ArgInfo) -> Option<(Vec<ListEntry>, Vec<ListEntry>)> {
        if let Some(s) = &*self.shown.borrow() {
            if s.action == fill.action && s.arg == arg.name {
                return Some((s.numbered.clone(), s.all.clone()));
            }
        }
        let all = self.entries_all(arg)?;
        Some((self.select(fill, arg, &all).0, all))
    }

    /// What the screen of a question shows of its list: the entries a number picks, the place of
    /// the first one printed, and the line that says what is not printed and how to see it.
    fn select(
        &self,
        fill: &Fill,
        arg: &ArgInfo,
        all: &[ListEntry],
    ) -> (Vec<ListEntry>, usize, Option<String>) {
        let total = all.len().to_string();
        let matches = |m: &[ListEntry], count: usize| {
            let shown: Vec<ListEntry> = m.iter().take(MAX_INLINE).cloned().collect();
            let fills = [
                ("n", shown.len().to_string()),
                ("matches", count.to_string()),
                ("total", total.clone()),
            ];
            let key = if count > shown.len() {
                "list_matches_cut"
            } else if count == 1 {
                "list_matches_one"
            } else {
                "list_matches"
            };
            let fills: Vec<(&str, &str)> = fills.iter().map(|(k, v)| (*k, v.as_str())).collect();
            (shown, 0, Some(self.cat.say(key, &fills)))
        };
        match (&fill.view, self.near.get(&arg.name)) {
            (View::Pages(from, to), _) => {
                let to = (*to).min(all.len());
                let key = if to < all.len() {
                    "list_page"
                } else {
                    "list_page_last"
                };
                let (a, b) = ((from + 1).to_string(), to.to_string());
                let note = self
                    .cat
                    .say(key, &[("from", &a), ("to", &b), ("total", &total)]);
                (all[..to].to_vec(), (*from).min(to), Some(note))
            }
            (View::Matches(m, count), _) => matches(m, *count),
            (View::Start, Some(m)) if !m.is_empty() => matches(m, m.len()),
            // a recipe's picture list may be empty and says nothing then: a path is typed at the question
            (View::Start, _) if all.is_empty() && self.cat.action(&fill.action).is_some_and(|a| a.recipe) => (Vec::new(), 0, None),
            (View::Start, _) if all.is_empty() => {
                (Vec::new(), 0, Some(self.cat.say("list_none", &[])))
            }
            (View::Start, _) if all.len() <= MAX_INLINE => (all.to_vec(), 0, None),
            (View::Start, _) => (
                Vec::new(),
                0,
                Some(self.cat.say("list_long", &[("total", &total)])),
            ),
        }
    }

    /// One entry as a screen shows it: fenced, cut at `MAX_NAME_CHARS` with the mark of a cut.
    fn label(&self, e: &ListEntry) -> String {
        let n = e.name.chars().count();
        let mut label = fence(
            &e.name.chars().take(MAX_NAME_CHARS).collect::<String>(),
            NonAscii::Always,
        );
        if n > MAX_NAME_CHARS {
            self.chars_cut
                .set(self.chars_cut.get() + n - MAX_NAME_CHARS);
            label.push_str(&self.cat.say("name_cut", &[("n", &n.to_string())]));
        }
        label
    }

    /// An entry as a choice shows it: its label, and for a name another device controls what tells it
    /// apart from the others (saved or paired or not, and what each detail list says of it: the signal of
    /// a network, the name a device gives itself), escaped as every name is.
    fn entry_label(&self, fill: &Fill, arg: &ArgInfo, e: &ListEntry) -> String {
        let label = self.label(e);
        let Some((key, src)) = self
            .cat
            .action(&fill.action)
            .and_then(|a| crate::order::list_key(arg, a))
            .and_then(|k| self.cat.list_sources.get(&k).filter(|s| s.broadcast()).map(|s| (k, s.clone())))
        else {
            return label;
        };
        let word = if self.cat.entry_trusted(&key, &e.name, &*self.lists) { "trusted" } else { "broadcast" };
        let mut parts = vec![self.cat.say(&format!("entry_{word}_{}", src.label.as_deref().unwrap_or("")), &[])];
        for d in &src.details {
            let said = self.lists.entries(d).unwrap_or_default().into_iter().find(|x| x.name == e.name);
            if let Some(x) = said {
                let text: String = crate::catalog::value_key(&x.value).chars().take(MAX_NAME_CHARS).collect();
                let k = format!("entry_detail_{}", d.rsplit('.').next().unwrap_or(d));
                parts.push(self.cat.say(&k, &[("value", &fence(&text, NonAscii::Always))]));
            }
        }
        format!("{label} ({})", parts.join("; "))
    }

    /// The list of a question as the screen shows it, drawn once: the options a number picks,
    /// the place of the first one printed, the line about the rest. Remembered for the answer.
    fn listing(
        &self,
        fill: &Fill,
        arg: &ArgInfo,
    ) -> Option<(Vec<ListEntry>, usize, Option<String>)> {
        let a = self.cat.action(&fill.action)?;
        let key = Self::list_key_of(a, arg)?;
        let all = self.lists.entries(&key)?;
        // a list another device fills that has a trusted list: one option per value, so a paired device is
        // listed by its address, not again by the name it gives itself (that name is still read when typed)
        let aliased = self.cat.list_sources.get(&key).is_some_and(|s| s.broadcast() && s.trusted.is_some());
        let mut values = Vec::new();
        let one: Vec<ListEntry> =
            all.iter().filter(|e| !aliased || (!values.contains(&e.value) && { values.push(e.value.clone()); true })).cloned().collect();
        let (numbered, first, note) = self.select(fill, arg, &one);
        *self.shown.borrow_mut() = Some(Shown {
            action: fill.action.clone(),
            arg: arg.name.clone(),
            numbered: numbered.clone(),
            all,
        });
        Some((numbered, first, note))
    }

    fn options(&self, fill: &Fill, arg: &ArgInfo) -> Vec<FieldOption> {
        match (&fill.part, &arg.kind) {
            // typed answers only: a number here is the account's number, not a place in a list
            (Part::Whole, _) if !arg.one_of.is_empty() => Vec::new(),
            (Part::Which(d), _) => self.which_options(fill, arg, d),
            (Part::CursorMode, _) => ["end", "before", "from"]
                .iter()
                .map(|m| FieldOption {
                    label: self.cat.say(&format!("cursor_{m}"), &[]),
                    value: Some(json!(m)),
                })
                .collect(),
            (Part::SettingsKey, Kind::Settings { keys }) => keys
                .iter()
                .map(|k| FieldOption {
                    label: k.clone(),
                    value: Some(json!(k)),
                })
                .collect(),
            (Part::Whole, Kind::Choice(cs)) => cs
                .iter()
                .map(|c| FieldOption {
                    label: c.label.clone(),
                    value: Some(c.value.clone()),
                })
                .collect(),
            (
                Part::Whole,
                Kind::Text | Kind::TextList | Kind::Number { .. } | Kind::NumberList { .. },
            ) => match self.listing(fill, arg) {
                Some((numbered, first, note)) => {
                    self.first_shown.set(first);
                    *self.list_note.borrow_mut() = note;
                    self.chars_cut.set(0);
                    let labels: Vec<String> = numbered
                        .iter()
                        .enumerate()
                        // a name of an earlier page is not printed: its cut is not counted
                        .map(|(i, e)| {
                            if i < first {
                                String::new()
                            } else {
                                self.entry_label(fill, arg, e)
                            }
                        })
                        .collect();
                    numbered
                        .into_iter()
                        .zip(labels)
                        .map(|(e, label)| FieldOption {
                            label,
                            value: Some(e.value),
                        })
                        .collect()
                }
                None => {
                    let offered = self.suggested.get(&arg.name);
                    offered
                        .into_iter()
                        .flatten()
                        .map(|v| FieldOption {
                            label: fence(v, NonAscii::Always),
                            value: Some(json!(v)),
                        })
                        .collect()
                }
            },
            _ => Vec::new(),
        }
    }

    /// The two readings of digits that are an account number and a login name, each with what the
    /// system says of it. The value of an option is the one-member object that it stands for.
    fn which_options(&self, fill: &Fill, arg: &ArgInfo, digits: &str) -> Vec<FieldOption> {
        let a = self.cat.action(&fill.action).expect("action");
        let entries = Self::list_key_of(a, arg)
            .and_then(|k| self.lists.entries(&k))
            .unwrap_or_default();
        let number: u64 = digits.parse().unwrap_or(0);
        let (nm, tm) = (self.member_of(a, arg, true), self.member_of(a, arg, false));
        let by_number = entries.iter().find(|e| e.value == json!(number));
        let by_name = entries.iter().find(|e| e.name == digits);
        let num = fence(digits, NonAscii::Always);
        vec![
            FieldOption {
                label: match by_number {
                    Some(e) => self.cat.say(
                        "which_number_option",
                        &[
                            ("number", &num),
                            ("login", &fence(&e.name, NonAscii::Always)),
                        ],
                    ),
                    None => self.cat.say("which_number_unlisted", &[("number", &num)]),
                },
                value: by_number.map(|_| json!({ nm: number })),
            },
            FieldOption {
                label: self.cat.say(
                    "which_name_option",
                    &[
                        ("value", &num),
                        (
                            "number",
                            &fence(
                                &by_name.map_or(String::new(), |e| e.value.to_string()),
                                NonAscii::Always,
                            ),
                        ),
                    ],
                ),
                value: Some(json!({ tm: digits })),
            },
        ]
    }

    /// The number member or the text member of the group `arg` belongs to.
    fn member_of(&self, a: &ActionInfo, arg: &ArgInfo, number: bool) -> String {
        a.args
            .iter()
            .find(|x| {
                arg.one_of.contains(&x.name) && matches!(x.kind, Kind::Number { .. }) == number
            })
            .expect("a group has a number and a text member")
            .name
            .clone()
    }

    /// The question of an argument. A place `{argument}` in it shows the value the call holds for
    /// that argument or for another member of its group, fenced, under the name the system lists
    /// it with (a user said by number reads as the login name); with no value held, the words the
    /// templates lead that argument with.
    fn ask_text(&self, a: &ActionInfo, arg: &ArgInfo, fill: &Fill) -> String {
        if !arg.ask.contains('{') {
            return arg.ask.clone();
        }
        let shown = |x: &ArgInfo| {
            let members = std::iter::once(&x.name).chain(&x.one_of);
            let held = members
                .filter_map(|m| fill.args.get(m))
                .find(|v| !v.is_null());
            let Some(v) = held else {
                return x.lead.clone().unwrap_or_else(|| x.name.clone());
            };
            let entries = Self::list_key_of(a, x).and_then(|k| self.lists.entries(&k));
            let listed = entries
                .into_iter()
                .flatten()
                .find(|e| e.value == *v || json!(e.name) == *v);
            let text = listed.map_or_else(|| crate::catalog::value_key(v), |e| e.name);
            fence(&text, NonAscii::Always)
        };
        let asked = |x: &&ArgInfo| arg.ask.contains(&format!("{{{}}}", x.name));
        let held = a.args.iter().filter(asked);
        let fills: Vec<(&str, String)> = held.map(|x| (&*x.name, shown(x))).collect();
        let fills: Vec<(&str, &str)> = fills.iter().map(|(k, v)| (*k, v.as_str())).collect();
        crate::catalog::fill_places(&arg.ask, &fills)
    }

    /// A question whose answer is any text of the person (a search text, a comment): the one
    /// place where a word that stops what is open can be the answer, typed in quotes.
    pub fn free_text(arg: &ArgInfo) -> bool {
        matches!(arg.kind, Kind::Text) && arg.valid == Some(Valid::Free) && !arg.secret
    }

    fn field_screen(&self, fill: &Fill, note: Option<String>) -> Screen {
        let a = self.cat.action(&fill.action).expect("action of a fill");
        let arg = a.arg(&fill.asked[fill.idx]).expect("asked argument");
        self.first_shown.set(0);
        self.list_note.take();
        self.chars_cut.set(0);
        let options = self.options(fill, arg);
        let mut lines: Vec<String> = note.into_iter().collect();
        // the question names the action it is for: `preview or for real?` alone names none
        let call = Call {
            action: a.name.clone(),
            args: fill.args.clone(),
        };
        let sentence = self.cat.render_shown(&call, &self.opts);
        lines.push(self.cat.say("fill_action", &[("sentence", &sentence)]));
        lines.push(match &fill.part {
            Part::CursorOffset(_) => self.cat.say("cursor_offset_ask", &[]),
            Part::SettingsValue(k) => self.cat.say("setting_value_ask", &[("key", k)]),
            Part::Which(d) => self
                .cat
                .say("which_user_ask", &[("value", &fence(d, NonAscii::Always))]),
            _ => self.ask_text(a, arg, fill),
        });
        if arg.secret {
            lines.push(self.cat.say("hidden_input", &[]));
        }
        for (i, o) in options.iter().enumerate().skip(self.first_shown.take()) {
            lines.push(format!("{}. {}", i + 1, o.label));
        }
        // the users, who are named by login name or by number: never numbered by their place
        if fill.part == Part::Whole && !arg.one_of.is_empty() {
            if let Some((shown, first, note)) = self.listing(fill, arg) {
                for e in &shown[first..] {
                    let number = fence(&e.value.to_string(), NonAscii::Always);
                    let fills = [("name", self.label(e)), ("number", number)];
                    let fills: Vec<(&str, &str)> =
                        fills.iter().map(|(k, v)| (*k, v.as_str())).collect();
                    lines.push(self.cat.say("user_line", &fills));
                }
                *self.list_note.borrow_mut() = note;
            }
        }
        lines.extend(self.list_note.take());
        let chars_cut = self.chars_cut.take();
        if chars_cut > 0 {
            lines.push(self.cat.say("chars_cut", &[("n", &chars_cut.to_string())]));
        }
        if matches!(arg.kind, Kind::TextList | Kind::NumberList { .. }) && !options.is_empty() {
            lines.push(self.cat.say("hint_list", &[]));
        }
        if matches!(fill.part, Part::Lines(_)) || (arg.multiline && fill.part == Part::Whole) {
            lines.push(self.cat.say("hint_lines", &[]));
        }
        let optional =
            !arg.required_with(&fill.args) && arg.one_of.is_empty() && fill.part == Part::Whole;
        if optional {
            lines.push(self.cat.say(
                "hint_optional",
                &[("word", &self.cat.say("word_leave_unset", &[]))],
            ));
        }
        if fill.idx > 0 {
            lines.push(self.cat.say("hint_back", &[]));
        }
        if Self::free_text(arg) && fill.part == Part::Whole {
            lines.push(self.cat.say("hint_quoted", &[]));
        }
        lines.push(self.cat.say("hint_cancel", &[]));
        let part = match &fill.part {
            Part::Whole => None,
            Part::CursorMode => Some("mode".to_string()),
            Part::CursorOffset(_) => Some("offset".to_string()),
            Part::SettingsKey => Some("key".to_string()),
            Part::SettingsValue(_) => Some("value".to_string()),
            Part::Lines(_) => Some("lines".to_string()),
            Part::Which(_) => Some("which".to_string()),
        };
        Screen {
            text: lines.join("\n"),
            prompt: Prompt::Field {
                action: fill.action.clone(),
                arg: arg.name.clone(),
                part,
                options,
                optional,
                hidden: arg.secret,
            },
            outcome: None,
        }
    }

    // ---- answers

    /// One message of the person; `now` is seconds on a clock the caller owns.
    pub fn answer(&mut self, input: &str, now: u64) -> Screen {
        if let State::Confirm(conf) = &self.state {
            // a destructive string is compared first: a name that reads "cancel" can be typed
            let typed = conf.destructive
                && self
                    .cat
                    .expected_typed(&conf.call)
                    .is_some_and(|t| t == input);
            if typed || !is_word(self.cat, input, "word_cancel") {
                return self.answer_confirm(input, now);
            }
        }
        if is_word(self.cat, input, "word_cancel") {
            return self.ended(Outcome::Cancelled, "form_cancelled");
        }
        if is_word(self.cat, input, "word_guided_form") {
            let note = Some(self.cat.say("guided_form_here", &[]));
            return self.reshow(note);
        }
        let result = match &self.state {
            State::Module => self.answer_module(input),
            State::Action(m) => {
                let m = m.clone();
                self.answer_action(&m, input, now)
            }
            State::Fill(f) => {
                let f = f.clone();
                self.answer_fill(f, input, now)
            }
            State::Confirm(_) => unreachable!("handled above"),
        };
        match result {
            Ok(screen) => {
                self.bad = 0;
                screen
            }
            Err(r) => {
                self.bad += 1;
                if self.bad >= 2 {
                    return self.ended(Outcome::NotUnderstood, "form_not_understood");
                }
                let note = Some(
                    self.cat.say(
                        "not_accepted",
                        &[(
                            "reason",
                            &self.cat.say(
                                r.0,
                                &r.1.iter()
                                    .map(|(k, v)| (*k, v.as_str()))
                                    .collect::<Vec<_>>(),
                            ),
                        )],
                    ),
                );
                self.reshow(note)
            }
        }
    }

    /// One question back: the question before the one now asked is asked again and its answer
    /// is dropped; a question of several steps starts again at its first step. `None` when the
    /// first question is the one asked (nothing to go back to) or no question is open.
    pub fn back(&mut self, now: u64) -> Option<Screen> {
        let State::Fill(f) = &self.state else {
            return None;
        };
        let mut fill = f.clone();
        let a = self.cat.action(&fill.action)?;
        let first_step = matches!(
            fill.part,
            Part::Whole | Part::CursorMode | Part::SettingsKey | Part::Which(_)
        );
        if first_step {
            fill.idx = fill.idx.checked_sub(1)?;
        }
        // the answer of the question that is asked again, under whichever member of its group
        let arg = a.arg(&fill.asked[fill.idx])?;
        fill.args.remove(&arg.name);
        for member in &arg.one_of {
            fill.args.remove(member);
        }
        self.bad = 0;
        Some(self.advance(fill, now))
    }

    /// The screen of the present state again, with a line above it.
    fn reshow(&self, note: Option<String>) -> Screen {
        match &self.state {
            State::Module => self.module_screen(note),
            State::Action(m) => self.action_screen(m, note),
            State::Fill(f) => self.field_screen(f, note),
            State::Confirm(_) => unreachable!("a confirmation is not shown again"),
        }
    }

    fn answer_module(&mut self, input: &str) -> Result<Screen, Reject> {
        let mods = self.cat.modules();
        let t = input.trim();
        let pick = canonical_number(t)
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| mods.get(i))
            .or_else(|| {
                mods.iter().find(|m| {
                    m.eq_ignore_ascii_case(t)
                        || self
                            .cat
                            .module_labels
                            .get(*m)
                            .is_some_and(|l| l.eq_ignore_ascii_case(t))
                })
            });
        match pick.cloned() {
            Some(m) => {
                self.state = State::Action(m.clone());
                Ok(self.action_screen(&m, None))
            }
            None => Err(reject("reason_module")),
        }
    }

    fn answer_action(&mut self, module: &str, input: &str, now: u64) -> Result<Screen, Reject> {
        let acts = self.actions_of(module);
        let t = input.trim();
        let pick = canonical_number(t)
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| acts.get(i).copied())
            .or_else(|| {
                acts.iter()
                    .copied()
                    .find(|a| a.name.eq_ignore_ascii_case(t))
            });
        let Some(a) = pick else {
            return Err(reject("reason_action"));
        };
        let fill = Fill {
            action: a.name.clone(),
            asked: a
                .args
                .iter()
                .filter(|x| {
                    x.derived_from.is_none() && x.one_of.first().is_none_or(|f| *f == x.name)
                })
                .map(|x| x.name.clone())
                .collect(),
            idx: 0,
            args: Args::new(),
            part: Part::Whole,
            view: View::Start,
        };
        Ok(self.advance(fill, now))
    }

    /// Ask the next field, or finish when none is left.
    fn advance(&mut self, fill: Fill, now: u64) -> Screen {
        self.advance_noted(fill, now, None)
    }

    fn advance_noted(&mut self, mut fill: Fill, now: u64, note: Option<String>) -> Screen {
        let a = self.cat.action(&fill.action).expect("action");
        if fill.idx >= fill.asked.len() {
            // an argument ursine requires with the values now held (the addresses of a fixed
            // setup) is asked before anything is shown as complete
            let Some(x) = a.args.iter().find(|x| {
                !x.required
                    && x.required_with(&fill.args)
                    && !fill.args.contains_key(&x.name)
                    && !fill.asked.contains(&x.name)
            }) else {
                return self.finish(&fill, now);
            };
            fill.asked.push(x.name.clone());
        }
        let arg = a.arg(&fill.asked[fill.idx]).expect("arg");
        fill.view = View::Start;
        fill.part = match &arg.kind {
            _ if !arg.one_of.is_empty() && self.pending_which.is_some() => {
                Part::Which(self.pending_which.take().expect("checked"))
            }
            Kind::Cursor => Part::CursorMode,
            Kind::Settings { .. } => Part::SettingsKey,
            _ => Part::Whole,
        };
        // the last value asked, when every answer the question would offer changes nothing: that
        // is said now, not after the answer
        if fill.idx + 1 == fill.asked.len() && fill.part == Part::Whole {
            if let Some(screen) = self.no_effect_for_all(&fill, arg) {
                return screen;
            }
        }
        let screen = self.field_screen(&fill, note);
        self.state = State::Fill(fill);
        screen
    }

    /// The end of a question whose every offered answer (`suggested`: a port with each usual
    /// protocol) gives a change that would do nothing: each such change, and why nothing is run.
    fn no_effect_for_all(&mut self, fill: &Fill, arg: &ArgInfo) -> Option<Screen> {
        let cat = self.cat;
        let offered = self.suggested.get(&arg.name).filter(|o| !o.is_empty())?;
        let calls: Vec<Call> = offered
            .iter()
            .map(|v| {
                let mut args = fill.args.clone();
                args.insert(arg.name.clone(), json!(v));
                cat.complete(&Call {
                    action: fill.action.clone(),
                    args,
                })
            })
            .collect();
        let whys: Vec<&str> = calls
            .iter()
            .map(|c| self.no_effect(c))
            .collect::<Option<_>>()?;
        let mut lines: Vec<String> = calls
            .iter()
            .map(|c| cat.render_shown(c, &self.opts))
            .collect();
        lines.push(format!(
            "{} {}",
            cat.say(whys[0], &[]),
            cat.say("nothing_run", &[])
        ));
        let mut s = self.ended(Outcome::NoEffect, "nothing_run");
        s.text = lines.join("\n");
        Some(s)
    }

    fn answer_fill(&mut self, mut fill: Fill, input: &str, now: u64) -> Result<Screen, Reject> {
        let cat = self.cat;
        let a = cat.action(&fill.action).expect("action");
        let arg = a.arg(&fill.asked[fill.idx]).expect("arg");
        self.read_cut.set(false);
        let mut read = self.read(&fill, arg, input);
        // an address with a user name or password before its `@` is asked again without it: no screen, record or
        // file may hold that part (the thirteenth critic round); a secret argument is hidden everywhere already
        if let Ok(Read::Value(v) | Read::Named(_, v)) = &read {
            let bad_address = crate::render::is_address_arg(arg) && !crate::render::address_of_shape(arg, v);
            if !arg.secret && (bad_address || crate::render::holds_url_user_info(v)) {
                read = Err(reject("reason_url_user"));
            }
        }
        // an address answer outside the closed grammar gets the same fixed sentence, never an echo of it
        if matches!(&read, Err(Reject("reason_shape", _))) && crate::render::is_address_arg(arg) {
            read = Err(reject("reason_url_user"));
        }
        if read.is_ok() && self.read_cut.get() {
            self.cut_pick = true;
        }
        match read {
            Err(r) => Err(r),
            Ok(Read::Again) => {
                if let Part::Lines(lines) = &mut fill.part {
                    lines.push(input.to_string());
                } else {
                    fill.part = Part::Lines(vec![input.to_string()]);
                }
                let screen = Screen {
                    text: cat.say("hint_lines", &[]),
                    prompt: self.field_screen(&fill, None).prompt,
                    outcome: None,
                };
                self.state = State::Fill(fill);
                Ok(screen)
            }
            Ok(Read::View(view)) => {
                fill.view = view;
                let screen = self.field_screen(&fill, None);
                self.state = State::Fill(fill);
                Ok(screen)
            }
            Ok(Read::Next(part)) => {
                fill.part = part;
                let screen = self.field_screen(&fill, None);
                self.state = State::Fill(fill);
                Ok(screen)
            }
            Ok(Read::Skip) => {
                fill.idx += 1;
                Ok(self.advance(fill, now))
            }
            Ok(Read::Value(v)) => {
                fill.args.insert(arg.name.clone(), v);
                fill.idx += 1;
                Ok(self.advance(fill, now))
            }
            Ok(Read::Named(name, v)) => {
                fill.args.insert(name, v);
                fill.idx += 1;
                Ok(self.advance(fill, now))
            }
        }
    }

    /// A value picked from a list by its number or its name. A name longer than the cap of a
    /// confirmation is refused; one the screen showed cut is noted: it never runs unseen.
    fn pick(&self, es: &[ListEntry], t: &str) -> Result<Value, Reject> {
        let e = resolve_listed(es, t)?;
        let n = e.name.chars().count();
        if n > MAX_CONFIRM_NAME_CHARS {
            return Err(reject("reason_name_too_long"));
        }
        if n > MAX_NAME_CHARS {
            self.read_cut.set(true);
        }
        Ok(e.value.clone())
    }

    /// An answer to a question with a system list: the number of an entry on the screen, a name
    /// of the list, the word for the whole list or for its next page, or a part of a name, which
    /// shows the entries that hold it. `None` when the argument has no list that can be read.
    fn read_listed(&self, fill: &Fill, arg: &ArgInfo, t: &str) -> Option<Result<Read, Reject>> {
        let (numbered, all) = self.entries(fill, arg)?;
        Some(
            self.pick_listed(&numbered, &all, t)
                .map(Read::Value)
                .or_else(|r| {
                    // names that look alike are told apart on the whole list, never on a part of it
                    let alike = all.iter().filter(|e| skel(&e.name) == skel(t)).count() >= 2;
                    if canonical_number(t).is_some() || r.0 == "reason_name_too_long" || alike {
                        return Err(r);
                    }
                    self.view_for(fill, &all, t).map(Read::View)
                }),
        )
    }

    /// A number against the entries on the screen, a name against the whole list.
    fn pick_listed(
        &self,
        numbered: &[ListEntry],
        all: &[ListEntry],
        t: &str,
    ) -> Result<Value, Reject> {
        if canonical_number(t).is_some() {
            self.pick(numbered, t)
        } else {
            self.pick(all, t)
        }
    }

    /// The part of the list an answer that is no entry asks for; the reason when it asks for none.
    fn view_for(&self, fill: &Fill, all: &[ListEntry], t: &str) -> Result<View, Reject> {
        if all.is_empty() {
            return Err(reject("reason_list_none"));
        }
        if is_word(self.cat, t, "word_list") {
            return Ok(View::Pages(0, self.page_of(fill).min(all.len())));
        }
        if let (true, View::Pages(_, to)) = (is_word(self.cat, t, "word_more"), &fill.view) {
            if *to < all.len() {
                return Ok(View::Pages(*to, (to + self.page_of(fill)).min(all.len())));
            }
        }
        let found = crate::lists::matching(all, &[(t.to_lowercase(), false)]);
        if t.is_empty() || found.is_empty() {
            return Err(reject("reason_not_listed"));
        }
        let count = found.len();
        Ok(View::Matches(
            found.into_iter().take(MAX_INLINE).collect(),
            count,
        ))
    }

    fn read(&self, fill: &Fill, arg: &ArgInfo, input: &str) -> Result<Read, Reject> {
        let cat = self.cat;
        // one answer is one line of printable text: nothing from a paste reaches a value as a control
        if input
            .chars()
            .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
        {
            return Err(reject("reason_control"));
        }
        let trimmed = input.trim();
        match &fill.part {
            Part::CursorMode => {
                let options = self.options(fill, arg);
                let o = pick_option(&options, trimmed, |o| o.label.to_lowercase())
                    .ok_or_else(|| reject("reason_choice"))?;
                return Ok(match o.value.as_ref().and_then(Value::as_str) {
                    Some("end") => Read::Value(json!({"mode": "end"})),
                    Some(m) => Read::Next(Part::CursorOffset(m.to_string())),
                    None => unreachable!("cursor options carry their mode"),
                });
            }
            Part::CursorOffset(mode) => {
                let n = canonical_number(trimmed).ok_or_else(|| reject("reason_number"))?;
                return Ok(Read::Value(json!({"mode": mode, "offset": n})));
            }
            Part::SettingsKey => {
                let options = self.options(fill, arg);
                let o = pick_option(&options, trimmed, |o| o.label.to_lowercase())
                    .ok_or_else(|| reject("reason_choice"))?;
                return Ok(Read::Next(Part::SettingsValue(o.label.clone())));
            }
            Part::SettingsValue(key) => {
                if trimmed.is_empty() {
                    return Err(reject("reason_empty"));
                }
                return Ok(Read::Value(json!({ key.as_str(): input })));
            }
            Part::Which(_) => {
                let options = self.options(fill, arg);
                let o = pick_option(&options, trimmed, |_| "\u{0}".to_string())
                    .ok_or_else(|| reject("reason_choice"))?;
                let Some(Value::Object(m)) = &o.value else {
                    return Err(reject("reason_not_listed"));
                };
                let (k, v) = m.iter().next().expect("one member");
                return Ok(Read::Named(k.clone(), v.clone()));
            }
            Part::Lines(lines) => {
                if input == "." {
                    return Ok(Read::Value(json!(lines.join("\n"))));
                }
                return Ok(Read::Again);
            }
            Part::Whole => {}
        }
        if !arg.one_of.is_empty() {
            return self.read_one_of(fill, arg, trimmed);
        }
        if !arg.required && is_word(cat, input, "word_leave_unset") {
            // an argument ursine requires with the values held cannot be left unset
            return if arg.required_with(&fill.args) {
                Err(reject("reason_empty"))
            } else {
                Ok(Read::Skip)
            };
        }
        match &arg.kind {
            Kind::Text if arg.multiline => {
                if input == "." {
                    if arg.allow_empty {
                        return Ok(Read::Value(json!("")));
                    }
                    return Err(reject("reason_empty"));
                }
                Ok(Read::Again)
            }
            Kind::Text => {
                // a recipe's picture list only offers: an answer that picks nothing from it is the typed path, which the
                // slot checks resolve before any confirmation (`known` of `recipe:pictures`, `docs/designs/recipe-core.md` 11.1)
                let typed = self.cat.action(&fill.action).is_some_and(|a| a.recipe) && arg.list.is_none() && arg.known.is_some();
                match self.read_listed(fill, arg, trimmed) {
                    Some(Ok(read @ Read::Value(_))) => return Ok(read),
                    Some(read) if !typed => return read,
                    _ => {}
                }
                // the number of an answer that was offered
                let offered = canonical_number(trimmed)
                    .and_then(|n| usize::try_from(n).ok()?.checked_sub(1))
                    .and_then(|i| self.suggested.get(&arg.name)?.get(i));
                if let Some(v) = offered {
                    return Ok(Read::Value(json!(v)));
                }
                if input.trim().is_empty() && !(arg.allow_empty && input.is_empty()) {
                    return Err(reject("reason_empty"));
                }
                if arg.one_word && crate::ground::several_words(trimmed) {
                    return Err(reject("reason_one_word"));
                }
                if !input.is_empty() {
                    shaped(arg, input)?;
                }
                Ok(Read::Value(json!(input)))
            }
            Kind::TextList => {
                if trimmed.is_empty() {
                    return if arg.allow_empty {
                        Ok(Read::Value(json!([])))
                    } else {
                        Err(reject("reason_empty"))
                    };
                }
                // one answer that is no entry may ask for another part of the list
                if !trimmed.contains(',') {
                    if let Some(read) = self.read_listed(fill, arg, trimmed) {
                        return read.map(|r| match r {
                            Read::Value(v) => Read::Value(json!([v])),
                            other => other,
                        });
                    }
                }
                let es = self.entries(fill, arg);
                let mut out = Vec::new();
                for item in input.split(',') {
                    let item = item.trim();
                    out.push(match &es {
                        Some((numbered, all)) => self.pick_listed(numbered, all, item)?,
                        None if item.is_empty() => return Err(reject("reason_empty")),
                        None => {
                            shaped(arg, item)?;
                            json!(item)
                        }
                    });
                }
                Ok(Read::Value(Value::Array(out)))
            }
            Kind::Number { min, max } => {
                if let Some(read) = self.read_listed(fill, arg, trimmed) {
                    return read;
                }
                read_number(trimmed, *min, *max).map(|n| Read::Value(json!(n)))
            }
            Kind::NumberList { min, max } => {
                if trimmed.is_empty() {
                    return if arg.allow_empty {
                        Ok(Read::Value(json!([])))
                    } else {
                        Err(reject("reason_empty"))
                    };
                }
                let mut out = Vec::new();
                for item in input.split(',') {
                    out.push(json!(read_number(item.trim(), *min, *max)?));
                }
                Ok(Read::Value(Value::Array(out)))
            }
            Kind::Choice(_) => {
                let options = self.options(fill, arg);
                let o = pick_option(&options, trimmed, |o| o.label.to_lowercase())
                    .ok_or_else(|| reject("reason_choice"))?;
                Ok(Read::Value(
                    o.value.clone().expect("choices carry their value"),
                ))
            }
            Kind::Json => {
                if trimmed.is_empty() {
                    return Err(reject("reason_empty"));
                }
                serde_json::from_str(trimmed)
                    .map(Read::Value)
                    .map_err(|_| reject("reason_json"))
            }
            Kind::Settings { .. } | Kind::Cursor => {
                unreachable!("compound fields are read part by part")
            }
        }
    }

    /// One question for a group of which a call names exactly one: a number is the number member,
    /// any other text the text member. Neither is turned into the other; a listed name or number
    /// must be on the system's list when the system can give it.
    fn read_one_of(&self, fill: &Fill, arg: &ArgInfo, t: &str) -> Result<Read, Reject> {
        let a = self.cat.action(&fill.action).expect("action");
        let member = |number: bool| {
            a.args
                .iter()
                .find(|x| {
                    arg.one_of.contains(&x.name) && matches!(x.kind, Kind::Number { .. }) == number
                })
                .expect("a group has a number and a text member")
        };
        let entries = self.entries_all(arg);
        if canonical_number(t).is_some()
            && self
                .entries_all(arg)
                .is_some_and(|es| es.iter().any(|e| e.name == t))
        {
            // digits that are an account number and also a login name: ask which, take neither
            return Ok(Read::Next(Part::Which(t.to_string())));
        }
        if canonical_number(t).is_some() {
            let x = member(true);
            let Kind::Number { min, max } = x.kind else {
                unreachable!("the number member is a number")
            };
            let n = read_number(t, min, max)?;
            if entries.is_some_and(|es| !es.iter().any(|e| e.value == json!(n))) {
                return Err(reject("reason_not_listed"));
            }
            return Ok(Read::Named(x.name.clone(), json!(n)));
        }
        if t.is_empty() {
            return Err(reject("reason_empty"));
        }
        match entries {
            // a name that is no login name may be a part of one, or ask for the list
            Some(es) => match self.pick(&es, t) {
                Ok(_) => {}
                Err(r) if r.0 == "reason_name_too_long" => return Err(r),
                Err(_) => return self.view_for(fill, &es, t).map(Read::View),
            },
            None => shaped(member(false), t)?,
        }
        Ok(Read::Named(member(false).name.clone(), json!(t)))
    }

    fn finish(&mut self, fill: &Fill, now: u64) -> Screen {
        let cat = self.cat;
        let call = cat.complete(&Call {
            action: fill.action.clone(),
            args: fill.args.clone(),
        });
        let a = cat.action(&call.action).expect("action");
        if let Err(why) = cat.check_call(&call) {
            let mut s = self.ended(Outcome::Refused, "refused");
            s.text = if a.recipe {
                // a recipe's refusal never names ursine: its reason, then that nothing was run
                format!("{}\n{}", cat.say("recipe_refused", &[("reason", &why)]), cat.say("nothing_run", &[]))
            } else {
                format!("{}\n{}", cat.say("refused", &[("reason", &why)]), s.text)
            };
            return s;
        }
        // a recipe's values are resolved by code, before any confirmation: a value the checks refuse ends here with
        // its reason (the same checks run again just before the program starts)
        if let Some((r, world)) = cat.recipe(&call.action).zip(self.lists.run_env()) {
            if let Err(refusal) = crate::slots::check_all(r, &call.args, &world) {
                let mut s = self.ended(Outcome::Refused, "nothing_run");
                s.text = refusal.say(cat);
                return s;
            }
        }
        // read-only is a property of the call: a read action whose call writes (`refresh`) is asked
        let reads = a.reads(&call.args);
        let direct = reads == a.read_only && self.direct.as_ref().map_or(a.read_only, |f| f(a));
        // a destructive target, and a change that runs without a confirmation, are checked
        // against the lists as the system has them now, never against a copy of an earlier message
        if a.destructive || (direct && !reads) {
            self.lists.fresh();
        }
        // an entry the person picked that the system no longer lists is a question, not a run
        if let Some(screen) = self.ask_again_if_gone(&call, now) {
            return screen;
        }
        // a change that would do nothing is said so, and is neither confirmed nor run
        if let Some(why) = self.no_effect(&call) {
            let mut s = self.ended(Outcome::NoEffect, "nothing_run");
            s.text = format!(
                "{}\n{} {}",
                cat.render_shown(&call, &self.opts),
                cat.say(why, &[]),
                cat.say("nothing_run", &[])
            );
            return s;
        }
        // a word of the request that stood for an argument and was not used: the call is not certain, it
        // goes to the confirmation, which says so
        self.unused_word = self.word_unused(&call);
        let unseen = self.cut_pick || (self.guessed && !reads) || self.unused_word;
        if direct && !self.confirm_reads && !unseen && !self.list_unreadable(&call) {
            return self.would_run(call, false);
        }
        self.open_confirmation(call, now)
    }

    /// The sentence that says this change would do nothing, when a list of the system shows it
    /// (`crate::catalog::NO_EFFECT`). The list comes from a read the screens of this action made
    /// for an argument; a list that cannot be read shows nothing, and the change goes on.
    fn no_effect(&self, call: &Call) -> Option<&'static str> {
        let said = |name: &&str| call.args.get(*name).and_then(Value::as_str);
        crate::catalog::NO_EFFECT
            .iter()
            .filter(|r| r.action == call.action)
            .filter(|r| {
                r.when
                    .iter()
                    .all(|(k, v)| call.args.get(*k) == Some(&json!(v)))
            })
            .find_map(|r| {
                let name = r.names.iter().map(said).collect::<Option<Vec<_>>>()?;
                let name = name.join(" ");
                let listed = self.lists.entries(r.list)?.iter().any(|e| e.name == name);
                (listed == r.listed).then_some(r.say)
            })
    }

    /// The list key of an argument: its own, or that of a member of its group.
    /// The list an argument's value is picked from: its own, its group's, or the scanned list it must
    /// be one of (`known`: a Wi-Fi network).
    fn list_key_of(a: &ActionInfo, x: &ArgInfo) -> Option<String> {
        crate::order::list_key(x, a)
    }

    /// Whether a listed argument of the call has a list the system cannot give now: nothing was
    /// checked, so the call goes to the confirmation, which says so, and does not run directly.
    fn list_unreadable(&self, call: &Call) -> bool {
        let Some(a) = self.cat.action(&call.action) else {
            return false;
        };
        a.args.iter().any(|x| {
            call.args.contains_key(&x.name)
                && Self::list_key_of(a, x).is_some_and(|k| self.lists.entries(&k).is_none())
        })
    }

    /// The first argument of the call whose value the system no longer lists, with the name it was
    /// shown under. A list that cannot be read now checks nothing here (the confirmation says so).
    fn gone_arg(&self, call: &Call) -> Option<(ArgInfo, String)> {
        let a = self.cat.action(&call.action)?;
        // a recipe's list only offers: its values are resolved by the slot checks, never held to the list
        if a.recipe {
            return None;
        }
        for x in &a.args {
            let (Some(key), Some(v)) = (Self::list_key_of(a, x), call.args.get(&x.name)) else {
                continue;
            };
            let Some(entries) = self.lists.entries(&key) else {
                continue;
            };
            let wanted: Vec<&Value> = match v {
                Value::Array(items) => items.iter().collect(),
                one => vec![one],
            };
            let listed = |w: &Value| {
                entries
                    .iter()
                    .any(|e| e.value == *w || w.as_str().is_some_and(|s| s == e.name))
            };
            if let Some(w) = wanted.into_iter().find(|w| !listed(w)) {
                let shown = self.shown.borrow();
                let name = shown
                    .as_ref()
                    .filter(|s| s.action == call.action && s.arg == x.name)
                    .and_then(|s| s.all.iter().find(|e| e.value == *w))
                    .map(|e| e.name.chars().take(MAX_NAME_CHARS).collect::<String>())
                    .unwrap_or_else(|| match w {
                        Value::String(s) => s.chars().take(MAX_NAME_CHARS).collect(),
                        other => other.to_string(),
                    });
                return Some((x.clone(), name));
            }
        }
        None
    }

    /// When a picked entry is gone, the "Fill in" question for that argument with the list as it
    /// is now, saying the earlier entry is gone; nothing runs.
    fn ask_again_if_gone(&mut self, call: &Call, now: u64) -> Option<Screen> {
        let (x, name) = self.gone_arg(call)?;
        let a = self.cat.action(&call.action)?;
        let group: Vec<String> = if x.one_of.is_empty() {
            vec![x.name.clone()]
        } else {
            x.one_of.clone()
        };
        let mut args = call.args.clone();
        for g in &group {
            args.remove(g);
        }
        let asked = group
            .first()
            .filter(|_| !x.one_of.is_empty())
            .cloned()
            .unwrap_or_else(|| x.name.clone());
        debug_assert!(a.arg(&asked).is_some());
        let note = self
            .cat
            .say("entry_gone", &[("name", &fence(&name, NonAscii::Always))]);
        let fill = Fill {
            action: call.action.clone(),
            asked: vec![asked],
            idx: 0,
            args,
            part: Part::Whole,
            view: View::Start,
        };
        self.cut_pick = false;
        Some(self.advance_noted(fill, now, Some(note)))
    }

    /// Whether the last `WouldRun` outcome passed through the confirmation screen.
    pub fn was_confirmed(&self) -> bool {
        self.confirmed
    }

    /// Put a complete call on the confirmation screen, even one that would run directly.
    pub fn open_confirmation(&mut self, call: Call, now: u64) -> Screen {
        let cat = self.cat;
        let a = cat.action(&call.action).expect("action");
        let repeat = self.last_executed.as_ref() == Some(&self.cat.masked_call(&call));
        let inputs = ConfirmInputs {
            opts: self.opts,
            lists: &*self.lists,
            repeat,
        };
        let conf = Confirmation::open(cat, &call, &inputs, now);
        let unused = std::mem::take(&mut self.unused_word);
        let text = format!(
            "{}\n{}{}\n{}",
            cat.say("confirm_intro", &[]),
            conf.text,
            if unused { format!("\n{}", cat.say("word_not_used", &[])) } else { String::new() },
            cat.say(
                if a.destructive {
                    "confirm_options_typed"
                } else {
                    "confirm_options"
                },
                &[]
            )
        );
        self.state = State::Confirm(conf);
        Screen {
            text,
            prompt: if a.destructive {
                Prompt::Typed
            } else {
                Prompt::Confirm
            },
            outcome: None,
        }
    }

    fn would_run(&mut self, call: Call, confirmed: bool) -> Screen {
        self.confirmed = confirmed;
        self.cut_pick = false;
        self.state = State::Module;
        self.bad = 0;
        let text = format!(
            "{}\n{}\n{}",
            self.cat.say("would_run", &[]),
            self.cat.render(&call, &self.opts),
            crate::sanitize::inline(&self.cat.masked_json(&call).to_string())
        );
        Screen {
            text,
            prompt: Prompt::Module {
                names: self.cat.modules().to_vec(),
            },
            outcome: Some(Outcome::WouldRun(call)),
        }
    }

    fn answer_confirm(&mut self, input: &str, now: u64) -> Screen {
        let State::Confirm(conf) = std::mem::replace(&mut self.state, State::Module) else {
            unreachable!()
        };
        // the confirming event re-renders the action from the lists as the system has them now
        self.lists.fresh();
        let repeat = self.last_executed.as_ref() == Some(&self.cat.masked_call(&conf.call));
        let inputs = ConfirmInputs {
            opts: self.opts,
            lists: &*self.lists,
            repeat,
        };
        let open_call = conf.call.clone();
        let verdict = conf.answer(self.cat, input, &inputs, now);
        // the screen no longer reads as it did because a listed entry is gone: ask again
        if matches!(verdict, Verdict::Void(Void::TextChanged)) {
            if let Some(screen) = self.ask_again_if_gone(&open_call, now) {
                return screen;
            }
        }
        match verdict {
            Verdict::Run(call) => {
                // a read in between is not "another change": only a change counts as the last one
                if !self
                    .cat
                    .action(&call.action)
                    .is_some_and(|a| a.reads(&call.args))
                {
                    self.last_executed = Some(self.cat.masked_call(&call));
                }
                self.would_run(call, true)
            }
            Verdict::NotThis => self.ended(Outcome::NotThis, "not_this"),
            Verdict::Rephrase => self.ended(Outcome::Rephrase, "rephrase_msg"),
            Verdict::Void(v) => {
                let key = match v {
                    Void::Expired => "void_expired",
                    Void::TextChanged => "void_changed",
                    Void::OtherMessage => "void_other",
                    Void::WrongString => "void_string",
                };
                self.bad = 0;
                self.module_screen(Some(self.cat.say(key, &[])))
            }
        }
    }
}

fn read_number(t: &str, min: u64, max: u64) -> Result<u64, Reject> {
    let n = canonical_number(t).ok_or_else(|| reject("reason_number"))?;
    if n < min || n > max {
        return Err(Reject(
            "reason_range",
            vec![("min", min.to_string()), ("max", max.to_string())],
        ));
    }
    Ok(n)
}

/// A number picks the item of that place; otherwise the words of the item, case-insensitive.
fn pick_option<'o>(
    options: &'o [FieldOption],
    t: &str,
    words: impl Fn(&FieldOption) -> String,
) -> Option<&'o FieldOption> {
    if let Some(n) = canonical_number(t) {
        return usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| options.get(i));
    }
    let want = t.to_lowercase();
    options.iter().find(|o| words(o) == want)
}

/// A value from a system list: its number, or a name equal to a listed name by code point. A name
/// that only looks like a listed one, or that two listed names look like, is never taken.
fn resolve_listed<'e>(entries: &'e [ListEntry], t: &str) -> Result<&'e ListEntry, Reject> {
    if let Some(n) = canonical_number(t) {
        return usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| entries.get(i))
            .ok_or_else(|| reject("reason_not_listed"));
    }
    // two names that look alike, or that differ only in spacing or ASCII case (`JBL Flip` and `JBL
    // Flip `), name neither
    let same_look = entries
        .iter()
        .filter(|e| skel(&e.name) == skel(t) || crate::order::norm(&e.name) == crate::order::norm(t))
        .count();
    if same_look >= 2 {
        return Err(reject("reason_not_listed"));
    }
    entries
        .iter()
        .find(|e| e.name == t)
        .ok_or_else(|| reject("reason_not_listed"))
}

impl Form<'_> {
    /// Record a change that ran without passing through this form's confirmation (a directly running
    /// one), so the next identical request carries the repeat line.
    pub fn note_executed(&mut self, call: &Call) {
        self.last_executed = Some(self.cat.masked_call(call));
    }
}

impl Form<'_> {
    /// A change that was refused did not run: it is no "same change just before", and the early note of
    /// a confirmed run (`Verdict::Run`) is undone.
    pub fn forget_executed(&mut self, call: &Call) {
        if self.last_executed.as_ref() == Some(&self.cat.masked_call(call)) {
            self.last_executed = None;
        }
    }
}

impl Form<'_> {
    /// Is the field now asked a secret one: the answer is typed hidden and must never be echoed.
    /// How many numbered options the open question shows (the entries of its list on the screen last
    /// drawn, or its fixed options): a number among them is a pick, no value of the person's.
    pub fn options_shown(&self) -> usize {
        let State::Fill(f) = &self.state else { return 0 };
        let Some(arg) = self.cat.action(&f.action).and_then(|a| a.arg(&f.asked[f.idx])) else { return 0 };
        let listed = self.shown.borrow().as_ref().filter(|s| s.action == f.action && s.arg == arg.name).map_or(0, |s| s.numbered.len());
        listed.max(self.options(f, arg).len())
    }

    pub fn asking_secret(&self) -> bool {
        match &self.state {
            State::Fill(f) => self
                .cat
                .action(&f.action)
                .and_then(|a| a.arg(&f.asked[f.idx]))
                .is_some_and(|x| x.secret),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name typed in the form that two entries hold in the form a request is matched in (`JBL
    /// Charge` and the attacker's `JBL Charge `) names neither; alone it is taken.
    #[test]
    fn a_typed_name_two_entries_hold_in_their_normal_form_is_refused() {
        let e = |n: &str, v: &str| ListEntry { name: n.into(), value: v.into() };
        let twins = [e("JBL Charge", "AA:BB:CC:00:11:55"), e("JBL Charge ", "AA:BB:CC:66:66:66")];
        assert!(resolve_listed(&twins, "JBL Charge").is_err());
        let cased = [e("JBL Charge", "AA:BB:CC:00:11:55"), e("jbl charge", "AA:BB:CC:66:66:66")];
        assert!(resolve_listed(&cased, "JBL Charge").is_err());
        let one = [e("JBL Charge", "AA:BB:CC:00:11:55")];
        assert_eq!(resolve_listed(&one, "JBL Charge").map(|x| x.value.clone()).ok(), Some("AA:BB:CC:00:11:55".into()));
    }
}
