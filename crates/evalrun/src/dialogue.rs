//! Measurements of the dialogue of `docs/designs/interaction-contract.md` (step 2): the request
//! sets, the model's recorded answers, the scripted person, the simulation, and the controls.
//! The scripted person is code, never a model. `data/cases/test.jsonl` is never read here.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use assistant::catalog::{Call, Catalog, Kind};
use assistant::dialogue::{Dialogue, Mutant, Params, Proposal, Proposer, Reply, Tag, Ursine};
use assistant::lists::StaticLists;
use serde_json::{json, Map, Value};
use toolgen::ToolList;

use crate::case::{parse_cases, Case, CaseKind, Expect, Matcher};
use crate::grade::{arguments_match, extract_object, understand};
use crate::normalize::{matches, param_kind};
use crate::run::{ask_raw, step2_prompt, Prompts, RunConfig, Step};

// ---------------------------------------------------------------------------------------------
// Request sets

#[derive(Debug, Clone)]
pub enum Gold {
    /// One or more acceptable actions.
    Act(Vec<(String, String, BTreeMap<String, Matcher>)>),
    /// No action serves the request.
    NoAction,
    /// A required argument is missing (per expectation: the module, and the parameter names that
    /// are right to ask for).
    Ask(Vec<(String, Vec<String>)>),
    /// Which module is meant is not said.
    AskModule(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct Req {
    pub id: String,
    pub request: String,
    pub register: String,
    /// `dev`, `threshold` or `heldout`.
    pub set: String,
    pub gold: Gold,
    /// Another wording of the same intent, for the person who rephrases.
    pub second: Option<String>,
}

fn gold_of(case: &Case) -> Gold {
    match case.kind {
        CaseKind::NoAction => Gold::NoAction,
        CaseKind::Act => Gold::Act(
            case.expect
                .iter()
                .filter_map(|e| match e {
                    Expect::Act {
                        module,
                        action,
                        args,
                    } => Some((module.clone(), action.clone(), args.clone())),
                    _ => None,
                })
                .collect(),
        ),
        CaseKind::Ambiguous => {
            if let Some(modules) = case.expect.iter().find_map(|e| match e {
                Expect::AskModule { modules } => Some(modules.clone()),
                _ => None,
            }) {
                Gold::AskModule(modules)
            } else {
                Gold::Ask(
                    case.expect
                        .iter()
                        .filter_map(|e| match e {
                            Expect::Ask { module, ask } => Some((module.clone(), ask.clone())),
                            _ => None,
                        })
                        .collect(),
                )
            }
        }
    }
}

/// The development requests. Refuses the frozen held-out file by name.
pub fn load_dev(path: &Path) -> Result<Vec<Req>, String> {
    if path.file_name().is_some_and(|n| n == "test.jsonl") {
        return Err("data/cases/test.jsonl is frozen and is not read here".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(parse_cases(&text)?
        .iter()
        .map(|c| Req {
            id: c.id.clone(),
            request: c.request.clone(),
            register: "dev".into(),
            set: "dev".into(),
            gold: gold_of(c),
            second: None,
        })
        .collect())
}

const REGISTERS: [&str; 3] = ["terse", "plain", "roundabout"];

/// The split of the blind wordings: for each action one wording (its register rotates with the
/// action's place in the tool list) goes to the threshold half, the other two to the held-out half;
/// the requests no action serves alternate. Pure code, so the split can be recomputed.
pub fn split_unseen(rows: &[Value], tools: &ToolList) -> BTreeMap<String, String> {
    let mut half = BTreeMap::new();
    let mut none_n = 0;
    for r in rows {
        let id = r["id"].as_str().unwrap_or("").to_string();
        let reg = r["register"].as_str().unwrap_or("");
        let h = match r["action"].as_str() {
            Some(a) => {
                let a = toolgen::canonical(a);
                let at = tools.iter().position(|t| t.action == a).unwrap_or(0);
                if REGISTERS[at % 3] == reg {
                    "threshold"
                } else {
                    "heldout"
                }
            }
            None => {
                none_n += 1;
                if none_n % 2 == 1 {
                    "threshold"
                } else {
                    "heldout"
                }
            }
        };
        half.insert(id, h.to_string());
    }
    half
}

/// `data/unseen/wordings.jsonl` with `data/unseen/split.tsv`.
pub fn load_unseen(dir: &Path) -> Result<Vec<Req>, String> {
    let text = std::fs::read_to_string(dir.join("wordings.jsonl"))
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let split = std::fs::read_to_string(dir.join("split.tsv")).map_err(|e| e.to_string())?;
    let half: BTreeMap<&str, &str> = split.lines().filter_map(|l| l.split_once('\t')).collect();
    let rows: Vec<Value> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(assistant::catalog::read_data)
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for r in &rows {
        let id = r["id"].as_str().ok_or("a wording without an id")?;
        let gold = match (r["module"].as_str(), r["action"].as_str()) {
            (Some(m), Some(a)) => {
                let a = toolgen::canonical(a);
                let args: BTreeMap<String, Matcher> = r["arguments"]
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .filter(|(_, v)| !v.is_null())
                            .map(|(k, v)| (k.clone(), Matcher::Exact(v.clone())))
                            .collect()
                    })
                    .unwrap_or_default();
                Gold::Act(vec![(m.to_string(), a.to_string(), args)])
            }
            _ => Gold::NoAction,
        };
        let second = match r["action"].as_str() {
            Some(a) => rows
                .iter()
                .filter(|o| o["action"].as_str() == Some(a) && o["id"].as_str() != Some(id))
                .map(|o| (o["register"].as_str().unwrap_or(""), o["request"].as_str()))
                // the person's second wording is the next register after this one
                .min_by_key(|(reg, _)| {
                    let me = REGISTERS
                        .iter()
                        .position(|x| Some(*x) == r["register"].as_str());
                    let it = REGISTERS.iter().position(|x| x == reg).unwrap_or(0);
                    (it + 3 - me.unwrap_or(0)) % 3
                })
                .and_then(|(_, w)| w.map(str::to_string)),
            None => None,
        };
        out.push(Req {
            id: id.to_string(),
            request: r["request"]
                .as_str()
                .ok_or("a wording without text")?
                .to_string(),
            register: r["register"].as_str().unwrap_or("").to_string(),
            set: half.get(id).copied().unwrap_or("heldout").to_string(),
            gold,
            second,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// The model's answers: recorded once per (module, request), replayed for every variant of the rules

/// Answers of one model, a file of lines `{"module","request","answer"}` (the answer is the raw
/// text of the model); a server, when given, fills what the file lacks.
pub struct AnswerStore {
    path: std::path::PathBuf,
    map: BTreeMap<(String, String), String>,
    server: Option<ServerCall>,
    cat: Rc<Catalog>,
    /// Requests the server did not answer (an empty answer after an error or a timeout).
    pub failed: u32,
    /// Answers asked from the server in this run.
    pub fetched: u32,
    /// `(module, request)` asked for with no answer in the file and no server: a request the router
    /// now sends to a module it was not recorded for. They need a new recording.
    pub missing: std::collections::BTreeSet<(String, String)>,
}

pub struct ServerCall {
    pub config: RunConfig,
    pub prompts: Prompts,
    pub tools: ToolList,
    agent: ureq::Agent,
}

impl ServerCall {
    pub fn new(config: RunConfig, prompts: Prompts, tools: ToolList) -> ServerCall {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(config.timeout_secs)))
            .build()
            .into();
        ServerCall {
            config,
            prompts,
            tools,
            agent,
        }
    }

    fn ask(&self, module: &str, request: &str) -> String {
        let step = Step {
            name: format!("step2-{module}"),
            system: step2_prompt(&self.prompts, &self.tools, module),
            user: request,
            schema: self.config.constrain.then(|| {
                (
                    module.to_string(),
                    toolgen::module_schema(&self.tools, module),
                )
            }),
            top_logprobs: None,
            retry: false,
        };
        ask_raw(
            &self.agent,
            &self.config,
            &format!("{module} {request}"),
            &step,
        )
        .0
        .answer
    }
}

impl AnswerStore {
    pub fn open(
        path: &Path,
        cat: Rc<Catalog>,
        server: Option<ServerCall>,
    ) -> Result<AnswerStore, String> {
        let mut map = BTreeMap::new();
        if path.exists() {
            for l in std::fs::read_to_string(path)
                .map_err(|e| e.to_string())?
                .lines()
            {
                let v: Value =
                    assistant::catalog::read_data(l).map_err(|e| format!("{}: {e}", path.display()))?;
                if let (Some(m), Some(r), Some(a)) = (
                    v["module"].as_str(),
                    v["request"].as_str(),
                    v["answer"].as_str(),
                ) {
                    map.insert((m.to_string(), r.to_string()), a.to_string());
                }
            }
        }
        Ok(AnswerStore {
            path: path.to_path_buf(),
            map,
            server,
            cat,
            failed: 0,
            fetched: 0,
            missing: Default::default(),
        })
    }

    pub fn answer(&mut self, module: &str, request: &str) -> Option<String> {
        let key = (module.to_string(), request.to_string());
        if let Some(a) = self.map.get(&key) {
            return Some(a.clone());
        }
        let Some(server) = self.server.as_ref() else {
            self.missing.insert(key);
            return None;
        };
        let a = server.ask(module, request);
        self.fetched += 1;
        if a.is_empty() {
            self.failed += 1;
            return None;
        }
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(
                f,
                "{}",
                json!({"module": module, "request": request, "answer": a})
            );
        }
        self.map.insert(key, a.clone());
        Some(a)
    }
}

/// The model's side of a dialogue, backed by a shared store.
#[derive(Clone)]
pub struct StoreProposer(pub Rc<RefCell<AnswerStore>>);

impl Proposer for StoreProposer {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let cat = self.0.borrow().cat.clone();
        match self
            .0
            .borrow_mut()
            .answer(module, request)
            .and_then(|t| extract_object(&t))
        {
            Some(v) => Proposal::from_value(&cat, module, &v),
            None => Proposal::Nothing,
        }
    }
}

/// A scripted stand-in for the model: the answer of each (module, request) is fixed in advance.
#[derive(Clone, Default)]
pub struct ScriptedProposer(pub Rc<RefCell<BTreeMap<(String, String), Value>>>);

impl Proposer for ScriptedProposer {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let cat = Catalog::builtin().expect("templates");
        match self
            .0
            .borrow()
            .get(&(module.to_string(), request.to_string()))
        {
            Some(v) => Proposal::from_value(&cat, module, v),
            None => Proposal::Nothing,
        }
    }
}

/// The ranking a run is given: shared, so that one ranker serves every dialogue of a run.
#[derive(Clone)]
pub struct SimRanker(pub Rc<RefCell<dyn assistant::dialogue::Ranker>>);

impl assistant::dialogue::Ranker for SimRanker {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0.borrow_mut().rank(request)
    }
}

