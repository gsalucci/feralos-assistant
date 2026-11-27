//! The command line driver of the guided form, for tests: answers from standard input or a script
//! file, one per line, and what the person would see on standard output. No terminal tricks.
//!
//! Script lines are answers, except: `@wait N` moves the clock `N` seconds, `@lists FILE` swaps the
//! system lists, `@@` at the start is a literal `@`. A hidden prompt's answer is never echoed.

use std::collections::BTreeMap;
use std::io::Read;

use serde_json::Value;

use crate::catalog::Catalog;
use crate::dialogue::{Dialogue, Params, Proposal, Proposer, Ursine};
use crate::form::{Form, Prompt, Screen};
use crate::lists::{ListEntry, StaticLists};
use crate::render::RenderOptions;
use crate::rules;
use crate::similar;

const USAGE: &str = "usage: assistant chat [--socket PATH] [--model-endpoint URL] [--embedding-endpoint URL] [--model NAME]\n       assistant ask [--proposals FILE] [--lists FILE] [--script FILE] [--threshold N] [--margin N]\n       assistant form [--lists FILE] [--script FILE]\n       assistant check\n       assistant similar-pairs\n\nform: answers come from standard input or --script, one per line; `@wait N` moves the clock N seconds,\n`@lists FILE` swaps the system lists; FILE is a JSON object of lists: {\"list_users.users\": [{\"name\": \"bob\", \"value\": 1001}]}";

fn load_lists(path: &str) -> Result<StaticLists, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: BTreeMap<String, Vec<Value>> =
        crate::catalog::read_data(&text).map_err(|e| format!("{path}: {e}"))?;
    let mut m = BTreeMap::new();
    for (k, items) in v {
        let mut es = Vec::new();
        for it in items {
            let name = it
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{path}: {k}: an entry without a name"))?;
            let value = it
                .get("value")
                .cloned()
                .ok_or_else(|| format!("{path}: {k}: an entry without a value"))?;
            es.push(ListEntry {
                name: name.to_string(),
                value,
            });
        }
        m.insert(k, es);
    }
    Ok(StaticLists(m))
}

fn show(screen: &Screen) {
    println!("{}\n", screen.text);
}

fn form(cat: &Catalog, args: &[String]) -> Result<i32, String> {
    let (mut lists_path, mut script_path) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--lists" => lists_path = Some(it.next().ok_or("--lists needs a file")?.clone()),
            "--script" => script_path = Some(it.next().ok_or("--script needs a file")?.clone()),
            other => return Err(format!("unknown option {other}")),
        }
    }
    let lists = match &lists_path {
        Some(p) => load_lists(p)?,
        None => StaticLists::default(),
    };
    let script = match script_path {
        Some(p) => std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?,
        None => {
            let mut s = String::new();
            std::io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| e.to_string())?;
            s
        }
    };
    let mut form = Form::new(cat, Box::new(lists), RenderOptions::default());
    let mut screen = form.start();
    show(&screen);
    let mut now = 0u64;
    for raw in script.lines() {
        let line = raw.trim_end_matches('\r');
        if let Some(n) = line.strip_prefix("@wait ") {
            now += n
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("@wait needs a number of seconds: {line}"))?;
            continue;
        }
        if let Some(p) = line.strip_prefix("@lists ") {
            form.set_lists(Box::new(load_lists(p.trim())?));
            continue;
        }
        let answer = line
            .strip_prefix('@')
            .filter(|r| r.starts_with('@'))
            .unwrap_or(line);
        let hidden = matches!(screen.prompt, Prompt::Field { hidden: true, .. });
        println!("> {}", if hidden { "[hidden]" } else { answer });
        now += 1;
        screen = form.answer(answer, now);
        show(&screen);
    }
    Ok(0)
}

