//! Integrity checks of the test set (acceptance scenario 3) and the family computation.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Map, Value};
use toolgen::{Tool, ToolList};
use ursine_api::Action;

use crate::case::{parse_case, Case, CaseKind, Expect, Matcher};
use crate::grade::{clean_action, module_names};
use crate::normalize::{normalize_request, normalize_value, param_kind, request_slug, ParamKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ViolationKind {
    /// A line that is not a case, or a case with a wrong shape or matcher.
    Malformed,
    /// A module, action or parameter that is not in the tool list.
    UnknownName,
    /// The expected action (a representative instance of its matchers) does not deserialize
    /// into `ursine_api::Action`.
    NotDeserializable,
    /// Two cases with one `id` in one file.
    DuplicateId,
    /// The stored `family` differs from the computed one.
    StoredFamilyMismatch,
    FamilyInBothFiles,
    /// Same module, action and target template in both files.
    TemplateInBothFiles,
    /// Same module and action, template word sets with Jaccard similarity 0.8 or more.
    TemplateTooSimilar,
    /// The same normalized request (words sorted) in both files.
    RequestInBothFiles,
    /// Request word sets with Jaccard similarity 0.8 or more.
    RequestTooSimilar,
    /// Total, `act`, `none` or `ambiguous` count differs from the shares.
    WrongCount,
    /// A module has fewer `act` cases than its minimum.
    ActBelowMinimum,
    /// A module's `act` count differs from [`act_allocation`].
    ActAllocationMismatch,
    /// A module with a required-argument action has fewer `ambiguous` cases than the minimum.
    AmbiguousBelowMinimum,
    /// A module with a non-read-only action has no `act` case.
    ModuleWithoutAct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub kind: ViolationKind,
    pub detail: String,
}

fn violation(kind: ViolationKind, detail: impl Into<String>) -> Violation {
    Violation {
        kind,
        detail: detail.into(),
    }
}

/// The size rule of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shares {
    pub total: usize,
    pub act: usize,
    pub none: usize,
    pub ambiguous: usize,
    /// Minimum `act` cases per module (every module of the tool list); `None` for no minimum.
    pub min_act_per_module: Option<usize>,
    /// The `act` count of every module must equal [`act_allocation`] (needs a minimum).
    pub proportional: bool,
    /// Minimum `ambiguous` cases per module that has a required argument.
    pub min_ambiguous_per_module: usize,
}

/// `test.jsonl`: 596 cases, 370 act, 100 none, 126 ambiguous; at least 10 act per module; at least 2
/// ambiguous per module with a required argument. The 350 act cases of the first plan were spread
/// over the modules in proportion to their actions; the 20 added on 2026-11-23 (cases that carry a
/// cue for the manager or the radio, next to the module asks) are not, so the proportion is no
/// longer checked (amendment 2026-11-23 of the plan).
pub const TEST_SHARES: Shares = Shares {
    total: 596,
    act: 370,
    none: 100,
    ambiguous: 126,
    min_act_per_module: Some(10),
    proportional: false,
    min_ambiguous_per_module: 2,
};

/// `dev.jsonl`: 388 cases, 159 act, 100 none, 129 ambiguous; at least 1 ambiguous per module with a
/// required argument. No per-module `act` minimum beyond [`check_shares`]'s `ModuleWithoutAct`.
pub const DEV_SHARES: Shares = Shares {
    total: 388,
    act: 159,
    none: 100,
    ambiguous: 129,
    min_act_per_module: None,
    proportional: false,
    min_ambiguous_per_module: 1,
};

fn tool_of<'a>(tools: &'a ToolList, module: &str, action: &str) -> Option<&'a Tool> {
    tools
        .iter()
        .find(|t| t.module == module && t.action == action)
}

/// The values that satisfy the matcher, for the deserialization check: each `any_of` spelling.
fn representatives(m: &Matcher) -> Vec<Value> {
    match m {
        Matcher::Exact(v) => vec![v.clone()],
        Matcher::AnyOf(vs) => vs.clone(),
        Matcher::Free => vec![Value::from("x")],
        Matcher::Set(vs) => vec![Value::Array(vs.clone())],
    }
}

