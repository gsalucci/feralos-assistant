//! The five states and the certainty rule of `docs/designs/interaction-contract.md`.
//!
//! Every request ends in exactly one of: run a read, confirm a change, choose, fill in, out of
//! scope. All of it is decided here, in code; the model only proposes (behind [`Proposer`]) and
//! ursine is reached only behind [`Ursine`], which a later step implements on the daemon's socket
//! and the tests implement with a recorder. A change runs only on the confirming event of the bound
//! confirmation of [`crate::form::Form`]; a pick is never that event.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use serde_json::Value;
use toolgen::ToolList;

use crate::catalog::{ActionInfo, Args, Call, Catalog, Kind, ReadbackSpec};
use crate::choose::{build_list, Scorer, LIST_LEN};
use crate::escape::{fence, NonAscii};
use crate::form::{Form, Outcome, Prompt, Screen};
use crate::ground::{evaluate, Eval};
use crate::lists::{ListEntry, SystemLists};
use crate::render::{ConfirmInputs, RenderOptions};
use crate::router::{self, AskRule, Route, Text};
use crate::text::split_lines;

/// What the model proposed for one request in one module.
#[derive(Debug, Clone, PartialEq)]
pub enum Proposal {
    Action {
        action: String,
        args: Args,
    },
    /// `{"ask": "<parameter>"}`: the model says a value is missing; with no action named it picks
    /// nothing, so the code's own reading builds the list.
    Ask(String),
    Nothing,
}

impl Proposal {
    /// The model's JSON answer, checked against `module`: a known action of that module, its own
    /// arguments only, nulls dropped, digit strings of number arguments turned into numbers.
    pub fn from_value(cat: &Catalog, module: &str, v: &Value) -> Proposal {
        let Some(o) = v.as_object() else {
            return Proposal::Nothing;
        };
        if let Some(a) = o.get("action").and_then(Value::as_str) {
            let Some(info) = cat.action(a).filter(|i| i.module == module) else {
                return Proposal::Nothing;
            };
            let mut args = Args::new();
            for arg in &info.args {
                let Some(x) = o.get(&arg.name).filter(|x| !x.is_null()) else {
                    continue;
                };
                let x = match (&arg.kind, x) {
                    (Kind::Number { .. }, Value::String(s)) => s
                        .parse::<u64>()
                        .ok()
                        .filter(|n| n.to_string() == *s)
                        .map_or_else(|| x.clone(), Value::from),
                    _ => x.clone(),
                };
                args.insert(arg.name.clone(), x);
            }
            return Proposal::Action {
                action: a.to_string(),
                args,
            };
        }
        match o.get("ask").and_then(Value::as_str) {
            Some(p) => Proposal::Ask(p.to_string()),
            None => Proposal::Nothing,
        }
    }
}

/// The model's side: one answer per module and request line, forced to the module's schema.
pub trait Proposer {
    fn propose(&mut self, module: &str, request: &str) -> Proposal;
}

/// ursine's side: runs one typed action as the logged-in person and returns what it said.
pub trait Ursine {
    fn execute(&mut self, call: &Call) -> Result<String, String>;
}

/// Everything the certainty rule is judged with; the numbers are the contract's starting values.
#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub router_threshold: f64,
    pub ask: AskRule,
    pub text: Text,
    /// Condition 4's margin, in shared words.
    pub margin: usize,
    pub mutant: Mutant,
    pub confirm: ConfirmPolicy,
    pub decline: Decline,
    /// Measurement only: every non-destructive change runs unconfirmed under `destructive_only`,
    /// whatever the list says.
    pub unconfirmed_all: bool,
}

/// What a request does that the router declines (its best score is under the threshold).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decline {
    /// The plan: no candidate at all, out of scope.
    OutOfScope,
    /// A choice among the code-scored actions of the two best modules, never certain, the model
    /// not asked; out of scope only when even the best score is under 1.0 (the ask rule's floor).
    Choose,
}

