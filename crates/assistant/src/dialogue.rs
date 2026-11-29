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

use assistant_service::debug::Recorder;
use serde_json::{json, Value};
use toolgen::ToolList;

use crate::catalog::{ActionInfo, Args, Call, Catalog, Kind, ReadbackSpec, Valid};
use crate::choose::{build_list, Scorer, LIST_LEN};
use crate::escape::{fence, NonAscii};
use crate::form::{Form, Outcome, Prompt, Screen};
use crate::ground::{
    carry_listed, carry_search, carry_stated, dropped_listed, evaluate, near_listed, own_user, suggestions, Eval,
};
use crate::secret::Hidden;
use crate::lists::{ListEntry, SystemLists};
use crate::render::{ConfirmInputs, RenderOptions};
use crate::router::{self, AskRule, Route, Text};

/// What the model proposed for one request in one module.
#[derive(Debug, Clone, PartialEq)]
pub enum Proposal {
    Action {
        action: String,
        args: Args,
    },
    /// `{"action": "<name>", "ask": "<parameter>"}`: the model names the action and says which of
    /// its values the request lacks; `args` are the values it does state (never the asked one).
    /// Judged by the same certainty conditions as an action answer, then the fill-in question.
    Ask {
        action: String,
        args: Args,
        param: String,
    },
    Nothing,
}

impl Proposal {
    /// The model's JSON answer, checked against `module`: a known action of that module, its own
    /// arguments only, nulls dropped, digit strings of number arguments turned into numbers. A
    /// question (`ask`) that names no action, or a parameter its action does not have, is no answer.
    pub fn from_value(cat: &Catalog, module: &str, v: &Value) -> Proposal {
        let Some(o) = v.as_object() else {
            return Proposal::Nothing;
        };
        // a model trained before ursine renamed an action answers with the older name
        if let Some(a) = o
            .get("action")
            .and_then(Value::as_str)
            .map(toolgen::canonical)
        {
            let Some(info) = cat.action(a).filter(|i| i.module == module) else {
                return Proposal::Nothing;
            };
            let param = match o.get("ask") {
                None => None,
                Some(p) => match p
                    .as_str()
                    .filter(|p| info.args.iter().any(|a| a.name == *p))
                {
                    Some(p) => Some(p.to_string()),
                    None => return Proposal::Nothing,
                },
            };
            let mut args = Args::new();
            for arg in info.args.iter().filter(|a| Some(&a.name) != param.as_ref()) {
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
            let action = a.to_string();
            return match param {
                Some(param) => Proposal::Ask {
                    action,
                    args,
                    param,
                },
                None => Proposal::Action { action, args },
            };
        }
        Proposal::Nothing
    }
}

/// The model's side: one answer per module and request line, forced to the module's schema.
pub trait Proposer {
    fn propose(&mut self, module: &str, request: &str) -> Proposal;

    /// The debug record of the conversation this proposer serves; the default records nothing.
    fn set_recorder(&mut self, _recorder: Recorder) {}
}

/// The second, independent reading of a request: the 142 actions ranked by a small embedding model
/// against their sentences, best first. `None` when the ranking is not available.
pub trait Ranker {
    fn rank(&mut self, request: &str) -> Option<Vec<String>>;

    /// The debug record of the conversation this ranker serves; the default records nothing.
    fn set_recorder(&mut self, _recorder: Recorder) {}
}

/// ursine's side: runs one typed action as the logged-in person and returns what it said.
pub trait Ursine {
    fn execute(&mut self, call: &Call) -> Result<String, String>;

    /// The last `execute` failed after its request had gone out: whether the action ran is not
    /// known, so it is never reported as refused.
    fn outcome_unknown(&self) -> bool {
        false
    }

    /// The last `execute` failed because the person could not be logged in: the action was not
    /// sent, so it is neither shown as run nor reported as refused.
    fn login_failed(&self) -> bool {
        false
    }

    /// The last `execute` ended before anything ran (a recipe whose value was refused, whose program is missing): its
    /// error is a complete sentence of ours, and it is neither a refusal by ursine nor an unknown outcome.
    fn nothing_ran(&self) -> bool {
        false
    }

    /// What the last `execute` ran, when it was a recipe, as the audit line says it: no value of a slot, no word the program
    /// printed. `None` for an ursine action and for a stand-in.
    fn ran(&self) -> Option<String> {
        None
    }

    /// Wait `d` between two reads of a job. Stand-ins of the tests do not sleep.
    fn pause(&mut self, d: std::time::Duration) {
        std::thread::sleep(d);
    }
}

/// How long a change that ursine only accepted as a background job (a package install) is followed
/// for its real end, in seconds; after it the job is said to be still running, with its number.
pub const JOB_WAIT_SECS: u64 = 60;
/// Seconds between two reads of the output of a job.
const JOB_POLL_SECS: u64 = 2;
/// The most of a job's log that is kept: its reason is in its last lines.
const JOB_LOG_KEEP: usize = 100_000;

/// How a job that ursine accepted ended, as far as the assistant could read it.
enum JobEnd {
    /// Ended with exit code 0.
    Done,
    /// Ended with another exit code (or none): the reason in plain words.
    Failed(String),
    /// Still running when the wait ran out, or its output could not be read: the sentence to say.
    Pending(&'static str),
}

/// The job id of the answer to a change that started a background job: an object whose only key is
/// `job_id`, 16 hexadecimal digits.
fn job_id_of(text: &str) -> Option<String> {
    let Value::Object(o) = serde_json::from_str::<Value>(text).ok()? else {
        return None;
    };
    let id = o.get("job_id")?.as_str()?;
    (o.len() == 1 && id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| id.to_string())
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
    /// The embedding reading: the model's action must be among the first `embed_top` actions of the
    /// embedding ranking to be certain. At least 1: `Dialogue::new` refuses 0, the reading cannot be
    /// switched off ("Settings").
    pub embed_top: usize,
    /// A declined request is a choice (not out of scope) when the router's best score is at least this.
    pub oos_floor: f64,
    pub reads: ReadPolicy,
}

/// Whether a read runs directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadPolicy {
    /// Every read runs directly when certain (the plan as reviewed).
    Direct,
    /// Under `destructive_only` a read runs directly only when its action is on the measured list
    /// (`runs-unconfirmed.json`); otherwise its sentence is shown for a confirmation.
    Listed,
}

/// What a request does that the router declines (its best score is under the threshold).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decline {
    /// The plan: no candidate at all, out of scope.
    OutOfScope,
    /// A choice among the code-scored actions of the two best modules, never certain, the model
    /// not asked; out of scope only when even the best score is under `Params::oos_floor` (3.0).
    Choose,
}

/// Which changes need the person's confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmPolicy {
    /// Every change is confirmed (the plan as first reviewed).
    EveryChange,
    /// Only destructive actions are confirmed (typed string); other changes run directly when
    /// certain, if their action is in `data/runs-unconfirmed.json`, else they are confirmed.
    DestructiveOnly,
}

pub const RUNS_UNCONFIRMED: &str = include_str!("../../../data/runs-unconfirmed.json");

/// The action names of the data file.
pub fn runs_unconfirmed_list() -> BTreeSet<String> {
    let v: Value = crate::catalog::read_data(RUNS_UNCONFIRMED).expect("data/runs-unconfirmed.json");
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
    /// The shipped build without the verb condition of a destructive action (the control that
    /// the condition is not vacuous); never built by the shipped program.
    NoVerbTest,
    /// The shipped build without the grammar of a certain request (`order`; it replaced the accounting
    /// rule, whose name the variant and its command-line word `no-accounting` keep); the control that
    /// shows what the verb condition alone stops; never built by the shipped program.
    NoAccounting,
    /// Neither the verb condition nor the grammar: the pair to `NoAccounting` that shows the
    /// verb condition is not vacuous; never built by the shipped program.
    NoVerbNoAccounting,
    /// The margin control: neither the verb condition nor the converse of grounding (a stated
    /// value no argument carries), so that the replay differs from the computed counts by the
    /// margin alone; never built by the shipped program.
    MarginOnly,
    /// The shipped build without the code reading that stands in for the embedding reading when
    /// the router chose the module (the control for the step, and the way a test makes the
    /// embedding reading the only one); never built by the shipped program.
    NoCodeReading,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            router_threshold: 4.5,
            ask: AskRule::Group {
                ratio: 0.65,
                floor: 1.0,
                members: 0.65,
            },
            text: Text::Full,
            margin: 1,
            mutant: Mutant::None,
            confirm: ConfirmPolicy::DestructiveOnly,
            decline: Decline::Choose,
            unconfirmed_all: false,
            embed_top: 1,
            oos_floor: router::OUT_OF_SCOPE_FLOOR,
            reads: ReadPolicy::Direct,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    RunRead,
    /// A change that runs without a confirmation (policy `destructive_only`, an action that is
    /// listed in `data/runs-unconfirmed.json`).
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
    /// The hidden prompt for a secret value the message named without giving it (`set the password
    /// of bob to`): the next line is that value, read hidden; an empty line stops.
    Secret,
    Info,
}

/// What [`Dialogue::can_you`] made of a line.
enum CanYou {
    /// The reply, nothing else is read.
    Answer(Reply),
    /// The line is a request the router places: it goes the normal way, with a yes first.
    Routed,
    /// Not a "can you" question, or one that goes the normal way as it is.
    Unrouted,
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
    /// The audit file could not be written for an entry of this message (why); the line saying
    /// so is in `text` too, and the entry is kept in memory.
    pub audit_error: Option<String>,
    /// The next line is a secret value and every front end reads it hidden: a hidden prompt is open,
    /// the dialogue's own for a secret object named without its value ([`Tag::Secret`]) or the
    /// form's for a secret argument.
    pub secret_next: bool,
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
            audit_error: None,
            secret_next: false,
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

    fn fresh(&self) {
        self.0.borrow().fresh();
    }

    fn ready(&self) -> bool {
        self.0.borrow().ready()
    }

    fn run_env(&self) -> Option<crate::slots::RunEnv> {
        self.0.borrow().run_env()
    }
}

/// The lists with these keys only; any other list reads as one that cannot be had.
struct OnlyLists<'l>(&'l dyn SystemLists, &'l BTreeSet<String>);

impl SystemLists for OnlyLists<'_> {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        self.1.contains(key).then(|| self.0.entries(key)).flatten()
    }

    fn ready(&self) -> bool {
        self.0.ready()
    }
}

#[derive(Debug, Clone)]
struct Opt {
    action: String,
    /// What the model proposed for this action; empty for a candidate the code scored.
    proposed: Args,
    /// The line as the screens show it (redacted).
    line: String,
    /// The line the grounding and the grammar read on this machine: every word the redaction hid a
    /// marker (`secret::Hidden::line`), every other token as typed.
    local: String,
    line_no: Option<usize>,
    /// What the redaction did to the line and what the person typed for each of its markers, in memory only (both
    /// print the marker, never a word): after a pick, `fill_hidden` may carry the one hidden word into the call.
    hidden: Option<Hidden>,
    words: Vec<crate::secret::RawWord>,
}

enum Mode {
    Idle,
    Choose { opts: Vec<Opt>, multi: bool },
    AwaitRephrase,
    Fill { multi: bool },
    Confirm { multi: bool },
    Guided,
    /// The hidden prompt for the value of a secret object the message `request` named without it.
    Secret { request: String },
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
    ranker: Option<Box<dyn Ranker + 'a>>,
    form: Form<'a>,
    recorder: Recorder,
    mode: Mode,
    rounds: u32,
    // what may run unconfirmed, and what ran
    now: u64,
    model_identity: String,
    state_dir: Option<std::path::PathBuf>,
    override_list: Option<BTreeSet<String>>,
    in_force: Rc<RefCell<BTreeSet<String>>>,
    list_id: String,
    markers: crate::unconf::Markers,
    runs: Vec<Run>,
    audit: Vec<Audit>,
    changes: Vec<(u64, bool)>,
    last_change: Option<Call>,
    /// How many reads of a job's output one change waits for (`JOB_WAIT_SECS` over the pause).
    job_polls: u64,
    removed_now: BTreeSet<String>,
    vocab: crate::secret::Vocabulary,
    /// The redacted request this dialogue began with, for the audit log.
    cur_request: String,
    /// The redacted lines of the request being decided: what the verb condition of a destructive
    /// action reads, over all lines (a secret is never in them).
    verb_lines: Vec<String>,
    /// The lines of a paste no request was read from, named on its choice ([`Dialogue::show_choose`]).
    unplaced: Vec<usize>,
    embedding_identity: String,
    /// A check that could not be made kept a candidate from being certain (said once).
    check_unavailable: bool,
    /// The request had no action of its own and the nearest ones are offered as the choice.
    dead_end_offer: bool,
    audit_file: Option<std::path::PathBuf>,
    audit_error: Option<String>,
    /// The value typed at the hidden prompt of [`Mode::Secret`], while the request that named it is
    /// read again: the answer to the form's hidden prompt it leads to, then dropped. In memory only.
    typed_secret: Option<String>,
    /// The last result shown, laid out, and which of its lines were shown: what "more" pages
    /// through. In memory only, and never sent to a model.
    last_result: Option<crate::result::Pager>,
    /// "Fill in": the action and the argument now asked, to tell a control word from a value.
    fill_arg: Option<(String, String)>,
    /// The whole last result, for the lines a typed part of a name asks for, and whether its
    /// screen said that a part of a name can be typed.
    last_doc: Option<crate::result::Doc>,
    narrow: bool,
    /// The action that made `last_doc`, and the read that shows the one entry a typed word narrowed
    /// it to (`results.json`, `follow`): what "show me the content" runs.
    last_action: String,
    named: Option<(String, Args, Args)>,
    /// The local time, in seconds east of Greenwich (`set_zone`): how a time of a result reads.
    zone: i64,
    /// Lines of a result or of a list on one screen, and the characters of a line (`set_screen`).
    page: usize,
    width: usize,
    /// The login name of the person of this conversation: who "my" and "me" mean.
    login_user: Option<String>,
}

