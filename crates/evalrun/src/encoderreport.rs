//! The fits and tables of `evalrun encoder report`: threshold fitted on half of the development
//! cases (the half is a hash of the case family, so near copies stay on one side), reported on
//! both halves. Pure functions of the score files; nothing here talks to a server.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use toolgen::ToolList;

use crate::case::{Case, CaseKind, Expect};
use crate::encoder::{items, limited, Choices, Item, Scores, Statements};
use crate::freeze::sha256_hex;
use crate::grade::module_names;
use crate::router::{descriptions, rank, Text};

/// The default of strategy `routed`: the router declines under this best score.
pub const ROUTER_THRESHOLD: f64 = 5.0;

/// Fit half: a hash of the family text, so the two halves never share a family.
pub fn is_fit(family: &str) -> bool {
    u8::from_str_radix(&sha256_hex(family.as_bytes())[..2], 16).is_ok_and(|b| b % 2 == 0)
}

/// Thresholds worth trying for these values: under all, between neighbours, over all.
pub fn cut_points(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v.dedup();
    let mut out = vec![v.first().map_or(0.0, |x| x - 1.0)];
    out.extend(v.windows(2).map(|w| (w[0] + w[1]) / 2.0));
    out.push(v.last().map_or(0.0, |x| x + 1.0));
    out
}

/// The cut with the best objective; of equal ones the middle of the run, so the threshold sits
/// away from both edges. `None` objective means not allowed.
pub fn pick(cuts: &[f64], objective: impl Fn(f64) -> Option<i64>) -> f64 {
    let values: Vec<Option<i64>> = cuts.iter().map(|&c| objective(c)).collect();
    let best = values.iter().flatten().max();
    let hits: Vec<usize> = values
        .iter()
        .enumerate()
        .filter(|(_, v)| v.as_ref() == best && best.is_some())
        .map(|(i, _)| i)
        .collect();
    match hits.get(hits.len() / 2) {
        Some(&i) => cuts[i],
        None => cuts[0],
    }
}

fn ms(v: &[f64]) -> String {
    if v.is_empty() {
        "-".into()
    } else {
        format!("{:.1}", median(v))
    }
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(s.len() / 2).copied().unwrap_or(f64::NAN)
}

/// One development case with what every table needs of it.
#[derive(Clone)]
struct Row<'a> {
    case: &'a Case,
    fit: bool,
    /// Modules ranked by the keyword router, best first.
    router: Vec<(String, f64)>,
}

impl Row<'_> {
    fn kind(&self) -> CaseKind {
        self.case.kind
    }
    fn gold(&self) -> &str {
        self.case.module()
    }
    /// The router passes the request (does not decline).
    fn passes(&self) -> bool {
        self.router[0].1 >= ROUTER_THRESHOLD
    }
}

/// Counts of one half for the two kinds that keep a module.
#[derive(Default)]
struct Counts {
    n: [usize; 3],
    /// Declined, by kind (act, none, ambiguous).
    declined: [usize; 3],
    /// Not declined and the module is right, by kind.
    right: [usize; 3],
    /// The best module is the right one, whether or not the request is declined.
    top: [usize; 3],
}

fn slot(k: CaseKind) -> usize {
    match k {
        CaseKind::Act => 0,
        CaseKind::NoAction => 1,
        CaseKind::Ambiguous => 2,
    }
}

/// Per action: the index of its module in `modules`.
fn action_modules(tools: &ToolList, modules: &[String]) -> Vec<usize> {
    tools
        .iter()
        .map(|t| modules.iter().position(|m| *m == t.module).unwrap_or(0))
        .collect()
}

/// Best score per module of one case's action scores.
fn module_best(scores: &[f64], of: &[usize], n: usize) -> Vec<f64> {
    let mut out = vec![f64::NEG_INFINITY; n];
    for (s, &m) in scores.iter().zip(of) {
        out[m] = out[m].max(*s);
    }
    out
}

fn argmax(v: &[f64]) -> usize {
    v.iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(i, _)| i)
}

fn frac(a: usize, b: usize) -> String {
    format!("{a}/{b}")
}