/// Which changes need the person's confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmPolicy {
    /// Every change is confirmed (the plan as first reviewed).
    EveryChange,
    /// Only destructive actions are confirmed (typed string); other changes run directly when
    /// certain, if their action is in `data/templates/runs-unconfirmed.txt`, else they are confirmed.
    DestructiveOnly,
}

pub const RUNS_UNCONFIRMED: &str = include_str!("../../../data/runs-unconfirmed.json");

/// The action names of the data file.
pub fn runs_unconfirmed_list() -> BTreeSet<String> {
    let v: Value = serde_json::from_str(RUNS_UNCONFIRMED).expect("data/runs-unconfirmed.json");
    v["actions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// A deliberately broken build, for the controls of "How it is measured".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutant {
    None,
    /// Proposes the first candidate of the list as certain every time.
    FirstIsCertain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            router_threshold: 4.5,
            ask: AskRule::Group {
                ratio: 0.7,
                floor: 1.0,
            },
            text: Text::Full,
            margin: 1,
            mutant: Mutant::None,
            confirm: ConfirmPolicy::DestructiveOnly,
            decline: Decline::OutOfScope,
            unconfirmed_all: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    RunRead,
    /// A change that runs without a confirmation (policy `destructive_only`, an action that is
    /// listed in `data/templates/runs-unconfirmed.txt`).
    RunChange,
    Confirm,
    Choose,
    FillIn,
    OutOfScope,
    /// A confirmed change (or a read confirmed after a paste) was sent to ursine.
    Executed,
    Cancelled,
    GuidedForm,
    GuidedOffer,
    NotThis,
    Rephrase,
    Refused,
    /// A void confirmation: one line, nothing run (the message that voided it is handled after).
    Void,
    Info,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub text: String,
    pub tag: Tag,
    /// The calls sent to ursine because of this message.
    pub executed: Vec<Call>,
    /// "Choose": the options, each as the call its sentence shows (unfilled slots are unset).
    pub options: Vec<Call>,
    /// "Confirm", "Run a read", "Fill in": the typed action as shown (what is grounded so far).
    pub call: Option<Call>,
    /// "Fill in": the argument that is asked.
    pub asked: Option<String>,
    /// What a destructive confirmation asks to be typed.
    pub typed: Option<String>,
}

impl Reply {
    pub fn new(tag: Tag, text: String) -> Reply {
        Reply {
            text,
            tag,
            executed: Vec::new(),
            options: Vec::new(),
            call: None,
            asked: None,
            typed: None,
        }
    }
}

/// The lists, shared between the dialogue and the form it drives, and swappable at any time.
#[derive(Clone)]
struct SharedLists(Rc<RefCell<Box<dyn SystemLists>>>);

impl SystemLists for SharedLists {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        self.0.borrow().entries(key)
    }
}

#[derive(Debug, Clone)]
struct Opt {
    action: String,
    /// What the model proposed for this action; empty for a candidate the code scored.
    proposed: Args,
    line: String,
    line_no: Option<usize>,
}

enum Mode {
    Idle,
    Choose { opts: Vec<Opt>, multi: bool },
    AwaitRephrase,
    Fill { multi: bool },
    Confirm { multi: bool },
    Guided,
}

enum Verdict {
    OutOfScope(Vec<String>),
    Choose(Vec<Opt>),
    /// One action: its grounded arguments and the ones still to ask.
    One(Opt, Eval),
}

pub struct Dialogue<'a> {
    cat: &'a Catalog,
    tools: ToolList,
    descs: Vec<(String, String)>,
    scorer: Scorer,
    params: Params,
    proposer: Box<dyn Proposer + 'a>,
    ursine: Box<dyn Ursine + 'a>,
    lists: SharedLists,
    form: Form<'a>,
    mode: Mode,
    rounds: u32,
}

/// Unsuccessful rounds in a row after which the guided form is offered.
const ROUNDS: u32 = 2;

fn is_word(cat: &Catalog, input: &str, key: &str) -> bool {
    input.trim().to_lowercase() == cat.say(key, &[])
}