/// Names, shapes and values of one case against the tool list.
fn check_case(case: &Case, tools: &ToolList) -> Vec<Violation> {
    let mut out = Vec::new();
    let id = &case.id;
    let modules = module_names(tools);
    let known_modules = &modules;
    for e in &case.expect {
        match e {
            Expect::Decline => {}
            Expect::AskModule { modules } => {
                for module in modules.iter().filter(|m| !known_modules.contains(m)) {
                    out.push(violation(
                        ViolationKind::UnknownName,
                        format!("{id}: no module {module}"),
                    ));
                }
            }
            Expect::Ask { module, ask } => {
                if !modules.contains(module) {
                    out.push(violation(
                        ViolationKind::UnknownName,
                        format!("{id}: no module {module}"),
                    ));
                    continue;
                }
                for name in ask {
                    let known = tools
                        .iter()
                        .filter(|t| t.module == *module)
                        .flat_map(|t| &t.params)
                        .any(|p| p.name == *name);
                    if !known {
                        out.push(violation(
                            ViolationKind::UnknownName,
                            format!("{id}: module {module} has no parameter {name}"),
                        ));
                    }
                }
            }
            Expect::Act {
                module,
                action,
                args,
            } => {
                let Some(tool) = tool_of(tools, module, action) else {
                    out.push(violation(
                        ViolationKind::UnknownName,
                        format!("{id}: module {module} has no action {action}"),
                    ));
                    continue;
                };
                let mut unknown = false;
                for name in args.keys() {
                    if !tool.params.iter().any(|p| p.name == *name) {
                        unknown = true;
                        out.push(violation(
                            ViolationKind::UnknownName,
                            format!("{id}: action {action} has no parameter {name}"),
                        ));
                    }
                }
                for p in tool.params.iter().filter(|p| p.required) {
                    if !args.contains_key(&p.name) {
                        out.push(violation(
                            ViolationKind::Malformed,
                            format!(
                                "{id}: the case does not mention the required parameter {}",
                                p.name
                            ),
                        ));
                    }
                }
                if unknown {
                    continue;
                }
                // One call per spelling: every value an `any_of` lists must deserialize.
                let width = args
                    .values()
                    .map(|m| representatives(m).len())
                    .max()
                    .unwrap_or(1);
                for i in 0..width {
                    let mut call = Map::new();
                    call.insert("action".into(), Value::from(action.as_str()));
                    for (name, m) in args {
                        let vs = representatives(m);
                        call.insert(name.clone(), vs[i.min(vs.len() - 1)].clone());
                    }
                    let refused = if tool.recipe {
                        toolgen::check_recipe_call(tool, &call).err()
                    } else {
                        serde_json::from_value::<Action>(clean_action(tool, &call)).err().map(|e| e.to_string())
                    };
                    if let Some(e) = refused {
                        out.push(violation(
                            ViolationKind::NotDeserializable,
                            format!("{id}: {e}"),
                        ));
                    }
                }
            }
        }
    }
    out
}

