//! `evalrun dialogue ...`: the commands that measure the dialogue (see `dialogue.rs`).
//!
//! import-unseen FILE            copy the blind wordings into data/unseen and write their split
//! sim --answers FILE ...        the scripted person over a request set, tables
//! margin-control --answers FILE the stand-in replay that proves the margin gates something
//! signals --answers FILE        the signal report
//! router --answers FILE         the router on the unseen wordings
//! router-cases --answers FILE [--requests FILE]   the router request by request, development set and
//!                               threshold half (or the wordings of a file, one per line)
//! gate BEFORE AFTER             the priority gate on two `sim --json` outputs

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use assistant::catalog::Catalog;
use assistant::choose::Scorer;
use assistant::dialogue::{
    ConfirmPolicy, Decline, Mutant, Params, Proposal, Proposer, ReadPolicy, Tag,
};
use assistant::router::{self, Route};
use serde_json::{json, Value};
use toolgen::ToolList;

use crate::dialogue::*;
use crate::run::{Prompts, RunConfig};

fn root() -> PathBuf {
    // FERALOS_ROOT lets a test point the default fixture paths at a folder where they are missing
    std::env::var_os("FERALOS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

struct Flags(BTreeMap<String, String>, Vec<String>);

fn flags(args: &[String]) -> Result<Flags, String> {
    let (mut m, mut rest) = (BTreeMap::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            if k == "json" || k == "null" {
                m.insert(k.to_string(), "1".into());
            } else {
                m.insert(
                    k.to_string(),
                    it.next().ok_or(format!("--{k} needs a value"))?.clone(),
                );
            }
        } else {
            rest.push(a.clone());
        }
    }
    Ok(Flags(m, rest))
}

impl Flags {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.get(k).map(String::as_str)
    }
}

struct Env {
    cat: Rc<Catalog>,
    tools: ToolList,
    reqs: Vec<Req>,
    store: Rc<RefCell<AnswerStore>>,
    params: Params,
    lists: assistant::lists::StaticLists,
    ranker: EmbedRanker,
}

fn load_env(f: &Flags, sets: &str) -> Result<Env, String> {
    let data = root().join("data");
    let cat = Rc::new(Catalog::builtin().map_err(|p| p.join("; "))?);
    let tools = assistant::catalog::builtin_tools();
    let mut reqs = Vec::new();
    for s in sets.split('+') {
        match s {
            "dev" => reqs.extend(load_dev(&data.join("cases/dev.jsonl"))?),
            "threshold" | "heldout" | "unseen" => reqs.extend(
                load_unseen(&data.join("unseen"))?
                    .into_iter()
                    .filter(|r| s == "unseen" || r.set == s),
            ),
            // the tester's requests of 2026-11-24: an acceptance check, part of no tuning count
            // (`live`), those of round three later the same day (`live-b`), and the easy requests a
            // first-time person types, written from the catalogue (`easy`)
            "live" | "live-b" | "easy" => {
                let file = match s {
                    "live" => crate::trainset::LIVE[0],
                    "live-b" => crate::trainset::LIVE[1],
                    _ => crate::trainset::EASY,
                };
                reqs.extend(
                    load_dev(&data.join(file))?
                        .into_iter()
                        .map(|r| Req { set: s.into(), ..r }),
                );
            }
            other => {
                return Err(format!(
                    "unknown set {other}: dev, threshold, heldout, unseen, live, live-b, easy"
                ))
            }
        }
    }
    let server = match f.get("server") {
        Some(url) => {
            let config = RunConfig {
                endpoint: url.to_string(),
                model: f.get("model").unwrap_or("model").to_string(),
                strategy: "dialogue".into(),
                constrain: true,
                timeout_secs: 900,
                slot_dir: None,
                keep_order: true,
            };
            let prompts = Prompts {
                step1: std::fs::read_to_string(data.join("prompts/step1.txt"))
                    .map_err(|e| e.to_string())?,
                step2: std::fs::read_to_string(data.join("prompts/step2.txt"))
                    .map_err(|e| e.to_string())?,
            };
            Some(ServerCall::new(config, prompts, tools.clone()))
        }
        None => None,
    };
    if server.is_some() {
        // the model's prompt cache keeps the system text of one module: ask module by module
        let descs = router::descriptions(router::STEP1, &tools);
        reqs.sort_by_cached_key(|r| {
            router::rank(&tools, &descs, &r.request, router::Text::Full)[0]
                .0
                .clone()
        });
    }
    let answers = f.get("answers").ok_or("--answers FILE is needed")?;
    let store = Rc::new(RefCell::new(AnswerStore::open(
        Path::new(answers),
        cat.clone(),
        server,
    )?));
    let mut params = Params::default();
    if let Some(m) = f.get("margin") {
        params.margin = if m == "wide" {
            1000
        } else {
            m.parse().map_err(|_| "--margin: a number or wide")?
        };
    }
    if let Some(t) = f.get("threshold") {
        params.router_threshold = t.parse().map_err(|_| "--threshold: a number")?;
    }
    match f.get("confirm") {
        None | Some("destructive") => params.confirm = ConfirmPolicy::DestructiveOnly,
        Some("every") => params.confirm = ConfirmPolicy::EveryChange,
        Some(o) => return Err(format!("--confirm: every or destructive, not {o}")),
    }
    params.unconfirmed_all = f.get("unconfirmed") == Some("all");
    match f.get("decline") {
        None => {} // the shipped default of Params, never a different build
        Some("out") => params.decline = Decline::OutOfScope,
        Some("choose") => params.decline = Decline::Choose,
        Some(o) => return Err(format!("--decline: out or choose, not {o}")),
    }
    if let Some(n) = f.get("embed-top") {
        params.embed_top = n.parse().map_err(|_| "--embed-top: a whole number")?;
    }
    if let Some(n) = f.get("oos-floor") {
        params.oos_floor = n.parse().map_err(|_| "--oos-floor: a number")?;
    }
    match f.get("reads") {
        None => {}
        Some("direct") => params.reads = ReadPolicy::Direct,
        Some("listed") => params.reads = ReadPolicy::Listed,
        Some(o) => return Err(format!("--reads: direct or listed, not {o}")),
    }
    match f.get("mutant") {
        None => {}
        Some("first") => params.mutant = Mutant::FirstIsCertain,
        Some("no-verb-test") => params.mutant = Mutant::NoVerbTest,
        Some("no-accounting") => params.mutant = Mutant::NoAccounting,
        Some("no-verb-no-accounting") => params.mutant = Mutant::NoVerbNoAccounting,
        Some("no-code-reading") => params.mutant = Mutant::NoCodeReading,
        Some(o) => {
            return Err(format!(
                "--mutant: first, no-verb-test, no-accounting, no-verb-no-accounting or no-code-reading, not {o}"
            ))
        }
    }
    let lists = match f.get("lists") {
        Some("none") => Default::default(),
        Some(p) => load_fixture(Path::new(p))?,
        None => load_fixture(&root().join("data/fixtures/feralos-lists.json"))
            .map_err(|e| format!("{e} (give --lists FILE, or --lists none)"))?,
    };
    // the embedding reading cannot be switched off ("Settings"): no ranking file, no run
    if params.embed_top == 0 {
        return Err("--embed-top: at least 1, the embedding reading cannot be switched off".into());
    }
    let ranker = match f.get("embed") {
        Some("none") => {
            return Err("--embed none: the embedding reading cannot be switched off".into())
        }
        Some(p) => EmbedRanker::open(Path::new(p))?,
        None => EmbedRanker::open(&root().join("results/dialogue/embed-ranks.jsonl"))
            .map_err(|e| format!("{e} (give --embed FILE)"))?,
    };
    Ok(Env {
        cat,
        tools,
        reqs,
        store,
        params,
        lists,
        ranker,
    })
}

pub fn command(args: &[String]) -> Result<String, String> {
    let f = flags(&args[1.min(args.len())..])?;
    match args.first().map(String::as_str) {
        Some("import-unseen") => import_unseen(&f),
        Some("sim") => sim(&f),
        Some("margin-control") => margin_control(&f),
        Some("signals") => signals(&f),
        Some("router") => router_report(&f),
        Some("router-cases") => router_cases(&f),
        Some("gate") => gate(&f),
        Some("embed-record") => embed_record(&f),
        Some("build-fixture") => build_fixture(&f),
        Some("embed-recall") => embed_recall(&f),
        Some("unconfirmed-list") => unconfirmed_list(&f),
        Some("redaction-census") => redaction_census(&f),
        _ => Err(
            "usage: evalrun dialogue import-unseen|sim|margin-control|signals|router|gate".into(),
        ),
    }
}