fn pick_number(t: &str, n: usize) -> Option<usize> {
    let k: usize = t.parse().ok().filter(|k: &usize| k.to_string() == t)?;
    (1..=n).contains(&k).then(|| k - 1)
}

impl<'a> Dialogue<'a> {
    pub fn new(
        cat: &'a Catalog,
        tools: ToolList,
        step1: &str,
        proposer: Box<dyn Proposer + 'a>,
        ursine: Box<dyn Ursine + 'a>,
        lists: Box<dyn SystemLists>,
        params: Params,
    ) -> Dialogue<'a> {
        let shared = SharedLists(Rc::new(RefCell::new(lists)));
        let descs = router::descriptions(step1, &tools);
        let mut d = Dialogue {
            cat,
            descs,
            tools,
            scorer: Scorer::new(cat),
            params,
            proposer,
            ursine,
            form: Form::new(cat, Box::new(shared.clone()), RenderOptions::default()),
            lists: shared,
            mode: Mode::Idle,
            rounds: 0,
        };
        d.set_unconfirmed(None);
        d
    }

    /// Which non-destructive changes run unconfirmed under `destructive_only`: the data file's list,
    /// or the list given here (measurement and tests).
    pub fn set_unconfirmed(&mut self, list: Option<BTreeSet<String>>) {
        let list = list.unwrap_or_else(runs_unconfirmed_list);
        let (policy, all) = (self.params.confirm, self.params.unconfirmed_all);
        self.form.set_direct(Rc::new(move |a: &ActionInfo| {
            a.read_only
                || (policy == ConfirmPolicy::DestructiveOnly
                    && !a.destructive
                    && (all || list.contains(&a.name)))
        }));
    }

    pub fn set_lists(&mut self, lists: Box<dyn SystemLists>) {
        *self.lists.0.borrow_mut() = lists;
    }

    fn opts(&self) -> RenderOptions {
        RenderOptions::default()
    }

    // ---- one message

    /// One message of the person; `now` is seconds on a clock the caller owns.
    pub fn message(&mut self, raw: &str, now: u64) -> Reply {
        let mode = std::mem::replace(&mut self.mode, Mode::Idle);
        match mode {
            Mode::Guided => self.forward(raw, now, false, true),
            Mode::Confirm { multi } => {
                let r = self.forward(raw, now, multi, false);
                if r.tag == Tag::Void {
                    // the message is handled as if no confirmation were open
                    let next = self.request(raw, now);
                    return Reply {
                        text: format!("{}\n{}", r.text, next.text),
                        ..next
                    };
                }
                r
            }
            Mode::Fill { multi } => {
                if is_word(self.cat, raw, "word_cancel") {
                    self.rounds = 0;
                    return Reply::new(Tag::Cancelled, self.cat.say("form_cancelled", &[]));
                }
                if is_word(self.cat, raw, "word_guided_form") {
                    return self.open_guided();
                }
                self.forward(raw, now, multi, false)
            }
            Mode::Choose { opts, multi } => self.answer_choose(opts, multi, raw, now),
            Mode::AwaitRephrase => self.request(raw, now),
            Mode::Idle => {
                if is_word(self.cat, raw, "word_guided_form") {
                    return self.open_guided();
                }
                if is_word(self.cat, raw, "word_cancel") {
                    return Reply::new(Tag::Info, self.cat.say("form_cancelled", &[]));
                }
                self.rounds = 0;
                self.request(raw, now)
            }
        }
    }

    fn open_guided(&mut self) -> Reply {
        self.rounds = 0;
        self.form.set_bad(0);
        let s = self.form.start();
        self.mode = Mode::Guided;
        Reply::new(Tag::GuidedForm, s.text)
    }

    /// Offer the guided form instead of asking again.
    fn offer_guided(&mut self) -> Reply {
        self.rounds = 0;
        self.mode = Mode::Idle;
        Reply::new(Tag::GuidedOffer, self.cat.say("offer_guided", &[]))
    }

    /// Hand the message to the form, which owns the fill-in questions, the bound confirmation and
    /// the guided form itself, and turn its screen into a reply.
    fn forward(&mut self, raw: &str, now: u64, multi: bool, guided: bool) -> Reply {
        self.form.set_bad(self.rounds);
        let screen = self.form.answer(raw, now);
        self.rounds = self.form.bad();
        self.after_form(screen, multi, guided, true)
    }

    fn after_form(&mut self, screen: Screen, multi: bool, guided: bool, answered: bool) -> Reply {
        let cat = self.cat;
        match (&screen.outcome, &screen.prompt) {
            (Some(Outcome::WouldRun(call)), _) => {
                let call = call.clone();
                self.rounds = 0;
                self.mode = Mode::Idle;
                self.execute(call, answered)
            }
            (Some(Outcome::Cancelled), _) => {
                self.rounds = 0;
                self.mode = Mode::Idle;
                Reply::new(Tag::Cancelled, cat.say("form_cancelled", &[]))
            }
            (Some(Outcome::NotThis), _) => {
                self.mode = Mode::Idle;
                Reply::new(Tag::NotThis, cat.say("not_this", &[]))
            }
            (Some(Outcome::Rephrase), _) => {
                self.mode = Mode::Idle;
                Reply::new(Tag::Rephrase, cat.say("rephrase_msg", &[]))
            }
            (Some(Outcome::Refused), _) => {
                self.mode = Mode::Idle;
                Reply::new(Tag::Refused, screen.text)
            }
            (Some(Outcome::NotUnderstood), _) if !guided => self.offer_guided(),
            (Some(Outcome::NotUnderstood), _) => {
                self.mode = Mode::Guided;
                Reply::new(Tag::GuidedForm, screen.text)
            }
            (None, Prompt::Field { arg, .. }) => {
                self.mode = Mode::Fill { multi };
                let mut r = Reply::new(Tag::FillIn, screen.text.clone());
                r.asked = Some(arg.clone());
                r.call = self.form.current_call();
                r
            }
            (None, Prompt::Confirm | Prompt::Typed) => {
                self.mode = Mode::Confirm { multi };
                let call = self.form.current_call();
                let mut r = Reply::new(Tag::Confirm, screen.text.clone());
                r.typed = call.as_ref().and_then(|c| cat.expected_typed(c));
                r.call = call;
                r
            }
            (None, _) if guided => {
                self.mode = Mode::Guided;
                Reply::new(Tag::GuidedForm, screen.text)
            }
            // the form dropped a confirmation: its first line says why
            (None, _) => {
                self.mode = Mode::Idle;
                let first = screen.text.lines().next().unwrap_or("").to_string();
                Reply::new(Tag::Void, first)
            }
        }
    }

    fn execute(&mut self, call: Call, confirmed: bool) -> Reply {
        let cat = self.cat;
        let info = cat.action(&call.action).expect("a known action");
        let read = info.read_only;
        let result = self.ursine.execute(&call);
        let framed = |r: &Result<String, String>| match r {
            Ok(t) => frame(t),
            Err(e) => frame(&format!("ursine refused: {e}")),
        };
        let mut text = if read {
            format!(
                "{}\n{}",
                cat.showing_line(&call, &self.opts()),
                framed(&result)
            )
        } else {
            // a change: what ran, its consequence, what ursine said, then the state read back
            let inputs = ConfirmInputs {
                opts: self.opts(),
                lists: &self.lists,
                repeat: false,
            };
            let body = cat.confirmation_body(&call, &inputs);
            let said = match &result {
                Ok(_) => cat.say("reported_success", &[]),
                Err(e) => cat.say("reported_refusal", &[("reason", &frame(e))]),
            };
            format!("{}\n{body}\n{said}", cat.say("ran_change", &[]))
        };
        if !read && result.is_ok() {
            text.push_str(&format!("\n{}", self.read_back(&call)));
        }
        let tag = match (read, confirmed) {
            (true, false) => Tag::RunRead,
            (false, false) => Tag::RunChange,
            _ => Tag::Executed,
        };
        let mut r = Reply::new(tag, text);
        r.call = Some(call.clone());
        r.executed.push(call);
        r
    }

    /// The read of the action's `readback` field, run at once as the same person, framed under its
    /// own sentence; or the plain statement that the effect cannot be shown by a read.
    fn read_back(&mut self, call: &Call) -> String {
        let cat = self.cat;
        let Some(ReadbackSpec::Read(rb)) =
            cat.action(&call.action).and_then(|a| a.readback.clone())
        else {
            return cat.say("not_verified", &[]);
        };
        let mut args = Args::new();
        for (read_arg, from) in &rb.args {
            match call.args.get(from) {
                Some(v) => {
                    args.insert(read_arg.clone(), v.clone());
                }
                None => return cat.say("not_verified", &[]),
            }
        }
        let read = Call {
            action: rb.action,
            args,
        };
        match self.ursine.execute(&read) {
            Ok(t) => format!("{}\n{}", cat.showing_line(&read, &self.opts()), frame(&t)),
            Err(_) => cat.say("check_failed", &[]),
        }
    }

    // ---- a request

    fn request(&mut self, raw: &str, now: u64) -> Reply {
        let lines = split_lines(raw);
        match lines.len() {
            0 => Reply::new(Tag::Info, self.cat.say("nothing_to_do", &[])),
            1 => {
                let v = self.analyze(&lines[0], None);
                self.state_of(v, false, &[], now)
            }
            _ => self.paste(&lines, now),
        }
    }

    /// A paste of several lines, line by line (item 7 of "Prompt injection").
    fn paste(&mut self, lines: &[String], now: u64) -> Reply {
        let verdicts: Vec<(usize, Verdict)> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i + 1, self.analyze(l, Some(i + 1))))
            .filter(|(_, v)| !matches!(v, Verdict::OutOfScope(_)))
            .collect();
        match verdicts.len() {
            0 => {
                let near = self.nearest(lines.first().map_or("", String::as_str));
                self.out_of_scope(near)
            }
            1 => {
                let (n, v) = verdicts.into_iter().next().expect("one");
                self.state_of(v, true, &[n], now)
            }
            _ => {
                let mut opts: Vec<Opt> = Vec::new();
                let mut seen: Vec<(String, Args)> = Vec::new();
                let mut left_out: Vec<usize> = Vec::new();
                for (n, v) in verdicts {
                    let first = match v {
                        Verdict::Choose(list) => list.into_iter().next(),
                        Verdict::One(o, _) => Some(o),
                        Verdict::OutOfScope(_) => None,
                    };
                    let Some(o) = first else { continue };
                    let key = (o.action.clone(), self.sent_of(&o));
                    if seen.contains(&key) {
                        continue;
                    }
                    if opts.len() >= LIST_LEN {
                        left_out.push(n);
                        continue;
                    }
                    seen.push(key);
                    opts.push(o);
                }
                self.show_choose(opts, true, &left_out)
            }
        }
    }

    fn sent_of(&self, o: &Opt) -> Args {
        match self.cat.action(&o.action) {
            Some(a) => evaluate(self.cat, a, &o.proposed, &o.line, &self.lists).sent,
            None => Args::new(),
        }
    }

    fn nearest(&self, line: &str) -> Vec<String> {
        router::rank(&self.tools, &self.descs, line, self.params.text)
            .into_iter()
            .take(3)
            .map(|r| r.0)
            .collect()
    }

    /// The router's modules for a line, the model's answers, and the verdict of the rules.
    fn analyze(&mut self, line: &str, line_no: Option<usize>) -> Verdict {
        let cat = self.cat;
        let ranked = router::rank(&self.tools, &self.descs, line, self.params.text);
        let route = router::decide(&ranked, line, self.params.router_threshold, self.params.ask);
        let score_of = |m: &str| ranked.iter().find(|r| r.0 == m).map_or(0.0, |r| r.1);
        let tops: Vec<String> = match &route {
            Route::Decline(_) => Vec::new(),
            Route::Module(m, _) => vec![m.clone()],
            Route::AskModule(ms) => {
                let mut v = ms.clone();
                v.sort_by(|a, b| score_of(b).total_cmp(&score_of(a)).then(a.cmp(b)));
                v
            }
        };
        let mut declined = false;
        let mut tops = tops;
        if tops.is_empty() {
            let best = ranked.first().map_or(0.0, |r| r.1);
            if self.params.decline == Decline::OutOfScope || best < 1.0 {
                return Verdict::OutOfScope(self.nearest(line));
            }
            declined = true;
            tops = ranked.iter().take(2).map(|r| r.0.clone()).collect();
        }
        let answers: Vec<Option<(usize, Args)>> = tops
            .iter()
            .map(
                |m| match (!declined).then(|| self.proposer.propose(m, line)) {
                    Some(Proposal::Action { action, args }) => cat
                        .actions()
                        .iter()
                        .position(|a| a.name == action)
                        .map(|i| (i, args)),
                    _ => None,
                },
            )
            .collect();
        let req = Scorer::request_words(cat, line);
        let idx: Vec<Option<usize>> = answers.iter().map(|a| a.as_ref().map(|x| x.0)).collect();
        let list = build_list(cat, &self.scorer, &req, &tops, &idx);
        let opt_of = |i: usize| -> Opt {
            let proposed = answers
                .iter()
                .flatten()
                .find(|(j, _)| *j == i)
                .map(|(_, a)| a.clone())
                .unwrap_or_default();
            Opt {
                action: cat.actions()[i].name.clone(),
                proposed,
                line: line.to_string(),
                line_no,
            }
        };
        let one = |this: &Self, i: usize| -> Verdict {
            let o = opt_of(i);
            let ev = evaluate(cat, &cat.actions()[i], &o.proposed, line, &this.lists);
            Verdict::One(o, ev)
        };
        if declined {
            return Verdict::Choose(list.into_iter().map(opt_of).collect());
        }
        if self.params.mutant == Mutant::FirstIsCertain {
            return list
                .first()
                .map_or_else(|| Verdict::OutOfScope(Vec::new()), |&i| one(self, i));
        }
        // conditions 1, 2 and 4 decide the action; condition 3 only then
        if let (Route::Module(m, _), Some(Some((i, _)))) = (&route, answers.first()) {
            let top = self
                .scorer
                .ranked(cat, m, &req)
                .first()
                .map_or(0, |&t| self.scorer.score(t, &req));
            let passes = !self.scorer.in_pair(*i)
                && self.scorer.score(*i, &req) >= top.saturating_sub(self.params.margin);
            if passes {
                return one(self, *i);
            }
        }
        Verdict::Choose(list.into_iter().map(opt_of).collect())
    }

    /// Turn a verdict into the screen of its state.
    fn state_of(&mut self, v: Verdict, multi: bool, lines: &[usize], now: u64) -> Reply {
        match v {
            Verdict::OutOfScope(near) => self.out_of_scope(near),
            Verdict::Choose(opts) => self.show_choose(opts, multi, &[]),
            Verdict::One(o, ev) => self.proceed(&o, ev, multi, lines.first().copied(), now),
        }
    }

    fn out_of_scope(&mut self, near: Vec<String>) -> Reply {
        self.mode = Mode::Idle;
        Reply::new(
            Tag::OutOfScope,
            self.cat
                .say("out_of_scope", &[("modules", &near.join(", "))]),
        )
    }

    /// One action is settled: ask what is missing, or run the read, or confirm the change.
    fn proceed(
        &mut self,
        o: &Opt,
        ev: Eval,
        multi: bool,
        line_no: Option<usize>,
        now: u64,
    ) -> Reply {
        let call = Call {
            action: o.action.clone(),
            args: ev.sent,
        };
        let screen = self.form.begin(call, ev.fill, multi, now);
        self.form.set_bad(self.rounds);
        let mut r = self.after_form(screen, multi, false, false);
        if let Some(n) = line_no.or(o.line_no).filter(|_| multi) {
            r.text = format!(
                "{}\n{}",
                self.cat.say(
                    "from_line",
                    &[
                        ("n", &n.to_string()),
                        ("line", &fence(&o.line, NonAscii::Always))
                    ]
                ),
                r.text
            );
        }
        r
    }

    fn show_choose(&mut self, opts: Vec<Opt>, multi: bool, left_out: &[usize]) -> Reply {
        let cat = self.cat;
        let mut lines = vec![cat.say("choose_intro", &[])];
        let mut calls = Vec::new();
        for (i, o) in opts.iter().enumerate() {
            let call = Call {
                action: o.action.clone(),
                args: self
                    .cat
                    .action(&o.action)
                    .map(|a| evaluate(cat, a, &o.proposed, &o.line, &self.lists).sent)
                    .unwrap_or_default(),
            };
            let mut s = format!("{}. {}", i + 1, cat.render(&call, &self.opts()));
            if multi {
                if let Some(n) = o.line_no {
                    s = format!(
                        "{}. {}",
                        i + 1,
                        cat.say(
                            "from_line_option",
                            &[
                                ("n", &n.to_string()),
                                ("line", &fence(&o.line, NonAscii::Always)),
                                ("sentence", &cat.render(&call, &self.opts())),
                            ]
                        )
                    );
                }
            }
            lines.push(s);
            calls.push(call);
        }
        if !left_out.is_empty() {
            lines.push(cat.say("lines_left_out", &[("lines", &join_numbers(left_out))]));
        }
        lines.push(cat.say("choose_options", &[]));
        self.mode = Mode::Choose { opts, multi };
        let mut r = Reply::new(Tag::Choose, lines.join("\n"));
        r.options = calls;
        r
    }

    fn answer_choose(&mut self, opts: Vec<Opt>, multi: bool, raw: &str, now: u64) -> Reply {
        let cat = self.cat;
        let t = raw.trim();
        if is_word(cat, raw, "word_cancel") {
            self.rounds = 0;
            return Reply::new(Tag::Cancelled, cat.say("form_cancelled", &[]));
        }
        if is_word(cat, raw, "word_guided_form") {
            return self.open_guided();
        }
        if let Some(i) = pick_number(t, opts.len()) {
            self.rounds = 0;
            let o = opts[i].clone();
            let a: &ActionInfo = cat.action(&o.action).expect("a listed action");
            let ev = evaluate(cat, a, &o.proposed, &o.line, &self.lists);
            return self.proceed(&o, ev, multi, o.line_no, now);
        }
        // "none of these", "rephrase", or an answer that is not an option: an unsuccessful round
        self.rounds += 1;
        if self.rounds >= ROUNDS {
            return self.offer_guided();
        }
        if is_word(cat, raw, "word_none_of_these") || is_word(cat, raw, "word_rephrase") {
            self.mode = Mode::AwaitRephrase;
            return Reply::new(Tag::Info, cat.say("rephrase_ask", &[]));
        }
        let note = cat.say("not_an_option", &[]);
        let mut r = self.show_choose(opts, multi, &[]);
        r.text = format!("{note}\n{}", r.text);
        r
    }
}

fn join_numbers(n: &[usize]) -> String {
    let s: Vec<String> = n.iter().map(usize::to_string).collect();
    match s.len() {
        1 => s[0].clone(),
        _ => format!("{} and {}", s[..s.len() - 1].join(", "), s[s.len() - 1]),
    }
}

/// A result of ursine as the person sees it: every line behind a fixed gutter, control
/// characters shown as code points.
fn frame(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for l in text.split('\n') {
        let safe: String = l
            .chars()
            .map(|c| {
                if c.is_control() {
                    format!("\\u{{{:X}}}", c as u32)
                } else {
                    c.to_string()
                }
            })
            .collect();
        out.push(format!("| {safe}"));
    }
    out.join("\n")
}

/// The words of the request that no list can say; kept for the callers that report them.
pub fn request_words(cat: &Catalog, line: &str) -> BTreeSet<String> {
    Scorer::request_words(cat, line)
}