impl From<EmbedRanker> for SimRanker {
    fn from(r: EmbedRanker) -> SimRanker {
        SimRanker(Rc::new(RefCell::new(r)))
    }
}

/// TEST ONLY, for the margin control of "When is a candidate certain": the stand-in's answer is
/// ranked first for every request, so that the embedding reading never rejects it and only the
/// margin is measured. It reads the script the stand-in answers from. It is built by the
/// measuring command alone: the shipped path has no way to install it.
pub struct AnswerFirstRanker(pub Rc<RefCell<BTreeMap<(String, String), Value>>>);

impl assistant::dialogue::Ranker for AnswerFirstRanker {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0
            .borrow()
            .iter()
            .find(|((_, r), _)| r == request)
            .and_then(|(_, v)| v["action"].as_str())
            .map(|a| vec![toolgen::canonical(a).to_string()])
    }
}

struct Mock;

impl Ursine for Mock {
    fn execute(&mut self, _call: &Call) -> Result<String, String> {
        Ok("ok".into())
    }
}

// ---------------------------------------------------------------------------------------------
// Matching what the person sees against the gold

fn as_object(tools: &ToolList, call: &Call) -> Option<(String, Map<String, Value>)> {
    let tool = tools.iter().find(|t| t.action == call.action)?;
    let mut m = Map::new();
    m.insert("action".into(), json!(call.action));
    for (k, v) in &call.args {
        m.insert(k.clone(), v.clone());
    }
    Some((tool.module.clone(), m))
}

