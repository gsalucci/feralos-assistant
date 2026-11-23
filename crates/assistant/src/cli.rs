//! The command line driver of the guided form, for tests: answers from standard input or a script
//! file, one per line, and what the person would see on standard output. No terminal tricks.
//!
//! Script lines are answers, except: `@wait N` moves the clock `N` seconds, `@lists FILE` swaps the
//! system lists, `@@` at the start is a literal `@`. A hidden prompt's answer is never echoed.

use std::collections::BTreeMap;
use std::io::Read;

use serde_json::Value;

use crate::catalog::Catalog;
use crate::form::{Form, Prompt, Screen};
use crate::lists::{ListEntry, StaticLists};
use crate::render::RenderOptions;
use crate::rules;
use crate::similar;

const USAGE: &str = "usage: assistant form [--lists FILE] [--script FILE]\n       assistant check\n       assistant similar-pairs\n\nform: answers come from standard input or --script, one per line; `@wait N` moves the clock N seconds,\n`@lists FILE` swaps the system lists; FILE is a JSON object of lists: {\"list_users.users\": [{\"name\": \"bob\", \"value\": 1001}]}";

fn load_lists(path: &str) -> Result<StaticLists, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: BTreeMap<String, Vec<Value>> =
        serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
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
        Some("form") => match form(&cat, &args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("{e}");
                2
            }
        },
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}
