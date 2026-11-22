//! `evalrun gates ...`: the tables of the gate experiments, computed from run files.
//!
//! - `fit <run>`: the decline thresholds, fitted on the even-numbered cases (by id order) of a
//!   `two_step_gated` run without gates and reported on the odd-numbered ones.
//! - `pairs <a> <b>`: the same cases in two runs, per kind: passes in each, cases gained and lost.
//! - `steps <oracle run> <base run>`: the per-step accuracies.
//! - `order <base run> <reversed run>`: step-one decisions that changed.

use std::collections::BTreeMap;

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
        _ => Err("usage: evalrun gates fit <run> | pairs <a> <b> | steps <oracle> <base> | order <base> <reversed> | replay <run> <cases> <gates> <out>".into()),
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
            } else if let (true, Some(t)) = (gates.span, two.as_deref()) {
                if let Ok((graded, event)) = span_gate(t, &module, &case.request, &tools) {
                    info.events.extend(event);
                    two = Some(graded);
                }
            }
        }
        r.verdict = grade(case, &tools, &one, two.as_deref());
    }
    run.header.strategy = format!("replay[{spec}]");
    run.write(std::path::Path::new(out))?;
    Ok(format!("wrote {out}\n"))
}