/// One unconfirmed change that ran, numbered for the session ("wrong run 2").
#[derive(Debug, Clone)]
struct Run {
    n: usize,
    action: String,
    removed: bool,
    audit_id: u64,
}

/// One line of the audit log: what was shown, who confirmed it, the outcome. The request text is
/// not kept here (the redaction of the request belongs to step 3).
#[derive(Debug, Clone, PartialEq)]
pub struct Audit {
    pub id: u64,
    pub sentence: String,
    /// `unconfirmed: listed` with the policy and the list identity, `do it`, `typed string`, or `read`.
    pub how: String,
    pub outcome: String,
    pub readback_ran: bool,
    /// The redacted request this dialogue began with (step 3).
    pub request: String,
    /// What a recipe ran: the program, its arguments with every slot place `[hidden]`, the exit status, the duration and the
    /// byte counts of the two streams, never a value and never a word the program printed (`Ursine::ran`). Empty for an
    /// ursine action, and then not written to the file.
    pub ran: String,
}

/// Words that stop what is open like the cancel word of the language pack, in every state.
// shortcut: English and in the code, move to the language pack when it gets a list of cancel words
const STOP_WORDS: [&str; 6] = [
    "stop",
    "never mind",
    "nevermind",
    "back",
    "go back",
    "abort",
];

/// The natural ways to say that no option of a list is the one meant, besides the word of the language pack.
/// "no" and "nope" are left out: "no" answers a confirmation, and here it is not a refusal of the list.
// shortcut: English and in the code, move to the language pack when it gets lists of words
const NONE_WORDS: [&str; 6] = [
    "none",
    "none of these",
    "none of them",
    "none of the above",
    "neither",
    "not these",
];

/// Lines of a question around its list that the page of a result does not have (`set_screen`),
/// with two rows for the line that names the action (a longer one takes its rows from the list:
/// `form::Form::set_page`).
const FORM_LINES: usize = 6;

/// The words among [`STOP_WORDS`] that go back one question where there is one before.
const BACK_WORDS: [&str; 2] = ["back", "go back"];

/// The characters of a line when the width of the screen is not known.
pub const SCREEN_COLUMNS: usize = 100;

/// Unsuccessful rounds in a row after which the guided form is offered.
const ROUNDS: u32 = 2;

/// The call sends a secret argument: no text the system service answers for it (a result, a refusal, the state read
/// back) reaches a screen, a log, the audit or the state, only whether it ran (the thirteenth fix round). A service may
/// quote the value split, folded, masked or encoded in any way, so no replacement of the value can be complete.
fn holds_secret(cat: &Catalog, call: &Call) -> bool {
    cat.action(&call.action).is_some_and(|a| a.args.iter().any(|x| x.secret && call.args.contains_key(&x.name)))
}

fn is_word(cat: &Catalog, input: &str, key: &str) -> bool {
    input.trim().to_lowercase() == cat.say(key, &[])
}

/// What is left of a line after the courtesy words (`it`, `me`, `the`, `please`) when it asks to read
/// the one entry a list was narrowed to.
// shortcut: English and in the code, move to the language pack when it gets lists of words
const FOLLOW_WORDS: [&str; 12] = [
    "show", "open", "read", "view", "content", "contents", "show content", "show contents",
    "open file", "read file", "show file", "what is in",
];

/// "None of these" in the language pack, or one of the forms of [`NONE_WORDS`] (any case, a closing `.` or `!` allowed).
fn is_none(cat: &Catalog, input: &str) -> bool {
    is_word(cat, input, "word_none_of_these")
        || NONE_WORDS.contains(&input.trim().to_lowercase().trim_end_matches(['.', '!']).trim_end())
}

fn pick_number(t: &str, n: usize) -> Option<usize> {
    let k: usize = t.parse().ok().filter(|k: &usize| k.to_string() == t)?;
    (1..=n).contains(&k).then(|| k - 1)
}

/// What the person typed for each marker of a line the redaction rewrote, in order (a marker covers one typed word or
/// several; an empty word where the typed tokens do not line up with the redacted ones).
fn marker_words(h: &Hidden, line: &str) -> Vec<crate::secret::RawWord> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let (mut at, mut spans) = (0usize, Vec::new());
    for tok in h.line.split_whitespace() {
        let n = if tok == crate::secret::HIDDEN { h.covers.get(spans.len()).copied().unwrap_or(0) } else { 1 };
        if tok == crate::secret::HIDDEN {
            spans.push(at..at + n);
        }
        at += n;
    }
    let aligned = at == words.len();
    spans
        .iter()
        .map(|r| crate::secret::RawWord::new(&if aligned { words[r.clone()].join(" ") } else { String::new() }))
        .collect()
}

/// The lines of one request and what the model, the logs and the screen receive of them: the
/// names of the system's own lists that the lines say are kept. The one copy of the redaction: the
/// dialogue and the evaluations that report a route call it.
pub fn redact(
    cat: &Catalog,
    vocab: &crate::secret::Vocabulary,
    tools: &ToolList,
    descs: &[(String, String)],
    params: &Params,
    lists: &dyn SystemLists,
    raw: &str,
) -> crate::secret::Message {
    let keys = lists_of_request(cat, tools, descs, params, &crate::text::split_lines(raw));
    let only = OnlyLists(lists, &keys);
    crate::secret::redact_message(cat, vocab, &only, raw)
}

/// The system lists a request can need: the ones the arguments of the modules read that the
/// router names for its lines (its one module, the modules it would ask about, its two best
/// when it declines; none when the request is out of scope), as `analyze` takes them, with those of
/// its best module when the router declines it. The
/// redaction keeps the listed names of these lists only, so a request (every line is redacted since
/// the tenth critic round) does not make ursine read every list of the system.
fn lists_of_request(
    cat: &Catalog,
    tools: &ToolList,
    descs: &[(String, String)],
    params: &Params,
    lines: &[String],
) -> BTreeSet<String> {
    let mut modules: BTreeSet<String> = BTreeSet::new();
    for line in lines {
        // any possessive owner may be a person here: this only decides which lists are read, the
        // users list among them
        let ranked = router::rank_for(tools, descs, line, params.text, &|_| true);
        let route = router::decide(&ranked, line, params.router_threshold, params.ask);
        // a request the router declines may be placed by the embedding vote in the router's best module
        // (`router::second_vote`): its lists are read too, so a name the system lists there is kept for the
        // model (`turn eth0 off`); every line is redacted since the tenth critic round
        if let (Route::Decline(score), Some(best)) = (&route, ranked.first()) {
            if *score > 0.0 {
                modules.insert(best.0.clone());
            }
        }
        // the easy case reads what the dialogue's routing reads (`route`); a value the system lists that places a
        // declined request in its best module (`restart sshd`) needs no reading of its own: the clause above reads it
        match router::easy(route, &ranked, tools, line, |_| false) {
            Route::Module(m, _) => {
                modules.insert(m);
            }
            Route::AskModule(ms) => modules.extend(ms),
            Route::Decline(best)
                if params.decline == Decline::Choose && best >= params.oos_floor =>
            {
                modules.extend(ranked.iter().take(2).map(|r| r.0.clone()));
            }
            Route::Decline(_) => {}
        }
    }
    cat.actions()
        .iter()
        .filter(|a| modules.contains(&a.module))
        // only the lists of the arguments: a scanned list (`known`) holds names another device chose,
        // which the redaction never keeps
        .flat_map(|a| a.args.iter().filter_map(|x| x.list.clone()))
        // with the trusted list of a broadcast one, which says whether its entry is the system's own
        // (a paired device is kept)
        .flat_map(|k| [cat.list_sources.get(&k).and_then(|s| s.trusted.clone()), Some(k)])
        .flatten()
        .collect()
}

/// The embedding reading of the redacted line, when there is one: action indexes, best first.
/// No ranker, no ranking for this request, or no text to rank: the reading gives nothing.
pub fn embedding(cat: &Catalog, ranker: Option<&mut (dyn Ranker + '_)>, shown: &str) -> Vec<usize> {
    ranker
        .filter(|_| !shown.trim().is_empty())
        .and_then(|r| r.rank(shown))
        .map(|names| {
            names
                .iter()
                .filter_map(|n| cat.actions().iter().position(|a| a.name == *n))
                .collect()
        })
        .unwrap_or_default()
}

/// The modules the deterministic router (scores, the cued member, the easy case; no embedding, no model) places a
/// line in: one when it routes, several when it asks which of them (sorted), none when it declines.
pub fn deterministic_modules(
    cat: &Catalog,
    tools: &ToolList,
    descs: &[(String, String)],
    lists: &dyn SystemLists,
    params: &Params,
    line: &str,
) -> Vec<String> {
    let ranked = router::rank_for(tools, descs, line, params.text, &person_of(lists));
    if ranked.is_empty() {
        return Vec::new();
    }
    let route = router::decide(&ranked, line, params.router_threshold, params.ask);
    match router::easy(route, &ranked, tools, line, |m| router::named_by_list(cat, lists, m, line)) {
        Route::Module(m, _) => vec![m],
        Route::AskModule(ms) => ms,
        Route::Decline(_) => Vec::new(),
    }
}

/// Whether a word is the name of a person the system lists.
fn person_of(lists: &dyn SystemLists) -> impl Fn(&str) -> bool + '_ {
    move |w| {
        lists
            .entries(crate::ground::USERS_LIST)
            .is_some_and(|es| es.iter().any(|e| e.name.to_lowercase() == w))
    }
}

/// What the routing made of one line, and how it got there.
pub struct Routing {
    /// The router's scores, best first.
    pub ranked: Vec<(String, f64)>,
    pub route: Route,
    /// The easy case placed a request the scores put under the threshold or declined.
    pub easy: bool,
    /// Only a manager's name placed the request, under the threshold.
    pub by_name: bool,
    /// The easy case went by a value the system lists (`restart sshd`).
    pub by_list: bool,
    /// Neither the scores nor the easy case placed it: the embedding's vote was asked.
    pub declined_by_router: bool,
    /// The embedding reading, when the vote asked for it.
    pub emb: Option<Vec<usize>>,
}

