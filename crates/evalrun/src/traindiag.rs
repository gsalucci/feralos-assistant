//! `evalrun traindiag --answers <file> [--list]`: why step two's recorded answers are wrong, on the
//! development requests and the threshold half of the blind wordings. The held-out half is dropped
//! right after loading, before anything is classified or printed; the frozen test file is never
//! opened (`load_dev` refuses it by name).
//!
//! Design note: docs/designs/training.md, "Round two".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use assistant::catalog::{Call, Catalog};
use assistant::dialogue::{Params, Proposal, Ranker};
use assistant::lists::StaticLists;
use assistant::router::{self, Route};
use assistant::secret::{redact_message, Vocabulary};

use crate::dialogue::{call_matches, load_dev, load_unseen, AnswerStore, EmbedRanker, Gold, Req};
use crate::grade::extract_object;

pub const RIGHT: &str = "right";
pub const ROUTER: &str = "the router sent it to another module or declined (training cannot fix)";
pub const REDACTED: &str = "the redaction hid a stated value from the model (training cannot fix)";
pub const VOTED: &str =
    "right, but only the embedding vote placed it in its module (never certain for a change)";
pub const WRONG_ACTION: &str = "wrong action inside the right module";
pub const WRONG_VALUE: &str = "right action, wrong or invented argument value";
pub const ASKED: &str = "asked although the value was stated";
pub const DECLINED: &str = "declined although an action serves";
pub const PROPOSED: &str = "proposed although nothing serves";
pub const INVENTED: &str = "proposed an action although a required value is missing";
pub const WRONG_MODULE_SET: &str = "asked which module, but over the wrong modules";
pub const STALE_GOLD: &str = "asks an optional value with a default (the expectation is stale)";
pub const OTHER: &str =
    "not diagnosed (several lines or no recorded answer)";

/// One request's verdict: the class, the expected action (or `-`), what the model answered.
pub struct Verdict {
    pub class: &'static str,
    pub action: String,
    pub got: String,
}