pub fn run(args: Vec<String>) -> i32 {
    // The service and its commands (crate `assistant-service`) need no templates. Each
    // conversation of the service is a dialogue of its own, talking to the model servers the
    // service started; with `--no-model-servers` the service keeps its stand-in.
    let engines = crate::engine::DialogueEngine::factory;
    if let Some(code) = assistant_service::launch::run_command(&args, &engines) {
        return code;
    }
    // no command, only options of the service: the conversation in this terminal
    if args.first().is_none_or(|a| a.starts_with("--")) {
        return assistant_service::terminal::run(&args);
    }
    let cat = match Catalog::builtin() {
        Ok(c) => c,
        Err(problems) => {
            eprintln!("the templates do not load:\n{}", problems.join("\n"));
            return 1;
        }
    };
    match args.first().map(String::as_str) {
        Some("check") => {
            let found = rules::check_all(&cat);
            for f in &found {
                println!("{f}");
            }
            println!("{} actions, {} problems", cat.actions().len(), found.len());
            i32::from(!found.is_empty())
        }
        Some("similar-pairs") => {
            print!("{}", similar::similar_pairs_file(&cat));
            0
        }
        Some("ask") => match ask(&cat, &args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("{e}");
                2
            }
        },
        Some("chat") => match crate::chat::chat(&cat, &args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("{e}");
                2
            }
        },
        Some("form") => match form(&cat, &args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("{e}");
                2
            }
        },
        _ => {
            eprintln!("{USAGE}\n       {}", assistant_service::launch::USAGE);
            2
        }
    }
}

/// The model's answers from a file, one JSON object per line: `{"module": ..., "request": ...,
/// "answer": {...}}` (the answer is an object, or a string holding one). A pair that is not in
/// the file is an answer that proposes nothing.
struct FileProposer<'a> {
    cat: &'a Catalog,
    answers: BTreeMap<(String, String), Value>,
}

impl Proposer for FileProposer<'_> {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        match self.answers.get(&(module.to_string(), request.to_string())) {
            Some(Value::String(s)) => serde_json::from_str(s).map_or(Proposal::Nothing, |v| {
                Proposal::from_value(self.cat, module, &v)
            }),
            Some(v) => Proposal::from_value(self.cat, module, v),
            None => Proposal::Nothing,
        }
    }
}

fn load_proposals(path: &str) -> Result<BTreeMap<(String, String), Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut out = BTreeMap::new();
    for (n, l) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let v: Value = crate::catalog::read_data(l).map_err(|e| format!("{path}:{}: {e}", n + 1))?;
        let get = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let (Some(m), Some(r)) = (get("module"), get("request")) else {
            return Err(format!("{path}:{}: needs module and request", n + 1));
        };
        out.insert((m, r), v.get("answer").cloned().unwrap_or(Value::Null));
    }
    Ok(out)
}

/// What stands at ursine's socket in the driver: it records the call and sends nothing.
struct Recorder;

impl Ursine for Recorder {
    fn execute(&mut self, _call: &crate::catalog::Call) -> Result<String, String> {
        Ok("recorded, not sent".to_string())
    }
}