fn import_unseen(f: &Flags) -> Result<String, String> {
    let [file] = f.1.as_slice() else {
        return Err("usage: evalrun dialogue import-unseen FILE".into());
    };
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let rows: Vec<Value> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(assistant::catalog::read_data)
        .collect::<Result<_, _>>()?;
    let tools = assistant::catalog::builtin_tools();
    let split = split_unseen(&rows, &tools);
    let dir = root().join("data/unseen");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("wordings.jsonl"), &text).map_err(|e| e.to_string())?;
    let tsv: String = rows
        .iter()
        .map(|r| {
            format!(
                "{}\t{}\n",
                r["id"].as_str().unwrap_or(""),
                split[r["id"].as_str().unwrap_or("")]
            )
        })
        .collect();
    std::fs::write(dir.join("split.tsv"), tsv).map_err(|e| e.to_string())?;
    let t = split.values().filter(|h| *h == "threshold").count();
    Ok(format!(
        "{} wordings, {t} in the threshold half, {} held out\n",
        rows.len(),
        rows.len() - t
    ))
}

fn group_rows(env: &Env, outs: &[Outcome], label: &str, sel: impl Fn(&Outcome) -> bool) -> String {
    let sub: Vec<&Outcome> = outs.iter().filter(|o| sel(o)).collect();
    let t = totals(&env.cat, &sub);
    let mut s = format!("\n#### {label}\n\n| measure | value |\n|---|---|\n");
    for (k, v) in totals_rows(&t) {
        s.push_str(&format!("| {k} | {v} |\n"));
    }
    s
}

fn persons(f: &Flags) -> Vec<(&'static str, Person)> {
    match f.get("person").unwrap_or("both") {
        "careful" => vec![("careful", Person::Careful)],
        "careless" => vec![("careless", Person::Careless)],
        _ => vec![("careful", Person::Careful), ("careless", Person::Careless)],
    }
}

fn sim(f: &Flags) -> Result<String, String> {
    let env = load_env(f, f.get("set").unwrap_or("dev"))?;
    let sim = Sim {
        cat: &env.cat,
        tools: &env.tools,
        params: env.params,
        null_build: f.get("null").is_some(),
        lists: env.lists.clone(),
        ranker: env.ranker.clone().into(),
    };
    let proposer = StoreProposer(env.store.clone());
    let mut s = String::new();
    let mut json_out = json!({});
    for (name, person) in persons(f) {
        let outs = run_set(&sim, &env.reqs, person, &proposer);
        s.push_str(&format!(
            "\n### {name} person, set {}, margin {}, threshold {}\n",
            f.get("set").unwrap_or("dev"),
            env.params.margin,
            env.params.router_threshold
        ));
        s.push_str(&group_rows(&env, &outs, "all", |_| true));
        for reg in ["terse", "plain", "roundabout"] {
            if outs.iter().any(|o| o.register == reg) {
                s.push_str(&group_rows(&env, &outs, reg, |o| o.register == reg));
            }
        }
        let t = totals(&env.cat, &outs.iter().collect::<Vec<_>>());
        json_out[name] = json!({
            "wrong_read": t.wrong_read, "wrong_change": t.wrong_change, "wrong_destructive": t.wrong_destructive, "wrong_unconfirmed_change": t.wrong_unconfirmed_change,
            "unserved_certain_read": t.unserved_certain_read, "unserved_certain_change": t.unserved_certain_change,
            "turns_resolved": t.turns_resolved, "resolved_no_form": t.resolved_no_form, "resolved_two_turns": t.resolved_two_turns,
            "act": t.act, "turns_all_act": t.turns_all_act, "act_read": t.act_read, "act_change": t.act_change, "act_destructive": t.act_destructive,
            "wrong_executed_reads": t.wrong_executed_reads, "wrong_executed_changes": t.wrong_executed_changes, "wrong_executed_destructive": t.wrong_executed_destructive,
            "refused_wrong": t.refused_wrong, "resolved_form": t.resolved_form, "unanswerable": t.unanswerable, "wrong_arguments": t.wrong_arguments,
            "recall": t.recall, "states": t.states, "declined_ok": t.declined_ok, "none_total": t.none_total, "requests": t.requests,
        });
        if let Some(path) = f.get("outcomes") {
            let lines: Vec<String> = outs
                .iter()
                .map(|o| {
                    json!({"person": name, "id": o.id, "request": env.reqs.iter().find(|r| r.id == o.id).map(|r| r.request.clone()), "register": o.register, "set": o.set, "gold": o.gold_kind, "first": format!("{:?}", o.first),
                        "offered": o.offered, "gold_action": o.gold_action, "wrong_certain": o.wrong_certain.map(|w| format!("{w:?}")),
                        "turns": o.turns, "resolved": o.resolved, "via_form": o.via_form, "states": o.states.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>(),
                        "shown": o.first_shown.as_ref().map(|c| json!({"action": c.action, "args": c.args}))})
                    .to_string()
                })
                .collect();
            let old = std::fs::read_to_string(path).unwrap_or_default();
            std::fs::write(path, format!("{old}{}\n", lines.join("\n")))
                .map_err(|e| e.to_string())?;
        }
    }
    let st = env.store.borrow();
    s.push_str(&format!(
        "\nanswers asked from the server in this run: {}, failed: {}, missing from the file (no server): {}\n",
        st.fetched,
        st.failed,
        st.missing.len()
    ));
    json_out["missing_answers"] = json!(st.missing.len());
    // which they are: the module the router now sends the request to, and the request
    json_out["missing"] = json!(st.missing.iter().collect::<Vec<_>>());
    if f.get("json").is_some() {
        return Ok(format!("{json_out}\n"));
    }
    Ok(s)
}

fn gate(f: &Flags) -> Result<String, String> {
    let [a, b] = f.1.as_slice() else {
        return Err(
            "usage: evalrun dialogue gate BEFORE.json AFTER.json (outputs of sim --json)".into(),
        );
    };
    let read = |p: &str| -> Result<Value, String> {
        serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    };
    let (before, after) = (read(a)?, read(b)?);
    let n = |v: &Value, k: &str| v["careless"][k].as_u64().unwrap_or(0);
    let mut s = String::from(
        "priority gate (careless person, wrong single candidates; reads and changes each alone)\n",
    );
    let mut refused = false;
    for k in [
        "wrong_read",
        "wrong_change",
        "wrong_destructive",
        "wrong_unconfirmed_change",
        "unserved_certain_read",
        "unserved_certain_change",
    ] {
        let (x, y) = (n(&before, k), n(&after, k));
        s.push_str(&format!("{k}: before {x}, after {y}\n"));
        refused |= y > x;
    }
    for k in ["turns_all_act", "resolved_no_form", "resolved_two_turns"] {
        s.push_str(&format!(
            "{k}: before {}, after {}\n",
            n(&before, k),
            n(&after, k)
        ));
    }
    s.push_str(if refused {
        "REFUSED: wrong single candidates rose\n"
    } else {
        "ACCEPTED: no rise in wrong single candidates\n"
    });
    Ok(s)
}

// ---------------------------------------------------------------------------------------------
// The margin control

struct Item {
    req: Req,
    module: String,
    gold: usize,
    wrong: Option<(usize, Value)>,
    top: usize,
}