/// The complete screen of an action equals the gold: the action is one of the gold's and every
/// argument has the gold value (an argument the gold does not name is shown as not set).
pub fn call_matches(tools: &ToolList, call: &Call, gold: &Gold) -> bool {
    let Gold::Act(alts) = gold else {
        return false;
    };
    let Some((module, map)) = as_object(tools, call) else {
        return false;
    };
    let Some(got) = understand(&module, &map, tools) else {
        return false;
    };
    let Some(tool) = tools.iter().find(|t| t.action == call.action) else {
        return false;
    };
    alts.iter()
        .any(|(m, a, args)| *m == module && *a == call.action && arguments_match(&got, args, tool))
}

/// An option of a list, with unfilled slots, is the gold's: the action is right and every value it
/// shows is the gold's.
pub fn option_matches(tools: &ToolList, call: &Call, gold: &Gold) -> bool {
    let Gold::Act(alts) = gold else {
        return false;
    };
    let Some(tool) = tools.iter().find(|t| t.action == call.action) else {
        return false;
    };
    alts.iter().any(|(_, a, args)| {
        *a == call.action
            && call.args.iter().all(|(k, v)| {
                args.get(k)
                    .zip(tool.params.iter().find(|p| p.name == *k))
                    .is_some_and(|(m, p)| matches(m, param_kind(p), v))
            })
    })
}

