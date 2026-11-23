//! `evalrun gates ...`: the tables of the gate experiments, computed from run files.
//!
//! - `fit <run>`: the decline thresholds, fitted on the even-numbered cases (by id order) of a
//!   `two_step_gated` run without gates and reported on the odd-numbered ones.
//! - `pairs <a> <b>`: the same cases in two runs, per kind: passes in each, cases gained and lost.
//! - `steps <oracle run> <base run>`: the per-step accuracies.
//! - `order <base run> <reversed run>`: step-one decisions that changed.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::grade::{extract_object, Verdict};
use crate::run::{Record, Run};

const KINDS: [&str; 3] = ["act", "none", "ambiguous"];

fn read(path: &str) -> Result<Run, String> {
    Run::read(std::path::Path::new(path))
}

/// The module step one named (`none` for a decline); `None` when the answer has no module.
fn named(r: &Record) -> Option<String> {
    let obj = extract_object(&r.step1.answer)?;
    Some(obj.get("module")?.as_str()?.to_string())
}

fn by_id(run: &Run) -> BTreeMap<&str, &Record> {
    run.records.iter().map(|r| (r.id.as_str(), r)).collect()
}

fn per_kind(rows: &[(String, bool)]) -> String {
    KINDS
        .iter()
        .map(|k| {
            let n = rows.iter().filter(|r| r.0 == *k).count();
            let p = rows.iter().filter(|r| r.0 == *k && r.1).count();
            format!("{k} {p}/{n}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Passes of a record under a decline of every module answer the rule picks.
fn after_decline(r: &Record, decline: bool) -> bool {
    if decline && named(r).is_some_and(|m| m != "none") {
        r.kind == "none"
    } else {
        r.verdict == Verdict::Pass
    }
}

fn gap(r: &Record, rule: &str) -> Option<f64> {
    let alts = &r.gate.as_ref()?.alts;
    match rule {
        // Decline when this is below the threshold.
        "margin" => Some(alts.first()?.1 - alts.get(1)?.1),
        // Decline when this is above minus the threshold.
        _ => {
            let none = alts.iter().find(|a| a.0 == "none")?.1;
            Some(none - alts.iter().find(|a| a.0 != "none")?.1)
        }
    }
}

fn declines(r: &Record, rule: &str, t: f64) -> bool {
    match (rule, gap(r, rule)) {
        ("margin", Some(g)) => g < t,
        (_, Some(g)) => g > -t,
        _ => false,
    }
}

pub fn fit(path: &str) -> Result<String, String> {
    let run = read(path)?;
    let mut records: Vec<&Record> = run.records.iter().collect();
    records.sort_by(|a, b| a.id.cmp(&b.id));
    let halves: [Vec<&Record>; 2] = [0, 1].map(|h| {
        records
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 2 == h)
            .map(|(_, r)| *r)
            .collect()
    });
    let passes = |half: &[&Record], rule: &str, t: f64| -> Vec<(String, bool)> {
        half.iter()
            .map(|r| (r.kind.clone(), after_decline(r, declines(r, rule, t))))
            .collect()
    };
    let total = |v: &[(String, bool)]| v.iter().filter(|r| r.1).count();
    let mut out = format!(
        "{path}: {} cases, fit on {} (even), reported on {} (odd)\n",
        records.len(),
        halves[0].len(),
        halves[1].len()
    );
    for rule in ["margin", "none"] {
        let grid: Vec<f64> = (0..=24).map(|i| f64::from(i) * 0.25).collect();
        out.push_str(&format!(
            "\n{rule} gate: threshold | fit half | held-out half\n"
        ));
        let mut best = (0, 0.0);
        for &t in &grid {
            let (a, b) = (passes(&halves[0], rule, t), passes(&halves[1], rule, t));
            if total(&a) > best.0 {
                best = (total(&a), t);
            }
            out.push_str(&format!(
                "{t:>5.2} | {:>3} ({}) | {:>3} ({})\n",
                total(&a),
                per_kind(&a),
                total(&b),
                per_kind(&b)
            ));
        }
        let off = |h: &[&Record]| passes(h, rule, -100.0);
        let (a, b) = (
            passes(&halves[0], rule, best.1),
            passes(&halves[1], rule, best.1),
        );
        out.push_str(&format!(
            "fitted {rule} threshold {:.2}: fit {} -> {} passes; held out {} -> {} passes ({})\n",
            best.1,
            total(&off(&halves[0])),
            total(&a),
            total(&off(&halves[1])),
            total(&b),
            per_kind(&b)
        ));
    }
    Ok(out)
}

pub fn pairs(a: &str, b: &str) -> Result<String, String> {
    let (ra, rb) = (read(a)?, read(b)?);
    let (ma, mb) = (by_id(&ra), by_id(&rb));
    let mut out = format!("{a} -> {b}\nkind | n | a pass | b pass | gained | lost\n");
    let (mut gained_ids, mut lost_ids) = (Vec::new(), Vec::new());
    for k in KINDS.iter().chain(&["all"]) {
        let ids: Vec<&&str> = ma
            .keys()
            .filter(|id| mb.contains_key(**id) && (*k == "all" || ma[**id].kind == *k))
            .collect();
        let pass = |m: &BTreeMap<&str, &Record>, id: &&str| m[*id].verdict == Verdict::Pass;
        let gained: Vec<&&str> = ids
            .iter()
            .copied()
            .filter(|i| !pass(&ma, i) && pass(&mb, i))
            .collect();
        let lost: Vec<&&str> = ids
            .iter()
            .copied()
            .filter(|i| pass(&ma, i) && !pass(&mb, i))
            .collect();
        out.push_str(&format!(
            "{k} | {} | {} | {} | {} | {}\n",
            ids.len(),
            ids.iter().filter(|i| pass(&ma, i)).count(),
            ids.iter().filter(|i| pass(&mb, i)).count(),
            gained.len(),
            lost.len()
        ));
        if *k == "all" {
            gained_ids = gained.iter().map(|s| (**s).to_string()).collect();
            lost_ids = lost.iter().map(|s| (**s).to_string()).collect();
        }
    }
    out.push_str(&format!(
        "gained: {}\nlost: {}\n",
        gained_ids.join(" "),
        lost_ids.join(" ")
    ));
    let events: BTreeMap<String, usize> = rb
        .records
        .iter()
        .flat_map(|r| r.gate.iter().flat_map(|g| g.events.iter()))
        .fold(BTreeMap::new(), |mut m, e| {
            *m.entry(e.split(':').next().unwrap_or("").to_string())
                .or_default() += 1;
            m
        });
    out.push_str(&format!("gate events in b: {events:?}\n"));
    Ok(out)
}

pub fn steps(oracle: &str, base: &str) -> Result<String, String> {
    let (o, b) = (read(oracle)?, read(base)?);
    let count = |run: &Run, kind: &str, f: &dyn Fn(&Record) -> bool| {
        let rows: Vec<&Record> = run.records.iter().filter(|r| r.kind == kind).collect();
        (rows.iter().filter(|r| f(r)).count(), rows.len())
    };
    let action_ok = |r: &Record| matches!(r.verdict, Verdict::Pass | Verdict::WrongArguments);
    let (module_ok, n) = count(&b, "act", &|r| {
        named(r).as_deref() == Some(r.module.as_str())
    });
    let (act_ok, n_act) = count(&o, "act", &action_ok);
    let (args_ok, _) = count(&o, "act", &|r| r.verdict == Verdict::Pass);
    let (ask_ok, n_ask) = count(&o, "ambiguous", &|r| r.verdict == Verdict::Pass);
    let (ask_kind, _) = count(&o, "ambiguous", &|r| {
        !matches!(r.verdict, Verdict::WrongKind | Verdict::Invalid)
    });
    Ok(format!(
        "module accuracy on act cases (step one, {base}): {module_ok}/{n}\naction accuracy given the true module (oracle): {act_ok}/{n_act}\nargument accuracy given the true action (oracle): {args_ok}/{act_ok}\nend to end given the true module: {args_ok}/{n_act}\nambiguous given the true module: asked {ask_kind}/{n_ask}, right parameter {ask_ok}/{n_ask}\n"
    ))
}

pub fn order(base: &str, reversed: &str) -> Result<String, String> {
    let (a, b) = (read(base)?, read(reversed)?);
    let (ma, mb) = (by_id(&a), by_id(&b));
    let (mut n, mut changed) = (0, 0);
    for (id, x) in &ma {
        let Some(y) = mb.get(id) else { continue };
        n += 1;
        changed += usize::from(named(x) != named(y));
    }
    Ok(format!(
        "step-one decisions changed by the reversed order: {changed}/{n}\n"
    ))
}

pub fn command(args: &[String]) -> Result<String, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a[..] {
        ["fit", run] => fit(run),
        ["pairs", x, y] => pairs(x, y),
        ["steps", o, b] => steps(o, b),
        ["order", x, y] => order(x, y),
        ["replay", run, cases, spec, out] => replay(run, cases, spec, out),
        ["compose", one, oracle, cases, out] => compose(one, oracle, cases, out),
        ["router", cases] => router_report(cases),
        ["stepone", run, ref rest @ ..] => stepone(run, rest),
        ["args", oracle, cases] => args_report(oracle, cases, 3),
        ["args", oracle, cases, n] => args_report(oracle, cases, n.parse().map_err(|_| "examples is a number")?),
        ["router-fit", cases, text] => router_fit(cases, text),
        ["router-run", cases, text, threshold, out] => router_run(cases, text, threshold, out),
        ["router-eval", cases, text, threshold] => router_eval(cases, text, threshold),
        ["router-misses", cases, text, threshold] => router_misses(cases, text, threshold),
        _ => Err("usage: evalrun gates fit <run> | pairs <a> <b> | steps <oracle> <base> | order <base> <reversed> | replay <run> <cases> <gates> <out> | compose <step one run> <oracle run> <cases> <out> | args <oracle run> <cases> [examples per class] | router <cases> | router-fit <cases> <names|full> | router-run <cases> <names|full> <threshold> <out> | router-eval <cases> <names|full> <threshold> | router-misses <cases> <names|full> <threshold>".into()),
    }
}

/// `replay <run> <cases> <gates> <out>`: the verdicts the margin, none-gap and span gates would
/// have given on the recorded answers of a gate-free `two_step_gated` run (exact for those gates:
/// a decline skips step two, and the span check reads only the recorded step-two answer; the retry
/// and the fallback need live requests and are not replayed, a broken answer stays broken).
pub fn replay(run: &str, cases: &str, spec: &str, out: &str) -> Result<String, String> {
    use crate::case::parse_cases;
    use crate::gated::{decline_reason, span_gate, Gates};
    use crate::grade::{grade, parse_step_one, StepOne};
    let gates = Gates::parse(spec)?;
    let mut run = read(run)?;
    let tools = toolgen::load_tools(std::path::Path::new("data/tools.json"))?;
    let text = std::fs::read_to_string(cases).map_err(|e| format!("{cases}: {e}"))?;
    let cases = parse_cases(&text)?;
    for r in &mut run.records {
        let case = cases.iter().find(|c| c.id == r.id).ok_or("case missing")?;
        let info = r.gate.get_or_insert_with(Default::default);
        info.events.clear();
        let (mut one, mut two) = (
            r.step1.answer.clone(),
            r.step2.as_ref().map(|s| s.answer.clone()),
        );
        if let Some(StepOne::Module(module)) = parse_step_one(&one, &tools) {
            if let Some(why) = decline_reason(&gates, &info.alts) {
                info.events.push(format!("decline:{why}"));
                one = r#"{"module":"none"}"#.into();
            } else if let Some(t) = two.as_deref() {
                let (t, events) =
                    crate::gated::pre_gates(t, &module, &case.request, &tools, &gates);
                info.events.extend(events);
                two = Some(t);
                if let (true, Some(t)) = (gates.span, two.as_deref()) {
                    if let Ok((graded, event)) = span_gate(t, &module, &case.request, &tools) {
                        info.events.extend(event);
                        two = Some(graded);
                    }
                }
            }
        }
        r.verdict = grade(case, &tools, &one, two.as_deref());
    }
    run.header.strategy = format!("replay[{spec}]");
    run.write(std::path::Path::new(out))?;
    Ok(format!("wrote {out}\n"))
}

fn load(cases: &str) -> Result<(toolgen::ToolList, Vec<crate::case::Case>), String> {
    let tools = toolgen::load_tools(std::path::Path::new("data/tools.json"))?;
    let text = std::fs::read_to_string(cases).map_err(|e| format!("{cases}: {e}"))?;
    Ok((tools, crate::case::parse_cases(&text)?))
}

/// `compose <step one run> <oracle run> <cases> <out>`: the run a step-one variant would give end
/// to end, from its recorded step-one answers and the recorded step-two answers of an oracle run:
/// when step one names the case's module, the oracle's answer for that case is the step-two answer
/// (the same prompt, the same request, so the same reply); any other module cannot pass, except an
/// accepted second module of a case, which is counted and left without a step two. Verdicts are
/// graded on the raw answers, no code gate applied; `replay` applies those.
pub fn compose(one: &str, oracle: &str, cases: &str, out: &str) -> Result<String, String> {
    use crate::grade::{grade, parse_step_one, StepOne};
    let (mut run, oracle) = (read(one)?, read(oracle)?);
    let (tools, cases) = load(cases)?;
    let oracle = by_id(&oracle);
    let (mut other, mut missing) = (0, 0);
    for r in &mut run.records {
        let case = cases.iter().find(|c| c.id == r.id).ok_or("case missing")?;
        r.step2 = None;
        if let Some(StepOne::Module(m)) = parse_step_one(&r.step1.answer, &tools) {
            if m == case.module() {
                r.step2 = oracle.get(r.id.as_str()).and_then(|o| o.step2.clone());
                missing += usize::from(r.step2.is_none());
            } else if case.expect.iter().any(|e| {
                matches!(e, crate::case::Expect::Act { module, .. } | crate::case::Expect::Ask { module, .. } if *module == m)
            }) {
                other += 1;
            }
        }
        r.verdict = grade(
            case,
            &tools,
            &r.step1.answer,
            r.step2.as_ref().map(|s| s.answer.as_str()),
        );
    }
    run.header.strategy = format!("compose[{}]", run.header.strategy);
    run.write(std::path::Path::new(out))?;
    Ok(format!(
        "wrote {out}; accepted other modules left ungraded: {other}; true module without an oracle answer: {missing}\n"
    ))
}

/// `router <cases>`: top-1 and top-3 accuracy of the keyword router per kind.
pub fn router_report(cases: &str) -> Result<String, String> {
    use crate::case::Expect;
    use crate::router::{descriptions, rank, Text};
    let (tools, cases) = load(cases)?;
    let step1 = std::fs::read_to_string("data/prompts/step1.txt").map_err(|e| e.to_string())?;
    let descs = descriptions(&step1, &tools);
    let mut out = String::new();
    for (label, text) in [("names", Text::Names), ("names+descriptions", Text::Full)] {
        out.push_str(&format!("router text: {label}\n"));
        for kind in ["act", "ambiguous"] {
            let rows: Vec<_> = cases.iter().filter(|c| c.kind.name() == kind).collect();
            let hit = |k: usize, any: bool| {
                rows.iter()
                    .filter(|c| {
                        let top: Vec<String> = rank(&tools, &descs, &c.request, text)
                            .into_iter()
                            .take(k)
                            .map(|r| r.0)
                            .collect();
                        let ok = |m: &String| {
                            if any {
                                c.expect.iter().any(|e| matches!(e, Expect::Act { module, .. } | Expect::Ask { module, .. } if module == m))
                            } else {
                                m == c.module()
                            }
                        };
                        top.iter().any(ok)
                    })
                    .count()
            };
            out.push_str(&format!(
                "  {kind} ({}): top-1 {} top-2 {} top-3 {} top-4 {} top-5 {} (first expected module); top-1 {} top-3 {} (any expected module)\n",
                rows.len(),
                hit(1, false),
                hit(2, false),
                hit(3, false),
                hit(4, false),
                hit(5, false),
                hit(1, true),
                hit(3, true)
            ));
        }
    }
    Ok(out)
}

fn router_text(s: &str) -> Result<crate::router::Text, String> {
    match s {
        "names" => Ok(crate::router::Text::Names),
        "full" => Ok(crate::router::Text::Full),
        other => Err(format!("router text is names or full, not {other}")),
    }
}

/// The router's answer to one case: its best module, or `none` when the best score is under
/// `threshold`; the best score.
fn router_pick(
    tools: &toolgen::ToolList,
    descs: &[(String, String)],
    case: &crate::case::Case,
    text: crate::router::Text,
    threshold: f64,
) -> (String, f64) {
    let (module, score) = crate::router::rank(tools, descs, &case.request, text).swap_remove(0);
    (
        if score < threshold {
            "none".into()
        } else {
            module
        },
        score,
    )
}

/// `router-fit <cases> <names|full>`: step-one accuracy of the router with a decline threshold on
/// its best score, per kind, fitted on the even-numbered cases (ids sorted) and reported on the odd
/// ones. A step-one decision is right when an `act` or `ambiguous` case gets its first expected
/// module and a `none` case is declined.
pub fn router_fit(cases: &str, text: &str) -> Result<String, String> {
    let text = router_text(text)?;
    let (tools, mut cases) = load(cases)?;
    cases.sort_by(|a, b| a.id.cmp(&b.id));
    let step1 = std::fs::read_to_string("data/prompts/step1.txt").map_err(|e| e.to_string())?;
    let descs = crate::router::descriptions(&step1, &tools);
    let score = |half: usize, t: f64| -> Vec<(String, bool)> {
        cases
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 2 == half)
            .map(|(_, c)| {
                let (m, _) = router_pick(&tools, &descs, c, text, t);
                (c.kind.name().to_string(), m == c.module())
            })
            .collect()
    };
    let total = |v: &[(String, bool)]| v.iter().filter(|r| r.1).count();
    let mut out = String::from("threshold | fit half | held-out half (step-one decisions right)\n");
    let mut best = (0, 0.0);
    for i in 0..=40 {
        let t = f64::from(i) * 0.5;
        let (a, b) = (score(0, t), score(1, t));
        if total(&a) > best.0 {
            best = (total(&a), t);
        }
        out.push_str(&format!(
            "{t:>5.1} | {:>3} ({}) | {:>3} ({})\n",
            total(&a),
            per_kind(&a),
            total(&b),
            per_kind(&b)
        ));
    }
    let (a, b) = (score(0, 0.0), score(1, 0.0));
    let (c, d) = (score(0, best.1), score(1, best.1));
    out.push_str(&format!(
        "fitted threshold {:.1}: fit {} -> {}; held out {} -> {} ({})\n",
        best.1,
        total(&a),
        total(&c),
        total(&b),
        total(&d),
        per_kind(&d)
    ));
    Ok(out)
}

/// `router-eval <cases> <names|full> <threshold>`: the router alone at one threshold, on all cases and
/// on each half (cases sorted by id; even-numbered are the fit half, odd-numbered the held-out
/// half, as in `router-fit`): `act` cases with the right module first and in the top three,
/// `act` cases declined, `none` cases declined, `ambiguous` cases with the right module first.
pub fn router_eval(cases: &str, text: &str, threshold: &str) -> Result<String, String> {
    let text = router_text(text)?;
    let t: f64 = threshold.parse().map_err(|_| "threshold is a number")?;
    let (tools, mut cases) = load(cases)?;
    cases.sort_by(|a, b| a.id.cmp(&b.id));
    let step1 = std::fs::read_to_string("data/prompts/step1.txt").map_err(|e| e.to_string())?;
    let descs = crate::router::descriptions(&step1, &tools);
    let mut out = format!(
        "router text {}, threshold {t}\n",
        if text == crate::router::Text::Full {
            "full"
        } else {
            "names"
        }
    );
    for (label, half) in [
        ("all", None),
        ("fit half", Some(0)),
        ("held-out half", Some(1)),
    ] {
        // act total, act top-1, act top-3, act declined, none total, none declined, ambiguous total, ambiguous top-1 (not declined)
        let mut c = [0usize; 9];
        for (_, case) in cases
            .iter()
            .enumerate()
            .filter(|(i, _)| half.is_none_or(|h| i % 2 == h))
        {
            let ranked = crate::router::rank(&tools, &descs, &case.request, text);
            let declined = ranked[0].1 < t;
            let top1 = ranked[0].0 == case.module();
            let top3 = ranked.iter().take(3).any(|r| r.0 == case.module());
            match case.kind.name() {
                "act" => {
                    c[0] += 1;
                    c[1] += usize::from(top1);
                    c[2] += usize::from(top3);
                    c[3] += usize::from(declined);
                    c[8] += usize::from(top1 && !declined);
                }
                "none" => {
                    c[4] += 1;
                    c[5] += usize::from(declined);
                }
                _ => {
                    c[6] += 1;
                    c[7] += usize::from(top1 && !declined);
                }
            }
        }
        out.push_str(&format!(
            "{label:<14} act {}: top-1 {} top-3 {} wrongly declined {} right and kept {} | none {}: declined {} | ambiguous {}: right module and not declined {}\n",
            c[0], c[1], c[2], c[3], c[8], c[4], c[5], c[6], c[7]
        ));
    }
    Ok(out)
}

/// `router-misses <cases> <names|full> <threshold>`: every case the router gets wrong at the
/// threshold (an `act` or `ambiguous` case sent to another module or declined, a `none` case not
/// declined), with the half it is in and the scores of its top three modules.
pub fn router_misses(cases: &str, text: &str, threshold: &str) -> Result<String, String> {
    let text = router_text(text)?;
    let t: f64 = threshold.parse().map_err(|_| "threshold is a number")?;
    let (tools, mut cases) = load(cases)?;
    cases.sort_by(|a, b| a.id.cmp(&b.id));
    let step1 = std::fs::read_to_string("data/prompts/step1.txt").map_err(|e| e.to_string())?;
    let descs = crate::router::descriptions(&step1, &tools);
    let mut out = String::new();
    for (i, case) in cases.iter().enumerate() {
        let ranked = crate::router::rank(&tools, &descs, &case.request, text);
        let declined = ranked[0].1 < t;
        let class = match (case.kind.name(), declined, ranked[0].0 == case.module()) {
            ("none", false, _) => "none-not-declined",
            ("none", true, _) => continue,
            (_, true, _) => "declined",
            (_, false, false) => "wrong-module",
            _ => continue,
        };
        let top: Vec<String> = ranked
            .iter()
            .take(3)
            .map(|r| format!("{} {:.2}", r.0, r.1))
            .collect();
        out.push_str(&format!(
            "{class}\t{}\t{}\t{}\twant {}\t{}\t{}\n",
            case.kind.name(),
            if i % 2 == 0 { "fit" } else { "held" },
            case.id,
            case.module(),
            top.join(" | "),
            case.request
        ));
    }
    Ok(out)
}

/// `router-run <cases> <names|full> <threshold> <out>`: a step-one run made by the router alone
/// (no model), to be composed with an oracle run.
pub fn router_run(cases: &str, text: &str, threshold: &str, out: &str) -> Result<String, String> {
    use crate::run::{Header, Record, StepRecord};
    let text = router_text(text)?;
    let threshold: f64 = threshold.parse().map_err(|_| "threshold is a number")?;
    let (tools, cases) = load(cases)?;
    let step1 = std::fs::read_to_string("data/prompts/step1.txt").map_err(|e| e.to_string())?;
    let descs = crate::router::descriptions(&step1, &tools);
    let records = cases
        .iter()
        .map(|c| {
            let mut s = StepRecord::empty();
            s.answer =
                serde_json::json!({ "module": router_pick(&tools, &descs, c, text, threshold).0 })
                    .to_string();
            Record {
                id: c.id.clone(),
                module: c.module().to_string(),
                kind: c.kind.name().to_string(),
                verdict: Verdict::Invalid,
                step1: s,
                step2: None,
                gate: None,
            }
        })
        .collect();
    let run = Run {
        header: Header {
            model: "router".into(),
            strategy: format!("router[{threshold}]"),
            constrain: false,
            cases_sha256: String::new(),
            prompt_sha256: String::new(),
        },
        records,
    };
    run.write(std::path::Path::new(out))?;
    Ok(format!("wrote {out}\n"))
}

/// One argument that the grader would not accept, with its class (see `args_report`).
struct Miss {
    class: &'static str,
    param: String,
    got: Value,
    want: String,
}

fn squash(v: &Value) -> String {
    v.to_string()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The parameters of an answer that fail the case's matchers, each with a class.
fn misses(
    got: &crate::grade::Understood,
    args: &BTreeMap<String, crate::case::Matcher>,
    tool: &toolgen::Tool,
    request: &str,
) -> Vec<Miss> {
    use crate::gated::{grounded_text, is_enum};
    use crate::normalize::{matches, normalize_value, param_kind, ParamKind};
    let mut out = Vec::new();
    for p in &tool.params {
        let kind = param_kind(p);
        let given = got.args.get(&p.name).unwrap_or(&Value::Null);
        let miss = |class: &'static str, want: String| Miss {
            class,
            param: p.name.clone(),
            got: given.clone(),
            want,
        };
        let grounded = |v: &Value| match v {
            Value::String(s) => grounded_text(s, request, kind == ParamKind::Path),
            Value::Number(_) => request.chars().any(|c| c.is_ascii_digit()),
            Value::Array(a) => a
                .iter()
                .all(|x| x.as_str().is_some_and(|s| grounded_text(s, request, false))),
            _ => true,
        };
        match args.get(&p.name) {
            Some(m) if !matches(m, kind, given) => {
                let want = format!("{m:?}");
                let others_have = args
                    .iter()
                    .any(|(k, o)| *k != p.name && !given.is_null() && matches(o, kind, given));
                out.push(if given.is_null() {
                    miss("optional value the case requires is missing", want)
                } else if is_enum(&p.schema) || kind == ParamKind::Bool {
                    miss("wrong choice from a fixed list or flag", want)
                } else if others_have {
                    miss("value placed in the wrong field", want)
                } else if kind == ParamKind::Number {
                    miss("wrong number", want)
                } else if !matches!(given, Value::String(_)) {
                    miss("list or object value differs", want)
                } else {
                    let want_values: Vec<Value> = match m {
                        crate::case::Matcher::Exact(v) => vec![v.clone()],
                        crate::case::Matcher::AnyOf(v) | crate::case::Matcher::Set(v) => v.clone(),
                        crate::case::Matcher::Free => vec![],
                    };
                    let g = squash(given);
                    if want_values.iter().any(|w| {
                        let w = squash(w);
                        !g.is_empty() && !w.is_empty() && (g.contains(&w) || w.contains(&g))
                    }) {
                        miss("text almost right (one contains the other)", want)
                    } else if grounded(given) {
                        miss("text taken from the request, but the wrong piece", want)
                    } else {
                        miss("text not in the request (invented)", want)
                    }
                });
            }
            Some(_) => {}
            None if p.required => {}
            None => {
                let default = got.defaults.get(&p.name).unwrap_or(&Value::Null);
                if normalize_value(kind, given) != normalize_value(kind, default) {
                    out.push(miss(
                        if grounded(given) {
                            "extra optional argument, its value is in the request"
                        } else {
                            "extra optional argument, its value is not in the request"
                        },
                        "(not mentioned: must equal the default)".into(),
                    ));
                }
            }
        }
    }
    out
}

/// `args <oracle run> <cases>`: why the `wrong_arguments` cases of an oracle run fail. Every
/// failing argument of the closest accepted action gets a class; a case counts once per class it
/// has, and once as `only` when it has just that one. Three raw examples per class.
pub fn args_report(oracle: &str, cases: &str, examples: usize) -> Result<String, String> {
    use crate::grade::understand;
    let (tools, cases) = load(cases)?;
    let run = read(oracle)?;
    let mut classes: BTreeMap<&'static str, Vec<(String, usize, String)>> = BTreeMap::new();
    let (mut n, mut asked_other) = (0, 0);
    for r in run
        .records
        .iter()
        .filter(|r| r.verdict == Verdict::WrongArguments)
    {
        n += 1;
        let case = cases.iter().find(|c| c.id == r.id).ok_or("case missing")?;
        let answer = r.step2.as_ref().map_or("", |s| s.answer.as_str());
        let obj = extract_object(answer).unwrap_or(Value::Null);
        let Some(map) = obj.as_object() else { continue };
        if map.contains_key("ask") {
            asked_other += 1;
            classes
                .entry("asked another parameter than the case accepts")
                .or_default()
                .push((
                    r.id.clone(),
                    1,
                    format!("{} | asked {:?}", case.request, map["ask"]),
                ));
            continue;
        }
        let Some(got) = understand(&r.module, map, &tools) else {
            continue;
        };
        let Some(tool) = tools
            .iter()
            .find(|t| t.module == r.module && t.action == got.action)
        else {
            continue;
        };
        let best = case
            .expect
            .iter()
            .filter_map(|e| match e {
                crate::case::Expect::Act {
                    module,
                    action,
                    args,
                } if *module == r.module && *action == got.action => {
                    Some(misses(&got, args, tool, &case.request))
                }
                _ => None,
            })
            .min_by_key(Vec::len)
            .unwrap_or_default();
        let total = best.len();
        for m in best {
            classes.entry(m.class).or_default().push((
                r.id.clone(),
                total,
                format!(
                    "{} | {}: got {} want {}",
                    case.request, m.param, m.got, m.want
                ),
            ));
        }
    }
    let mut out = format!(
        "{oracle}: {n} wrong_arguments cases ({asked_other} asked a parameter the case does not accept)\nclass | cases with it | only that class\n"
    );
    let mut rows: Vec<_> = classes.iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (class, v) in &rows {
        let mut ids: Vec<&str> = v.iter().map(|x| x.0.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        out.push_str(&format!(
            "{class} | {} | {}\n",
            ids.len(),
            v.iter().filter(|x| x.1 == 1).count()
        ));
    }
    for (class, v) in &rows {
        out.push_str(&format!("\n{class}\n"));
        for (id, _, text) in v.iter().take(examples) {
            out.push_str(&format!("  {id}: {text}\n"));
        }
    }
    Ok(out)
}

/// `stepone <run>...`: what step one alone decided, per run: `act` cases whose module is the
/// first expected one, `none` cases declined, `ambiguous` cases that got the first expected
/// module, and answers that were not a module at all.
pub fn stepone(run: &str, more: &[&str]) -> Result<String, String> {
    let mut out =
        String::from("run | act module right | none declined | ambiguous module right | invalid\n");
    for path in std::iter::once(run).chain(more.iter().copied()) {
        let r = read(path)?;
        let count = |kind: &str, ok: &dyn Fn(&Record) -> bool| {
            let rows: Vec<&Record> = r.records.iter().filter(|x| x.kind == kind).collect();
            format!("{}/{}", rows.iter().filter(|x| ok(x)).count(), rows.len())
        };
        let right = |x: &Record| named(x).as_deref() == Some(x.module.as_str());
        out.push_str(&format!(
            "{path} | {} | {} | {} | {}\n",
            count("act", &right),
            count("none", &right),
            count("ambiguous", &right),
            r.records.iter().filter(|x| named(x).is_none()).count()
        ));
    }
    Ok(out)
}