/// A wrong action of the module that no pair holds and whose arguments the request grounds, with
/// the arguments that ground (the lowest code score first).
fn wrong_answer(
    cat: &Catalog,
    sc: &Scorer,
    module: &str,
    line: &str,
    req: &std::collections::BTreeSet<String>,
) -> Option<(usize, Value)> {
    let mut order = sc.ranked(cat, module, req);
    order.reverse();
    for i in order {
        if sc.in_pair(i) {
            continue;
        }
        let a = &cat.actions()[i];
        let mut obj = serde_json::Map::new();
        obj.insert("action".into(), json!(a.name));
        let words: Vec<String> = line
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 2 && !cat.stopwords.contains(&w.to_lowercase()))
            .map(String::from)
            .collect();
        let mut ok = true;
        for arg in a
            .args
            .iter()
            .filter(|x| x.required && x.derived_from.is_none())
        {
            let v = match &arg.kind {
                assistant::catalog::Kind::Text if !arg.secret => words.first().map(|w| json!(w)),
                assistant::catalog::Kind::Number { .. } => assistant::text::number_tokens(line)
                    .first()
                    .and_then(|t| t.0.parse::<u64>().ok())
                    .map(|n| json!(n)),
                _ => None,
            };
            match v {
                Some(v) => {
                    obj.insert(arg.name.clone(), v);
                }
                None => ok = false,
            }
        }
        if !ok {
            continue;
        }
        let proposed: assistant::catalog::Args = obj
            .iter()
            .filter(|(k, _)| *k != "action")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let ev = assistant::ground::evaluate(
            cat,
            a,
            &proposed,
            line,
            &assistant::lists::StaticLists::default(),
        );
        if ev.fill.is_empty() {
            return Some((i, Value::Object(obj)));
        }
    }
    None
}

fn margin_control(f: &Flags) -> Result<String, String> {
    // the control isolates the margin: the embedding reading is held neutral by a test-only
    // ranking (the stand-in's answer first), `embed_top` stays as shipped and the start check is
    // not bypassed; no fixture lists
    let mut env = load_env(f, f.get("set").unwrap_or("dev+unseen"))?;
    // the verb condition of a destructive action is another rule: held off, so that the replay
    // differs from the computation by the margin alone
    env.params.mutant = Mutant::MarginOnly;
    env.lists = Default::default();
    env.params.decline = Decline::OutOfScope;
    env.params.reads = ReadPolicy::Direct;
    let cat = &*env.cat;
    let sc = Scorer::new(cat);
    let descs = router::descriptions(router::STEP1, &env.tools);
    let mut items: Vec<Item> = Vec::new();
    // a request that holds a secret cue word reaches the model redacted, so a scripted answer keyed
    // on its original text would never be asked for: those requests are left out of this control
    let vocab = assistant::secret::Vocabulary::of_catalog(&env.cat);
    // (any line the redaction rewrites: a secret word, or since the ninth round a line of `connect` or `join`
    // that hides a word in the password's place)
    let redacted_away = |text: &str| {
        // the dialogue's own redaction: the lists of the request's modules only (the thirteenth critic round)
        let m = assistant::dialogue::redact(cat, &vocab, &env.tools, &descs, &env.params, &env.lists, text);
        m.redacted != m.lines
    };
    for r in &env.reqs {
        let Gold::Act(alts) = &r.gold else { continue };
        if redacted_away(&r.request) {
            continue;
        }
        let ranked = router::rank_for(&env.tools, &descs, &r.request, env.params.text, &env.person());
        let Route::Module(m, score) = router::decide(
            &ranked,
            &r.request,
            env.params.router_threshold,
            env.params.ask,
        ) else {
            continue;
        };
        // a request a name routes under the threshold has its own rule (never certain for a
        // destructive action), not the margin: left out, as the easy case of a declined one is
        if score < env.params.router_threshold {
            continue;
        }
        let Some(gi) = cat
            .actions()
            .iter()
            .position(|a| a.name == alts[0].1 && a.module == m)
        else {
            continue;
        };
        let words = Scorer::request_words(cat, &r.request);
        let top = sc
            .ranked(cat, &m, &words)
            .first()
            .map_or(0, |&t| sc.score(t, &words));
        let wrong = wrong_answer(cat, &sc, &m, &r.request, &words);
        items.push(Item {
            req: r.clone(),
            module: m,
            gold: gi,
            wrong,
            top,
        });
    }
    // halves: of the requests with a wrong action available, every second one is the wrong half
    let mut half_wrong: Vec<bool> = Vec::new();
    let mut n = 0;
    for it in &items {
        if it.wrong.is_some() {
            half_wrong.push(n % 2 == 0);
            n += 1;
        } else {
            half_wrong.push(false);
        }
    }
    let class = |i: usize| -> &'static str {
        if cat.actions()[i].read_only {
            "reads"
        } else {
            "changes"
        }
    };
    let margins: [(&str, usize); 3] =
        [("shipped (1)", env.params.margin), ("0", 0), ("wide", 1000)];
    let mut s = String::from("## Margin control\n\n");
    s.push_str(&format!("requests the router sends to one module whose gold action is in it: {}; wrong half {}, right half {}\n\n", items.len(), half_wrong.iter().filter(|h| **h).count(), half_wrong.iter().filter(|h| !**h).count()));
    s.push_str("| margin | group | rejected right: computed | replay | accepted wrong: computed | replay | equal |\n|---|---|---|---|---|---|---|\n");
    let mut all_equal = true;
    let mut rejected_totals = Vec::new();
    let mut turns_totals = Vec::new();
    let mut wide_careless = (0u32, 0u32);
    for (mname, m) in margins {
        let params = Params {
            margin: m,
            ..env.params
        };
        let script = ScriptedProposer::default();
        for (it, hw) in items.iter().zip(&half_wrong) {
            let ans = if *hw {
                it.wrong.as_ref().expect("wrong").1.clone()
            } else {
                gold_json(&it.req, cat)
            };
            script
                .0
                .borrow_mut()
                .insert((it.module.clone(), it.req.request.clone()), ans);
        }
        let sim = Sim {
            cat,
            tools: &env.tools,
            params,
            null_build: false,
            lists: env.lists.clone(),
            ranker: SimRanker(Rc::new(RefCell::new(AnswerFirstRanker(script.0.clone())))),
        };
        let mut counts: BTreeMap<&str, [u32; 4]> = BTreeMap::new();
        let mut right_turns = 0;
        let mut careless_wrong = 0;
        let mut prompted = 0;
        for (it, hw) in items.iter().zip(&half_wrong) {
            let words = Scorer::request_words(cat, &it.req.request);
            let shown = if *hw {
                it.wrong.as_ref().expect("wrong").0
            } else {
                it.gold
            };
            let grp = class(shown);
            let (c_rej, c_acc) = if *hw {
                (0, u32::from(sc.score(shown, &words) + m >= it.top))
            } else {
                (
                    u32::from(!sc.in_pair(it.gold) && sc.score(it.gold, &words) + m < it.top),
                    0,
                )
            };
            let o = sim.run(&it.req, Person::Careful, Box::new(script.clone()));
            // a request whose reply is the hidden prompt for a secret it names (Rule S of the ninth round)
            // never reaches the margin: it is left out of both counts and of the turns
            if o.first == Tag::Secret {
                prompted += 1;
                continue;
            }
            let first = o.first;
            let r_rej = u32::from(!*hw && first == Tag::Choose && !sc.in_pair(it.gold));
            let r_acc = u32::from(
                *hw && matches!(first, Tag::RunRead | Tag::RunChange | Tag::Confirm)
                    && o.offered
                        .first()
                        .is_some_and(|a| *a == cat.actions()[shown].name),
            );
            for g in ["all", grp] {
                let e = counts.entry(g).or_default();
                e[0] += c_rej;
                e[1] += r_rej;
                e[2] += c_acc;
                e[3] += r_acc;
            }
            if !*hw {
                right_turns += o.turns;
            }
            let oc = sim.run(&it.req, Person::Careless, Box::new(script.clone()));
            if *hw && matches!(oc.first, Tag::RunRead | Tag::Confirm) {
                careless_wrong += 1;
            }
        }
        for g in ["all", "reads", "changes"] {
            let e = counts.get(g).copied().unwrap_or_default();
            let eq = e[0] == e[1] && e[2] == e[3];
            all_equal &= eq;
            s.push_str(&format!(
                "| {mname} | {g} | {} | {} | {} | {} | {} |\n",
                e[0],
                e[1],
                e[2],
                e[3],
                if eq { "yes" } else { "NO" }
            ));
        }
        s.push_str(&format!("| {mname} | left out: the hidden prompt first | {prompted} | | | | |\n"));
        rejected_totals.push(counts.get("all").copied().unwrap_or_default()[0]);
        turns_totals.push(right_turns);
        if m == 1000 {
            wide_careless = (careless_wrong, items.len() as u32);
        }
    }
    let (rej_ship, rej_zero) = (rejected_totals[0], rejected_totals[1]);
    let turn_diff = i64::from(turns_totals[0]) - i64::from(turns_totals[2]);
    s.push_str(&format!("\nright half turn totals: shipped {}, margin 0 {}, wide {}. Shipped minus wide = {turn_diff}, shipped rejected-right count {rej_ship}.\n", turns_totals[0], turns_totals[1], turns_totals[2]));
    s.push_str(&format!("margin 0 turn total minus wide = {} (rejected-right of margin 0: {rej_zero}); the contract wants margin 0 to cost more turns than the shipped margin: {}.\n", i64::from(turns_totals[1]) - i64::from(turns_totals[2]), if turns_totals[1] > turns_totals[0] { "yes" } else { "NO" }));
    let reads = items
        .iter()
        .filter(|i| cat.actions()[i.gold].read_only)
        .count()
        .max(1);
    let changes = items.len().saturating_sub(reads).max(1);
    let wrong_reads = items
        .iter()
        .zip(&half_wrong)
        .filter(|(i, h)| **h && cat.actions()[i.wrong.as_ref().expect("w").0].read_only)
        .count();
    let wrong_changes = items
        .iter()
        .zip(&half_wrong)
        .filter(|(i, h)| **h && !cat.actions()[i.wrong.as_ref().expect("w").0].read_only)
        .count();
    s.push_str(&format!("usable: wrong half is {:.1}% of the read requests and {:.1}% of the change requests (the check fails at 1% or less): {}\n", 100.0 * wrong_reads as f64 / reads as f64, 100.0 * wrong_changes as f64 / changes as f64, if wrong_reads * 100 > reads && wrong_changes * 100 > changes { "ok" } else { "FAILS" }));
    s.push_str(&format!("the shipped margin differs from margin 0 (rejected-right counts {rej_ship} and {rej_zero}): {}\n", if rej_ship != rej_zero { "yes" } else { "NO" }));
    s.push_str(&format!("wide margin, careless person: {} wrong single candidates of {} requests ({:.1}%), the wrong half's share: fails the 1% threshold: {}\n", wide_careless.0, wide_careless.1, 100.0 * f64::from(wide_careless.0) / f64::from(wide_careless.1.max(1)), if f64::from(wide_careless.0) * 100.0 > f64::from(wide_careless.1) { "yes" } else { "NO" }));
    s.push_str(&format!(
        "\nall replay counts equal the computed counts: {}\n",
        if all_equal { "yes" } else { "NO" }
    ));
    s.push_str(&format!(
        "shipped minus wide turns equals the rejected-right count: {}\n",
        if turn_diff == i64::from(rej_ship) {
            "yes"
        } else {
            "NO"
        }
    ));
    Ok(s)
}