/// The routing of one line: the scores, the easy case, then for a request still declined the
/// embedding's vote and the family question. `line` is what the person typed, `shown` the
/// redacted line the embedding model reads. The one copy of the routing: the dialogue
/// (`analyze`), `evalrun dialogue router-cases` and `evalrun traindiag` call it.
#[allow(clippy::too_many_arguments)]
pub fn route(
    cat: &Catalog,
    tools: &ToolList,
    descs: &[(String, String)],
    lists: &dyn SystemLists,
    params: &Params,
    line: &str,
    shown: &str,
    ranker: Option<&mut (dyn Ranker + '_)>,
) -> Routing {
    let ranked = router::rank_for(tools, descs, line, params.text, &person_of(lists));
    let route = router::decide(&ranked, line, params.router_threshold, params.ask);
    // A declined request the second reading places in the router's best module goes there, and
    // is then certain for a read at most: the embedding reading has given its vote to the
    // routing and cannot count a second time as the independent reading of a change (measured:
    // with the vote counted twice an untrained model showed a wrong destructive candidate as
    // certain). The easy case: a request the scores decline that is the name of a read of the
    // router's best module, or is short and names that module, goes there without the vote, so
    // the embedding reading stays an independent reading of the action (a request a manager's
    // name routes under the threshold is under it all the same).
    let under = match &route {
        Route::Decline(_) => true,
        Route::Module(_, score) => *score < params.router_threshold,
        Route::AskModule(_) => false,
    };
    // a manager's name placed it under the threshold: no score is behind the placement but the name
    let by_name = under
        && matches!(route, Route::Module(..))
        && router::name_placed(params.ask, &ranked, line);
    // the easy case went by a value the system lists (`restart sshd`): its action may then be
    // certain without the embedding reading, as for a route the scores chose
    let mut by_list = false;
    let route = router::easy(route, &ranked, tools, line, |m| {
        by_list = router::named_by_list(cat, lists, m, line);
        by_list
    });
    let easy = under && !matches!(route, Route::Decline(_));
    let declined_by_router = matches!(route, Route::Decline(_));
    let mut emb = None;
    let route = if declined_by_router {
        let reading = embedding(cat, ranker, shown);
        let modules: Vec<&str> = reading
            .iter()
            .map(|&i| cat.actions()[i].module.as_str())
            .collect();
        let route = router::second_vote(route, &ranked, &modules);
        // still declined: when the embedding's first three actions all lie in one family the
        // router also scores, the family is the question (it never yields a certain action)
        let route = match (&route, router::family_vote(params.ask, &ranked, &modules, line)) {
            (Route::Decline(_), Some(family)) => Route::AskModule(family),
            _ => route,
        };
        emb = Some(reading);
        route
    } else {
        route
    };
    Routing {
        ranked,
        route,
        easy,
        by_name,
        by_list,
        declined_by_router,
        emb,
    }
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
    ) -> Result<Dialogue<'a>, String> {
        if params.embed_top == 0 {
            return Err(
                "embed_top must be at least 1: the embedding reading cannot be switched off".into(),
            );
        }
        if let Some(a) = cat
            .actions()
            .iter()
            .find(|a| a.destructive && a.verb_family.is_empty() && a.verb_phrases.is_empty())
        {
            return Err(format!(
                "{} is destructive and has no verb family in the language file (`verb_families`)",
                a.name
            ));
        }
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
            ranker: None,
            recorder: Recorder::off(),
            form: Form::new(cat, Box::new(shared.clone()), RenderOptions::default()),
            lists: shared,
            mode: Mode::Idle,
            rounds: 0,
            now: 0,
            model_identity: String::new(),
            state_dir: None,
            override_list: None,
            in_force: Rc::new(RefCell::new(BTreeSet::new())),
            list_id: String::new(),
            markers: crate::unconf::Markers::builtin(),
            runs: Vec::new(),
            audit: Vec::new(),
            changes: Vec::new(),
            last_change: None,
            job_polls: JOB_WAIT_SECS / JOB_POLL_SECS,
            removed_now: BTreeSet::new(),
            vocab: crate::secret::Vocabulary::of_catalog(cat),
            cur_request: String::new(),
            verb_lines: Vec::new(),
            unplaced: Vec::new(),
            embedding_identity: String::new(),
            check_unavailable: false,
            dead_end_offer: false,
            audit_file: None,
            audit_error: None,
            typed_secret: None,
            last_result: None,
            fill_arg: None,
            last_doc: None,
            last_action: String::new(),
            named: None,
            narrow: false,
            zone: 0,
            page: crate::form::PAGE_LINES,
            width: SCREEN_COLUMNS,
            login_user: None,
        };
        d.install_direct_rule();
        d.refresh_list();
        Ok(d)
    }

    /// The model the installed list must have been measured with (its identity string).
    pub fn set_model_identity(&mut self, model: &str) {
        self.model_identity = model.to_string();
        self.refresh_list();
    }

    /// Where the exclusion file lives (`runs-unconfirmed-removed.json`); checked writable at start.
    pub fn set_state_dir(&mut self, dir: &std::path::Path) {
        self.state_dir = Some(dir.to_path_buf());
        self.refresh_list();
    }

    /// The request as the model, the logs and the screen see it: redacted (step 3).
    pub fn shown_request(&self, raw: &str) -> String {
        // a message over the length limit is never read, so it is never shown either: the redaction
        // would read only a part of it
        if raw.chars().count() > crate::text::MAX_CHARS {
            let n = crate::text::MAX_CHARS.to_string();
            return self.cat.say("message_too_long_echo", &[("n", &n)]);
        }
        // the answer to a hidden prompt is never shown, whatever it holds
        if self.hidden_prompt() {
            return crate::secret::HIDDEN.to_string();
        }
        // the number of an option the open screen shows is a pick, shown as typed; any other number is
        // hidden as every number is (the tenth critic round)
        let shown = match &self.mode {
            Mode::Choose { opts, .. } => opts.len(),
            Mode::Fill { .. } => self.form.options_shown(),
            _ => 0,
        };
        let t = raw.trim();
        if t.parse::<usize>().is_ok_and(|n| n.to_string() == t && (1..=shown).contains(&n)) {
            return t.to_string();
        }
        self.redact_message(raw).redacted.join(" / ")
    }

    /// A hidden prompt is open: the next message is the secret value it asks for (the dialogue's own,
    /// or the form's for a secret argument; the guided form asks its fields as such questions too).
    fn hidden_prompt(&self) -> bool {
        matches!(self.mode, Mode::Secret { .. }) || (matches!(self.mode, Mode::Fill { .. }) && self.form.asking_secret())
    }

    /// The lines of one request and what the model, the logs and the screen receive of them.
    fn redact_message(&self, raw: &str) -> crate::secret::Message {
        redact(self.cat, &self.vocab, &self.tools, &self.descs, &self.params, &self.lists, raw)
    }

    /// The embedding model's identity, part of the identity of the list in force.
    pub fn set_embedding_identity(&mut self, embedding: &str) {
        self.embedding_identity = embedding.to_string();
        self.refresh_list();
    }

    /// Append every audit entry, as one JSON line, to this file. The entries hold the redacted
    /// request only. A failed write is reported with the reply (`Reply::audit_error`, a line of
    /// text); the entry stays in memory.
    pub fn set_audit_file(&mut self, path: &std::path::Path) {
        self.audit_file = Some(path.to_path_buf());
    }

    fn log_audit(&mut self, mut entry: Audit) {
        entry.request = self.cur_request.clone();
        if let Some(p) = &self.audit_file {
            use std::io::Write;
            let mut line = json!({"id": entry.id, "request": entry.request, "sentence": entry.sentence,
                "how": entry.how, "outcome": entry.outcome, "readback_ran": entry.readback_ran});
            if !entry.ran.is_empty() {
                line["ran"] = json!(entry.ran);
            }
            let written = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .and_then(|mut f| writeln!(f, "{line}"));
            if let Err(e) = written {
                self.audit_error = Some(e.kind().to_string());
            }
        }
        self.audit.push(entry);
    }

    pub fn audit(&self) -> &[Audit] {
        &self.audit
    }

    /// The list in force now: the installed list when its running parts match this machine's, minus
    /// the removals for it; a list given by `set_unconfirmed` (measurement and tests) replaces it.
    pub fn list_in_force(&self) -> BTreeSet<String> {
        self.in_force.borrow().clone()
    }

    fn running_parts(&self) -> std::collections::BTreeMap<String, String> {
        identity_parts_full(&self.params, &self.model_identity, &self.embedding_identity)
    }

    fn refresh_list(&mut self) {
        let running = self.running_parts();
        self.list_id = crate::unconf::list_identity(&running);
        let list = match &self.override_list {
            Some(l) => l.clone(),
            None => {
                let installed = crate::unconf::installed_list(RUNS_UNCONFIRMED, &running);
                let file = self
                    .state_dir
                    .as_ref()
                    .map(|d| d.join("runs-unconfirmed-removed.json"));
                let mut l = crate::unconf::in_force(&installed, file.as_deref(), &self.list_id);
                // a state directory the person cannot write to makes the list empty
                if let Some(d) = &self.state_dir {
                    if std::fs::metadata(d)
                        .map(|m| m.permissions().readonly() || !m.is_dir())
                        .unwrap_or(true)
                    {
                        l.clear();
                    }
                }
                l
            }
        };
        let mut l = list;
        for a in &self.removed_now {
            l.remove(a);
        }
        *self.in_force.borrow_mut() = l;
    }

    /// Tests: follow a job for `n` reads of its output instead of `JOB_WAIT_SECS`.
    pub fn set_job_polls(&mut self, n: u64) {
        self.job_polls = n;
    }

    /// Measurement and tests: replace the installed list by this one (`None`: the installed list).
    pub fn set_unconfirmed(&mut self, list: Option<BTreeSet<String>>) {
        self.override_list = list;
        self.refresh_list();
    }

    /// The one rule that says which actions run without a confirmation when complete: reads (all of
    /// them, or only the listed ones under `ReadPolicy::Listed`), and under `destructive_only` the
    /// listed non-destructive changes. The list is read live, so a removal holds from the next request.
    fn install_direct_rule(&mut self) {
        let (policy, all, reads) = (
            self.params.confirm,
            self.params.unconfirmed_all,
            self.params.reads,
        );
        let list = self.in_force.clone();
        self.form.set_direct(Rc::new(move |a: &ActionInfo| {
            direct_rule(policy, all, reads, &list.borrow(), a)
        }));
    }

    fn runs_direct(&self, a: &ActionInfo) -> bool {
        direct_rule(
            self.params.confirm,
            self.params.unconfirmed_all,
            self.params.reads,
            &self.in_force.borrow(),
            a,
        )
    }

    /// The size of the screen the replies are written to: a page of a result or of a list has
    /// `lines` lines, and a table is laid out for `columns` characters. Without this call a page
    /// has `crate::form::PAGE_LINES` lines and a line `SCREEN_COLUMNS` characters.
    pub fn set_screen(&mut self, lines: usize, columns: usize) {
        self.page = lines.max(1);
        self.width = columns.max(20);
        // around the list of a question stand the rule, the action, the question, the line about the
        // rest of the list and up to three lines of hints: the list takes what is left of the screen
        self.form
            .set_page(self.page.saturating_sub(FORM_LINES).max(3), self.width);
    }

    /// The local time of the person, in seconds east of Greenwich; without this call a time of
    /// a result reads as the time at Greenwich.
    pub fn set_zone(&mut self, seconds_east: i64) {
        self.zone = seconds_east;
    }

    /// The login name of the person who talks: the user "my", "me" and "mine" mean.
    pub fn set_login_user(&mut self, name: &str) {
        self.login_user = Some(name.to_string());
    }

    pub fn set_ranker(&mut self, r: Box<dyn Ranker + 'a>) {
        self.ranker = Some(r);
    }

    /// The debug record of this conversation: the routing of every line is written to it.
    pub fn set_recorder(&mut self, recorder: Recorder) {
        self.recorder = recorder;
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
        self.audit_error = None;
        let mut r = self.message_secret(raw, now);
        // the next line is read hidden by every front end while a hidden prompt is open
        r.secret_next = self.hidden_prompt();
        if let Some(why) = self.audit_error.take() {
            r.text = format!(
                "{}\n{}",
                r.text,
                self.cat.say("audit_unsaved", &[("reason", &why)])
            );
            r.audit_error = Some(why);
        }
        r
    }

    /// The cancel button at a hidden prompt: a signal, never a text. The dialogue's own prompt stops;
    /// at the form's, the question is dropped as its cancel word drops it.
    pub fn cancel_hidden(&mut self, now: u64) -> Reply {
        if matches!(self.mode, Mode::Secret { .. }) {
            self.mode = Mode::Idle;
            return Reply::new(Tag::Cancelled, self.cat.say("secret_cancelled", &[]));
        }
        let cancel = self.cat.say("word_cancel", &[]);
        self.message(&cancel, now)
    }

    /// A message, with the secret rule first (Rule S of `docs/designs/dialogue-result.md`): a message
    /// that names a secret object and gives no value for it gets the hidden prompt for that value,
    /// whatever was open; the line typed at that prompt is the value, never a request.
    fn message_secret(&mut self, raw: &str, now: u64) -> Reply {
        // a message longer than the limit would be cut, and the cut part never read: it may change
        // what the rest means (`stop nginx`, spaces, `if it crashes`), so none of it is read, as a
        // request or as an answer; an open question stays open
        if raw.chars().count() > crate::text::MAX_CHARS {
            let n = crate::text::MAX_CHARS.to_string();
            return Reply::new(Tag::Refused, self.cat.say("message_too_long", &[("n", &n)]));
        }
        if let Mode::Secret { request } = &self.mode {
            let request = request.clone();
            self.mode = Mode::Idle;
            if raw.trim().is_empty() {
                return Reply::new(Tag::Cancelled, self.cat.say("secret_cancelled", &[]));
            }
            return self.with_secret(&request, raw, now);
        }
        // the answer to the form's hidden prompt is a secret, and the string a confirmation asks to be
        // typed (`setpassword`) is no request: neither is read for a secret word
        let typed = matches!(self.mode, Mode::Confirm { .. })
            && self.form.current_call().and_then(|c| self.cat.expected_typed(&c)).as_deref() == Some(raw);
        if !self.hidden_prompt() && !typed {
            if let Some(p) = self.redact_message(raw).prompt {
                return self.secret_prompt(raw, &p);
            }
        }
        self.message_inner(raw, now)
    }

    /// The hidden prompt for the value of the secret object `raw` names: what was open is cancelled
    /// first, and the reply says so. Leaving the open mode is the cancel: the form's state is read only in
    /// a mode that a new screen of the form sets, and every such screen replaces that state.
    fn secret_prompt(&mut self, raw: &str, p: &crate::secret::Prompt) -> Reply {
        let cat = self.cat;
        let mut lines = Vec::new();
        if !matches!(std::mem::replace(&mut self.mode, Mode::Idle), Mode::Idle) {
            lines.push(cat.say("secret_set_aside", &[]));
        }
        self.rounds = 0;
        let object = p.object.as_str();
        lines.push(match &p.owner {
            Some(o) => cat.say("secret_prompt_for", &[("object", object), ("owner", &fence(o, NonAscii::Always))]),
            None => cat.say("secret_prompt", &[("object", object)]),
        });
        self.mode = Mode::Secret { request: raw.to_string() };
        Reply::new(Tag::Secret, lines.join("\n"))
    }

    /// The request that named a secret object, read again as it was (the model and the embedding model
    /// get the same redacted text, never the value): the value answers the form's hidden prompt the
    /// request leads to. A value no hidden prompt takes is dropped, and the reply says so.
    fn with_secret(&mut self, request: &str, value: &str, now: u64) -> Reply {
        self.typed_secret = Some(value.to_string());
        let mut r = self.request(request, now);
        if let Some(v) = self.typed_secret.take() {
            match std::mem::replace(&mut self.mode, Mode::Idle) {
                Mode::Fill { multi } if self.form.asking_secret() => {
                    let next = self.forward(&v, now, multi, false);
                    r = next;
                }
                mode => {
                    self.mode = mode;
                    // first: the front ends print the options of a choice after the text
                    r.text = format!("{}\n{}", self.cat.say("secret_not_used", &[]), r.text);
                }
            }
        }
        r
    }

    /// Is this message a word that stops what is open ([`STOP_WORDS`]) and not an answer? It is an
    /// answer where a hidden value is typed, where the question offers it as a choice (the service
    /// operation `stop`), and where it is the string a destructive confirmation asks for.
    fn stops(&self, raw: &str) -> bool {
        let word = raw.trim().to_lowercase();
        if !STOP_WORDS.contains(&word.as_str()) {
            return false;
        }
        match &self.mode {
            Mode::Fill { .. } => {
                let offered = self.fill_arg.as_ref().is_some_and(|(action, arg)| {
                    let arg = self.cat.action(action).and_then(|a| a.arg(arg));
                    arg.is_some_and(|a| match &a.kind {
                        Kind::Choice(choices) => choices.iter().any(|c| {
                            c.label.to_lowercase() == word || c.value.as_str() == Some(&word)
                        }),
                        _ => false,
                    })
                });
                !offered && !self.form.asking_secret()
            }
            Mode::Confirm { .. } => {
                let typed = self.form.current_call();
                typed.and_then(|c| self.cat.expected_typed(&c)).as_deref() != Some(raw)
            }
            _ => true,
        }
    }

    /// The word inside the quotes, when the message is a word that stops in quotes (`"stop"`)
    /// and the question now asked takes any text (a search text, a comment).
    fn quoted_stop_word(&self, raw: &str) -> Option<String> {
        let (action, arg) = self.fill_arg.as_ref()?;
        let arg = self.cat.action(action).and_then(|a| a.arg(arg))?;
        if !matches!(self.mode, Mode::Fill { .. }) || !Form::free_text(arg) {
            return None;
        }
        let t = raw.trim();
        let inner = ['"', '\'']
            .iter()
            .find_map(|q| t.strip_prefix(*q)?.strip_suffix(*q))?;
        let word = inner.trim().to_lowercase();
        // the cancel word itself always cancels: the form reads it before any value
        STOP_WORDS
            .contains(&word.as_str())
            .then(|| inner.to_string())
    }

    fn message_inner(&mut self, raw: &str, now: u64) -> Reply {
        self.now = now;
        // "back" goes back one question where one was answered before the one now asked
        let word = raw.trim().to_lowercase();
        if let (Mode::Fill { multi }, true) = (&self.mode, self.stops(raw)) {
            let multi = *multi;
            if BACK_WORDS.contains(&word.as_str()) {
                if let Some(screen) = self.form.back(now) {
                    self.rounds = 0;
                    return self.after_form(screen, multi, false);
                }
            }
        }
        // where any text is asked, a word that stops is that text when it is typed in quotes
        let quoted = self.quoted_stop_word(raw);
        // a word that stops is read as the cancel word, whatever is open
        let cancel = self.cat.say("word_cancel", &[]);
        let raw = match &quoted {
            Some(text) => text,
            None if self.stops(raw) => &cancel,
            None => raw,
        };
        if matches!(self.mode, Mode::Idle) {
            if let Some(which) = self.parse_wrong_run(raw) {
                return self.wrong_run(which, now);
            }
        }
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
            // read before this, in `message_secret`
            Mode::Secret { .. } => self.request(raw, now),
            Mode::AwaitRephrase => {
                // the control words hold here too: "cancel" is not a new request
                if is_word(self.cat, raw, "word_cancel") {
                    self.rounds = 0;
                    return Reply::new(Tag::Cancelled, self.cat.say("form_cancelled", &[]));
                }
                if is_word(self.cat, raw, "word_guided_form") {
                    return self.open_guided();
                }
                self.request(raw, now)
            }
            Mode::Idle => {
                if is_word(self.cat, raw, "word_guided_form") {
                    return self.open_guided();
                }
                if is_word(self.cat, raw, "word_cancel") {
                    return Reply::new(Tag::Info, self.cat.say("form_cancelled", &[]));
                }
                if is_word(self.cat, raw, "word_more") {
                    return Reply::new(Tag::Info, self.page_text(None, 0));
                }
                if let Some(r) = self.ordinary_question(raw) {
                    return r;
                }
                // a "can you" line that routes is the plain request, with a yes first
                let yes = match self.can_you(raw) {
                    CanYou::Answer(r) => return r,
                    CanYou::Routed => true,
                    CanYou::Unrouted => false,
                };
                let r = if let Some(r) = self.follow_named(raw, now) {
                    r
                } else if let Some(lines) = self.result_lines(raw) {
                    Reply::new(Tag::Info, lines)
                } else {
                    self.rounds = 0;
                    self.request(raw, now)
                };
                if yes {
                    return Reply { text: format!("{}\n{}", self.cat.say("can_yes", &[]), r.text), ..r };
                }
                r
            }
        }
    }

    /// The answers that need no request: what the assistant can do, and whether a program is installed.
    fn ordinary_question(&mut self, raw: &str) -> Option<Reply> {
        if let Some(a) = crate::help::ask(self.cat, raw) {
            return Some(Reply::new(Tag::Info, crate::help::reply_text(self.cat, &a)));
        }
        self.transcript_answer(raw)
            .or_else(|| self.installed_answer(raw))
    }

    /// "can you reboot the computer?" (docs/designs/harness-next.md, section 3). Easy everyday requests must work at
    /// once, so when the deterministic router (no model) routes the rest of the line to a module, or asks which of
    /// several, the whole line goes the normal way (the same choice, confirmation, question or result as without
    /// "can you"; the confirmation is the offer) and the caller puts one line saying yes in front. When nothing
    /// routes, the answer says not yet and names the nearest action of the embedding ranking in plain words, or points
    /// to the capability answer. "can you" with nothing after it is the capability answer. A rest that names a secret
    /// object or holds a cue word goes the normal way without the yes.
    fn can_you(&mut self, raw: &str) -> CanYou {
        let t = raw.trim().trim_end_matches(['?', '.', '!']).trim_end();
        // shortcut: the English opening in the code, move to the language pack when it gets lists of words
        if !t.get(..7).is_some_and(|h| h.eq_ignore_ascii_case("can you")) {
            return CanYou::Unrouted;
        }
        let rest = t[7..].trim();
        if rest.is_empty() {
            return CanYou::Answer(Reply::new(Tag::Info, crate::help::reply_text(self.cat, &crate::help::Ask::Everything)));
        }
        if !t[7..].starts_with(char::is_whitespace) || rest.get(..7).is_some_and(|h| h.eq_ignore_ascii_case("can you")) {
            return CanYou::Unrouted;
        }
        let m = self.redact_message(rest);
        if m.lines.len() != 1 || m.prompt.is_some() {
            return CanYou::Unrouted;
        }
        let (line, shown) = (m.lines[0].clone(), m.redacted[0].clone());
        if line.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && crate::secret::is_cue_word(w, &self.vocab)) {
            return CanYou::Unrouted;
        }
        if !deterministic_modules(self.cat, &self.tools, &self.descs, &self.lists, &self.params, &line).is_empty() {
            return CanYou::Routed;
        }
        let nearest = embedding(self.cat, self.ranker.as_deref_mut(), &shown)
            .into_iter()
            .map(|i| &self.cat.actions()[i])
            .find(|a| !a.destructive);
        let second = match nearest {
            Some(a) => {
                // the sentence a choice shows, not the description written for the model
                let call = Call { action: a.name.clone(), args: Default::default() };
                let shown = format!("{}.", self.cat.render_shown(&call, &self.opts()));
                self.cat.say("can_not_yet_nearest", &[("nearest", &shown)])
            }
            None => self.cat.say("can_not_yet_none", &[]),
        };
        CanYou::Answer(Reply::new(Tag::Info, format!("{} {second}", self.cat.say("can_not_yet", &[]))))
    }

    /// "where are the transcriptions of this conversation?": the conversation is kept only in the debug record, so the
    /// answer says that file, or that none is kept. Read by code, no model; the line is echoed nowhere, and a line that
    /// holds a secret or a paste goes the normal way.
    fn transcript_answer(&self, raw: &str) -> Option<Reply> {
        let lower = raw.to_lowercase();
        let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        // shortcut: English words in the code, move to the language pack when it gets lists of words
        let asks = words.iter().any(|w| w.starts_with("transcri"))
            && words.contains(&"where")
            && words.iter().any(|w| matches!(*w, "conversation" | "conversations" | "chat" | "session" | "dialogue"));
        if !asks {
            return None;
        }
        // the answer echoes nothing, but a line that names a secret object or holds a cue word is read the normal way
        let m = self.redact_message(raw);
        if m.lines.len() != 1 || m.prompt.is_some() || words.iter().any(|w| crate::secret::is_cue_word(w, &self.vocab)) {
            return None;
        }
        let text = match self.recorder.path().filter(|_| self.recorder.is_on()) {
            Some(p) => self.cat.say("transcript_kept", &[("path", &p.display().to_string())]),
            None => self.cat.say("transcript_none", &[]),
        };
        Some(Reply::new(Tag::Info, text))
    }

    /// "is vscode installed?": read from the lists the dialogue already holds, never asked as a choice
    /// and never sent to ursine. Only the words before the one that starts with `instal` name what is
    /// asked about; a list that cannot be read leaves the line to the router when nothing was found.
    fn installed_answer(&self, raw: &str) -> Option<Reply> {
        // shortcut: English opening words in the code, move to the language pack when it gets lists of words
        const OPENERS: [&str; 6] = ["is", "are", "check", "do", "does", "have"];
        // shortcut: prefix `instal` covers one-letter typos only, upgrade to edit distance if more typos show
        const SKIPPED: [&str; 7] = ["if", "whether", "system", "computer", "machine", "already", "there"];
        if !raw.to_lowercase().contains("instal") {
            return None;
        }
        // the words are echoed back: a line that names a secret object (the hidden prompt) or is a paste goes the normal way
        let m = self.redact_message(raw);
        if m.lines.len() != 1 || m.prompt.is_some() || m.hidden[0].as_ref().is_some_and(|h| h.digits.contains(&true)) {
            return None;
        }
        let line = raw.trim().trim_end_matches(['?', '.']).to_lowercase();
        let words: Vec<&str> = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let at = words.iter().position(|w| w.starts_with("instal"))?;
        if !OPENERS.contains(words.first()?) {
            return None;
        }
        let cat = self.cat;
        let subject: Vec<&str> = words[..at]
            .iter()
            .copied()
            .filter(|w| {
                ![&cat.stopwords, &cat.question_words, &cat.look_words, &cat.auxiliary_words, &cat.courtesy_words, &cat.preposition_words]
                    .iter()
                    .any(|s| s.contains(*w))
                    && !SKIPPED.contains(w)
            })
            .collect();
        if subject.is_empty() {
            return None;
        }
        let keys = [("list_installed_nix.packages", "Nix"), ("list_apk.packages", "Alpine"), ("list_flatpak.apps", "Flatpak")];
        let read: Vec<(&str, Option<Vec<ListEntry>>)> = keys.iter().map(|(k, m)| (*m, self.lists.entries(k))).collect();
        let mut sentences = Vec::new();
        for w in &subject {
            // a name is the word itself or one of its parts: `chromium-120.0`, `org.mozilla.firefox`
            let found = read.iter().find(|(_, es)| {
                es.iter().flatten().any(|e| {
                    e.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|p| p == *w)
                })
            });
            sentences.push(match found {
                Some((manager, _)) => self.cat.say("installed_yes", &[("name", w), ("manager", manager)]),
                // "not installed" is said only when every list was read
                None if read.iter().all(|(_, es)| es.is_some()) => self.cat.say("installed_no", &[("name", w)]),
                None => return None,
            });
        }
        Some(Reply::new(Tag::Info, sentences.join("\n")))
    }

    /// "wrong run" or "wrong run 2": `Some(None)` bare, `Some(Some(n))` numbered.
    fn parse_wrong_run(&self, raw: &str) -> Option<Option<usize>> {
        let t = raw.trim().to_lowercase();
        let phrase = self.cat.say("word_wrong_run", &[]);
        let rest = t.strip_prefix(&phrase)?.trim();
        if rest.is_empty() {
            return Some(None);
        }
        rest.parse::<usize>()
            .ok()
            .filter(|n| n.to_string() == rest)
            .map(Some)
    }

    /// The person says an unconfirmed change was wrong: its action leaves the list in force at once,
    /// the exclusion file holds it, and the audit log keeps the case.
    fn wrong_run(&mut self, which: Option<usize>, now: u64) -> Reply {
        let cat = self.cat;
        let open: Vec<usize> = self
            .runs
            .iter()
            .filter(|r| !r.removed)
            .map(|r| r.n)
            .collect();
        let n = match (which, open.as_slice()) {
            (_, []) => return Reply::new(Tag::Info, cat.say("wrong_run_none", &[])),
            (Some(n), _) if open.contains(&n) => n,
            (Some(_), _) => return Reply::new(Tag::Info, cat.say("wrong_run_none", &[])),
            (None, [one]) => *one,
            (None, many) => {
                let list: Vec<String> = many
                    .iter()
                    .map(|n| format!("{n}: {}", self.runs[n - 1].action))
                    .collect();
                return Reply::new(
                    Tag::Info,
                    cat.say("wrong_run_which", &[("list", &list.join("; "))]),
                );
            }
        };
        let (action, audit_id) = {
            let r = &mut self.runs[n - 1];
            r.removed = true;
            (r.action.clone(), r.audit_id)
        };
        self.removed_now.insert(action.clone());
        let mut text = cat.say("wrong_run_done", &[("action", &action)]);
        if let Some(d) = self.state_dir.clone() {
            if crate::unconf::append_removal(
                &d.join("runs-unconfirmed-removed.json"),
                &action,
                now,
                &self.list_id,
                audit_id,
            )
            .is_err()
            {
                text.push_str(&format!("\n{}", cat.say("wrong_run_unsaved", &[])));
            }
        }
        self.refresh_list();
        let id = self.audit.len() as u64 + 1;
        self.log_audit(Audit {
            id,
            sentence: format!("wrong run {n} of audit entry {audit_id}: {action}"),
            how: "reported by the person".into(),
            outcome: "removed from the list in force".into(),
            readback_ran: false,
            request: String::new(),
            ran: String::new(),
        });
        Reply::new(Tag::Info, text)
    }

    /// The result of the read `action` under its `title`, as the person sees it: readable text
    /// (`crate::result`) laid out for the request and for what the data says of the action, every
    /// line behind the gutter and through the sanitizer, the first page of it. `above` rows of
    /// the same reply stand over the title.
    fn result_block(&mut self, action: &str, text: &str, title: &str, above: usize) -> String {
        let view = crate::result::View {
            width: self.width,
            hints: crate::result::hints().actions.get(action),
            request: &self.cur_request,
            zone: self.zone,
        };
        let doc = crate::result::document(text, &view);
        self.last_doc = Some(doc.clone());
        self.last_result = Some(crate::result::Pager::new(doc));
        self.narrow = false;
        self.last_action = action.to_string();
        self.named = None;
        self.page_text(Some(title), above)
    }

    /// The result of a read as it stands after a change of the entry `name` (the part after the last `#`): the
    /// lines that hold it under `title`, or the sentence that it is not in the list. The whole result stays
    /// for "more".
    fn named_block(&mut self, action: &str, text: &str, title: &str, name: &str) -> String {
        let cat = self.cat;
        let word = name.rsplit('#').next().unwrap_or(name).to_lowercase();
        let view = crate::result::View {
            width: self.width,
            hints: crate::result::hints().actions.get(action),
            request: &self.cur_request,
            zone: self.zone,
        };
        let doc = crate::result::document(text, &view);
        let held = doc.holding(&word);
        let shown = fence(&word, NonAscii::Always);
        let mut out = if held.is_empty() {
            format!("{title}\n{}", cat.say("readback_absent", &[("name", &shown)]))
        } else {
            format!("{title}\n{}", crate::sanitize::frame_from(&held.join("\n"), 0, self.page).0)
        };
        if held.len() < doc.lines.len() {
            out.push_str(&format!("\n{}", cat.say("more_lists", &[])));
            self.narrow = true;
            self.last_result = Some(crate::result::Pager::new(doc.clone()));
        } else {
            self.narrow = false;
            self.last_result = None;
        }
        self.named = None;
        self.last_doc = Some(doc);
        out
    }

    /// The next page of the last result, with its title above the first one. The page fits the
    /// screen: the rows of the title, of the result, of the line that says how to go on, the
    /// empty line and the prompt are the height of the terminal, and a line longer than the
    /// screen counts for the rows it takes. When lines are left, one line of the assistant says
    /// how to see them.
    fn page_text(&mut self, title: Option<&str>, above: usize) -> String {
        let cat = self.cat;
        let Some(pager) = &mut self.last_result else {
            return cat.say("more_none", &[]);
        };
        let lists = pager.doc().lists > 0;
        let hint = cat.say(if lists { "more_lists" } else { "more_hint" }, &[]);
        let rows = |t: &str| crate::result::rows_of(t, self.width);
        // the page of `set_screen` leaves four rows: the title, the hint, the empty line, the prompt
        let taken = title.map_or(0, rows) + rows(&hint) + above;
        let (page, left) = pager.page((self.page + 2).saturating_sub(taken).max(3), self.width);
        let mut lines: Vec<&str> = title.into_iter().collect();
        lines.push(&page);
        if left {
            lines.push(&hint);
            self.narrow = lists;
        } else {
            self.last_result = None;
        }
        lines.join("\n")
    }

    /// The entries of the last result that hold what was typed, when the message is one word and
    /// an entry holds it: the way to find an entry of a long list without paging through it.
    /// While the screen of the result says that a part of a name can be typed, any word narrows;
    /// else only a word the templates do not know (so it is no request of its own).
    fn result_lines(&mut self, raw: &str) -> Option<String> {
        let word = raw.trim().to_lowercase();
        let known = self.vocab.words.contains(&word) || self.vocab.plain.contains(&word);
        let request = known && !self.narrow;
        if word.chars().count() < 3 || word.contains(char::is_whitespace) || request {
            return None;
        }
        let doc = self.last_doc.as_ref()?;
        let held = doc.holding(&word);
        if held.is_empty() {
            return None;
        }
        // one entry held it: a bare reference after this reads that entry
        let follow = crate::result::hints().actions.get(&self.last_action).and_then(|h| h.follow.as_ref());
        let named = doc.sole_id(&word).zip(follow).map(|(id, f)| {
            let id = Args::from([(f.arg.clone(), Value::String(id.to_string()))]);
            (f.action.clone(), id, f.with.clone())
        });
        self.named = named;
        let (page, _) = crate::sanitize::frame_from(&held.join("\n"), 0, self.page);
        let shown = fence(raw.trim(), NonAscii::Always);
        Some(format!(
            "{}\n{page}\n{}",
            self.cat.say("result_lines", &[("word", &shown)]),
            self.cat.say("result_lines_leave", &[])
        ))
    }

    /// "show me the content", "open it", "read it" after a list was narrowed to one entry: the read
    /// the data names for that list, on that entry. Code decides it, never the model; it only reads.
    fn follow_named(&mut self, raw: &str, now: u64) -> Option<Reply> {
        self.named.as_ref()?;
        let said = raw.to_lowercase();
        let words: Vec<&str> = said
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && !self.cat.courtesy_words.contains(*w))
            .collect();
        if !FOLLOW_WORDS.contains(&words.join(" ").as_str()) {
            return None;
        }
        let (action, id, with) = self.named.take()?;
        let proposed: Args = id.iter().chain(&with).map(|(k, v)| (k.clone(), v.clone())).collect();
        let cat = self.cat;
        let a = cat.action(&action)?;
        self.now = now;
        self.refresh_list();
        self.rounds = 0;
        self.cur_request = raw.trim().to_string();
        // the person named the entry one line before: the grounding reads it as said now
        let named = id.values().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
        let local = format!("{} {named}", self.cur_request);
        let o = Opt { action, proposed, line: self.cur_request.clone(), local, line_no: None, hidden: None, words: Vec::new() };
        let mut ev = evaluate(cat, a, &o.proposed, &o.local, &self.lists);
        // what the data gives the read besides the entry (the end of a log) is not asked for
        for (k, v) in &with {
            if ev.fill.contains(k) {
                ev.fill.retain(|n| n != k);
                ev.sent.insert(k.clone(), v.clone());
            }
        }
        Some(self.proceed(&o, ev, false, None, now))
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
        self.after_form(screen, multi, guided)
    }

    fn after_form(&mut self, screen: Screen, multi: bool, guided: bool) -> Reply {
        let cat = self.cat;
        match (&screen.outcome, &screen.prompt) {
            (Some(Outcome::WouldRun(call)), _) => {
                let call = call.clone();
                self.rounds = 0;
                self.mode = Mode::Idle;
                let confirmed = self.form.was_confirmed();
                let info = cat.action(&call.action).expect("a known action");
                // a change that would run unconfirmed goes to the confirmation instead when it
                // repeats the last change that ran, or when the rate limit of unconfirmed changes
                // is reached; whatever way the call became complete (a fill-in answer included)
                if !confirmed && !info.reads(&call.args) {
                    let mut note = None;
                    let mut force =
                        self.last_change.as_ref() == Some(&cat.masked_call(&cat.complete(&call)));
                    let recent = self
                        .changes
                        .iter()
                        .filter(|(t, un)| {
                            *un && self.now.saturating_sub(*t) < crate::unconf::WINDOW_SECONDS
                        })
                        .count();
                    if recent >= crate::unconf::UNCONFIRMED_PER_MINUTE {
                        force = true;
                        note = Some(cat.say("limit_unconfirmed", &[]));
                    }
                    if force {
                        let screen = self.form.open_confirmation(cat.complete(&call), self.now);
                        let mut r = self.after_form(screen, multi, guided);
                        if let Some(n) = note {
                            r.text = format!("{n}\n{}", r.text);
                        }
                        return r;
                    }
                }
                self.execute(call, confirmed)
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
            (Some(Outcome::NoEffect), _) => {
                self.rounds = 0;
                self.mode = Mode::Idle;
                Reply::new(Tag::Info, screen.text)
            }
            (Some(Outcome::NotUnderstood), _) if !guided => self.offer_guided(),
            (Some(Outcome::NotUnderstood), _) => {
                self.mode = Mode::Guided;
                Reply::new(Tag::GuidedForm, screen.text)
            }
            (None, Prompt::Field { arg, .. }) => {
                self.mode = Mode::Fill { multi };
                let mut r = Reply::new(
                    Tag::FillIn,
                    format!("{}\n{}", cat.say("prompt_rule", &[]), screen.text),
                );
                r.asked = Some(arg.clone());
                let call = self.form.current_call();
                self.fill_arg = call.as_ref().map(|c| (c.action.clone(), arg.clone()));
                r.call = call.map(|c| cat.masked_call(&c));
                r
            }
            (None, Prompt::Confirm | Prompt::Typed) => {
                self.mode = Mode::Confirm { multi };
                let call = self.form.current_call();
                if let Some(c) = &call {
                    let id = self.audit.len() as u64 + 1;
                    self.log_audit(Audit {
                        id,
                        sentence: cat.audit_line(c, &self.opts(), &self.lists),
                        how: "proposed: confirmation shown".into(),
                        outcome: "waiting for the person".into(),
                        readback_ran: false,
                        request: String::new(),
                        ran: String::new(),
                    });
                }
                let mut r = Reply::new(
                    Tag::Confirm,
                    format!("{}\n{}", cat.say("prompt_rule", &[]), screen.text),
                );
                r.typed = call.as_ref().and_then(|c| cat.expected_typed(c));
                r.call = call.map(|c| cat.masked_call(&c));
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
        // the answer of a read action is shown as a read; whether this call counts as a change
        // (the limit, the audit line, the lists read again) is decided by the call
        let read = info.read_only;
        let changes = !info.reads(&call.args);
        if changes
            && self
                .changes
                .iter()
                .filter(|(t, _)| self.now.saturating_sub(*t) < crate::unconf::WINDOW_SECONDS)
                .count()
                >= crate::unconf::CHANGES_PER_MINUTE
        {
            // over the rate limit: nothing runs and nothing is queued
            return Reply::new(Tag::Refused, cat.say("limit_changes", &[]));
        }
        let result = self.ursine.execute(&call);
        // asked now: the read-back below runs a recipe of its own
        let ran = self.ursine.ran().unwrap_or_default();
        // a login that failed is not a refusal of the action: nothing was sent, only that is said, in a sentence of
        // our own (`socket::Session::login`, never the daemon's text), so the rule of a call that sends a secret
        // below does not apply to it (the thirteenth critic round)
        if let (Err(e), true) = (&result, self.ursine.login_failed()) {
            let id = self.audit.len() as u64 + 1;
            self.log_audit(Audit {
                id,
                sentence: cat.audit_line(&call, &self.opts(), &self.lists),
                how: if read { "read" } else { "change" }.into(),
                outcome: "login failed".into(),
                readback_ran: false,
                request: String::new(),
                ran: String::new(),
            });
            return Reply::new(Tag::Refused, cat.say("login_failed", &[("reason", e)]));
        }
        // ursine answers a package change with the acceptance of a background job: the real outcome is read
        // from the job before anything is said (the job id is read before a secret call's text is dropped)
        let mut pending: Option<(&'static str, String)> = None;
        // (a recipe's text is a program's: it never names a job of ursine)
        let result = match (changes && !info.recipe).then(|| result.as_ref().ok().and_then(|t| job_id_of(t))).flatten() {
            None => result,
            Some(id) => match self.follow_job(&id) {
                JobEnd::Done => result,
                JobEnd::Failed(reason) => Err(reason),
                JobEnd::Pending(key) => {
                    pending = Some((key, id));
                    Err(String::new())
                }
            },
        };
        // a call that sends a secret keeps only its outcome: the service's text is replaced by a sentence of ours
        let result = if holds_secret(cat, &call) {
            result.map(|_| String::new()).map_err(|_| cat.say("secret_not_shown", &[]))
        } else {
            result
        };
        let unknown = result.is_err() && (pending.is_some() || self.ursine.outcome_unknown());
        let nothing = result.is_err() && self.ursine.nothing_ran();
        let mut text = if info.recipe {
            self.recipe_text(&call, &result, (read, unknown, nothing))
        } else if read {
            // an answer the data knows to mean "nothing there" reads as a plain sentence; what
            // ursine wrote is kept for "more"
            let known = result.as_ref().err().and_then(|e| {
                let say = crate::result::known_message(e)?;
                let raw = crate::result::Doc::plain(&format!("ursine refused: {e}"));
                self.last_result = Some(crate::result::Pager::new(raw));
                (self.last_doc, self.narrow) = (None, false);
                self.named = None;
                Some(format!("{say}\n{}", cat.say("more_raw", &[])))
            });
            // a read ursine refused shows nothing: its title says so
            let title = match &result {
                Err(_) if known.is_none() => cat.not_shown_line(&call, &self.opts()),
                _ => cat.showing_line(&call, &self.opts()),
            };
            match (&result, known) {
                (_, Some(plain)) => format!("{title}\n{plain}"),
                (Ok(t), _) => self.result_block(&call.action, t, &title, 0),
                (Err(e), _) => {
                    let refusal = crate::sanitize::frame(&format!("ursine refused: {e}"));
                    format!("{title}\n{refusal}")
                }
            }
        } else {
            // a change: what ran, its consequence, what ursine said, then the state read back
            let inputs = ConfirmInputs {
                opts: self.opts(),
                lists: &self.lists,
                repeat: false,
            };
            let body = cat.ran_body(&call, &inputs);
            let said = match &result {
                Ok(_) => cat.say("reported_success", &[]),
                Err(_) if pending.is_some() => {
                    let (key, id) = pending.as_ref().expect("checked");
                    cat.say(key, &[("job_id", id)])
                }
                Err(e) => cat.say(
                    if unknown {
                        "reported_unknown"
                    } else {
                        "reported_refusal"
                    },
                    &[("reason", &crate::sanitize::frame(e))],
                ),
            };
            let head = if unknown { "sent_change" } else { "ran_change" };
            format!("{}\n{body}\n{said}", cat.say(head, &[]))
        };
        if !read && result.is_ok() {
            let above = crate::result::rows_of(&text, self.width);
            text.push_str(&format!("\n{}", self.read_back(&call, above)));
        }
        let tag = match (read, confirmed) {
            _ if nothing => Tag::Refused,
            (true, false) => Tag::RunRead,
            (false, false) => Tag::RunChange,
            _ => Tag::Executed,
        };
        let readback_ran =
            !read && result.is_ok() && matches!(info.readback, Some(ReadbackSpec::Read(_))) && !holds_secret(cat, &call);
        let audit_id = self.audit.len() as u64 + 1;
        let policy = if self.params.confirm == ConfirmPolicy::DestructiveOnly {
            "destructive_only"
        } else {
            "every_change"
        };
        let how = match (read, confirmed, info.destructive) {
            (true, false, _) => "read".to_string(),
            (false, false, _) => format!(
                "unconfirmed: listed, policy {policy}, list {}",
                self.list_id
            ),
            (_, true, true) => "typed string".to_string(),
            (_, true, false) => "do it".to_string(),
        };
        self.log_audit(Audit {
            id: audit_id,
            sentence: cat.audit_line(&call, &self.opts(), &self.lists),
            how,
            outcome: match (&result, unknown, nothing) {
                (Ok(_), ..) => "ok".into(),
                (Err(_), true, _) => "unknown".into(),
                (Err(_), _, true) => "not run".into(),
                (Err(_), false, false) => "refused".into(),
            },
            readback_ran,
            request: String::new(),
            ran,
        });
        if changes {
            self.changes.push((self.now, !confirmed));
            // only a change that ran (or may have run) is "the last change": a refused one is no repeat, and
            // there is nothing of it to undo
            let ran = result.is_ok() || unknown;
            if ran {
                self.last_change = Some(cat.masked_call(&cat.complete(&call)));
                self.form.note_executed(&call);
            } else {
                self.last_change = None;
                self.form.forget_executed(&call);
            }
            if !confirmed && ran {
                let n = self.runs.len() + 1;
                self.runs.push(Run {
                    n,
                    action: call.action.clone(),
                    removed: false,
                    audit_id,
                });
                text.push_str(&format!(
                    "\n{}",
                    cat.say("wrong_run_hint", &[("n", &n.to_string())])
                ));
            }
        }
        let mut r = Reply::new(tag, text);
        r.call = Some(cat.masked_call(&call));
        if !nothing {
            r.executed.push(call);
        }
        r
    }

    /// What a recipe's run says: a read shows the program's text framed, a change says what ran and how it ended.
    /// `nothing` means the error is already a whole sentence of ours (a value refused, a program missing); `unknown`
    /// that the program was stopped and may have changed something. The program's own words are only ever framed.
    fn recipe_text(&mut self, call: &Call, result: &Result<String, String>, (read, unknown, nothing): (bool, bool, bool)) -> String {
        let cat = self.cat;
        let program = cat.recipe(&call.action).map(|r| r.program.clone()).unwrap_or_default();
        if let (Err(e), true) = (result, nothing) {
            return e.clone();
        }
        let not_applied = |e: &str| {
            if unknown {
                e.to_string()
            } else {
                cat.say("recipe_not_applied", &[("reason", &crate::sanitize::frame(e))])
            }
        };
        if read {
            return match result {
                Ok(t) => {
                    let title = cat.showing_line(call, &self.opts());
                    self.result_block(&call.action, t, &title, 0)
                }
                Err(e) => format!("{}\n{}", cat.not_shown_line(call, &self.opts()), not_applied(e)),
            };
        }
        let inputs = ConfirmInputs { opts: self.opts(), lists: &self.lists, repeat: false };
        let body = cat.ran_body(call, &inputs);
        let said = match result {
            Ok(_) => cat.say("recipe_done", &[("program", &program)]),
            Err(e) => not_applied(e),
        };
        format!("{}\n{body}\n{said}", cat.say("recipe_ran_change", &[]))
    }

    /// Read the output of the job `id` until it is done or the wait is spent.
    fn follow_job(&mut self, id: &str) -> JobEnd {
        let (mut offset, mut log) = (0u64, String::new());
        for poll in 0..self.job_polls.max(1) {
            if poll > 0 {
                self.ursine.pause(std::time::Duration::from_secs(JOB_POLL_SECS));
            }
            let read = Call {
                action: "job_output".into(),
                args: Args::from([("job_id".into(), json!(id)), ("offset".into(), json!(offset))]),
            };
            let Some(Value::Object(o)) = self
                .ursine
                .execute(&read)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            else {
                return JobEnd::Pending("reported_job_lost");
            };
            log.push_str(o.get("lines").and_then(Value::as_str).unwrap_or(""));
            if log.len() > JOB_LOG_KEEP * 2 {
                let cut = (log.len() - JOB_LOG_KEEP..).find(|i| log.is_char_boundary(*i)).unwrap_or(0);
                log.drain(..cut);
            }
            offset = o.get("offset").and_then(Value::as_u64).unwrap_or(offset);
            if o.get("status").and_then(Value::as_str) == Some("done") {
                return match o.get("exit_code").and_then(Value::as_i64) {
                    Some(0) => JobEnd::Done,
                    code => JobEnd::Failed(crate::result::job_failure(&log).unwrap_or_else(|| {
                        let code = code.map_or_else(|| "none".to_string(), |c| c.to_string());
                        self.cat.say("job_failed_bare", &[("code", &code)])
                    })),
                };
            }
        }
        JobEnd::Pending("reported_job_running")
    }

    /// The read of the action's `readback` field, run at once as the same person, framed under its
    /// own sentence; or the plain statement that the effect cannot be shown by a read.
    fn read_back(&mut self, call: &Call, above: usize) -> String {
        let cat = self.cat;
        let spec = cat.action(&call.action).and_then(|a| a.readback.clone());
        // a recipe whose only read-back is the exit status says that no read shows the new state
        if spec == Some(ReadbackSpec::Status) {
            return cat.say("recipe_done_status", &[]);
        }
        let Some(ReadbackSpec::Read(rb)) = spec else {
            return cat.say("not_verified", &[]);
        };
        // the state read back after a change that sent a secret is not read: it is the service's text too
        if holds_secret(cat, call) {
            return cat.say("secret_not_verified", &[]);
        }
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
            Ok(t) => {
                let title = cat.showing_line(&read, &self.opts());
                // the state read back answers no question: no state word of the request sorts it
                let request = std::mem::take(&mut self.cur_request);
                let block = match rb.filter.as_ref().and_then(|f| call.args.get(f)).and_then(Value::as_str) {
                    Some(name) if !name.rsplit('#').next().unwrap_or("").is_empty() => {
                        self.named_block(&read.action, &t, &title, name)
                    }
                    _ => self.result_block(&read.action, &t, &title, above),
                };
                self.cur_request = request;
                block
            }
            Err(_) => cat.say("check_failed", &[]),
        }
    }

    // ---- a request

    fn request(&mut self, raw: &str, now: u64) -> Reply {
        let crate::secret::Message {
            lines,
            redacted: red,
            hidden,
            ..
        } = self.redact_message(raw);
        self.request_message(lines, red, hidden, now)
    }

    /// A request, as the lines the dialogue works on and what the model, the logs and the screens
    /// receive of them.
    fn request_message(&mut self, lines: Vec<String>, red: Vec<String>, hidden: Vec<Option<Hidden>>, now: u64) -> Reply {
        self.now = now;
        self.refresh_list();
        self.check_unavailable = false;
        self.dead_end_offer = false;
        // a request that runs or offers an action ends the paging of the result before it
        let prior = (self.last_result.take(), self.last_doc.take(), std::mem::replace(&mut self.narrow, false), self.named.take());
        self.cur_request = red.join(" / ");
        let mut r = self.request_lines(&lines, &red, &hidden, now);
        // a declined line ran nothing and offered nothing: the result before it is still the last one shown
        if r.tag == Tag::OutOfScope || self.dead_end_offer {
            (self.last_result, self.last_doc, self.narrow, self.named) = prior;
        }
        if self.check_unavailable && r.tag == Tag::Choose {
            r.text = format!("{}\n{}", self.cat.say("check_unavailable", &[]), r.text);
        }
        if self.dead_end_offer && r.tag == Tag::Choose {
            r.text = format!("{}\n{}", self.cat.say("dead_end_nearest", &[]), r.text);
        }
        r
    }

    fn request_lines(&mut self, lines: &[String], red: &[String], hidden: &[Option<Hidden>], now: u64) -> Reply {
        self.verb_lines = red.to_vec();
        match lines.len() {
            0 => Reply::new(Tag::Info, self.cat.say("nothing_to_do", &[])),
            1 => {
                let v = self.analyze(&lines[0], &red[0], hidden[0].as_ref(), None);
                // a line that looks pasted (a date, a log level, a stack frame, very long) is
                // handled like a multi-line paste: nothing from it runs without a confirmation
                let marked = self.markers.marked(&lines[0]);
                self.state_of(v, marked, if marked { &[1] } else { &[] }, now)
            }
            _ => self.paste(lines, red, hidden, now),
        }
    }

    /// A paste of several lines, line by line (item 7 of "Prompt injection").
    fn paste(&mut self, lines: &[String], red: &[String], hidden: &[Option<Hidden>], now: u64) -> Reply {
        let all: Vec<(usize, Verdict)> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i + 1, self.analyze(l, &red[i], hidden[i].as_ref(), Some(i + 1))))
            .collect();
        // a line no request is read from (`don't`, `never mind`, `but only on friday`) may change what another line
        // means: the paste is never confirmed past it, it asks and names it (the thirteenth critic round)
        self.unplaced = all.iter().filter(|(_, v)| matches!(v, Verdict::OutOfScope(_))).map(|(n, _)| *n).collect();
        let verdicts: Vec<(usize, Verdict)> = all.into_iter().filter(|(_, v)| !matches!(v, Verdict::OutOfScope(_))).collect();
        match verdicts.len() {
            0 => {
                self.unplaced.clear();
                let near = self.nearest(lines.first().map_or("", String::as_str));
                self.out_of_scope(near)
            }
            1 => {
                let (n, v) = verdicts.into_iter().next().expect("one");
                // a paste confirms only when every other line is empty, which no paste of this dialogue holds (its
                // empty lines are gone): the one action is offered as a choice, with the lines it could not place
                let v = match v {
                    Verdict::One(o, _) if !self.unplaced.is_empty() => Verdict::Choose(vec![o]),
                    v => v,
                };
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

    /// The values an option of a choice shows: the proposed ones that are in the person's words.
    /// No system list is read for a screen that only offers options (so it needs no login): a
    /// value a list must hold is checked against it after the pick, by `evaluate` with the lists.
    fn sent_of(&self, o: &Opt) -> Args {
        let Some(a) = self.cat.action(&o.action) else {
            return Args::new();
        };
        let mut unlisted = a.clone();
        unlisted.args.iter_mut().for_each(|x| x.list = None);
        let none = crate::lists::StaticLists::default();
        evaluate(self.cat, &unlisted, &o.proposed, &o.local, &none).sent
    }

    /// The modules a request nobody can serve is nearest to: at most three, and only those whose
    /// score reaches the floor under which a request is out of scope.
    fn nearest(&self, line: &str) -> Vec<String> {
        router::rank_for(&self.tools, &self.descs, line, self.params.text, &person_of(&self.lists))
            .into_iter()
            .filter(|r| r.1 >= self.params.oos_floor)
            .take(3)
            .map(|r| r.0)
            .collect()
    }

    /// The routing of one line for the debug record: the line is the redacted one, never the typed
    /// line, and the scores are numbers.
    fn record_route(
        &self,
        shown: &str,
        ranked: &[(String, f64)],
        route: &Route,
        (easy, by_name, by_list, declined_by_router): (bool, bool, bool, bool),
        embedding: Option<&[usize]>,
    ) {
        let route = match route {
            Route::Module(module, score) => json!({"kind": "module", "module": module, "score": score}),
            Route::Decline(score) => json!({"kind": "decline", "score": score}),
            Route::AskModule(modules) => json!({"kind": "ask", "modules": modules}),
        };
        let actions = embedding.map(|e| {
            e.iter()
                .map(|&i| self.cat.actions()[i].name.clone())
                .collect::<Vec<_>>()
        });
        self.recorder.record(
            "route",
            json!({"line": shown, "ranked": ranked, "route": route, "easy": easy,
                   "by_name": by_name, "by_list": by_list,
                   "declined_by_router": declined_by_router, "embedding": actions}),
        );
    }

    /// The router's modules for a line, the model's answers, and the verdict of the rules.
    /// `line` is what the person typed (the router and the code score read it); `shown` is the
    /// redacted line, the only text the model, the embedding model, the grounding and the screens
    /// ever hold.
    fn analyze(&mut self, line: &str, shown: &str, hidden: Option<&Hidden>, line_no: Option<usize>) -> Verdict {
        let cat = self.cat;
        let Routing {
            ranked,
            route,
            easy,
            by_name,
            by_list,
            declined_by_router,
            emb: early,
        } = route(
            cat,
            &self.tools,
            &self.descs,
            &self.lists,
            &self.params,
            line,
            shown,
            self.ranker.as_deref_mut(),
        );
        self.record_route(shown, &ranked, &route, (easy, by_name, by_list, declined_by_router), early.as_deref());
        let score_of = |m: &str| ranked.iter().find(|r| r.0 == m).map_or(0.0, |r| r.1);
        // what the grounding reads: the person's tokens, every one the redaction hid a marker, so a value
        // the model proposes is grounded in the words as typed (`/dev/sdd1`, `@daily`) and never in a
        // hidden one
        let local = hidden.map_or(line, |h| h.line.as_str());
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
            // a connecting verb whose name the redaction hid (`join CafeGuest`): the router cannot score the
            // name, so the verb names the module of the change it opens, as a choice (never certain)
            let joined = shown.contains(crate::secret::HIDDEN).then(|| self.connecting_module(line)).flatten();
            if let Some(m) = joined.filter(|_| self.params.decline == Decline::Choose) {
                declined = true;
                tops = vec![m];
            } else {
                if self.params.decline == Decline::OutOfScope || best < self.params.oos_floor {
                    // no action of its own: when the embedding ranking has candidates, the nearest ones are
                    // offered as the usual choice (never as certain); the bare dead end only when nothing ranks
                    // (a paste keeps its lines apart: its dead lines stay unplaced)
                    if self.params.decline == Decline::Choose && line_no.is_none() {
                        let emb = early.clone().unwrap_or_else(|| embedding(cat, self.ranker.as_deref_mut(), shown));
                        let near: Vec<usize> = emb
                            .into_iter()
                            .filter(|&i| !cat.actions()[i].destructive || cat.actions()[i].verb_in(&self.verb_lines))
                            .take(3)
                            .collect();
                        if !near.is_empty() {
                            self.dead_end_offer = true;
                            return Verdict::Choose(
                                near.into_iter()
                                    .map(|i| Opt {
                                        action: cat.actions()[i].name.clone(),
                                        proposed: Args::default(),
                                        line: shown.to_string(),
                                        local: local.to_string(),
                                        line_no,
                                        hidden: hidden.cloned(),
                                        words: hidden.filter(|h| h.plain).map_or_else(Vec::new, |h| marker_words(h, line)),
                                    })
                                    .collect(),
                            );
                        }
                    }
                    return Verdict::OutOfScope(self.nearest(line));
                }
                declined = true;
                tops = ranked.iter().take(2).map(|r| r.0.clone()).collect();
            }
        }
        // a question for a missing value names its action: it is judged like an action answer, and
        // the value it asks for is then part of the fill-in questions (`asked`)
        let mut asked: Option<String> = None;
        let answers: Vec<Option<(usize, Args)>> = tops
            .iter()
            .map(|m| {
                let (action, args) = match (!declined).then(|| self.proposer.propose(m, shown)) {
                    Some(Proposal::Action { action, args }) => (action, args),
                    Some(Proposal::Ask {
                        action,
                        args,
                        param,
                    }) => {
                        asked.get_or_insert(param);
                        (action, args)
                    }
                    _ => return None,
                };
                let i = cat.actions().iter().position(|a| a.name == action)?;
                Some((i, args))
            })
            .collect();
        let req = Scorer::request_words(cat, line);
        let idx: Vec<Option<usize>> = answers.iter().map(|a| a.as_ref().map(|x| x.0)).collect();
        let emb = match early {
            Some(emb) => emb,
            None => embedding(cat, self.ranker.as_deref_mut(), shown),
        };
        // a second reading that cannot be had (no embedding model, server down, no ranking, an
        // empty text) is a check that cannot be made: no candidate is certain, the screen says so
        if emb.is_empty() {
            self.check_unavailable = true;
        }

        let mut list = build_list(cat, &self.scorer, &req, &tops, &idx, &emb);
        // the which-module question is one line for each module of the family, and nothing
        // else. First the module where the system lists a name the request says (the package is
        // installed there: the lists are already read for the redaction), then by the embedding
        // reading of the answers, then by the router's score (the order of `tops`).
        if matches!(route, Route::AskModule(_)) && idx.iter().any(Option::is_some) {
            let listed = |i: usize, args: &Args| {
                let a = &cat.actions()[i];
                let sent = evaluate(cat, a, args, local, &self.lists).sent;
                a.args
                    .iter()
                    .any(|x| x.list.is_some() && sent.contains_key(&x.name))
            };
            let place = |i: usize| emb.iter().position(|&e| e == i).unwrap_or(usize::MAX);
            // a module whose answer is a read, while the request says a value of exactly one
            // change of the module (on, off, enable) is listed with that change: "switch it
            // back on" is not "show the bluetooth state"
            let mut lines: Vec<(usize, Args)> = Vec::new();
            for (m, a) in tops.iter().zip(&answers) {
                let Some((i, args)) = a else { continue };
                let change = cat.actions()[*i]
                    .read_only
                    .then(|| self.named_change(cat, m))
                    .flatten();
                lines.push(change.map_or_else(|| (*i, args.clone()), |c| (c, Args::default())));
            }
            lines.sort_by_key(|(i, args)| (!listed(*i, args), place(*i)));
            list = lines.iter().map(|x| x.0).collect();
            // a module the model has no answer for keeps its line, the code's best reading of it,
            // after the answers: the person may mean it all the same; a read there gives way to the
            // one change the request says a value of
            for (m, answer) in tops.iter().zip(&idx) {
                let best = self.scorer.ranked(cat, m, &req).first().copied();
                let best = match best {
                    Some(b) if cat.actions()[b].read_only => self.named_change(cat, m).or(best),
                    _ => best,
                };
                list.extend(best.filter(|b| answer.is_none() && !list.contains(b)));
            }
        }
        // a destructive action the request has no word of the verb family of, and that the model
        // did not answer, goes after the other options (the order is kept otherwise): a question
        // about a disk does not open with "Delete partition"
        list.sort_by_key(|&i| {
            let a = &cat.actions()[i];
            a.destructive && !idx.contains(&Some(i)) && !a.verb_in(&self.verb_lines)
        });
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
                line: shown.to_string(),
                local: local.to_string(),
                line_no,
                hidden: hidden.cloned(),
                words: hidden.filter(|h| h.plain).map_or_else(Vec::new, |h| marker_words(h, line)),
            }
        };
        let one = |this: &Self, i: usize| -> Verdict {
            let o = opt_of(i);
            let ev = evaluate(cat, &cat.actions()[i], &o.proposed, local, &this.lists);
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
            let action = &cat.actions()[*i];
            // a request the vote routed may be certain for a read only: a read changes nothing,
            // and the vote already used the embedding reading once. A request the easy case routed
            // is under the threshold all the same: never certain for a destructive action. A request
            // only a manager's name placed under the threshold is not certain for a change either
            let vote_ok = action.read_only
                || (!declined_by_router && !by_name && !(easy && action.destructive));
            // the request is the name of the read the model answers: a reading of its own, which
            // stands in for the embedding reading and for the similar-pair rule (no other read
            // has that name). Reads only
            let named = action.read_only
                && (router::named_read(&self.tools, line).is_some_and(|t| t.action == action.name)
                    || router::status_question(&self.tools, line)
                        .is_some_and(|t| t.action == action.name));
            // a read also passes in the second place of the embedding ranking when the first place
            // is a changing action of the same module: the two readings agree on the module, and
            // the embedding model ranks "turn it on" over "is it on" for a question
            let after_change = action.read_only
                && emb.get(1) == Some(i)
                && emb.first().is_some_and(|&e| {
                    let first = &cat.actions()[e];
                    !first.read_only
                        && first.module == action.module
                        && self.scorer.no_command(cat, line)
                });
            let embed_ok =
                emb.iter().take(self.params.embed_top).any(|e| e == i) || after_change || named;
            // condition 5: a destructive action is certain only when the request holds a word of
            // its verb family
            let verb_ok = !action.destructive
                || matches!(
                    self.params.mutant,
                    Mutant::NoVerbTest | Mutant::MarginOnly | Mutant::NoVerbNoAccounting
                )
                || action.verb_in(&self.verb_lines);
            // the similar-pair rule: a request that lands on one of a pair is a choice between
            // them. Two reads pass it: the read the request is the name of, and a read whose
            // partners all change something when the embedding model ranks that read first (the
            // model and the embedding model both chose "show it" over "change it")
            // the lists are read for the grounding only when a rule below needs it
            let o0 = opt_of(*i);
            let ev0 = std::cell::OnceCell::new();
            let ev_of =
                || ev0.get_or_init(|| evaluate(cat, action, &o0.proposed, local, &self.lists));
            let pair_ok = !self.scorer.in_pair(*i)
                || named
                || (action.read_only
                    && emb.first() == Some(i)
                    && self
                        .scorer
                        .partners(*i)
                        .iter()
                        .all(|&p| !cat.actions()[p].read_only))
                || (emb.first() == Some(i)
                    && self
                        .scorer
                        .partners(*i)
                        .iter()
                        .all(|&p| self.scorer.settled(cat, *i, p, local, ev_of())));
            // the router itself chose the module by its score (not the vote, not the easy case):
            // the code reading that names the action alone stands in for the embedding reading. A
            // read stands in only for a request that is no command, and the answer holds only the
            // values the action requires (an optional value is a guess that the embedding reading
            // used to check by luck)
            let coded = || {
                self.params.mutant != Mutant::NoCodeReading
                    && !emb.is_empty()
                    && !declined_by_router
                    && !easy
                    // a change says nothing more than it does: the grammar below
                    && (!action.read_only || self.scorer.no_command(cat, line))
                    && self.scorer.names(cat, m, *i, &req, 1)
                    && ev_of()
                        .sent
                        .keys()
                        .all(|k| action.args.iter().any(|a| a.name == *k && a.required))
            };
            // a request that names a value the system lists next to a cue of a choice (`restart
            // sshd`) is read by the code alone: the list-backed argument is grounded against the
            // system list and a choice argument by its cue. Never for a destructive action and
            // never for a vote route; the route is the router's own (its score, or this clause)
            let listed = || {
                let words = router::request_words(line);
                !emb.is_empty()
                    && !declined_by_router
                    && (!easy || by_list)
                    && !action.destructive
                    && ev_of().fill.is_empty()
                    && action
                        .args
                        .iter()
                        .any(|a| a.list.is_some() && ev_of().sent.contains_key(&a.name))
                    && action.args.iter().any(|a| {
                        ev_of()
                            .sent
                            .get(&a.name)
                            .is_some_and(|v| router::cued_choice(a, v, &words))
                    })
            };
            let passes = vote_ok
                && pair_ok
                // a read does not answer a request that orders a change
                && (self.params.mutant == Mutant::MarginOnly
                    || !action.read_only
                    || !self.scorer.orders_change(cat, *i, line))
                && self.scorer.score(*i, &req) >= top.saturating_sub(self.params.margin)
                && (embed_ok || coded() || listed())
                && verb_ok
                // a listed name the line says and the answer leaves out makes nothing certain
                && !dropped_listed(action, &ev_of().sent, line, &self.lists);
            if passes {
                let mut ev = ev_of().clone();
                let o = o0.clone();
                // the value the model asks for is asked even when the action could run without it
                // (an optional one); a group of which one is named is asked by its first member
                let ask = asked
                    .as_ref()
                    .and_then(|p| action.args.iter().find(|a| a.name == *p))
                    .filter(|a| a.derived_from.is_none())
                    // a read the request is the name of runs without an optional value the model asked for
                    // (any other read, and every change, still asks: an unserved request that got a read stays a question)
                    .filter(|a| !(action.read_only && !a.required && a.one_of.is_empty() && named))
                    .filter(|a| !a.one_of.iter().any(|m| ev.sent.contains_key(m)))
                    .map(|a| a.one_of.first().unwrap_or(&a.name));
                if let Some(name) = ask.filter(|n| !ev.fill.contains(n)) {
                    let place = |n: &String| action.args.iter().position(|a| a.name == *n);
                    let at = ev.fill.partition_point(|n| place(n) < place(name));
                    ev.fill.insert(at, name.clone());
                }
                // the grammar of a certain request, whatever routed it (the embedding reading, a
                // code reading or a listed value): the whole request is an order of the change, or a
                // question of the read, that says no more than the values sent; an asked argument
                // stands for no word (`order`, docs/designs/interaction-contract.md)
                // the grammar reads the line on this machine, every word the redaction hid a marker
                let text = local;
                // the request of a hidden prompt, its value typed: the grammar reads the value where the
                // message ended (`set the password of bob to [hidden]`); the model read it as it was
                let given = self.typed_secret.is_some() && line_no.is_none();
                let marked = given.then(|| {
                    let mut h = hidden.cloned().unwrap_or(Hidden { plain: true, line: line.to_string(), ..Hidden::default() });
                    h.covers.push(1);
                    h.digits.push(false);
                    h.slots.push(false);
                    h.line = format!("{} {}", h.line, crate::secret::HIDDEN);
                    (h.line.clone(), h)
                });
                let grammar = if action.read_only { crate::order::look } else { crate::order::order };
                // (a request that names no opener before the value reads as it was: `change my password`)
                let parsed = match &marked {
                    Some((t, h)) => grammar(cat, action, t, Some(h), &ev.sent, &self.lists)
                        .or_else(|_| grammar(cat, action, text, hidden, &ev.sent, &self.lists)),
                    None => grammar(cat, action, text, hidden, &ev.sent, &self.lists),
                };

                if matches!(
                    self.params.mutant,
                    Mutant::MarginOnly | Mutant::NoAccounting | Mutant::NoVerbNoAccounting
                ) || parsed.is_ok()
                {
                    // the value the verb says is sent; a choice the request does not state in its
                    // own words is asked
                    let reading = parsed.unwrap_or_default();
                    // the words the redaction hid that stand for an asked argument, read from the line as the
                    // dialogue has it: the form compares the answer with them (rule 4 of the tenth critic round)
                    if let Some(h) = hidden.filter(|h| h.plain) {
                        let said = marker_words(h, line);
                        ev.stood_for = reading
                            .stood_for
                            .iter()
                            .map(|(n, m)| (n.clone(), said.get(*m).cloned().unwrap_or_default()))
                            .collect();
                    }
                    for (name, value) in reading.implied {
                        ev.fill.retain(|n| *n != name);
                        ev.sent.insert(name, value);
                    }
                    // a default the request does not say is the default, as if the model had left it out
                    for name in reading.defaulted {
                        ev.sent.remove(&name);
                    }
                    for name in reading.unstated {
                        ev.sent.remove(&name);
                        if !ev.fill.contains(&name) {
                            let place = |n: &String| action.args.iter().position(|a| a.name == *n);
                            let at = ev.fill.partition_point(|n| place(n) < place(&name));
                            ev.fill.insert(at, name);
                        }
                    }
                    if let Some(h) = hidden {
                        self.fill_hidden(action, &mut ev, &reading.stood_for, h, &o.words, line_no);
                    }
                    // a choice the model gave a value that the call would not send (the verb says the
                    // other one, or the default stands for it) is not understood: `enable the firewall`
                    // with `enabled: false`, `apply the theme` with the minimize button hidden
                    let contradicted = o.proposed.iter().any(|(k, p)| {
                        let Some(a) = action.arg(k).filter(|a| matches!(a.kind, Kind::Choice(_))) else {
                            return false;
                        };
                        let sends = ev.sent.get(k).cloned().or_else(|| a.default_choice().map(|c| c.value.clone()));
                        !p.is_null() && !ev.fill.contains(k) && sends.as_ref() != Some(p)
                    });
                    if !contradicted || self.params.mutant != Mutant::None {
                        return Verdict::One(o, ev);
                    }
                }
            }
        }
        Verdict::Choose(list.into_iter().map(opt_of).collect())
    }

    /// A plain value from the person's own hidden word (owner decision of 2026-11-28, `docs/designs/dialogue-result.md`,
    /// "A hidden object word fills a plain value"). The model, the embedding model, the echo and the logged request still
    /// never see the word; the code carries it into the call, and the call never runs directly (the confirmation shows it),
    /// only when all of these hold: the message is one line that opened no hidden prompt and holds one marker that covers
    /// one typed word the frame hid as an object word (`Hidden::slots`); the action is a change that is not destructive
    /// and takes no secret; the argument the grammar says the word stands for is plain text with a shape check and no
    /// list, none of its alternatives reads a list, and the word has the shape (or the argument is a recipe's picture or
    /// application, whose value the slot checks resolve before any confirmation).
    fn fill_hidden(&self, action: &ActionInfo, ev: &mut Eval, stood: &[(String, usize)], hidden: &Hidden, words: &[crate::secret::RawWord], line_no: Option<usize>) {
        let [(name, 0)] = stood else { return };
        // a recipe's value is the typed word after the sentence's own preposition (`to bg.jpeg`), hidden as a value and
        // not as the object of a frame: the slot checks, not the frame, say whether it is an acceptable value
        let one = hidden.plain && hidden.covers == [1] && (hidden.slots == [true] || action.recipe);
        if !one || line_no.is_some() || self.typed_secret.is_some() {
            return;
        }
        if action.read_only || action.destructive || action.args.iter().any(|a| a.secret) {
            return;
        }
        let Some(arg) = action.arg(name).filter(|a| a.kind == Kind::Text && !a.multiline && a.list.is_none()) else { return };
        let alternatives_listed = arg.one_of.iter().filter_map(|m| action.arg(m)).any(|m| m.list.is_some());
        let Some(value) = words.first().and_then(crate::secret::RawWord::value) else { return };
        // the shape of a plain value is checked here; a recipe's picture or application (free text) has no shape: the
        // slot checks resolve it and refuse it before any confirmation (`slots::check`, run by the form)
        let shaped = match &arg.valid {
            Some(Valid::Shape(shape)) => value.as_str().is_some_and(|t| crate::shape::ok(shape, t)),
            Some(Valid::Free) => action.recipe,
            _ => false,
        };
        if alternatives_listed || !shaped || !ev.fill.contains(name) || ev.sent.contains_key(name) {
            return;
        }
        ev.fill.retain(|n| n != name);
        ev.sent.insert(name.clone(), value);
        ev.filled = true;
    }

    /// The module of the change a connecting verb of the line opens (`secret::Vocabulary::secret_action`:
    /// `join`, `connect`, a misspelling of one): the module of the first change whose sentence opens its
    /// secret with `with` and whose verb forms the vocabulary takes them from.
    fn connecting_module(&self, line: &str) -> Option<String> {
        let words: Vec<String> = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        if !words.iter().any(|w| self.vocab.secret_action(w)) {
            return None;
        }
        self.cat
            .actions()
            .iter()
            .find(|a| a.args.iter().any(|x| x.secret) && a.verb_forms.iter().any(|f| self.vocab.secret_verbs.contains(f)))
            .map(|a| a.module.clone())
    }

    /// The one action of `module` that changes something without destroying, and that has an on or
    /// off argument of which the request says the label ("on", "off"), a whole word as typed. `None` for none or for several: the request does not name one change.
    fn named_change(&self, cat: &Catalog, module: &str) -> Option<usize> {
        // a question about a state ("is the wireless on", "which devices are off") asks for a read:
        // `on` there is a preposition or a state, not the value of a change
        // The line is a question when it starts with a question or looking word, when it holds a
        // word of state ("is", "are", "if", "whether"), or when it ends in a question mark and
        // holds no word that switches ("can you turn the wifi on?" is still a request).
        let question = self.verb_lines.iter().any(|l| {
            let words: Vec<String> = l
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(str::to_lowercase)
                .collect();
            let has = |set: &[&str]| words.iter().any(|w| set.contains(&w.as_str()));
            let first = words.first().map(String::as_str).unwrap_or("");
            [
                "is", "are", "was", "were", "which", "what", "who", "whose", "when", "where",
                "check", "show", "list", "tell", "display", "see", "view", "find", "does",
            ]
            .contains(&first)
                || has(&["is", "are", "if", "whether"])
                || (l.trim_end().ends_with('?')
                    && !has(&[
                        "turn", "switch", "enable", "disable", "activate", "deactivate", "toggle",
                        "flip", "power", "put", "set", "start", "stop",
                    ]))
        });
        if question {
            return None;
        }
        let said: BTreeSet<String> = self
            .verb_lines
            .iter()
            .flat_map(|l| l.split(|c: char| !c.is_alphanumeric()))
            .map(str::to_lowercase)
            .collect();
        let mut hits = (0..cat.actions().len()).filter(|&i| {
            let a = &cat.actions()[i];
            a.module == module
                && !a.read_only
                && !a.destructive
                && a.args.iter().any(|x| match &x.kind {
                    Kind::Choice(cs) if x.kind.is_flag() => {
                        cs.iter().any(|c| said.contains(&c.label.to_lowercase()))
                    }
                    _ => false,
                })
        });
        hits.next().filter(|_| hits.next().is_none())
    }

    /// Turn a verdict into the screen of its state.
    fn state_of(&mut self, v: Verdict, multi: bool, lines: &[usize], now: u64) -> Reply {
        match v {
            Verdict::OutOfScope(near) => self.out_of_scope(near),
            Verdict::Choose(opts) => self.show_choose(opts, multi, &[]),
            Verdict::One(mut o, mut ev) => {
                // the text a search looks for, said after "about" or "for" or in quotes, is not
                // asked for when the model left it out: condition 3 grounds it as its own value
                if let Some(a) = self.cat.action(&o.action) {
                    if carry_search(a, &mut o.proposed, &ev.fill, &o.local) {
                        let again = evaluate(self.cat, a, &o.proposed, &o.local, &self.lists);
                        for (name, value) in again.sent {
                            if !ev.sent.contains_key(&name) {
                                ev.fill.retain(|n| *n != name);
                                ev.sent.insert(name, value);
                            }
                        }
                    }
                }
                self.proceed(&o, ev, multi, lines.first().copied(), now)
            }
        }
    }

    fn out_of_scope(&mut self, near: Vec<String>) -> Reply {
        self.mode = Mode::Idle;
        // the areas by their titles of the templates, never by the names the code has for them
        let titles: Vec<&str> = near
            .iter()
            .filter_map(|m| self.cat.module_labels.get(m).map(String::as_str))
            .collect();
        let text = match titles.as_slice() {
            [] => self.cat.say("out_of_scope_none", &[]),
            some => self
                .cat
                .say("out_of_scope", &[("modules", &some.join(", "))]),
        };
        Reply::new(Tag::OutOfScope, text)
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
        let mut ev = ev;
        if let Some(a) = self.cat.action(&o.action) {
            crate::ground::ask_broadcast(self.cat, a, &mut ev, &self.lists);
            self.form.set_suggested(suggestions(a, &ev.fill, &o.local));
            // a value code matches to the request instead of asking for it: the login user for "my".
            // The entries of a system list that a word of the request points at are the short
            // choice of the question, never settled. A change with a matched value never runs
            // directly: its confirmation shows the value.
            let known = |w: &str| self.vocab.words.contains(w) || self.vocab.plain.contains(w);
            let mut settled: Vec<(String, (String, Value))> = Vec::new();
            if let Some(login) = &self.login_user {
                let me = own_user(a, &ev.fill, &ev.sent, &o.local, login, &self.lists, &known);
                settled.extend(me);
            }
            let unsettled = |n: &&String| !settled.iter().any(|s| s.0 == **n);
            let asked: Vec<String> = ev.fill.iter().filter(unsettled).cloned().collect();
            let lists = &self.lists;
            let offered = near_listed(self.cat, a, &asked, &ev.sent, &o.local, lists, &known);
            // an asked value the request says nothing for is the one entry of its default list
            // (the default zone of the firewall): matched by code, so the confirmation shows it
            for x in a.args.iter().filter(|x| asked.contains(&x.name)) {
                let open = !offered.contains_key(&x.name) && !settled.iter().any(|s| s.0 == x.name);
                let default = x.default_list.as_deref().filter(|_| open);
                if let Some([e]) = default.and_then(|k| lists.entries(k)).as_deref() {
                    let value = Value::String(e.name.clone());
                    settled.push((x.name.clone(), (x.name.clone(), value)));
                }
            }
            for (asked, (to, value)) in &settled {
                ev.fill.retain(|n| n != asked);
                ev.sent.insert(to.clone(), value.clone());
            }
            self.form.set_near(offered, !settled.is_empty() || ev.filled);
        }
        let call = Call {
            action: o.action.clone(),
            args: ev.sent,
        };
        self.form.set_stood_for(ev.stood_for);
        let screen = self.form.begin(call, ev.fill, ev.which, multi, now);
        self.form.set_bad(self.rounds);
        let mut r = self.after_form(screen, multi, false);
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
                args: self.sent_of(o),
            };
            let mut s = format!("{}. {}", i + 1, cat.render_shown(&call, &self.opts()));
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
                                ("sentence", &cat.render_shown(&call, &self.opts())),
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
        let unplaced = std::mem::take(&mut self.unplaced);
        if !unplaced.is_empty() {
            lines.push(cat.say("lines_unplaced", &[("lines", &join_numbers(&unplaced))]));
        }
        lines.push(cat.say("choose_options", &[]));
        self.mode = Mode::Choose { opts, multi };
        let mut r = Reply::new(
            Tag::Choose,
            format!("{}\n{}", cat.say("prompt_rule", &[]), lines.join("\n")),
        );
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
            let mut o = opts[i].clone();
            let a: &ActionInfo = cat.action(&o.action).expect("a listed action");
            let mut ev = evaluate(cat, a, &o.proposed, &o.local, &self.lists);
            // a listed name the request states is not asked for again
            let listed = carry_listed(cat, a, &mut o.proposed, &ev.fill, &o.local, &self.lists);
            // nor is a new name or another value the request states by its shape
            let known = |w: &str| self.vocab.words.contains(w) || self.vocab.plain.contains(w);
            // nor is the text a search looks for, said after "about" or "for" or in quotes
            let searched = carry_search(a, &mut o.proposed, &ev.fill, &o.local);
            if carry_stated(a, &mut o.proposed, &ev.fill, &o.local, &known) || listed || searched {
                ev = evaluate(cat, a, &o.proposed, &o.local, &self.lists);
            }
            if let (Some(h), false) = (&o.hidden, a.read_only) {
                if let Ok(reading) = crate::order::order(cat, a, &o.local, Some(h), &ev.sent, &self.lists) {
                    self.fill_hidden(a, &mut ev, &reading.stood_for, h, &o.words, o.line_no);
                }
            }
            return self.proceed(&o, ev, multi, o.line_no, now);
        }
        let control = is_none(cat, raw) || is_word(cat, raw, "word_rephrase");
        // a line of two words or more that is no control word is a new request, as at a confirmation: it spends no
        // round (the mode is already idle)
        if !control && t.split_whitespace().nth(1).is_some() {
            self.rounds = 0;
            return self.request(raw, now);
        }
        // "none of these" and its forms, "rephrase", or a one-word answer that is not an option: an unsuccessful round
        self.rounds += 1;
        if self.rounds >= ROUNDS {
            return self.offer_guided();
        }
        if control {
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

/// The words of the request that no list can say; kept for the callers that report them.
pub fn request_words(cat: &Catalog, line: &str) -> BTreeSet<String> {
    Scorer::request_words(cat, line)
}

fn direct_rule(
    policy: ConfirmPolicy,
    all: bool,
    reads: ReadPolicy,
    list: &BTreeSet<String>,
    a: &ActionInfo,
) -> bool {
    let listed = all || list.contains(&a.name);
    if a.read_only {
        policy == ConfirmPolicy::EveryChange || reads == ReadPolicy::Direct || listed
    } else {
        policy == ConfirmPolicy::DestructiveOnly && !a.destructive && listed
    }
}

/// The running parts of the measurement identity for these settings and this model identity.
pub fn identity_parts(p: &Params, model: &str) -> std::collections::BTreeMap<String, String> {
    identity_parts_full(p, model, "")
}

impl Dialogue<'_> {
    /// Test hook: would this action run without a confirmation under the settings and list in force?
    pub fn runs_directly_for_test(&self, action: &str) -> bool {
        self.cat.action(action).is_some_and(|a| self.runs_direct(a))
    }
}