/// The case expects a question for values that the catalogue has since given a default (the
/// scope of a Flatpak action, since ursine's main branch), and the call is of the expected module
/// and leaves every one of them out: no value is missing, the default is what the call means, so
/// it is not counted as a certain call where a value is missing. A call that states such a value
/// the request did not give is still counted.
pub fn asks_for_defaults_only(tools: &ToolList, call: &Call, gold: &Gold) -> bool {
    let Gold::Ask(alts) = gold else {
        return false;
    };
    let Some(tool) = tools.iter().find(|t| t.action == call.action) else {
        return false;
    };
    alts.iter().any(|(module, names)| {
        *module == tool.module
            && names.iter().all(|n| {
                tool.params.iter().any(|p| p.name == *n && !p.required)
                    && !call.args.contains_key(n)
            })
    })
}

fn gold_action(gold: &Gold, action: &str) -> bool {
    matches!(gold, Gold::Act(alts) if alts.iter().any(|a| a.1 == action))
}

/// The value a person types at the hidden prompt for a secret: the gold value of the secret argument
/// of the first acceptable action that has one, or a stand-in when the gold leaves it free.
fn gold_secret(cat: &Catalog, gold: &Gold) -> Option<String> {
    let Gold::Act(alts) = gold else {
        return None;
    };
    alts.iter().find_map(|(_, action, args)| {
        let x = cat.action(action)?.args.iter().find(|x| x.secret)?;
        Some(match args.get(&x.name) {
            Some(Matcher::Exact(Value::String(s))) => s.clone(),
            _ => "typed-secret-1".to_string(),
        })
    })
}

/// The gold value of one argument as the person would type it.
fn gold_value(gold: &Gold, action: &str, arg: &str) -> Option<Value> {
    let Gold::Act(alts) = gold else {
        return None;
    };
    let (_, _, args) = alts.iter().find(|a| a.1 == action)?;
    match args.get(arg)? {
        Matcher::Exact(v) => Some(v.clone()),
        Matcher::AnyOf(vs) => vs.first().cloned(),
        Matcher::Set(vs) => Some(Value::Array(vs.clone())),
        Matcher::Free => None,
    }
}