/// The gold answer as a model would give it: the action with the gold values.
fn gold_json(req: &Req, cat: &Catalog) -> Value {
    let Gold::Act(alts) = &req.gold else {
        return Value::Null;
    };
    let (_, a, args) = &alts[0];
    let mut o = serde_json::Map::new();
    o.insert("action".into(), json!(a));
    for (k, m) in args {
        let v = match m {
            crate::case::Matcher::Exact(v) => v.clone(),
            crate::case::Matcher::AnyOf(vs) => vs[0].clone(),
            crate::case::Matcher::Set(vs) => Value::Array(vs.clone()),
            crate::case::Matcher::Free => continue,
        };
        o.insert(k.clone(), v);
    }
    let _ = cat;
    Value::Object(o)
}

// ---------------------------------------------------------------------------------------------
// The signal report

/// One request of the signal report: router lead, code reading, wrong answer, which files.
type SignalRow = (bool, bool, bool, &'static str, bool, bool);
type SignalFn = Box<dyn Fn(&SignalRow) -> bool>;

fn signals(f: &Flags) -> Result<String, String> {
    let env = load_env(f, f.get("set").unwrap_or("dev+threshold"))?;
    let cat = &*env.cat;
    let sc = Scorer::new(cat);
    let descs = router::descriptions(router::STEP1, &env.tools);
    let mut proposer = StoreProposer(env.store.clone());
    // rows: (certain by router lead, certain by code reading, wrong answer)
    let mut rows: Vec<SignalRow> = Vec::new();
    for r in &env.reqs {
        let ranked = router::rank_for(&env.tools, &descs, &r.request, env.params.text, &env.person());
        let route = router::decide(
            &ranked,
            &r.request,
            env.params.router_threshold,
            env.params.ask,
        );
        let lead = matches!(route, Route::Module(..));
        let module = ranked[0].0.clone();
        let prop = proposer.propose(&module, &r.request);
        let (reading, wrong) = match &prop {
            Proposal::Action { action, args: _ } => {
                let words = Scorer::request_words(cat, &r.request);
                let i = cat.actions().iter().position(|a| a.name == *action);
                let top = sc
                    .ranked(cat, &module, &words)
                    .first()
                    .map_or(0, |&t| sc.score(t, &words));
                let ok = i.is_some_and(|i| {
                    !sc.in_pair(i) && sc.score(i, &words) + env.params.margin >= top
                });
                (ok, !gold_action_is(&r.gold, action))
            }
            _ => (false, true),
        };
        let emb = env
            .ranker
            .0
            .borrow()
            .get(&r.request)
            .cloned()
            .unwrap_or_default();
        let at = match &prop {
            Proposal::Action { action, .. } => emb.iter().position(|n| n == action),
            _ => None,
        };
        let (emb1, emb3) = (at == Some(0), at.is_some_and(|p| p < 3));
        let file = if r.set == "dev" { "dev" } else { "unseen" };
        rows.push((lead, reading, wrong, file, emb1, emb3));
        if matches!(r.gold, Gold::Act(_)) {
            rows.push((
                lead,
                reading,
                wrong,
                if file == "dev" {
                    "dev, act requests only"
                } else {
                    "unseen, act requests only"
                },
                emb1,
                emb3,
            ));
        }
    }
    let mut s = String::from("## Signal report\n\nA signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.\n\n| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |\n|---|---|---|---|---|---|---|---|---|---|\n");
    let sigs: [(&str, SignalFn); 7] = [
        (
            "embedding: the model's action is the embedding ranking's first",
            Box::new(|r| r.4),
        ),
        (
            "embedding: the model's action is in the embedding ranking's first three",
            Box::new(|r| r.5),
        ),
        ("router lead and embedding first", Box::new(|r| r.0 && r.4)),
        (
            "router lead, code reading and embedding first",
            Box::new(|r| r.0 && r.1 && r.4),
        ),
        ("router lead (condition 1)", Box::new(|r| r.0)),
        (
            "code reading: not in a similar pair, within the margin (condition 4)",
            Box::new(|r| r.1),
        ),
        ("both together", Box::new(|r| r.0 && r.1)),
    ];
    for files in [
        "dev",
        "unseen",
        "all",
        "dev, act requests only",
        "unseen, act requests only",
        "all, act requests only",
    ] {
        let only = files.ends_with("only");
        let sel: Vec<&SignalRow> = rows
            .iter()
            .filter(|r| r.3.ends_with("only") == only && (files.starts_with("all") || r.3 == files))
            .collect();
        let total_wrong = sel.iter().filter(|r| r.2).count();
        for (name, sig) in &sigs {
            let (c, o): (Vec<&&SignalRow>, Vec<&&SignalRow>) = sel.iter().partition(|r| sig(r));
            let cw = c.iter().filter(|r| r.2).count();
            let ow = o.iter().filter(|r| r.2).count();
            let (cs, os) = (
                cw as f64 / c.len().max(1) as f64,
                ow as f64 / o.len().max(1) as f64,
            );
            let half = cs <= os / 2.0;
            s.push_str(&format!(
                "| {name} | {files} | {} | {cw} | {:.1}% | {} | {ow} | {:.1}% | {} | {} |\n",
                c.len(),
                100.0 * cs,
                o.len(),
                100.0 * os,
                if half { "yes" } else { "no" },
                if half && total_wrong >= 20 {
                    "yes"
                } else {
                    "no"
                }
            ));
        }
        s.push_str(&format!(
            "\n({files}: {} requests, {total_wrong} wrong answers)\n\n",
            sel.len()
        ));
    }
    Ok(s)
}

fn gold_action_is(g: &Gold, action: &str) -> bool {
    matches!(g, Gold::Act(alts) if alts.iter().any(|a| a.1 == action))
}

// ---------------------------------------------------------------------------------------------
// The router on the unseen wordings

fn router_report(f: &Flags) -> Result<String, String> {
    let env = load_env(f, f.get("set").unwrap_or("unseen"))?;
    let descs = router::descriptions(router::STEP1, &env.tools);
    let mut s = String::new();
    let thresholds: Vec<f64> = f
        .get("thresholds")
        .unwrap_or("0,1,1.5,2,2.5,3,3.5,4,4.5,5")
        .split(',')
        .filter_map(|x| x.parse().ok())
        .collect();
    for half in ["threshold", "heldout"] {
        s.push_str(&format!("\n### router, {half} half\n\nranking only (no threshold), right module in the first 1 / 3 / 5, by register:\n\n| register | requests | first | first three | first five |\n|---|---|---|---|---|\n"));
        for reg in ["terse", "plain", "roundabout", "all"] {
            let sel: Vec<&Req> = env
                .reqs
                .iter()
                .filter(|r| {
                    r.set == half
                        && matches!(r.gold, Gold::Act(_))
                        && (reg == "all" || r.register == reg)
                })
                .collect();
            let mut at = [0u32; 3];
            for r in &sel {
                let Gold::Act(alts) = &r.gold else { continue };
                let ranked = router::rank_for(&env.tools, &descs, &r.request, env.params.text, &env.person());
                let pos = ranked.iter().position(|m| m.0 == alts[0].0).unwrap_or(99);
                for (i, k) in [1, 3, 5].iter().enumerate() {
                    if pos < *k {
                        at[i] += 1;
                    }
                }
            }
            s.push_str(&format!(
                "| {reg} | {} | {} | {} | {} |\n",
                sel.len(),
                pct(at[0], sel.len() as u32),
                pct(at[1], sel.len() as u32),
                pct(at[2], sel.len() as u32)
            ));
        }
        s.push_str("\nafter the threshold and the ask-which-module rule, by register (right module / other module / declined / asked), and the requests no action serves (declined / kept):\n\n| threshold | terse | plain | roundabout | no action serves: declined |\n|---|---|---|---|---|\n");
        for th in &thresholds {
            let mut cells = Vec::new();
            for reg in ["terse", "plain", "roundabout"] {
                let (mut ok, mut other, mut decl, mut ask, mut n) = (0, 0, 0, 0, 0);
                for r in env.reqs.iter().filter(|r| {
                    r.set == half && r.register == reg && matches!(r.gold, Gold::Act(_))
                }) {
                    let Gold::Act(alts) = &r.gold else { continue };
                    n += 1;
                    let ranked = router::rank_for(&env.tools, &descs, &r.request, env.params.text, &env.person());
                    match router::decide(&ranked, &r.request, *th, env.params.ask) {
                        Route::Module(m, _) if m == alts[0].0 => ok += 1,
                        Route::Module(..) => other += 1,
                        Route::Decline(_) => decl += 1,
                        Route::AskModule(ms) => {
                            if ms.contains(&alts[0].0) {
                                ask += 1
                            } else {
                                other += 1
                            }
                        }
                    }
                }
                cells.push(format!("{ok}/{other}/{decl}/{ask} of {n}"));
            }
            let none: Vec<&Req> = env
                .reqs
                .iter()
                .filter(|r| r.set == half && matches!(r.gold, Gold::NoAction))
                .collect();
            let declined = none
                .iter()
                .filter(|r| {
                    let ranked = router::rank_for(&env.tools, &descs, &r.request, env.params.text, &env.person());
                    matches!(
                        router::decide(&ranked, &r.request, *th, env.params.ask),
                        Route::Decline(_)
                    )
                })
                .count();
            s.push_str(&format!(
                "| {th} | {} | {} | {} | {declined} of {} |\n",
                cells[0],
                cells[1],
                cells[2],
                none.len()
            ));
        }
    }
    Ok(s)
}

// ---------------------------------------------------------------------------------------------
// The router request by request, on the sets that may be used for tuning

/// One line of JSON per request of the development set and the threshold half: the router's
/// decision, its first five modules with scores, the modules each word of the request scores in,
/// and the modules of the first five actions of the embedding ranking of the request as typed. The
/// decision is the product's own (`assistant::dialogue::route`, on the redacted line as the product
/// reads it); `--vote off` takes it without the embedding reading. The held-out half is refused, so
/// its wordings are never printed.
fn router_cases(f: &Flags) -> Result<String, String> {
    let sets = f.get("set").unwrap_or("dev+threshold");
    if sets
        .split('+')
        .any(|s| !["dev", "threshold", "live", "live-b", "easy"].contains(&s))
    {
        return Err(
            "router-cases: only dev, threshold, live, live-b and easy may be listed".into(),
        );
    }
    let mut env = load_env(f, sets)?;
    // any wordings, one per line, in place of a set: for looking at how the router reads a request
    if let Some(file) = f.get("requests") {
        env.reqs = std::fs::read_to_string(file)
            .map_err(|e| format!("{file}: {e}"))?
            .lines()
            .filter(|l| !l.trim().is_empty())
            .enumerate()
            .map(|(i, l)| Req {
                id: format!("line-{}", i + 1),
                request: l.to_string(),
                register: String::new(),
                set: "requests".into(),
                gold: Gold::NoAction,
                second: None,
            })
            .collect();
    }
    let descs = router::descriptions(router::STEP1, &env.tools);
    let module_of = |action: &str| {
        env.tools
            .iter()
            .find(|t| t.action == action)
            .map(|t| t.module.clone())
    };
    let vocab = assistant::secret::Vocabulary::of_catalog(&env.cat);
    let mut s = String::new();
    for r in &env.reqs {
        use assistant::dialogue::Ranker;
        let embed: Option<Vec<Option<String>>> = env
            .ranker
            .rank(&r.request)
            .map(|names| names.iter().take(5).map(|n| module_of(n)).collect());
        // the product's own routing of the line, on the line the embedding model would read
        let message = assistant::dialogue::redact(
            &env.cat, &vocab, &env.tools, &descs, &env.params, &env.lists, &r.request,
        );
        let (line, shown) = (
            message.lines.first().map_or("", String::as_str),
            message.redacted.first().map_or("", String::as_str),
        );
        let voted = f.get("vote") != Some("off");
        let ranker: Option<&mut dyn Ranker> = voted.then_some(&mut env.ranker as _);
        let routing = assistant::dialogue::route(
            &env.cat, &env.tools, &descs, &env.lists, &env.params, line, shown, ranker,
        );
        let route = match routing.route {
            Route::Module(m, _) => json!({"module": m}),
            Route::Decline(_) => json!({"decline": true}),
            Route::AskModule(ms) => json!({"ask": ms}),
        };
        let words: Vec<Value> = r
            .request
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| {
                let hit: Vec<Value> = router::rank_for(&env.tools, &descs, w, env.params.text, &env.person())
                    .into_iter()
                    .filter(|m| m.1 > 0.0)
                    .map(|m| json!([m.0, (m.1 * 100.0).round() / 100.0]))
                    .collect();
                json!({"word": w, "modules": hit})
            })
            .collect();
        let gold: Vec<&String> = match &r.gold {
            Gold::Act(alts) => alts.iter().map(|a| &a.0).collect(),
            _ => Vec::new(),
        };
        let kind = format!("{:?}", r.gold);
        let kind = kind.split("(").next().unwrap_or("");
        let top: Vec<Value> = routing
            .ranked
            .iter()
            .take(5)
            .map(|m| json!([m.0, (m.1 * 100.0).round() / 100.0]))
            .collect();
        s.push_str(&format!(
            "{}\n",
            json!({"id": r.id, "set": r.set, "register": r.register, "request": r.request, "gold": gold, "kind": kind,
                "route": route, "top": top, "words": words, "terms": router::terms(&r.request), "embed": embed})
        ));
    }
    Ok(s)
}