/// The embedding ranking read from a file of lines `{"request": ..., "ranking": [action names]}`
/// (recorded once by `evalrun dialogue embed-record`, replayed).
#[derive(Clone, Default)]
pub struct RecordedRanker(pub Rc<RefCell<std::collections::BTreeMap<String, Vec<String>>>>);

impl RecordedRanker {
    pub fn open(path: &std::path::Path) -> Result<RecordedRanker, String> {
        let mut map = std::collections::BTreeMap::new();
        for l in std::fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .lines()
        {
            let v: Value = crate::catalog::read_data(l)?;
            if let (Some(r), Some(a)) = (v["request"].as_str(), v["ranking"].as_array()) {
                map.insert(
                    r.to_string(),
                    // a ranking recorded before ursine renamed an action holds the older name
                    a.iter()
                        .filter_map(|x| x.as_str().map(|n| toolgen::canonical(n).to_string()))
                        .collect(),
                );
            }
        }
        Ok(RecordedRanker(Rc::new(RefCell::new(map))))
    }
}

impl Ranker for RecordedRanker {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0.borrow().get(request).cloned()
    }
}

/// The running parts of the identity of the list: every setting that changes what is certain or what
/// the list was measured with (the embedding model, `embed_top`, the floor, the decline setting and
/// the reads policy among them).
pub fn identity_parts_full(
    p: &Params,
    model: &str,
    embedding: &str,
) -> std::collections::BTreeMap<String, String> {
    crate::unconf::running_parts(
        model,
        &format!(
            "{} {:?} {:?} {} {} {} {:?} {:?} {}",
            p.router_threshold,
            p.ask,
            p.text,
            p.margin,
            p.embed_top,
            p.oos_floor,
            p.decline,
            p.reads,
            embedding
        ),
    )
}