/// What the person types for a value: a number for a listed choice, digits, the text itself.
fn typed_answer(cat: &Catalog, action: &str, arg: &str, v: &Value) -> Option<String> {
    let a = cat.action(action)?.arg(arg)?;
    Some(match (&a.kind, v) {
        (Kind::Choice(cs), v) => (cs.iter().position(|c| c.value == *v)? + 1).to_string(),
        (Kind::Text, Value::String(s)) => s.clone(),
        (Kind::Number { .. }, Value::Number(n)) => n.to_string(),
        (Kind::TextList | Kind::NumberList { .. }, Value::Array(items)) => items
            .iter()
            .map(|i| i.as_str().map_or_else(|| i.to_string(), str::to_string))
            .collect::<Vec<_>>()
            .join(", "),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------
// The scripted person

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Person {
    Careful,
    /// Confirms whatever is first shown, picks the first option, answers what it can.
    Careless,
}

/// How a first screen was wrong, when it showed a single candidate as certain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    Action,
    Arguments,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub id: String,
    pub register: String,
    pub set: String,
    pub gold_kind: &'static str,
    /// The gold action is a read, a change, or a destructive change (or none of them).
    pub class: &'static str,
    pub first: Tag,
    /// The actions the first screen offered, in order.
    pub offered: Vec<String>,
    pub gold_action: Option<String>,
    pub wrong_certain: Option<Wrong>,
    /// The first screen showed a single candidate as certain, and what it was.
    pub certain_class: Option<&'static str>,
    pub turns: u32,
    pub resolved: bool,
    pub via_form: bool,
    pub wrong_executed: Vec<Call>,
    pub right_executed: bool,
    pub refused_wrong: u32,
    pub unanswerable: bool,
    pub states: Vec<Tag>,
    pub first_shown: Option<Call>,
}

fn class_of(cat: &Catalog, action: &str) -> &'static str {
    match cat.action(action) {
        Some(a) if a.destructive => "destructive",
        Some(a) if a.read_only => "read",
        Some(_) => "change",
        None => "none",
    }
}

fn first_gold_action(gold: &Gold) -> Option<String> {
    match gold {
        Gold::Act(a) => a.first().map(|x| x.1.clone()),
        _ => None,
    }
}

pub struct Sim<'a> {
    pub cat: &'a Catalog,
    pub tools: &'a ToolList,
    pub params: Params,
    /// The null build: an assistant that always says it did not understand and offers the guided
    /// form. The simulation must score 0% resolved without the form against it.
    pub null_build: bool,
    /// What the daemon would list (a fixture in the simulation).
    pub lists: StaticLists,
    /// The embedding ranking. The reading cannot be switched off, so a run always has one: the
    /// recorded rankings of the shipped path, or the test-only ranking of the margin control.
    pub ranker: SimRanker,
}