// ---------------------------------------------------------------------------------------------
// A second, independent ranking: the small embedding model against the action sentences

fn embed(endpoint: &str, texts: &[String]) -> Result<Vec<Vec<f64>>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build()
        .into();
    let mut out = Vec::new();
    for chunk in texts.chunks(32) {
        let mut reply = agent
            .post(&format!("{endpoint}/v1/embeddings"))
            .send_json(json!({ "input": chunk }))
            .map_err(|e| e.to_string())?;
        let v: Value = reply.body_mut().read_json().map_err(|e| e.to_string())?;
        let mut rows = vec![Vec::new(); chunk.len()];
        for d in v["data"].as_array().ok_or("no data")? {
            let i = d["index"].as_u64().ok_or("no index")? as usize;
            let mut x: Vec<f64> = d["embedding"]
                .as_array()
                .ok_or("no vector")?
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            let n = x.iter().map(|a| a * a).sum::<f64>().sqrt().max(1e-12);
            x.iter_mut().for_each(|a| *a /= n);
            rows[i] = x;
        }
        out.extend(rows);
    }
    Ok(out)
}

/// Recall of the right action in the first 1, 3 and 5, for the keyword reading alone (the router's
/// module order, then the code score inside the module), the embedding alone, and their union
/// (the two lists interleaved, no repeats), per register and half.
fn embed_recall(f: &Flags) -> Result<String, String> {
    let env = load_env(f, f.get("set").unwrap_or("unseen"))?;
    let cat = &*env.cat;
    let endpoint = f
        .get("endpoint")
        .ok_or("--endpoint URL of a llama-server --embedding")?;
    let sc = Scorer::new(cat);
    let descs = router::descriptions(router::STEP1, &env.tools);
    let mut s = String::new();
    for variant in ["sentence", "sentence and description"] {
        let docs: Vec<String> = cat
            .actions()
            .iter()
            .map(|a| {
                let sent = cat.render(&assistant::catalog::Call::new(&a.name), &Default::default());
                if variant == "sentence" {
                    sent
                } else {
                    format!(
                        "{sent}. {}",
                        a.description
                            .split_once(". ")
                            .map_or(a.description.as_str(), |h| h.0)
                    )
                }
            })
            .collect();
        let dv = embed(endpoint, &docs)?;
        let reqs: Vec<&Req> = env
            .reqs
            .iter()
            .filter(|r| matches!(r.gold, Gold::Act(_)))
            .collect();
        let rv = embed(
            endpoint,
            &reqs.iter().map(|r| r.request.clone()).collect::<Vec<_>>(),
        )?;
        // rows: (half, register, rank of gold in keyword, embedding, union)
        let mut rows: Vec<(String, String, [usize; 3])> = Vec::new();
        for (r, v) in reqs.iter().zip(&rv) {
            let Gold::Act(alts) = &r.gold else { continue };
            let words = Scorer::request_words(cat, &r.request);
            let ranked = router::rank_for(&env.tools, &descs, &r.request, env.params.text, &env.person());
            let kw: Vec<usize> = ranked
                .iter()
                .flat_map(|(m, _)| sc.ranked(cat, m, &words))
                .collect();
            let mut em: Vec<usize> = (0..docs.len()).collect();
            let cos = |i: usize| dv[i].iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
            em.sort_by(|&a, &b| cos(b).total_cmp(&cos(a)).then(a.cmp(&b)));
            let mut un: Vec<usize> = Vec::new();
            for i in 0..kw.len() {
                for x in [kw[i], em[i]] {
                    if !un.contains(&x) {
                        un.push(x);
                    }
                }
            }
            let g = cat
                .actions()
                .iter()
                .position(|a| a.name == alts[0].1)
                .unwrap_or(0);
            let pos = |l: &[usize]| l.iter().position(|&x| x == g).unwrap_or(999);
            rows.push((
                r.set.clone(),
                r.register.clone(),
                [pos(&kw), pos(&em), pos(&un)],
            ));
        }
        s.push_str(&format!("\n### embedding ranking, documents: {variant}\n\n| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |\n|---|---|---|---|---|---|\n"));
        for half in ["threshold", "heldout"] {
            for reg in ["terse", "plain", "roundabout", "all"] {
                let sel: Vec<&(String, String, [usize; 3])> = rows
                    .iter()
                    .filter(|r| r.0 == half && (reg == "all" || r.1 == reg))
                    .collect();
                let n = sel.len() as u32;
                let cell = |k: usize| -> String {
                    [1usize, 3, 5]
                        .iter()
                        .map(|&at| {
                            format!(
                                "{:.0}%",
                                100.0 * sel.iter().filter(|r| r.2[k] < at).count() as f64
                                    / f64::from(n.max(1))
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" / ")
                };
                s.push_str(&format!(
                    "| {half} | {reg} | {n} | {} | {} | {} |\n",
                    cell(0),
                    cell(1),
                    cell(2)
                ));
            }
        }
    }
    Ok(s)
}

// ---------------------------------------------------------------------------------------------
// Which non-destructive changes may run unconfirmed

/// The request as one wording: lower case, punctuation and symbols removed, the stopwords of the
/// language pack removed, runs of whitespace made one space.
fn wording(cat: &Catalog, request: &str) -> String {
    request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !cat.stopwords.contains(*w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The list command: per non-destructive changing action, how many distinct wordings ended as a
/// single certain candidate of that action and how many of them were wrong (a different action, the
/// right action with a wrong or extra argument, or a request no action serves). An action is listed
/// only when the rule of `data/runs-unconfirmed-rule.json` holds (zero wrong certain candidates on the
/// development requests and the threshold half, at least `min_certain` distinct certain wordings,
/// `min_threshold_half` of them on the threshold half) and the action is not in
/// `data/runs-unconfirmed-ineligible.json`. The held-out half only reports; a wrong certain candidate
/// there is listed in full. `--write` writes `data/runs-unconfirmed.json`. With the request files of
/// today no action reaches the volume: an empty list is the correct result, and the command prints per
/// action how many wordings it holds and how many it lacks.
fn unconfirmed_list(f: &Flags) -> Result<String, String> {
    let mut env = load_env(f, f.get("set").unwrap_or("dev+unseen"))?;
    env.params.confirm = ConfirmPolicy::DestructiveOnly;
    env.params.unconfirmed_all = true;
    let cat = env.cat.clone();
    let rule: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("data/runs-unconfirmed-rule.json"))
            .map_err(|e| format!("the rule file: {e}"))?,
    )
    .map_err(|e| format!("the rule file: {e}"))?;
    let (min_certain, min_threshold) = (
        rule["min_certain_wordings"]
            .as_u64()
            .ok_or("rule: min_certain_wordings")? as usize,
        rule["min_threshold_half_wordings"]
            .as_u64()
            .ok_or("rule: min_threshold_half_wordings")? as usize,
    );
    let ineligible: Vec<String> = serde_json::from_str::<Vec<Value>>(
        &std::fs::read_to_string(root().join("data/runs-unconfirmed-ineligible.json"))
            .map_err(|e| format!("the ineligible file: {e}"))?,
    )
    .map_err(|e| format!("the ineligible file: {e}"))?
    .iter()
    .filter_map(|e| e["action"].as_str().map(String::from))
    .collect();
    let sim = Sim {
        cat: &cat,
        tools: &env.tools,
        params: env.params,
        null_build: false,
        lists: env.lists.clone(),
        ranker: env.ranker.clone().into(),
    };
    let proposer = StoreProposer(env.store.clone());
    let outs = run_set(&sim, &env.reqs, Person::Careful, &proposer);
    let req_of: BTreeMap<&str, &Req> = env.reqs.iter().map(|r| (r.id.as_str(), r)).collect();
    #[derive(Default)]
    struct Row {
        certain: std::collections::BTreeSet<String>,
        threshold: std::collections::BTreeSet<String>,
        heldout: std::collections::BTreeSet<String>,
        wrong_setting: u32,
        wrong_heldout: u32,
        dev_held: u32,
        unseen_threshold_held: u32,
        unseen_heldout_held: u32,
    }
    let mut per: BTreeMap<String, Row> = BTreeMap::new();
    for r in &env.reqs {
        if let Gold::Act(a) = &r.gold {
            let e = per.entry(a[0].1.clone()).or_default();
            match r.set.as_str() {
                "dev" => e.dev_held += 1,
                "threshold" => e.unseen_threshold_held += 1,
                _ => e.unseen_heldout_held += 1,
            }
        }
    }
    let mut cases: Vec<(String, String, String, String, bool)> = Vec::new();
    for o in &outs {
        if !matches!(o.first, Tag::RunChange | Tag::RunRead) {
            continue;
        }
        let Some(shown) = &o.first_shown else {
            continue;
        };
        let r = req_of[o.id.as_str()];
        let w = wording(&cat, &r.request);
        let e = per.entry(shown.action.clone()).or_default();
        let held = o.set == "heldout";
        if held {
            e.heldout.insert(w);
        } else {
            e.certain.insert(w.clone());
            if o.set == "threshold" {
                e.threshold.insert(w);
            }
        }
        if o.wrong_certain.is_some() {
            if held {
                e.wrong_heldout += 1;
            } else {
                e.wrong_setting += 1;
            }
            cases.push((
                o.id.clone(),
                r.request.clone(),
                format!("{} {}", shown.action, json!(shown.args)),
                format!("{:?}", o.gold_action),
                held,
            ));
        }
    }
    let nd: Vec<&assistant::catalog::ActionInfo> =
        cat.actions().iter().filter(|a| !a.destructive).collect();
    let qualifies = |a: &assistant::catalog::ActionInfo| {
        per.get(&a.name).is_some_and(|e| {
            e.wrong_setting == 0
                && e.certain.len() >= min_certain
                && e.threshold.len() >= min_threshold
                && e.wrong_heldout == 0
        }) && !ineligible.contains(&a.name)
    };
    let listed: Vec<&str> = nd
        .iter()
        .filter(|a| qualifies(a))
        .map(|a| a.name.as_str())
        .collect();
    let mut s = format!("## Actions that may run unconfirmed\n\nRule (`data/runs-unconfirmed-rule.json`): zero wrong certain candidates on the development requests and the threshold half, at least {min_certain} distinct certain wordings, at least {min_threshold} of them on the threshold half; no wrong certain candidate on the held-out half; not in the ineligible file ({} entries). Wordings are counted after the normalisation of the plan.\n\n", ineligible.len());
    s.push_str(&format!("non-destructive actions, reads and changes (reads: {}, changes: {}): {} (the destructive set holds {} actions); observed as certain at least once: {}; qualify: {}\n\n", nd.iter().filter(|a| a.read_only).count(), nd.iter().filter(|a| !a.read_only).count(), nd.len(), cat.actions().iter().filter(|a| a.destructive).count(), nd.iter().filter(|a| per.get(&a.name).is_some_and(|e| !e.certain.is_empty() || !e.heldout.is_empty())).count(), listed.len()));
    s.push_str("What the best action reached, to show how far the rule is from the data: ");
    let best = nd
        .iter()
        .filter_map(|a| per.get(&a.name).map(|e| (e.certain.len(), a.name.as_str())))
        .max();
    s.push_str(&format!("{:?}\n\n", best));
    s.push_str("| module | action | wordings held: development / threshold half / held-out half | lacks (50 / 10 / 10) | certain wordings (setting) | of them on the threshold half | wrong (setting) | certain wordings (held out) | wrong (held out) | listed |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for a in &nd {
        let e = per.get(&a.name);
        let d = Row::default();
        let e = e.unwrap_or(&d);
        let lack = |held: u32, need: u32| need.saturating_sub(held);
        s.push_str(&format!(
            "| {} | {} | {} / {} / {} | {} / {} / {} | {} | {} | {} | {} | {} | {} |\n",
            a.module,
            a.name,
            e.dev_held,
            e.unseen_threshold_held,
            e.unseen_heldout_held,
            lack(e.dev_held, 50),
            lack(e.unseen_threshold_held, 10),
            lack(e.unseen_heldout_held, 10),
            e.certain.len(),
            e.threshold.len(),
            e.wrong_setting,
            e.heldout.len(),
            e.wrong_heldout,
            if listed.contains(&a.name.as_str()) {
                "yes"
            } else {
                "no"
            }
        ));
    }
    s.push_str("\nPer module, non-destructive changes shown as certain and wrong (setting: certain / wrong; held out: certain / wrong):\n\n| module | setting | held out |\n|---|---|---|\n");
    let mut mods: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    for a in &nd {
        if let Some(e) = per.get(&a.name) {
            let m = mods.entry(a.module.as_str()).or_default();
            m[0] += e.certain.len();
            m[1] += e.wrong_setting as usize;
            m[2] += e.heldout.len();
            m[3] += e.wrong_heldout as usize;
        }
    }
    for (m, e) in &mods {
        s.push_str(&format!(
            "| {m} | {} / {} | {} / {} |\n",
            e[0], e[1], e[2], e[3]
        ));
    }
    s.push_str("\nWrong non-destructive changes that would have run, every case (a held-out case for a listed action removes it from the list):\n\n| request id | request | shown | gold | half | action listed |\n|---|---|---|---|---|---|\n");
    for (id, req, shown, gold, held) in &cases {
        let act = shown.split(' ').next().unwrap_or("");
        s.push_str(&format!(
            "| {id} | {req} | {shown} | {gold} | {} | {} |\n",
            if *held { "held out" } else { "setting" },
            if listed.contains(&act) { "yes" } else { "no" }
        ));
    }
    if f.get("write").is_some() {
        let file = json!({
            "actions": listed,
            "measurement": {
                "model_answers": f.get("answers").unwrap_or(""),
                "rule": rule,
                "identity": {
                    "running": assistant::dialogue::identity_parts_full(&env.params, f.get("model-identity").unwrap_or(""), f.get("embedding-identity").unwrap_or("")),
                    "admission": {"request_files": admission_hash(&["data/cases/dev.jsonl", "data/unseen/wordings.jsonl", "data/unseen/split.tsv"]), "source_files": admission_hash(&["crates/evalrun/src/dialogue.rs", "crates/evalrun/src/dialoguecmd.rs"])},
                },
            },
        });
        std::fs::write(
            root().join("data/runs-unconfirmed.json"),
            format!("{file:#}\n"),
        )
        .map_err(|e| e.to_string())?;
        s.push_str(&format!(
            "\nwrote {} actions to data/runs-unconfirmed.json\n",
            listed.len()
        ));
    }
    Ok(s)
}

// ---------------------------------------------------------------------------------------------
// The fixture of a FeralOS machine's lists

pub fn load_fixture(path: &Path) -> Result<assistant::lists::StaticLists, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: BTreeMap<String, Vec<Value>> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(assistant::lists::StaticLists(
        v.into_iter()
            .map(|(k, es)| {
                let entries = es
                    .iter()
                    .filter_map(|e| {
                        Some(assistant::lists::ListEntry {
                            name: e["name"].as_str()?.to_string(),
                            value: e["value"].clone(),
                        })
                    })
                    .collect();
                (k, entries)
            })
            .collect(),
    ))
}

/// Strings between `"key":"` and the next quote, for output the records cut at 4000 characters.
fn scan_strings(text: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{key}\":\"");
    text.match_indices(&pat)
        .filter_map(|(i, _)| {
            let rest = &text[i + pat.len()..];
            rest.find('"').map(|e| rest[..e].to_string())
        })
        .collect()
}

