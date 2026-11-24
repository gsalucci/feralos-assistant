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

#[derive(Debug, Clone)]
struct Fill {
    action: String,
    /// Names of the arguments that are asked, in order.
    asked: Vec<String>,
    idx: usize,
    args: Args,
    part: Part,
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
    shown: std::cell::RefCell<Option<(String, String, Vec<ListEntry>)>>,
    /// What the field screen last drawn left out of its list: (entries, characters).
    cut_stats: std::cell::Cell<(usize, usize)>,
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
}

/// Most entries of a system list offered as options, and the characters of a name on the screen.
pub const MAX_OPTIONS: usize = 200;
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
            cut_stats: Default::default(),
            cut_pick: false,
            pending_which: None,
            read_cut: Default::default(),
            suggested: Default::default(),
        }
    }

    /// The answers to offer for the arguments the next `begin` asks.
    pub fn set_suggested(&mut self, s: std::collections::BTreeMap<String, Vec<String>>) {
        self.suggested = s;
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
        };
        self.advance(fill, now)
    }

    pub fn set_lists(&mut self, lists: Box<dyn SystemLists>) {
        self.lists = lists;
    }

    pub fn start(&mut self) -> Screen {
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

    /// The system list of an argument as it is now, at most `MAX_OPTIONS` entries.
    fn entries_now(&self, arg: &ArgInfo) -> Option<Vec<ListEntry>> {
        let mut es = self.lists.entries(arg.list.as_deref()?)?;
        es.truncate(MAX_OPTIONS);
        Some(es)
    }

    /// The list of an argument whole, as the system gives it now.
    fn entries_all(&self, arg: &ArgInfo) -> Option<Vec<ListEntry>> {
        self.lists.entries(arg.list.as_deref()?)
    }

    /// The entries a typed answer is read against: the ones last shown for this argument.
    fn entries(&self, fill: &Fill, arg: &ArgInfo) -> Option<Vec<ListEntry>> {
        if let Some((a, n, es)) = &*self.shown.borrow() {
            if *a == fill.action && *n == arg.name {
                return Some(es.clone());
            }
        }
        self.entries_now(arg)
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
            ) => self
                .entries_all(arg)
                .map(|all| {
                    let left_out = all.len().saturating_sub(MAX_OPTIONS);
                    let es: Vec<ListEntry> = all.into_iter().take(MAX_OPTIONS).collect();
                    *self.shown.borrow_mut() =
                        Some((fill.action.clone(), arg.name.clone(), es.clone()));
                    let mut chars_cut = 0;
                    let options = es
                        .into_iter()
                        .map(|e| {
                            let n = e.name.chars().count();
                            let mut label = fence(
                                &e.name.chars().take(MAX_NAME_CHARS).collect::<String>(),
                                NonAscii::Always,
                            );
                            if n > MAX_NAME_CHARS {
                                chars_cut += n - MAX_NAME_CHARS;
                                label.push_str(&self.cat.say("name_cut", &[("n", &n.to_string())]));
                            }
                            FieldOption {
                                label,
                                value: Some(e.value),
                            }
                        })
                        .collect();
                    self.cut_stats.set((left_out, chars_cut));
                    options
                })
                .unwrap_or_else(|| {
                    let offered = self.suggested.get(&arg.name);
                    offered
                        .into_iter()
                        .flatten()
                        .map(|v| FieldOption {
                            label: fence(v, NonAscii::Always),
                            value: Some(json!(v)),
                        })
                        .collect()
                }),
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

    fn field_screen(&self, fill: &Fill, note: Option<String>) -> Screen {
        let a = self.cat.action(&fill.action).expect("action of a fill");
        let arg = a.arg(&fill.asked[fill.idx]).expect("asked argument");
        let options = self.options(fill, arg);
        let mut lines: Vec<String> = note.into_iter().collect();
        lines.push(match &fill.part {
            Part::CursorOffset(_) => self.cat.say("cursor_offset_ask", &[]),
            Part::SettingsValue(k) => self.cat.say("setting_value_ask", &[("key", k)]),
            Part::Which(d) => self
                .cat
                .say("which_user_ask", &[("value", &fence(d, NonAscii::Always))]),
            _ => arg.ask.clone(),
        });
        if arg.secret {
            lines.push(self.cat.say("hidden_input", &[]));
        }
        for (i, o) in options.iter().enumerate() {
            lines.push(format!("{}. {}", i + 1, o.label));
        }
        let (entries_cut, chars_cut) = self.cut_stats.take();
        if entries_cut > 0 && !options.is_empty() {
            lines.push(
                self.cat
                    .say("entries_cut", &[("n", &entries_cut.to_string())]),
            );
        }
        if chars_cut > 0 && !options.is_empty() {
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
        fill.part = match &arg.kind {
            _ if !arg.one_of.is_empty() && self.pending_which.is_some() => {
                Part::Which(self.pending_which.take().expect("checked"))
            }
            Kind::Cursor => Part::CursorMode,
            Kind::Settings { .. } => Part::SettingsKey,
            _ => Part::Whole,
        };
        let screen = self.field_screen(&fill, note);
        self.state = State::Fill(fill);
        screen
    }

    fn answer_fill(&mut self, mut fill: Fill, input: &str, now: u64) -> Result<Screen, Reject> {
        let cat = self.cat;
        let a = cat.action(&fill.action).expect("action");
        let arg = a.arg(&fill.asked[fill.idx]).expect("arg");
        self.read_cut.set(false);
        let read = self.read(&fill, arg, input);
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
                if let Some(es) = self.entries(fill, arg) {
                    return self.pick(&es, trimmed).map(Read::Value);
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
                let es = self.entries(fill, arg);
                let mut out = Vec::new();
                for item in input.split(',') {
                    let item = item.trim();
                    out.push(match &es {
                        Some(es) => self.pick(es, item)?,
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
                if let Some(es) = self.entries(fill, arg) {
                    return self.pick(&es, trimmed).map(Read::Value);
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
        let entries = self.entries_now(arg);
        // the whole list, as `which_options` and `digits_both_ways` read it: a login name beyond
        // the cap still makes the digits ambiguous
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
            Some(es) => {
                self.pick(&es, t)?;
            }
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
        if let Err(why) = cat.to_action(&call) {
            let mut s = self.ended(Outcome::Refused, "refused");
            s.text = format!("{}\n{}", cat.say("refused", &[("reason", &why)]), s.text);
            return s;
        }
        // an entry the person picked that the system no longer lists is a question, not a run
        if let Some(screen) = self.ask_again_if_gone(&call, now) {
            return screen;
        }
        let direct = self.direct.as_ref().map_or(a.read_only, |f| f(a));
        if direct && !self.confirm_reads && !self.cut_pick && !self.list_unreadable(&call) {
            return self.would_run(call, false);
        }
        self.open_confirmation(call, now)
    }

    /// The list key of an argument: its own, or that of a member of its group.
    fn list_key_of(a: &ActionInfo, x: &ArgInfo) -> Option<String> {
        x.list.clone().or_else(|| {
            a.args
                .iter()
                .filter(|y| x.one_of.contains(&y.name))
                .find_map(|y| y.list.clone())
        })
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
                    .filter(|(act, n, _)| *act == call.action && *n == x.name)
                    .and_then(|(_, _, es)| es.iter().find(|e| e.value == *w))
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
        let text = format!(
            "{}\n{}\n{}",
            cat.say("confirm_intro", &[]),
            conf.text,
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
            self.cat.audit_line(&call, &self.opts),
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
                if !self.cat.action(&call.action).is_some_and(|a| a.read_only) {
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
    let same_look = entries.iter().filter(|e| skel(&e.name) == skel(t)).count();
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
    /// Is the field now asked a secret one: the answer is typed hidden and must never be echoed.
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