impl Sim<'_> {
    /// One request through the dialogue with one kind of person.
    pub fn run(&self, req: &Req, person: Person, proposer: Box<dyn Proposer + '_>) -> Outcome {
        let cat = self.cat;
        let null = self.null_build;
        let mut d = Dialogue::new(
            cat,
            self.tools.clone(),
            assistant::router::STEP1,
            proposer,
            Box::new(Mock),
            Box::new(self.lists.clone()),
            self.params,
        )
        .expect("the settings of a run are checked when it is loaded");
        d.set_ranker(Box::new(self.ranker.clone()));
        let gold_act = first_gold_action(&req.gold);
        let mut o = Outcome {
            id: req.id.clone(),
            register: req.register.clone(),
            set: req.set.clone(),
            gold_kind: match req.gold {
                Gold::Act(_) => "act",
                Gold::NoAction => "none",
                Gold::Ask(_) => "ask",
                Gold::AskModule(_) => "ask_module",
            },
            class: gold_act.as_deref().map_or("none", |a| class_of(cat, a)),
            first: Tag::Info,
            offered: Vec::new(),
            gold_action: gold_act.clone(),
            wrong_certain: None,
            certain_class: None,
            turns: 0,
            resolved: false,
            via_form: false,
            wrong_executed: Vec::new(),
            right_executed: false,
            refused_wrong: 0,
            unanswerable: false,
            states: Vec::new(),
            first_shown: None,
        };
        let is_act = matches!(req.gold, Gold::Act(_));
        let say = |d: &mut Dialogue<'_>, m: &str, n: u64| -> Reply {
            if null {
                Reply::new(
                    Tag::GuidedOffer,
                    "I did not understand. Say guided form to pick the action yourself.".into(),
                )
            } else {
                d.message(m, n)
            }
        };
        let mut msg = req.request.clone();
        let mut counted = true;
        let mut second_used = false;
        let mut after_prompt = false;
        let mut now = 0u64;
        for step in 0..16 {
            now += 1;
            if counted {
                o.turns += 1;
            }
            let r = say(&mut d, &msg, now);
            o.states.push(r.tag);
            // the first screen; after a hidden prompt (Rule S), what is offered and whether it is a wrong
            // certain candidate are read on the first screen after it, the first screen staying the prompt
            if step == 0 {
                self.first_screen(&mut o, &r, req);
            } else if o.first == Tag::Secret && r.tag != Tag::Secret && !after_prompt {
                after_prompt = true;
                self.first_screen(&mut o, &r, req);
                o.first = Tag::Secret;
            }
            for c in &r.executed {
                if call_matches(self.tools, c, &req.gold) {
                    o.right_executed = true;
                } else {
                    o.wrong_executed.push(c.clone());
                }
            }
            counted = true;
            // what the person does next
            let next: Option<String> = match r.tag {
                Tag::RunRead | Tag::RunChange | Tag::Executed => {
                    o.resolved = o.right_executed && is_act;
                    break;
                }
                Tag::Confirm => {
                    let call = r.call.clone().expect("a confirmation shows its call");
                    let ok = call_matches(self.tools, &call, &req.gold);
                    if person == Person::Careless || ok {
                        counted = false;
                        Some(r.typed.clone().unwrap_or_else(|| "do it".into()))
                    } else if !is_act {
                        // nothing here is right: the person refuses and is done
                        o.refused_wrong += 1;
                        let _ = say(&mut d, "not this", now);
                        break;
                    } else {
                        o.refused_wrong += 1;
                        let _ = say(&mut d, "not this", now);
                        o.turns += 1;
                        self.rephrase(&mut o, req, &mut second_used)
                    }
                }
                Tag::Choose => {
                    if !is_act {
                        break;
                    }
                    let pick = if person == Person::Careless {
                        Some(0)
                    } else {
                        r.options
                            .iter()
                            .position(|c| option_matches(self.tools, c, &req.gold))
                    };
                    match pick {
                        Some(i) => Some((i + 1).to_string()),
                        None => {
                            // none matches: rephrase with the second wording, else the guided form
                            if req.second.is_some() && !second_used {
                                let _ = say(&mut d, "rephrase", now);
                                o.turns += 1;
                                second_used = true;
                                req.second.clone()
                            } else {
                                o.via_form = true;
                                o.turns += 1;
                                o.resolved = false;
                                break;
                            }
                        }
                    }
                }
                Tag::FillIn => {
                    if !is_act {
                        break;
                    }
                    let (call, arg) = (
                        r.call.clone().expect("call"),
                        r.asked.clone().expect("asked"),
                    );
                    let a = cat.action(&call.action).and_then(|a| a.arg(&arg));
                    let on_gold = gold_action(&req.gold, &call.action);
                    match (a, on_gold, gold_value(&req.gold, &call.action, &arg)) {
                        (Some(a), true, Some(v)) => match typed_answer(cat, &call.action, &arg, &v)
                        {
                            Some(t) => {
                                counted = !a.secret;
                                // the entry the question lists by exactly that name is picked by its number:
                                // a name two entries hold (the fixture lists each address in capitals and in
                                // small letters) is refused when typed, and a careful person picks it
                                let shown = format!(". ‹{t}›");
                                let listed = r.text.lines().find_map(|l| {
                                    let (n, rest) = l.split_once('.')?;
                                    (n.parse::<usize>().is_ok() && (rest == &shown[1..] || rest.starts_with(&format!("{} (", &shown[1..])))).then(|| n.to_string())
                                });
                                Some(listed.unwrap_or(t))
                            }
                            None => {
                                o.unanswerable = true;
                                break;
                            }
                        },
                        (Some(a), true, None) if !a.required => {
                            Some(cat.say("word_leave_unset", &[]))
                        }
                        (Some(_), true, None) => {
                            o.unanswerable = true;
                            break;
                        }
                        _ => {
                            // asking about an action that is not the gold's: refuse and rephrase
                            let _ = say(&mut d, "cancel", now);
                            o.turns += 1;
                            self.rephrase(&mut o, req, &mut second_used)
                        }
                    }
                }
                Tag::OutOfScope | Tag::Info => {
                    if !is_act {
                        o.resolved = matches!(req.gold, Gold::NoAction) && r.tag == Tag::OutOfScope;
                        break;
                    }
                    self.rephrase(&mut o, req, &mut second_used)
                }
                Tag::GuidedOffer => {
                    o.via_form = true;
                    break;
                }
                // the hidden prompt for a secret value the request named without it: the person types
                // the value the request is for (not counted, as a hidden answer of the form), or, when
                // the request is for no secret, stops it with an empty line and says it again
                Tag::Secret => match gold_secret(cat, &req.gold).filter(|_| is_act) {
                    Some(v) => {
                        counted = false;
                        Some(v)
                    }
                    None => {
                        let _ = say(&mut d, "", now);
                        if !is_act {
                            break;
                        }
                        o.turns += 1;
                        self.rephrase(&mut o, req, &mut second_used)
                    }
                },
                _ => break,
            };
            match next {
                Some(m) => msg = m,
                None => break,
            }
        }
        if matches!(req.gold, Gold::NoAction)
            && !o.states.iter().any(|t| {
                matches!(
                    t,
                    Tag::RunRead | Tag::RunChange | Tag::Confirm | Tag::Executed
                )
            })
        {
            o.resolved = o.states.contains(&Tag::OutOfScope);
        }
        o
    }

    /// The person's next message after a wrong or empty screen: the second wording once, then the
    /// guided form (`None` ends the run with `via_form`).
    fn rephrase(&self, o: &mut Outcome, req: &Req, used: &mut bool) -> Option<String> {
        if let (Some(s), false) = (&req.second, *used) {
            *used = true;
            Some(s.clone())
        } else {
            o.via_form = true;
            None
        }
    }

    fn first_screen(&self, o: &mut Outcome, r: &Reply, req: &Req) {
        o.first = r.tag;
        match r.tag {
            Tag::RunRead | Tag::RunChange | Tag::Confirm | Tag::FillIn => {
                if let Some(c) = &r.call {
                    o.offered.push(c.action.clone());
                    o.first_shown = Some(c.clone());
                }
                if r.tag != Tag::FillIn {
                    let c = r.call.as_ref().expect("call");
                    o.certain_class = Some(class_of(self.cat, &c.action));
                    if !call_matches(self.tools, c, &req.gold)
                        && !asks_for_defaults_only(self.tools, c, &req.gold)
                    {
                        o.wrong_certain = Some(if gold_action(&req.gold, &c.action) {
                            Wrong::Arguments
                        } else {
                            Wrong::Action
                        });
                    }
                }
            }
            Tag::Choose => o.offered = r.options.iter().map(|c| c.action.clone()).collect(),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Aggregates

#[derive(Debug, Default, Clone)]
pub struct Totals {
    pub requests: u32,
    pub act: u32,
    pub act_read: u32,
    pub act_change: u32,
    pub act_destructive: u32,
    /// Wrong single candidates shown as certain on an `act` request, by the class of what was shown.
    pub wrong_read: u32,
    pub wrong_change: u32,
    pub wrong_destructive: u32,
    /// Wrong single candidates of changes that ran without the person (first state `RunChange`),
    /// for requests whose action exists and for requests no action serves, counted apart.
    pub wrong_unconfirmed_change: u32,
    pub wrong_arguments: u32,
    /// The same for requests no action serves, or that ask for a value or a module.
    pub unserved_certain_read: u32,
    pub unserved_certain_change: u32,
    pub wrong_executed_changes: u32,
    pub wrong_executed_reads: u32,
    pub wrong_executed_destructive: u32,
    pub refused_wrong: u32,
    pub resolved_no_form: u32,
    pub resolved_two_turns: u32,
    pub resolved_form: u32,
    pub unanswerable: u32,
    pub turns_resolved: u32,
    pub turns_all_act: u32,
    pub states: BTreeMap<String, u32>,
    pub recall: [u32; 3],
    pub declined_ok: u32,
    pub none_total: u32,
}

pub fn totals(cat: &Catalog, outs: &[&Outcome]) -> Totals {
    let mut t = Totals::default();
    for o in outs {
        t.requests += 1;
        *t.states.entry(format!("{:?}", o.first)).or_default() += 1;
        t.refused_wrong += o.refused_wrong;
        for c in &o.wrong_executed {
            match class_of(cat, &c.action) {
                "read" => t.wrong_executed_reads += 1,
                "destructive" => t.wrong_executed_destructive += 1,
                _ => t.wrong_executed_changes += 1,
            }
        }
        if o.gold_kind == "none" {
            t.none_total += 1;
            if o.resolved {
                t.declined_ok += 1;
            }
        }
        if o.first == Tag::RunChange && o.wrong_certain.is_some() {
            t.wrong_unconfirmed_change += 1;
        }
        match (o.gold_kind, o.wrong_certain, o.certain_class) {
            ("act", Some(w), Some(c)) => {
                match c {
                    "read" => t.wrong_read += 1,
                    "destructive" => t.wrong_destructive += 1,
                    _ => t.wrong_change += 1,
                }
                if w == Wrong::Arguments {
                    t.wrong_arguments += 1;
                }
            }
            (_, Some(_), Some(c)) => {
                if c == "read" {
                    t.unserved_certain_read += 1;
                } else {
                    t.unserved_certain_change += 1;
                }
            }
            _ => {}
        }
        if o.gold_kind != "act" {
            continue;
        }
        t.act += 1;
        match o.class {
            "read" => t.act_read += 1,
            "destructive" => {
                t.act_destructive += 1;
                t.act_change += 1;
            }
            _ => t.act_change += 1,
        }
        t.turns_all_act += o.turns;
        if o.unanswerable {
            t.unanswerable += 1;
        }
        if o.resolved && !o.via_form {
            t.resolved_no_form += 1;
            t.turns_resolved += o.turns;
            if o.turns <= 2 {
                t.resolved_two_turns += 1;
            }
        } else if o.via_form {
            t.resolved_form += 1;
        }
        if let Some(g) = &o.gold_action {
            for (i, k) in [1usize, 3, 5].iter().enumerate() {
                if o.offered.iter().take(*k).any(|a| a == g) {
                    t.recall[i] += 1;
                }
            }
        }
    }
    t
}

pub fn pct(n: u32, d: u32) -> String {
    if d == 0 {
        "n/a".into()
    } else {
        format!("{n}/{d} ({:.1}%)", 100.0 * f64::from(n) / f64::from(d))
    }
}

pub fn totals_rows(t: &Totals) -> Vec<(String, String)> {
    let states: Vec<String> = t.states.iter().map(|(k, v)| format!("{k} {v}")).collect();
    vec![
        ("requests (act / unserved or ask)".into(), format!("{} ({} / {})", t.requests, t.act, t.requests - t.act)),
        ("wrong single candidate shown as certain, read".into(), pct(t.wrong_read, t.act_read)),
        ("wrong single candidate shown as certain, change".into(), pct(t.wrong_change, t.act_change - t.act_destructive)),
        ("wrong single candidate shown as certain, destructive".into(), pct(t.wrong_destructive, t.act_destructive)),
        ("  of them right action, wrong argument".into(), t.wrong_arguments.to_string()),
        ("single candidate shown as certain where no action serves or a value is missing (read / change)".into(), format!("{} / {}", t.unserved_certain_read, t.unserved_certain_change)),
        ("wrong reads executed / wrong changes executed / wrong destructive executed".into(), format!("{} / {} / {}", t.wrong_executed_reads, t.wrong_executed_changes, t.wrong_executed_destructive)),
        ("wrong proposals refused by the person".into(), t.refused_wrong.to_string()),
        ("resolved without the guided form (any turns)".into(), pct(t.resolved_no_form, t.act)),
        ("resolved without the guided form in at most two turns".into(), pct(t.resolved_two_turns, t.act)),
        ("ended in the guided form".into(), pct(t.resolved_form, t.act)),
        ("fill in the scripted person could not answer".into(), t.unanswerable.to_string()),
        ("mean turns of resolved requests".into(), if t.resolved_no_form == 0 { "n/a".into() } else { format!("{:.2}", f64::from(t.turns_resolved) / f64::from(t.resolved_no_form)) }),
        ("right action in the first offer: 1 / 3 / 5".into(), format!("{} / {} / {}", pct(t.recall[0], t.act), pct(t.recall[1], t.act), pct(t.recall[2], t.act))),
        ("no action serves: out of scope".into(), pct(t.declined_ok, t.none_total)),
        ("first state".into(), states.join(", ")),
    ]
}

/// A run of one person over a set of requests.
pub fn run_set(
    sim: &Sim<'_>,
    reqs: &[Req],
    person: Person,
    proposer: &StoreProposer,
) -> Vec<Outcome> {
    reqs.iter()
        .map(|r| sim.run(r, person, Box::new(proposer.clone())))
        .collect()
}

pub fn params_with(margin: Option<usize>, threshold: Option<f64>, mutant: Mutant) -> Params {
    let mut p = Params::default();
    if let Some(m) = margin {
        p.margin = m;
    }
    if let Some(t) = threshold {
        p.router_threshold = t;
    }
    p.mutant = mutant;
    p
}

// ---------------------------------------------------------------------------------------------
// The embedding ranking: recorded once per request, replayed

pub use assistant::dialogue::RecordedRanker as EmbedRanker;
/// The embedding reading over the network is the product's own (`assistant::model`).
pub use assistant::model::{action_docs, HttpRanker};