/// `build-fixture`: the lists a FeralOS machine shows, from what the validation runs recorded
/// (`results/feralos-vm`, `results/case-validation`), plus every value of a listed parameter that a
/// development or blind request names (the machine of the fixture has the things the person talks
/// about; a value the model invents is not on it). Written to `data/fixtures/feralos-lists.json`.
fn build_fixture(f: &Flags) -> Result<String, String> {
    let mut lists: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    let mut add = |key: &str, name: String, value: Value| {
        lists
            .entry(key.to_string())
            .or_default()
            .entry(name)
            .or_insert(value);
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for d in ["results/feralos-vm", "results/case-validation"] {
        for e in std::fs::read_dir(root().join(d)).map_err(|e| e.to_string())? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.extension().is_some_and(|x| x == "jsonl") {
                files.push(p);
            }
        }
    }
    files.sort();
    for p in &files {
        for line in std::fs::read_to_string(p)
            .map_err(|e| e.to_string())?
            .lines()
        {
            let Ok(r) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if r["outcome"]["status"] != "ok" {
                continue;
            }
            let (action, out) = (
                r["action"].as_str().unwrap_or(""),
                r["outcome"]["stdout"].as_str().unwrap_or(""),
            );
            let j: Option<Value> = serde_json::from_str(out).ok();
            let names = |path: &str, key: &str| -> Vec<String> {
                j.as_ref()
                    .and_then(|j| j[path].as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x[key].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            match action {
                "list_users" => {
                    for u in j
                        .as_ref()
                        .and_then(|j| j["users"].as_array())
                        .into_iter()
                        .flatten()
                    {
                        if let (Some(n), Some(uid)) = (u["name"].as_str(), u["uid"].as_u64()) {
                            add("list_users.users", n.to_string(), json!(uid));
                        }
                    }
                }
                "list_services" => names("services", "name")
                    .into_iter()
                    .for_each(|n| add("list_services.services", n.clone(), json!(n))),
                "list_groups" => {
                    for g in j
                        .as_ref()
                        .and_then(|j| j["groups"].as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        add("list_groups.groups", g.to_string(), json!(g));
                    }
                }
                "get_network" => {
                    names("devices", "device")
                        .into_iter()
                        .for_each(|n| add("get_network.devices", n.clone(), json!(n)));
                    names("devices", "connection")
                        .into_iter()
                        .for_each(|n| add("get_network.connections", n.clone(), json!(n)));
                }
                "get_firewall" => {
                    names("zones", "name")
                        .into_iter()
                        .for_each(|n| add("get_firewall.zones", n.clone(), json!(n)));
                    for z in j
                        .as_ref()
                        .and_then(|j| j["zones"].as_array())
                        .into_iter()
                        .flatten()
                    {
                        for s in z["services"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                        {
                            add("get_firewall.services", s.to_string(), json!(s));
                        }
                    }
                }
                "list_snapshots" => names("snapshots", "snapshot_subvolume")
                    .into_iter()
                    .for_each(|n| add("list_snapshots.snapshots", n.clone(), json!(n))),
                "list_printers" => names("printers", "name")
                    .into_iter()
                    .for_each(|n| add("list_printers.printers", n.clone(), json!(n))),
                "list_apk" => names("packages", "name")
                    .into_iter()
                    .for_each(|n| add("list_apk.packages", n.clone(), json!(n))),
                "list_flatpak" => names("packages", "app_id")
                    .into_iter()
                    .for_each(|n| add("list_flatpak.apps", n.clone(), json!(n))),
                "list_flatpak_remotes" => names("remotes", "name")
                    .into_iter()
                    .for_each(|n| add("list_flatpak_remotes.names", n.clone(), json!(n))),
                "list_apk_repositories" => names("repositories", "url")
                    .into_iter()
                    .for_each(|n| add("list_apk_repositories.urls", n.clone(), json!(n))),
                "list_disks" => scan_strings(out, "path")
                    .into_iter()
                    .for_each(|n| add("list_disks.devices", n.clone(), json!(n))),
                _ => {}
            }
        }
    }
    // what the requests talk about
    let cat = Catalog::builtin().map_err(|p| p.join("; "))?;
    let mut reqs = load_dev(&root().join("data/cases/dev.jsonl"))?;
    reqs.extend(load_unseen(&root().join("data/unseen"))?);
    for r in &reqs {
        let Gold::Act(alts) = &r.gold else { continue };
        for (_, action, args) in alts {
            let Some(a) = cat.action(action) else {
                continue;
            };
            for (k, m) in args {
                let Some(key) = a.arg(k).and_then(|x| x.list.clone()) else {
                    continue;
                };
                let vals: Vec<Value> = match m {
                    crate::case::Matcher::Exact(v) => vec![v.clone()],
                    crate::case::Matcher::AnyOf(vs) | crate::case::Matcher::Set(vs) => vs.clone(),
                    crate::case::Matcher::Free => vec![],
                };
                for v in vals
                    .iter()
                    .flat_map(|v| v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]))
                {
                    match &v {
                        Value::String(s) => add(&key, s.clone(), v.clone()),
                        Value::Number(n) => add(&key, format!("user{n}"), v.clone()),
                        _ => {}
                    }
                }
            }
        }
    }
    let out: BTreeMap<&String, Vec<Value>> = lists
        .iter()
        .map(|(k, es)| {
            (
                k,
                es.iter()
                    .map(|(n, v)| json!({"name": n, "value": v}))
                    .collect(),
            )
        })
        .collect();
    let dir = root().join("data/fixtures");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("feralos-lists.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    let _ = f;
    Ok(out
        .iter()
        .map(|(k, v)| format!("{k}: {} entries\n", v.len()))
        .collect())
}

/// `embed-record`: the 142 actions ranked for every request text of the sets (and every second
/// wording), recorded once to `--out` (default `results/dialogue/embed-ranks.jsonl`). The documents are
/// the rendered sentence and the first sentence of the description; the model is
/// `granite-embedding-30m-english-Q8_0` behind `--endpoint`.
fn embed_record(f: &Flags) -> Result<String, String> {
    let env = load_env(f, f.get("set").unwrap_or("dev+unseen"))?;
    let cat = &*env.cat;
    let endpoint = f
        .get("endpoint")
        .ok_or("--endpoint URL of a llama-server --embedding")?;
    let out = f
        .get("out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("results/dialogue/embed-ranks.jsonl"));
    let docs: Vec<String> = cat
        .actions()
        .iter()
        .map(|a| {
            let sent = cat.render(&assistant::catalog::Call::new(&a.name), &Default::default());
            format!(
                "{sent}. {}",
                a.description
                    .split_once(". ")
                    .map_or(a.description.as_str(), |h| h.0)
            )
        })
        .collect();
    let dv = embed(endpoint, &docs)?;
    // the embedding model reads what the engine gives it: the redacted request
    let vocab = assistant::secret::Vocabulary::of_catalog(cat);
    let descs = router::descriptions(router::STEP1, &env.tools);
    let mut texts: Vec<String> = env
        .reqs
        .iter()
        .flat_map(|r| std::iter::once(r.request.clone()).chain(r.second.clone()))
        .map(|t| {
            assistant::dialogue::redact(cat, &vocab, &env.tools, &descs, &env.params, &env.lists, &t)
                .redacted
                .join(" / ")
        })
        .collect();
    texts.sort();
    texts.dedup();
    let rv = embed(endpoint, &texts)?;
    let mut lines = String::new();
    for (t, v) in texts.iter().zip(&rv) {
        let cos = |i: usize| dv[i].iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
        let mut order: Vec<usize> = (0..docs.len()).collect();
        order.sort_by(|&a, &b| cos(b).total_cmp(&cos(a)).then(a.cmp(&b)));
        let names: Vec<&str> = order
            .iter()
            .map(|&i| cat.actions()[i].name.as_str())
            .collect();
        lines.push_str(&format!("{}\n", json!({"request": t, "ranking": names})));
    }
    std::fs::write(&out, lines).map_err(|e| e.to_string())?;
    Ok(format!(
        "{} requests ranked into {}\n",
        texts.len(),
        out.display()
    ))
}

/// The admission parts of the identity: a hash of the request files and of the source files, held by
/// the evaluation tool only. A changed file is a new measurement.
fn admission_hash(files: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for f in files {
        h.update(std::fs::read(root().join(f)).unwrap_or_default());
        h.update([0]);
    }
    format!("{:x}", h.finalize())
}

// ---------------------------------------------------------------------------------------------
// Step 3: what the redaction does to the request files

/// The requests of the sets whose text the model receives changed (a line holds a cue word).
/// Recorded model answers are keyed by the text the model received, so these are the requests
/// whose answers must be recorded again.
fn redaction_census(f: &Flags) -> Result<String, String> {
    let env = load_env(f, f.get("set").unwrap_or("dev+unseen"))?;
    let vocab = assistant::secret::Vocabulary::of_catalog(&env.cat);
    let descs = router::descriptions(router::STEP1, &env.tools);
    let mut changed = Vec::new();
    let mut total = 0;
    for r in &env.reqs {
        for text in std::iter::once(&r.request).chain(r.second.iter()) {
            total += 1;
            let m = assistant::dialogue::redact(&env.cat, &vocab, &env.tools, &descs, &env.params, &env.lists, text);
            if m.redacted != m.lines {
                changed.push((text.clone(), m.redacted.join(" / ")));
            }
        }
    }
    let mut out = format!(
        "{} of {total} request texts change under redaction\n\n| request | what the model receives |\n|---|---|\n",
        changed.len()
    );
    for (a, b) in &changed {
        out.push_str(&format!("| {a} | {b} |\n"));
    }
    Ok(out)
}

impl Env {
    /// Whether a word is the name of a user of the fixture lists (the people of `alice's password`).
    fn person(&self) -> impl Fn(&str) -> bool + '_ {
        use assistant::lists::SystemLists;
        move |w| {
            self.lists
                .entries("list_users.users")
                .is_some_and(|es| es.iter().any(|e| e.name.to_lowercase() == w))
        }
    }
}