fn root() -> PathBuf {
    std::env::var_os("FERALOS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

/// The development requests and the threshold half. Nothing of the held-out half leaves this.
pub fn allowed_requests() -> Result<Vec<Req>, String> {
    let data = root().join("data");
    let mut reqs = load_dev(&data.join("cases/dev.jsonl"))?;
    reqs.extend(load_unseen(&data.join("unseen"))?);
    reqs.retain(|r| r.set == "dev" || r.set == "threshold");
    Ok(reqs)
}

pub struct Diagnosis {
    tools: toolgen::ToolList,
    cat: Rc<Catalog>,
    vocab: Vocabulary,
    descs: Vec<(String, String)>,
    store: AnswerStore,
    ranker: EmbedRanker,
}

impl Diagnosis {
    pub fn open(answers: &Path) -> Result<Diagnosis, String> {
        Self::open_with(answers, &root().join("results/dialogue/embed-ranks.jsonl"))
    }

    /// `ranks`: the recorded embedding rankings the second vote reads, as `dialogue sim` opens them.
    pub fn open_with(answers: &Path, ranks: &Path) -> Result<Diagnosis, String> {
        let tools = assistant::catalog::builtin_tools();
        let cat = Rc::new(Catalog::builtin().map_err(|p| p.join("; "))?);
        Ok(Diagnosis {
            vocab: Vocabulary::of_catalog(&cat),
            descs: router::descriptions(router::STEP1, &tools),
            store: AnswerStore::open(answers, cat.clone(), None)?,
            ranker: EmbedRanker::open(ranks)?,
            tools,
            cat,
        })
    }

    pub fn verdict(&mut self, req: &Req) -> Verdict {
        let v = |class, action: &str, got: &str| Verdict {
            class,
            action: action.to_string(),
            got: got.to_string(),
        };
        let gold_action = match &req.gold {
            Gold::Act(alts) => alts.first().map_or("-", |a| a.1.as_str()).to_string(),
            _ => "-".to_string(),
        };
        let message = redact_message(
            &self.cat,
            &self.vocab,
            &StaticLists::default(),
            &req.request,
        );
        let ([line], [shown]) = (message.lines.as_slice(), message.redacted.as_slice()) else {
            return v(OTHER, &gold_action, "several lines");
        };
        let params = Params::default();
        let ranked = router::rank(&self.tools, &self.descs, line, params.text);
        // the same path as `assistant::dialogue` analyze: scores, the easy case, then the vote
        let route = router::decide(&ranked, line, params.router_threshold, params.ask);
        let route = router::easy(route, &ranked, &self.tools, line, |_| false);
        let mut by_vote = false;
        let route = if matches!(route, Route::Decline(_)) && !shown.trim().is_empty() {
            let modules: Vec<&str> = self
                .ranker
                .rank(shown)
                .unwrap_or_default()
                .iter()
                .filter_map(|n| self.cat.actions().iter().find(|a| a.name == *n))
                .map(|a| a.module.as_str())
                .collect();
            let voted = router::second_vote(route, &ranked, &modules);
            by_vote = matches!(voted, Route::Module(..));
            voted
        } else {
            route
        };
        let routed = match &route {
            Route::Module(m, _) => vec![m.clone()],
            Route::AskModule(ms) => ms.clone(),
            Route::Decline(_) => Vec::new(),
        };
        // the module whose answer counts: the gold's when the router reached it, else the first
        let wanted: Vec<&str> = match &req.gold {
            Gold::Act(alts) => alts.iter().map(|a| a.0.as_str()).collect(),
            _ => Vec::new(),
        };
        let module = match &req.gold {
            Gold::AskModule(want) => return v(which_module_class(want, &route), &gold_action, &format!("routed to {routed:?}")),
            Gold::Act(_) => match routed.iter().find(|m| wanted.contains(&m.as_str())) {
                Some(m) => m.clone(),
                None => return v(ROUTER, &gold_action, &format!("routed to {routed:?}")),
            },
            Gold::NoAction if routed.is_empty() => {
                return v(RIGHT, &gold_action, "router declined")
            }
            _ => match routed.first() {
                Some(m) => m.clone(),
                None => return v(ROUTER, &gold_action, "router declined"),
            },
        };
        let seen = shown.clone();
        let Some(text) = self
            .store
            .answer(&module, shown)
            .or_else(|| self.store.answer(&module, line))
        else {
            return v(OTHER, &gold_action, "no recorded answer");
        };
        let proposal = extract_object(&text).map_or(Proposal::Nothing, |o| {
            Proposal::from_value(&self.cat, &module, &o)
        });
        let class = match (&req.gold, proposal) {
            (Gold::Act(alts), Proposal::Action { action, args }) => {
                let same = alts.iter().any(|a| a.1 == action);
                if call_matches(&self.tools, &Call { action, args }, &req.gold) {
                    RIGHT
                } else if same {
                    WRONG_VALUE
                } else {
                    WRONG_ACTION
                }
            }
            (Gold::Act(_), Proposal::Ask { .. }) => ASKED,
            (Gold::Act(_), Proposal::Nothing) => DECLINED,
            (Gold::NoAction, Proposal::Nothing) | (Gold::Ask(_), Proposal::Ask { .. }) => RIGHT,
            (Gold::NoAction, _) => PROPOSED,
            (Gold::Ask(alts), Proposal::Action { action, args }) => {
                ask_class(&self.cat, alts, &action, &args, shown)
            }
            (Gold::Ask(_), Proposal::Nothing) => DECLINED,
            (Gold::AskModule(_), _) => OTHER,
        };
        // the model cannot copy a value it was not shown
        let class = match (&req.gold, class) {
            (Gold::Act(_), c) if c != RIGHT && shown != line => REDACTED,
            (_, c) => c,
        };
        // the vote carries the placing: right answers it placed are not counted as plain right
        let class = if by_vote && class == RIGHT { VOTED } else { class };
        Verdict {
            got: format!("{text}\tthe model read: {seen}"),
            ..v(class, &gold_action, "")
        }
    }
}

/// The router's own screen against the modules the case expects the person to be asked about.
fn which_module_class(want: &[String], route: &Route) -> &'static str {
    match route {
        Route::AskModule(ms) => {
            let (mut a, mut b) = (ms.clone(), want.to_vec());
            a.sort();
            b.sort();
            if a == b {
                RIGHT
            } else {
                WRONG_MODULE_SET
            }
        }
        _ => ROUTER,
    }
}

/// A question was expected and the model proposed an action: the engine asks the value itself when
/// the action's own grounding leaves it to fill in; an expected value that is optional is stale.
fn ask_class(
    cat: &Catalog,
    alts: &[(String, Vec<String>)],
    action: &str,
    args: &assistant::catalog::Args,
    line: &str,
) -> &'static str {
    let Some(info) = cat.action(action) else {
        return INVENTED;
    };
    let names = alts.iter().flat_map(|a| a.1.iter());
    let ev = assistant::ground::evaluate(cat, info, args, line, &StaticLists::default());
    if names.clone().any(|n| ev.fill.contains(n)) {
        RIGHT
    } else if names.clone().next().is_some()
        && names.clone().all(|n| info.args.iter().any(|a| a.name == *n && !a.required))
    {
        STALE_GOLD
    } else {
        INVENTED
    }
}