/// The rows a score file has scores for (all of them unless it is a subsample).
fn subset<'a>(rows: &[Row<'a>], s: &Scores) -> Vec<Row<'a>> {
    rows.iter()
        .filter(|r| s.cases.contains_key(&r.case.id))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Use 1: decline

/// Rows of the first table: the keyword router alone, per half.
fn router_counts(rows: &[Row<'_>], fit: bool) -> Counts {
    let mut c = Counts::default();
    for r in rows.iter().filter(|r| r.fit == fit) {
        let k = slot(r.kind());
        c.n[k] += 1;
        c.top[k] += usize::from(r.router[0].0 == r.gold());
        if r.passes() {
            c.right[k] += usize::from(r.router[0].0 == r.gold());
        } else {
            c.declined[k] += 1;
        }
    }
    c
}

/// Decline by meaning, behind the router: the router passes a request, the encoder declines it
/// when its best score among the actions of the router's module is under `t`.
fn gate_counts(
    rows: &[Row<'_>],
    s: &Scores,
    modules: &[String],
    of: &[usize],
    fit: bool,
    t: f64,
) -> Counts {
    let mut c = router_counts(rows, fit);
    for r in rows.iter().filter(|r| r.fit == fit && r.passes()) {
        let k = slot(r.kind());
        let best = gate_score(r, s, modules, of);
        if best < t {
            c.declined[k] += 1;
            c.right[k] -= usize::from(r.router[0].0 == r.gold());
        }
    }
    c
}

fn gate_score(r: &Row<'_>, s: &Scores, modules: &[String], of: &[usize]) -> f64 {
    let mb = module_best(&s.cases[&r.case.id], of, modules.len());
    let m = modules
        .iter()
        .position(|x| *x == r.router[0].0)
        .unwrap_or(0);
    mb[m]
}

fn use1_gate(rows: &[Row<'_>], s: &Scores, modules: &[String], of: &[usize], out: &mut String) {
    let passed: Vec<(&Row<'_>, f64)> = rows
        .iter()
        .filter(|r| r.passes())
        .map(|r| (r, gate_score(r, s, modules, of)))
        .collect();
    let fit_rows: Vec<&(&Row<'_>, f64)> = passed.iter().filter(|(r, _)| r.fit).collect();
    let cuts = cut_points(fit_rows.iter().map(|(_, x)| *x).collect());
    let keep = fit_rows
        .iter()
        .filter(|(r, _)| r.kind() != CaseKind::NoAction)
        .count();
    let objective = |t: f64| -> Option<i64> {
        let ok = fit_rows
            .iter()
            .filter(|(r, x)| (r.kind() == CaseKind::NoAction) == (*x < t))
            .count();
        Some(ok as i64)
    };
    let capped = |t: f64| -> Option<i64> {
        let lost = fit_rows
            .iter()
            .filter(|(r, x)| r.kind() != CaseKind::NoAction && *x < t)
            .count();
        (lost * 50 <= keep).then(|| {
            fit_rows
                .iter()
                .filter(|(r, x)| r.kind() == CaseKind::NoAction && *x < t)
                .count() as i64
        })
    };
    for (rule, t) in [
        ("best accuracy", pick(&cuts, objective)),
        ("at most 2% of act and ambiguous lost", pick(&cuts, capped)),
    ] {
        for fit in [true, false] {
            let base = router_counts(rows, fit);
            let c = gate_counts(rows, s, modules, of, fit, t);
            let _ = writeln!(
                out,
                "| {} | {rule} | {t:.4} | {} | none {} -> {} of {} | act {} -> {} of {} | ambiguous {} -> {} of {} |",
                s.model,
                if fit { "fit" } else { "held out" },
                base.declined[1], c.declined[1], c.n[1],
                base.declined[0], c.declined[0], c.n[0],
                base.declined[2], c.declined[2], c.n[2],
            );
        }
    }
}

/// The encoder alone, over all actions: the module of the best action, declined under `t`.
fn alone_counts(
    rows: &[Row<'_>],
    s: &Scores,
    modules: &[String],
    of: &[usize],
    fit: bool,
    t: f64,
) -> Counts {
    let mut c = Counts::default();
    for r in rows.iter().filter(|r| r.fit == fit) {
        let k = slot(r.kind());
        let sc = &s.cases[&r.case.id];
        let best = argmax(sc);
        c.n[k] += 1;
        c.top[k] += usize::from(modules[of[best]] == r.gold());
        if sc[best] < t {
            c.declined[k] += 1;
        } else {
            c.right[k] += usize::from(modules[of[best]] == r.gold());
        }
    }
    c
}

fn use1_alone(rows: &[Row<'_>], s: &Scores, modules: &[String], of: &[usize], out: &mut String) {
    let fit_rows: Vec<&Row<'_>> = rows.iter().filter(|r| r.fit).collect();
    let tops: Vec<(f64, bool)> = fit_rows
        .iter()
        .map(|r| {
            let sc = &s.cases[&r.case.id];
            let b = argmax(sc);
            (sc[b], modules[of[b]] == r.gold())
        })
        .collect();
    let cuts = cut_points(tops.iter().map(|t| t.0).collect());
    let objective = |t: f64| -> Option<i64> {
        let ok = fit_rows
            .iter()
            .zip(&tops)
            .filter(|(r, (x, right))| match r.kind() {
                CaseKind::NoAction => *x < t,
                _ => *x >= t && *right,
            })
            .count();
        Some(ok as i64)
    };
    let t = pick(&cuts, objective);
    for fit in [true, false] {
        let c = alone_counts(rows, s, modules, of, fit, t);
        let _ = writeln!(
            out,
            "| {} | {t:.4} | {} | {} | {} | {} |",
            s.model,
            if fit { "fit" } else { "held out" },
            format_args!(
                "act right {} (module right before the threshold {}), declined {}",
                frac(c.right[0], c.n[0]),
                c.top[0],
                c.declined[0]
            ),
            format_args!("none declined {}", frac(c.declined[1], c.n[1])),
            format_args!(
                "ambiguous right {} (before the threshold {}), declined {}",
                frac(c.right[2], c.n[2]),
                c.top[2],
                c.declined[2]
            ),
        );
    }
}

/// One line: how often the best of all actions is the expected action of an `act` case.
fn action_pick(rows: &[Row<'_>], s: &Scores) -> String {
    let (mut n, mut top1, mut top3, mut bare, mut bare_right) = (0, 0, 0, 0, 0);
    for r in rows.iter().filter(|r| r.kind() == CaseKind::Act) {
        let Some(Expect::Act {
            module,
            action,
            args,
        }) = r.case.expect.first()
        else {
            continue;
        };
        let want = format!("{module}/{action}");
        let sc = &s.cases[&r.case.id];
        let mut order: Vec<usize> = (0..sc.len()).collect();
        order.sort_by(|&a, &b| sc[b].total_cmp(&sc[a]));
        let right = s.actions[order[0]] == want;
        n += 1;
        top1 += usize::from(right);
        top3 += usize::from(order.iter().take(3).any(|&i| s.actions[i] == want));
        if args.is_empty() {
            bare += 1;
            bare_right += usize::from(right);
        }
    }
    format!(
        "| {} | {top1}/{n} | {bare_right}/{bare} | {top3}/{n} |\n",
        s.model
    )
}

// ---------------------------------------------------------------------------------------------
// Use 3: ties

fn use3(rows: &[Row<'_>], s: &Scores, modules: &[String], of: &[usize], out: &mut String) {
    // Cases with a module to find; the two best modules of the router, close when the second
    // scores at least `ratio` of the first.
    let known: Vec<&Row<'_>> = rows
        .iter()
        .filter(|r| r.kind() != CaseKind::NoAction && r.passes())
        .collect();
    let tie =
        |r: &Row<'_>, ratio: f64| r.router.len() > 1 && r.router[1].1 >= ratio * r.router[0].1;
    // Encoder choice between the two: (picks second, margin).
    let choose = |r: &Row<'_>| -> (bool, f64) {
        let mb = module_best(&s.cases[&r.case.id], of, modules.len());
        let at = |m: &str| mb[modules.iter().position(|x| x == m).unwrap_or(0)];
        let (a, b) = (at(&r.router[0].0), at(&r.router[1].0));
        (b > a, (a - b).abs())
    };
    let ratios = [0.6, 0.7, 0.8, 0.9, 0.95];
    let gain = |ratio: f64, fit: bool| -> i64 {
        known
            .iter()
            .filter(|r| r.fit == fit && tie(r, ratio))
            .map(|r| {
                let second = r.router[1].0 == r.gold();
                let first = r.router[0].0 == r.gold();
                let (picks_second, _) = choose(r);
                i64::from(picks_second == second && (second || first)) - i64::from(first)
            })
            .sum()
    };
    let best = ratios
        .iter()
        .copied()
        .max_by_key(|&r| (gain(r, true), -((r * 100.0) as i64)))
        .unwrap_or(0.8);
    let margins: Vec<f64> = known
        .iter()
        .filter(|r| r.fit && tie(r, best))
        .map(|r| choose(r).1)
        .collect();
    let abstain_below = median(&margins);
    for fit in [true, false] {
        let set: Vec<&&Row<'_>> = known
            .iter()
            .filter(|r| r.fit == fit && tie(r, best))
            .collect();
        let n = set.len();
        let in_two = set
            .iter()
            .filter(|r| r.router[0].0 == r.gold() || r.router[1].0 == r.gold())
            .count();
        let router_right = set.iter().filter(|r| r.router[0].0 == r.gold()).count();
        let enc_right = set
            .iter()
            .filter(|r| {
                let (second, _) = choose(r);
                r.router[usize::from(second)].0 == r.gold()
            })
            .count();
        let (mut right, mut wrong, mut tied) = (0, 0, 0);
        for r in &set {
            let (second, margin) = choose(r);
            if margin < abstain_below {
                tied += 1;
            } else if r.router[usize::from(second)].0 == r.gold() {
                right += 1;
            } else {
                wrong += 1;
            }
        }
        let _ = writeln!(
            out,
            "| {} | {} | {best} | {n} | {in_two} | {router_right} | {enc_right} | {right} right, {wrong} wrong, {tied} called a tie (margin under {abstain_below:.4}) |",
            s.model,
            if fit { "fit" } else { "held out" },
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Use 2: is the flag stated

/// `(gold, predicted)` of one item; `None` is "not stated".
type Decision = (Option<String>, Option<String>);

#[derive(Default, Debug, PartialEq)]
pub struct FlagCounts {
    pub stated: usize,
    pub stated_right: usize,
    pub stated_wrong_value: usize,
    pub false_asks: usize,
    pub absent: usize,
    pub detected: usize,
}

pub fn flag_counts(ds: &[Decision]) -> FlagCounts {
    let mut c = FlagCounts::default();
    for (gold, pred) in ds {
        match gold {
            Some(g) => {
                c.stated += 1;
                match pred {
                    Some(p) if p == g => c.stated_right += 1,
                    Some(_) => c.stated_wrong_value += 1,
                    None => c.false_asks += 1,
                }
            }
            None => {
                c.absent += 1;
                c.detected += usize::from(pred.is_none());
            }
        }
    }
    c
}

fn flag_row(label: &str, half: &str, c: &FlagCounts, out: &mut String) {
    let _ = writeln!(
        out,
        "| {label} | {half} | {} | {} | {} | {} | {} |",
        frac(c.stated_right, c.stated),
        c.stated_wrong_value,
        c.false_asks,
        frac(c.detected, c.absent),
        frac(c.stated_right + c.detected, c.stated + c.absent),
    );
}

/// The best value of an item and its margin over the best not-stated statement.
fn best_value(it: &Item, st: &Statements, sc: &[f64]) -> (String, f64, f64) {
    let owners = st.owners();
    let mut best: Option<(usize, f64)> = None;
    let mut ns = f64::NEG_INFINITY;
    for (s, o) in sc.iter().zip(&owners) {
        match o {
            Some(v) if it.allowed.contains(&st.values[*v].value) => {
                if best.is_none_or(|(_, b)| *s > b) {
                    best = Some((*v, *s));
                }
            }
            Some(_) => {}
            None => ns = ns.max(*s),
        }
    }
    let (v, b) = best.unwrap_or((0, f64::NEG_INFINITY));
    (st.values[v].value.clone(), b, ns)
}

#[derive(Clone, Copy)]
enum Method {
    /// Never ask: the value with the best score.
    ArgmaxOnly,
    /// Not stated when the best value beats the best not-stated statement by less than tau.
    Margin,
    /// Not stated when the best value scores under tau.
    Floor,
}

fn decide(m: Method, tau: f64, (value, best, ns): &(String, f64, f64)) -> Option<String> {
    let ask = match m {
        Method::ArgmaxOnly => false,
        Method::Margin => best - ns < tau,
        Method::Floor => *best < tau,
    };
    (!ask).then(|| value.clone())
}

fn use2(
    list: &[(&Item, bool)],
    s: &Scores,
    statements: &BTreeMap<String, Statements>,
    out: &mut String,
) {
    let prepared: Vec<(&Item, bool, (String, f64, f64))> = list
        .iter()
        .filter_map(|(it, fit)| {
            let sc = s.items.get(&it.id)?;
            Some((*it, *fit, best_value(it, &statements[&it.param], sc)))
        })
        .collect();
    for (name, method) in [
        ("argmax, never asks", Method::ArgmaxOnly),
        ("margin to not-stated", Method::Margin),
        ("floor on best value", Method::Floor),
    ] {
        let key = |p: &(String, f64, f64)| match method {
            Method::Margin => p.1 - p.2,
            _ => p.1,
        };
        let fit_items: Vec<&(&Item, bool, (String, f64, f64))> =
            prepared.iter().filter(|p| p.1).collect();
        let cuts = cut_points(fit_items.iter().map(|p| key(&p.2)).collect());
        let objective = |tau: f64| -> Option<i64> {
            let ds: Vec<Decision> = fit_items
                .iter()
                .map(|p| (p.0.gold.clone(), decide(method, tau, &p.2)))
                .collect();
            let c = flag_counts(&ds);
            Some((c.stated_right + c.detected) as i64)
        };
        let tau = if matches!(method, Method::ArgmaxOnly) {
            0.0
        } else {
            pick(&cuts, objective)
        };
        for fit in [true, false] {
            let ds: Vec<Decision> = prepared
                .iter()
                .filter(|p| p.1 == fit)
                .map(|p| (p.0.gold.clone(), decide(method, tau, &p.2)))
                .collect();
            let label = if matches!(method, Method::ArgmaxOnly) {
                format!("{} / {name}", s.model)
            } else {
                format!("{} / {name} (tau {tau:.4})", s.model)
            };
            flag_row(
                &label,
                if fit { "fit" } else { "held out" },
                &flag_counts(&ds),
                out,
            );
        }
    }
}

fn use2_choices(
    list: &[(&Item, bool)],
    c: &Choices,
    statements: &BTreeMap<String, Statements>,
    out: &mut String,
) {
    for fit in [true, false] {
        let ds: Vec<Decision> = list
            .iter()
            .filter(|(_, f)| *f == fit)
            .filter_map(|(it, _)| {
                let label = c.answers.get(&it.id)?;
                let st = &statements[&it.param];
                let pred = st
                    .values
                    .iter()
                    .find(|v| &v.label == label)
                    .map(|v| v.value.clone());
                Some((it.gold.clone(), pred))
            })
            .collect();
        flag_row(
            &format!("{} (forced answer)", c.model),
            if fit { "fit" } else { "held out" },
            &flag_counts(&ds),
            out,
        );
    }
}

// ---------------------------------------------------------------------------------------------

/// All tables, as markdown.
pub fn report(
    scores: &[Scores],
    choices: &[Choices],
    cases: &[Case],
    tools: &ToolList,
    statements: &BTreeMap<String, Statements>,
    step1: &str,
) -> String {
    let descs = descriptions(step1, tools);
    let modules = module_names(tools);
    let of = action_modules(tools, &modules);
    let rows: Vec<Row<'_>> = cases
        .iter()
        .map(|case| Row {
            case,
            fit: is_fit(&case.family),
            router: rank(tools, &descs, &case.request, Text::Full),
        })
        .collect();
    let item_list = items(cases, tools, statements);
    let fit_of: BTreeMap<&str, bool> = cases
        .iter()
        .map(|c| (c.id.as_str(), is_fit(&c.family)))
        .collect();
    let list: Vec<(&Item, bool)> = item_list
        .iter()
        .map(|i| (i, fit_of[i.id.split('#').next().unwrap_or("")]))
        .collect();
    let mut out = String::new();
    let count = |fit: bool, kind: CaseKind| {
        rows.iter()
            .filter(|r| r.fit == fit && r.kind() == kind)
            .count()
    };
    let _ = writeln!(
        out,
        "Cases: fit half {} act, {} none, {} ambiguous; held-out half {} act, {} none, {} ambiguous.\nFlag items: fit {} stated and {} not stated; held out {} stated and {} not stated.\n",
        count(true, CaseKind::Act), count(true, CaseKind::NoAction), count(true, CaseKind::Ambiguous),
        count(false, CaseKind::Act), count(false, CaseKind::NoAction), count(false, CaseKind::Ambiguous),
        list.iter().filter(|(i, f)| *f && i.gold.is_some()).count(),
        list.iter().filter(|(i, f)| *f && i.gold.is_none()).count(),
        list.iter().filter(|(i, f)| !*f && i.gold.is_some()).count(),
        list.iter().filter(|(i, f)| !*f && i.gold.is_none()).count(),
    );
    out.push_str("### Use 1a: decline behind the keyword router\n\n| model | rule | threshold | half | none declined (router -> router + encoder) | act wrongly declined | ambiguous wrongly declined |\n|---|---|---|---|---|---|---|\n");
    for s in scores {
        use1_gate(&subset(&rows, s), s, &modules, &of, &mut out);
    }
    out.push_str("\n### Use 1b: the encoder alone over all 142 actions\n\n| model | threshold | half | act | none | ambiguous |\n|---|---|---|---|---|---|\n");
    for half in [true, false] {
        let c = router_counts(&rows, half);
        let _ = writeln!(
            out,
            "| keyword router | 5.0 | {} | act right {} (module right before the threshold {}), declined {} | none declined {} | ambiguous right {} (before the threshold {}), declined {} |",
            if half { "fit" } else { "held out" },
            frac(c.right[0], c.n[0]), c.top[0], c.declined[0], frac(c.declined[1], c.n[1]), frac(c.right[2], c.n[2]), c.top[2], c.declined[2],
        );
    }
    for s in scores {
        let sub = subset(&rows, s);
        if sub.len() < rows.len() {
            for half in [true, false] {
                let c = router_counts(&sub, half);
                let _ = writeln!(out, "| keyword router on the {} cases of {} | 5.0 | {} | act right {} (module right before the threshold {}), declined {} | none declined {} | ambiguous right {} (before the threshold {}), declined {} |", sub.len(), s.model, if half { "fit" } else { "held out" }, frac(c.right[0], c.n[0]), c.top[0], c.declined[0], frac(c.declined[1], c.n[1]), frac(c.right[2], c.n[2]), c.top[2], c.declined[2]);
            }
        }
        use1_alone(&sub, s, &modules, &of, &mut out);
    }
    out.push_str("\n### Use 2: is the flag stated\n\n| model / method | half | stated, value right | stated, wrong value | false asks | not stated, detected | all right |\n|---|---|---|---|---|---|---|\n");
    for s in scores {
        use2(&list, s, &limited(statements, s.statements), &mut out);
    }
    for c in choices {
        use2_choices(&list, c, statements, &mut out);
    }
    out.push_str("\n### Use 3: routing ties\n\n| model | half | closeness | ties | right module among the two | router right | encoder right | encoder with tie call |\n|---|---|---|---|---|---|---|---|\n");
    for s in scores {
        use3(&subset(&rows, s), s, &modules, &of, &mut out);
    }
    out.push_str("\n### Could the encoder replace the model call: top action over all actions\n\n| model | act cases, action right (of the cases scored) | of those, actions without parameters | acceptable: right action in the best 3 |\n|---|---|---|---|\n");
    for s in scores {
        out.push_str(&action_pick(&subset(&rows, s), s));
    }
    out.push_str("\n### Time of one decision (milliseconds, median of single calls)\n\n| model | kind | startup | request | request vs one module | request vs one parameter |\n|---|---|---|---|---|---|\n");
    for s in scores {
        let t = &s.timing;
        let _ = writeln!(
            out,
            "| {} | {} | {:.0} | {} | {} | {} |",
            s.model,
            s.kind,
            t.startup_ms,
            ms(&t.request_ms),
            ms(&t.module_ms),
            ms(&t.param_ms)
        );
    }
    out
}