/// Parse and check a whole cases file against the tool list: every line parses, every matcher is
/// well formed, module, action and parameter names exist, the expected action (each `exact` value,
/// each `any_of` value, `set` as the array, `free` as `"x"`) deserializes into
/// `ursine_api::Action`, an ask names a parameter of its module, and ids are unique in the file.
/// Beyond the plan: an `act` case must mention every required parameter of its action (a
/// parameter without a matcher would accept any value).
pub fn check_file(text: &str, tools: &ToolList) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    for (n, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        match parse_case(line) {
            Err(e) => out.push(violation(
                ViolationKind::Malformed,
                format!("line {}: {e}", n + 1),
            )),
            Ok(case) => {
                if !ids.insert(case.id.clone()) {
                    out.push(violation(
                        ViolationKind::DuplicateId,
                        format!("line {}: id {} is used twice", n + 1, case.id),
                    ));
                }
                out.extend(check_case(&case, tools));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Families and templates

/// Where a case sits before the union of spellings.
enum Head {
    /// The family is complete (a decline, an ask, no identifying parameter, a free matcher).
    Plain(String),
    /// `<module>/<action>/<smallest spelling of the joined cases>`.
    Spelled {
        module: String,
        action: String,
        spellings: Vec<String>,
    },
}

fn spelling(kind: ParamKind, v: &Value) -> String {
    match normalize_value(kind, v) {
        Value::String(s) => s,
        other => other.to_string(),
    }
}

/// The parameter the family of an action was named by when the case files were frozen, where
/// ursine has since made it optional (so the tool list no longer calls it identifying). A family
/// is a label that keeps near copies on one side of the split: it must not move with ursine.
const FAMILY_KEYS: &[(&str, &str)] = &[
    ("upgrade_nix", "all"),
    ("list_flatpak", "system"),
    ("list_flatpak_updates", "system"),
    ("update_flatpak", "system"),
    ("remove_flatpak_orphans", "system"),
];

fn head(case: &Case, tools: &ToolList) -> Head {
    let slug = request_slug(&case.request);
    match case.expect.first() {
        None | Some(Expect::Decline) => Head::Plain(format!("none/{slug}")),
        Some(Expect::AskModule { modules }) => {
            Head::Plain(format!("ask_module/{}/{slug}", modules.join("+")))
        }
        Some(Expect::Ask { module, ask }) => {
            let mut names = ask.clone();
            names.sort();
            Head::Plain(format!("{module}/ask-{}/{slug}", names.join("+")))
        }
        Some(Expect::Act {
            module,
            action,
            args,
        }) => {
            // No identifying value: the request slug keeps different wordings apart; leaks
            // between the files are caught by the template and request checks of `check_split`.
            let tool = tool_of(tools, module, action);
            // the label keeps the name the action had when the files were frozen
            let action = toolgen::legacy_name(action);
            let dash = || Head::Plain(format!("{module}/{action}/-/{slug}"));
            let Some(tool) = tool else {
                return dash();
            };
            let frozen = FAMILY_KEYS.iter().find(|(a, _)| *a == tool.action);
            let Some(param) = frozen
                .map(|(_, p)| *p)
                .or(tool.identifying.as_deref())
                .and_then(|name| tool.params.iter().find(|p| p.name == name))
            else {
                return dash();
            };
            let kind = param_kind(param);
            let spellings = match args.get(&param.name) {
                None => return dash(),
                Some(Matcher::Free) => {
                    return Head::Plain(format!("{module}/{action}/free/{slug}"));
                }
                Some(Matcher::Exact(v)) => vec![spelling(kind, v)],
                Some(Matcher::AnyOf(vs)) => vs.iter().map(|v| spelling(kind, v)).collect(),
                Some(Matcher::Set(vs)) => {
                    let mut members: Vec<String> = vs.iter().map(|v| spelling(kind, v)).collect();
                    members.sort();
                    vec![members.join(",")]
                }
            };
            Head::Spelled {
                module: module.clone(),
                action: action.to_string(),
                spellings,
            }
        }
    }
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Family and the spellings of the whole intent, per case.
struct Analysis {
    family: String,
    /// Normalized request words replaced in the template; empty for a plain family.
    spellings: Vec<String>,
}

fn analyse(cases: &[Case], tools: &ToolList) -> Vec<Analysis> {
    let heads: Vec<Head> = cases.iter().map(|c| head(c, tools)).collect();
    // Union and find over (module, action, spelling); a case joins all of its spellings.
    let mut index: HashMap<(&str, &str, &str), usize> = HashMap::new();
    let mut keys: Vec<(&str, &str, &str)> = Vec::new();
    let mut parent: Vec<usize> = Vec::new();
    for h in &heads {
        let Head::Spelled {
            module,
            action,
            spellings,
        } = h
        else {
            continue;
        };
        let mut first: Option<usize> = None;
        for s in spellings {
            let key = (module.as_str(), action.as_str(), s.as_str());
            let id = *index.entry(key).or_insert_with(|| {
                keys.push(key);
                parent.push(parent.len());
                parent.len() - 1
            });
            match first {
                None => first = Some(id),
                Some(f) => {
                    let (a, b) = (find(&mut parent, f), find(&mut parent, id));
                    parent[b] = a;
                }
            }
        }
    }
    let mut smallest: HashMap<usize, &str> = HashMap::new();
    let mut members: HashMap<usize, Vec<String>> = HashMap::new();
    for (i, key) in keys.iter().enumerate() {
        let root = find(&mut parent, i);
        let entry = smallest.entry(root).or_insert(key.2);
        if key.2 < *entry {
            *entry = key.2;
        }
        members.entry(root).or_default().push(key.2.to_string());
    }
    heads
        .iter()
        .map(|h| match h {
            Head::Plain(family) => Analysis {
                family: family.clone(),
                spellings: Vec::new(),
            },
            Head::Spelled {
                module,
                action,
                spellings,
            } => {
                let id = index[&(module.as_str(), action.as_str(), spellings[0].as_str())];
                let root = find(&mut parent, id);
                Analysis {
                    family: format!("{module}/{action}/{}", smallest[&root]),
                    spellings: members[&root].clone(),
                }
            }
        })
        .collect()
}

/// The family of every case, in order, computed over exactly these cases (union and find over the
/// shared spellings). Rules: "Split by family" of the plan. Only the first `expect` entry names
/// the module and action of a case.
pub fn compute_families(cases: &[Case], tools: &ToolList) -> Vec<String> {
    analyse(cases, tools)
        .into_iter()
        .map(|a| a.family)
        .collect()
}

/// `restart the ssh server` with the spellings `ssh`, `sshd` is `restart the <target> server`.
fn template(request: &str, spellings: &[String]) -> String {
    let mut normalized: Vec<String> = spellings
        .iter()
        .map(|s| normalize_request(s))
        .filter(|s| !s.is_empty())
        .collect();
    normalized.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    normalized.dedup();
    let mut words: Vec<String> = normalize_request(request)
        .split(' ')
        .map(str::to_string)
        .collect();
    for spelling in &normalized {
        let target: Vec<&str> = spelling.split(' ').collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < words.len() {
            if words[i..].len() >= target.len()
                && words[i..i + target.len()].iter().eq(target.iter())
            {
                out.push("<target>".to_string());
                i += target.len();
            } else {
                out.push(words[i].clone());
                i += 1;
            }
        }
        words = out;
    }
    words.join(" ")
}

/// The target template of every case, in order ("Split by family": normalize, replace the target
/// spellings of the case and of every case joined to it, longest first, whole words only, by
/// the word `<target>`).
pub fn compute_templates(cases: &[Case], tools: &ToolList) -> Vec<String> {
    cases
        .iter()
        .zip(analyse(cases, tools))
        .map(|(c, a)| template(&c.request, &a.spellings))
        .collect()
}

/// One violation per case whose stored `family` differs from the computed one.
pub fn check_stored_families(cases: &[Case], tools: &ToolList) -> Vec<Violation> {
    cases
        .iter()
        .zip(compute_families(cases, tools))
        .filter(|(c, f)| c.family != *f)
        .map(|(c, f)| {
            violation(
                ViolationKind::StoredFamilyMismatch,
                format!("{}: stored family {} but computed {f}", c.id, c.family),
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The split

fn sorted_words(s: &str) -> Vec<&str> {
    let mut w: Vec<&str> = s.split(' ').collect();
    w.sort_unstable();
    w
}

fn words(text: &str) -> BTreeSet<&str> {
    text.split(' ').filter(|w| !w.is_empty()).collect()
}

/// Jaccard similarity of 0.8 or more, in integers.
fn too_similar(a: &BTreeSet<&str>, b: &BTreeSet<&str>) -> bool {
    let inter = a.intersection(b).count();
    let union = a.union(b).count();
    inter * 5 >= union * 4
}

/// Families, templates, template similarity, request words and request similarity between the
/// two files (the families are computed over the union of both). Templates are compared for `act`
/// cases of one module and action; the requests of every kind are compared.
pub fn check_split(dev: &[Case], test: &[Case], tools: &ToolList) -> Vec<Violation> {
    let all: Vec<Case> = dev.iter().chain(test).cloned().collect();
    let families = compute_families(&all, tools);
    let templates = compute_templates(&all, tools);
    let (dev_fam, test_fam) = families.split_at(dev.len());
    let (dev_tpl, test_tpl) = templates.split_at(dev.len());
    let mut found: BTreeSet<(ViolationKind, String)> = BTreeSet::new();

    for f in dev_fam.iter().filter(|f| test_fam.contains(f)) {
        found.insert((ViolationKind::FamilyInBothFiles, f.clone()));
    }

    let act = |c: &Case| match c.expect.first() {
        Some(Expect::Act { module, action, .. }) if c.kind == CaseKind::Act => {
            Some((module.clone(), action.clone()))
        }
        _ => None,
    };
    for (d, dt) in dev.iter().zip(dev_tpl) {
        for (t, tt) in test.iter().zip(test_tpl) {
            if let (Some(a), Some(b)) = (act(d), act(t)) {
                if a == b {
                    let what = format!("{}/{}: `{dt}` ({}) and `{tt}` ({})", a.0, a.1, d.id, t.id);
                    if dt == tt {
                        found.insert((ViolationKind::TemplateInBothFiles, what));
                    } else if too_similar(&words(dt), &words(tt)) {
                        found.insert((ViolationKind::TemplateTooSimilar, what));
                    }
                }
            }
        }
    }

    let normalized = |cases: &[Case]| -> Vec<String> {
        cases
            .iter()
            .map(|c| normalize_request(&c.request))
            .collect()
    };
    let (dev_req, test_req) = (normalized(dev), normalized(test));
    for (d, dr) in dev.iter().zip(&dev_req) {
        for (t, tr) in test.iter().zip(&test_req) {
            let what = format!("`{dr}` ({}) and `{tr}` ({})", d.id, t.id);
            if sorted_words(dr) == sorted_words(tr) {
                found.insert((ViolationKind::RequestInBothFiles, what));
            } else if too_similar(&words(dr), &words(tr)) {
                found.insert((ViolationKind::RequestTooSimilar, what));
            }
        }
    }
    found
        .into_iter()
        .map(|(kind, detail)| violation(kind, detail))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Shares

/// The `act` count of every module: `min` each, the rest in proportion to the number of actions
/// of the module in the tool list, by the largest remainder, ties to the module name that sorts
/// first. Sums to `total_act`.
pub fn act_allocation(tools: &ToolList, total_act: usize, min: usize) -> BTreeMap<String, usize> {
    let mut actions: BTreeMap<String, usize> = BTreeMap::new();
    for t in tools {
        *actions.entry(t.module.clone()).or_default() += 1;
    }
    let spare = total_act.saturating_sub(min * actions.len());
    let all = tools.len().max(1);
    let mut counts: BTreeMap<String, usize> = actions
        .iter()
        .map(|(m, n)| (m.clone(), min + spare * n / all))
        .collect();
    let mut order: Vec<(&String, usize)> =
        actions.iter().map(|(m, n)| (m, spare * n % all)).collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let left = spare - actions.values().map(|n| spare * n / all).sum::<usize>();
    for (m, _) in order.into_iter().take(left) {
        *counts.entry(m.clone()).or_default() += 1;
    }
    counts
}

/// Counts, per-module minimums, the allocation and the coverage rules, for one file.
pub fn check_shares(cases: &[Case], tools: &ToolList, shares: &Shares) -> Vec<Violation> {
    let mut out = Vec::new();
    let count = |k: CaseKind| cases.iter().filter(|c| c.kind == k).count();
    for (name, got, want) in [
        ("total", cases.len(), shares.total),
        ("act", count(CaseKind::Act), shares.act),
        ("none", count(CaseKind::NoAction), shares.none),
        ("ambiguous", count(CaseKind::Ambiguous), shares.ambiguous),
    ] {
        if got != want {
            out.push(violation(
                ViolationKind::WrongCount,
                format!("{name}: {got} cases, the rule says {want}"),
            ));
        }
    }
    let per_module = |k: CaseKind, m: &str| {
        cases
            .iter()
            .filter(|c| c.kind == k && c.module() == m)
            .count()
    };
    let allocation = shares
        .proportional
        .then(|| act_allocation(tools, shares.act, shares.min_act_per_module.unwrap_or(0)));
    for module in module_names(tools) {
        let acts = per_module(CaseKind::Act, &module);
        if let Some(min) = shares.min_act_per_module {
            if acts < min {
                out.push(violation(
                    ViolationKind::ActBelowMinimum,
                    format!("{module}: {acts} act cases, at least {min}"),
                ));
            }
        }
        if let Some(want) = allocation.as_ref().and_then(|a| a.get(&module)) {
            if acts != *want {
                out.push(violation(
                    ViolationKind::ActAllocationMismatch,
                    format!("{module}: {acts} act cases, the allocation says {want}"),
                ));
            }
        }
        let own = || tools.iter().filter(|t| t.module == module);
        if acts == 0 && own().any(|t| !t.read_only) {
            out.push(violation(
                ViolationKind::ModuleWithoutAct,
                format!("{module} has an action that changes something and no act case"),
            ));
        }
        let asks = per_module(CaseKind::Ambiguous, &module);
        if own().any(|t| t.params.iter().any(|p| p.required))
            && asks < shares.min_ambiguous_per_module
        {
            out.push(violation(
                ViolationKind::AmbiguousBelowMinimum,
                format!(
                    "{module}: {asks} ambiguous cases, at least {}",
                    shares.min_ambiguous_per_module
                ),
            ));
        }
    }
    out
}