/// `assistant ask`: the dialogue of the contract, with the model's answers read from a file. The
/// script lines are messages, except `@wait N`, `@lists FILE`, `@multi a\nb` (one message of
/// several lines) and `@@` (a literal `@`). After each reply the driver prints `@state <state>`
/// and one `@call <json>` per call that reached ursine.
fn ask(cat: &Catalog, args: &[String]) -> Result<i32, String> {
    let mut params = Params::default();
    let (mut proposals, mut lists_path, mut script_path) = (None, None, None);
    let mut rankings: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |what: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{what} needs a value"))
        };
        match a.as_str() {
            "--proposals" => proposals = Some(val("--proposals")?),
            "--lists" => lists_path = Some(val("--lists")?),
            "--script" => script_path = Some(val("--script")?),
            "--unconfirmed" => params.unconfirmed_all = val("--unconfirmed")? == "all",
            "--rankings" => rankings = Some(val("--rankings")?),
            "--confirm" => {
                params.confirm = match val("--confirm")?.as_str() {
                    "every" => crate::dialogue::ConfirmPolicy::EveryChange,
                    "destructive" => crate::dialogue::ConfirmPolicy::DestructiveOnly,
                    o => return Err(format!("--confirm: every or destructive, not {o}")),
                }
            }
            "--threshold" => {
                params.router_threshold = val("--threshold")?
                    .parse()
                    .map_err(|_| "--threshold: a number")?
            }
            "--margin" => {
                params.margin = val("--margin")?
                    .parse()
                    .map_err(|_| "--margin: a whole number")?
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    let answers = match &proposals {
        Some(p) => load_proposals(p)?,
        None => BTreeMap::new(),
    };
    let lists = match &lists_path {
        Some(p) => load_lists(p)?,
        None => StaticLists::default(),
    };
    let script = match script_path {
        Some(p) => std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?,
        None => {
            let mut s = String::new();
            std::io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| e.to_string())?;
            s
        }
    };
    let vocab = crate::secret::Vocabulary::of_catalog(cat);
    let tools = crate::catalog::builtin_tools();
    let descs = crate::router::descriptions(crate::router::STEP1, &tools);
    let keyed = lists.clone();
    let shown = |r: &str| -> String {
        if r.contains(crate::secret::HIDDEN) {
            return r.to_string();
        }
        crate::dialogue::redact(cat, &vocab, &tools, &descs, &params, &keyed, r).redacted.join(" / ")
    };
    let answers: BTreeMap<(String, String), Value> = answers.into_iter().map(|((m, r), v)| ((m, shown(&r)), v)).collect();
    let mut d = Dialogue::new(
        cat,
        crate::catalog::builtin_tools(),
        crate::router::STEP1,
        Box::new(FileProposer { cat, answers }),
        Box::new(Recorder),
        Box::new(lists),
        params,
    )?;
    // the embedding reading cannot be switched off: no ranking file, no start
    let Some(p) = rankings else {
        return Err(
            "--rankings FILE is required: the embedding reading cannot be switched off".into(),
        );
    };
    let ranker = crate::dialogue::RecordedRanker::open(std::path::Path::new(&p))?;
    // the files hold the request as the person types it; the stand-ins answer what the model and the
    // embedding model receive of it, the request as the dialogue redacts it with the lists given (every
    // line is redacted since the tenth critic round). A request that holds the marker is that text.
    let recorded: Vec<(String, Vec<String>)> = std::mem::take(&mut *ranker.0.borrow_mut()).into_iter().collect();
    for (r, ranking) in recorded {
        let key = shown(&r);
        ranker.0.borrow_mut().insert(key, ranking);
    }
    d.set_ranker(Box::new(ranker));
    let mut now = 0u64;
    let mut hidden = false;
    for raw in script.lines() {
        let line = raw.trim_end_matches('\r');
        if let Some(n) = line.strip_prefix("@wait ") {
            now += n
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("@wait needs seconds: {line}"))?;
            continue;
        }
        if let Some(p) = line.strip_prefix("@lists ") {
            d.set_lists(Box::new(load_lists(p.trim())?));
            continue;
        }
        let message = if let Some(m) = line.strip_prefix("@multi ") {
            m.replace("\\n", "\n")
        } else {
            line.strip_prefix('@')
                .filter(|r| r.starts_with('@'))
                .unwrap_or(line)
                .to_string()
        };
        let shown = if hidden {
            "[hidden]".to_string()
        } else {
            d.shown_request(&message)
        };
        println!("> {shown}");
        now += 1;
        let r = d.message(&message, now);
        println!("{}", r.text);
        println!("@state {:?}", r.tag);
        for c in &r.executed {
            println!("@call {}", cat.masked_json(c));
        }
        println!();
        hidden = asks_secret(cat, &r);
    }
    Ok(0)
}

/// The reply asks for a secret value: the next line is the answer to a hidden prompt, or the value
/// of a secret object the message named without it (`set the password of bob to`).
pub(crate) fn asks_secret(cat: &Catalog, r: &crate::dialogue::Reply) -> bool {
    r.secret_next
        || (r.tag == crate::dialogue::Tag::FillIn
            && r.call
                .as_ref()
                .zip(r.asked.as_ref())
                .and_then(|(c, a)| cat.action(&c.action)?.arg(a))
                .is_some_and(|a| a.secret))
}