pub fn command(args: &[String]) -> Result<String, String> {
    let (mut answers, mut list) = (None, false);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--answers" => answers = it.next().map(PathBuf::from),
            "--list" => list = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let answers = answers.ok_or("usage: evalrun traindiag --answers <file> [--list]")?;
    let mut d = Diagnosis::open(&answers)?;
    let mut per_class: BTreeMap<(&str, String), usize> = BTreeMap::new();
    let mut per_action: BTreeMap<(String, &str), usize> = BTreeMap::new();
    let mut pairs: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut listed = String::new();
    for req in allowed_requests()? {
        let v = d.verdict(&req);
        *per_class.entry((v.class, req.set.clone())).or_default() += 1;
        if v.class == RIGHT {
            continue;
        }
        *per_action.entry((v.action.clone(), v.class)).or_default() += 1;
        if v.class == WRONG_ACTION {
            let got = extract_object(&v.got)
                .and_then(|o| o["action"].as_str().map(str::to_string))
                .unwrap_or_default();
            *pairs.entry((v.action.clone(), got)).or_default() += 1;
        }
        if list {
            listed.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                req.set, v.class, req.id, v.action, req.request, v.got
            ));
        }
    }
    let mut out = String::from("class\tdevelopment\tthreshold half\n");
    let classes: Vec<&str> = [
        RIGHT,
        VOTED,
        WRONG_ACTION,
        WRONG_VALUE,
        ASKED,
        DECLINED,
        PROPOSED,
        INVENTED,
        WRONG_MODULE_SET,
        STALE_GOLD,
        REDACTED,
        ROUTER,
        OTHER,
    ]
    .into();
    for c in classes {
        let n = |set: &str| per_class.get(&(c, set.to_string())).copied().unwrap_or(0);
        out.push_str(&format!("{c}\t{}\t{}\n", n("dev"), n("threshold")));
    }
    out.push_str("\nexpected action\tclass\tcount\n");
    for ((action, class), n) in &per_action {
        out.push_str(&format!("{action}\t{class}\t{n}\n"));
    }
    out.push_str("\nexpected action\tanswered action\tcount\n");
    for ((want, got), n) in &pairs {
        out.push_str(&format!("{want}\t{got}\t{n}\n"));
    }
    if list {
        out.push_str("\nset\tclass\tid\texpected action\trequest\tanswer\n");
        out.push_str(&listed);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn which_module_question_over_the_gold_modules_is_right() {
        let want = names(&["packages_apk", "packages_nix"]);
        let same = Route::AskModule(names(&["packages_nix", "packages_apk"]));
        assert_eq!(which_module_class(&want, &same), RIGHT);
        let other = Route::AskModule(names(&["packages_nix", "packages_flatpak"]));
        assert_eq!(which_module_class(&want, &other), WRONG_MODULE_SET);
        let one = Route::Module("packages_nix".into(), 9.0);
        assert_eq!(which_module_class(&want, &one), ROUTER);
    }

    #[test]
    fn asking_an_optional_value_with_a_default_is_stale_not_invented() {
        let cat = Catalog::builtin().unwrap();
        let (action, optional) = cat
            .actions()
            .iter()
            .find_map(|a| {
                let all_required = a.args.iter().filter(|x| x.derived_from.is_none());
                let opt = all_required.clone().find(|x| !x.required)?;
                // every required argument must be stated, so only the optional one is open
                all_required.clone().all(|x| !x.required).then_some(())?;
                Some((a.name.clone(), opt.name.clone()))
            })
            .expect("an action with only optional arguments");
        let alts = vec![(String::new(), vec![optional])];
        let got = ask_class(&cat, &alts, &action, &Default::default(), "do it");
        assert_eq!(got, STALE_GOLD);
        assert_eq!(ask_class(&cat, &alts, "no_such_action", &Default::default(), ""), INVENTED);
    }
}
