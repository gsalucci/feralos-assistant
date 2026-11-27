//! The independent reading of condition 4 (a code score by word overlap), the similar pairs, and
//! the order and cut of the "choose" list. All code, all frozen by the contract.

use std::collections::BTreeSet;

use crate::catalog::{Catalog, Kind, Valid};
use crate::ground::Eval;
use crate::shape;
use crate::similar::{action_words, similar_pairs};
use crate::text::stated_values;

/// The longest "choose" list (the contract: five candidate actions).
pub const LIST_LEN: usize = 5;

pub struct Scorer {
    words: Vec<BTreeSet<String>>,
    /// Every verb form any changing action has in its verb family.
    verbs: BTreeSet<String>,
    partners: Vec<Vec<usize>>,
}

impl Scorer {
    pub fn new(cat: &Catalog) -> Scorer {
        let words = cat.actions().iter().map(|a| action_words(cat, a)).collect();
        let index = |n: &str| cat.actions().iter().position(|a| a.name == n);
        let mut partners = vec![Vec::new(); cat.actions().len()];
        for (a, b) in similar_pairs(cat) {
            if let (Some(i), Some(j)) = (index(&a), index(&b)) {
                partners[i].push(j);
                partners[j].push(i);
            }
        }
        for p in &mut partners {
            p.sort_unstable();
        }
        let verbs = cat
            .actions()
            .iter()
            .filter(|a| !a.read_only)
            .flat_map(|a| a.verb_forms.iter().cloned())
            .collect();
        Scorer {
            words,
            verbs,
            partners,
        }
    }

    /// The distinct lowercase words of a request, minus the stopwords of the data file.
    pub fn request_words(cat: &Catalog, request: &str) -> BTreeSet<String> {
        request
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .filter(|w| !cat.stopwords.contains(w))
            .collect()
    }

    /// The number of request words that occur in the action's template or cue words.
    pub fn score(&self, action: usize, request: &BTreeSet<String>) -> usize {
        self.words[action].intersection(request).count()
    }

    pub fn in_pair(&self, action: usize) -> bool {
        !self.partners[action].is_empty()
    }

    /// Similar-pair partners in tool-list order.
    pub fn partners(&self, action: usize) -> &[usize] {
        &self.partners[action]
    }

    /// The actions of `module` by code score, highest first, ties by tool-list position.
    pub fn ranked(&self, cat: &Catalog, module: &str, request: &BTreeSet<String>) -> Vec<usize> {
        let mut v: Vec<usize> = (0..cat.actions().len())
            .filter(|&i| cat.actions()[i].module == module)
            .collect();
        v.sort_by(|&a, &b| {
            self.score(b, request)
                .cmp(&self.score(a, request))
                .then(a.cmp(&b))
        });
        v
    }
}

/// The five passes of "The 'choose' list". `tops` are the modules in order, `answers` the model's
/// valid answer in each (an action index) and `request` the request's words. Returns the action
/// indexes, cut after `LIST_LEN`.
pub fn build_list(
    cat: &Catalog,
    scorer: &Scorer,
    request: &BTreeSet<String>,
    tops: &[String],
    answers: &[Option<usize>],
    emb: &[usize],
) -> Vec<usize> {
    let mut list: Vec<usize> = Vec::new();
    let add = |list: &mut Vec<usize>, i: usize| {
        if !list.contains(&i) {
            list.push(i);
        }
    };
    let answered: Vec<usize> = answers.iter().flatten().copied().collect();
    for &a in &answered {
        add(&mut list, a);
    }
    for &a in &answered {
        for &p in scorer.partners(a) {
            add(&mut list, p);
        }
    }
    let ranked: Vec<Vec<usize>> = tops
        .iter()
        .map(|m| scorer.ranked(cat, m, request))
        .collect();
    let tops_of: Vec<usize> = ranked.iter().filter_map(|r| r.first().copied()).collect();
    // the code's own reading, in the plan's order: the top score of each top module, their partners,
    // then the next scores of the first top module
    let mut code: Vec<usize> = tops_of.clone();
    for &t in &tops_of {
        code.extend_from_slice(scorer.partners(t));
    }
    if let Some(first) = ranked.first() {
        code.extend(first.iter().skip(1).copied());
    }
    // with an embedding reading the two readings are interleaved, embedding first; without it the
    // code's reading alone, as the plan has it
    for k in 0..emb.len().max(code.len()) {
        if let Some(&e) = emb.get(k) {
            add(&mut list, e);
        }
        if let Some(&c) = code.get(k) {
            add(&mut list, c);
        }
    }
    list.truncate(LIST_LEN);
    list
}

fn lower_words(s: &str) -> BTreeSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// A question: it ends with a question mark or opens with a word of the closed list of the language
/// file (`is`, `which`, `how`).
fn asks(cat: &Catalog, line: &str) -> bool {
    line.trim_end().ends_with('?')
        || line
            .split(|c: char| !c.is_alphanumeric())
            .find(|w| !w.is_empty())
            .is_some_and(|w| cat.question_words.contains(&w.to_lowercase()))
}

impl Scorer {
    /// The words of the action: template and cue words with its verb family.
    fn own(&self, cat: &Catalog, i: usize) -> BTreeSet<String> {
        let mut w = self.words[i].clone();
        w.extend(cat.actions()[i].verb_forms.iter().cloned());
        w
    }

    /// The code reading names action `i` of `module`: its template and cue words and its verb
    /// family words found in the request number at least two, and more than for every other action
    /// of the module (by `gap`). It stands in for the embedding reading when the router itself
    /// chose the module.
    pub fn names(
        &self,
        cat: &Catalog,
        module: &str,
        i: usize,
        req: &BTreeSet<String>,
        gap: usize,
    ) -> bool {
        // for a destructive action a rival counts a plural noun as its singular ("snapshots" names
        // `delete_snapshot` as it names the plural, so "delete old snapshots" is no delete-all); the
        // action itself counts only the word it has, so the folding can take the reading away, never give it
        let folded: BTreeSet<&str> = req.iter().map(|w| singular(w)).collect();
        let count = |j: usize, fold: bool| {
            let has = |w: &String| {
                if fold {
                    folded.contains(singular(w))
                } else {
                    req.contains(w)
                }
            };
            // a phrasal verb counts only with its particle (`set up` is no `set`)
            let a = &cat.actions()[j];
            let verbs: BTreeSet<String> = a
                .verb_family
                .iter()
                .chain(a.verb_phrases.iter().filter(|(_, p)| req.contains(p)).map(|(v, _)| v))
                .flat_map(|v| cat.forms_of(v))
                .collect();
            self.words[j].iter().filter(|w| has(w)).count()
                + verbs
                    .iter()
                    // folded, the third person of a verb is the verb itself (`cleans`, `clean`), not a second word
                    .filter(|w| !(fold && singular(w) != w.as_str() && verbs.contains(singular(w))))
                    .filter(|w| has(w) && !self.words[j].contains(*w))
                    .count()
        };
        let mine = count(i, false);
        mine >= 2
            && 2 * mine >= req.len()
            && cat.actions()[i].module == module
            && (0..cat.actions().len())
                .filter(|&j| j != i && cat.actions()[j].module == module)
                .all(|j| count(j, cat.actions()[i].destructive) + gap <= mine)
    }

    /// The partner `p` of a similar pair is settled against `i` by what the request itself says,
    /// so that the pair is no choice: the request holds no word that belongs to `p` and not to
    /// `i`, a question asks for no change, no value that the request says by a cue word of a fixed
    /// choice was left out of the answer, and one sign tells `i` from `p`: a word of `i` that `p`
    /// lacks while every word of the request is accounted for (a), a value of an argument `p` has
    /// not (b), no value of the shape `p` requires (c), or "all" where `i` needs nothing more and
    /// `p` needs a value (e).
    pub fn settled(&self, cat: &Catalog, i: usize, p: usize, line: &str, ev: &Eval) -> bool {
        // `line` is the line of the machine (`secret::Hidden::line`): a word the redaction hid is no word
        // of either action here; the grammar of the order that follows places it or refuses the request
        let line = &line.replace(crate::secret::HIDDEN, " ");
        let (a, b) = (&cat.actions()[i], &cat.actions()[p]);
        if !a.read_only && asks(cat, line) {
            return false;
        }
        let raw = lower_words(line);
        let (wi, wp) = (self.own(cat, i), self.own(cat, p));
        if wp.difference(&wi).any(|w| raw.contains(w)) {
            return false;
        }
        let dropped = a.args.iter().any(|x| {
            x.derived_from.is_none()
                && !ev.sent.contains_key(&x.name)
                && matches!(&x.kind, Kind::Choice(cs)
                    if cs.iter().flat_map(|c| &c.cues).any(|w| raw.contains(w)))
        });
        if dropped {
            return false;
        }
        let lacks = |name: &str| !a.args.iter().any(|x| x.name == name);
        // the weakest sign: a qualifier the answer dropped ("my account only", "without") must not
        // slip through, so every word of the request has to be accounted for
        let accounted = || {
            let said: BTreeSet<String> = ev
                .sent
                .values()
                .flat_map(|v| lower_words(&v.to_string()))
                .collect();
            let cues: BTreeSet<&String> = a
                .args
                .iter()
                .filter_map(|x| match &x.kind {
                    Kind::Choice(cs) => Some(cs),
                    _ => None,
                })
                .flatten()
                .flat_map(|c| &c.cues)
                .collect();
            raw.iter().all(|w| {
                cat.stopwords.contains(w)
                    || cat.all_words.contains(w)
                    || wi.contains(w)
                    || said.contains(w)
                    || cues.contains(w)
            })
        };
        let word_of_i = wi.difference(&wp).any(|w| raw.contains(w)) && accounted();
        let value_of_i = ev.sent.keys().any(|k| !b.args.iter().any(|x| x.name == *k));
        let shape_missing = || {
            let said = stated_values(line);
            b.args.iter().any(|x| {
                x.required
                    && x.derived_from.is_none()
                    && lacks(&x.name)
                    && matches!(&x.valid, Some(Valid::Shape(s))
                        if !said.iter().any(|v| shape::ok(s, v)))
            })
        };
        let all_of_it = || {
            raw.iter().any(|w| cat.all_words.contains(w))
                && accounted()
                && !ev
                    .fill
                    .iter()
                    .any(|n| a.args.iter().any(|x| x.name == *n && x.required))
                && b.args
                    .iter()
                    .any(|x| x.required && x.derived_from.is_none() && lacks(&x.name))
        };
        word_of_i || value_of_i || shape_missing() || all_of_it()
    }

    /// The request orders a change of the module of the read `read`: a clause of it opens with a verb
    /// form of a changing action of that module that is no word of the read itself, after courtesy, modals and filler (`please delete`, `could you
    /// delete`, `i want to delete`), or a verb form follows `be` after an obligation (`all users should be
    /// deleted`, not `which packages can be updated`). A read does not answer it (`delete all users` is not `list the users`); a verb inside
    /// a clause (`list disabled services`) is a state, not an order. A clause opens at the start, at
    /// a comma, a semicolon, a colon or a stop, and after a joiner (`users: delete them all`).
    pub fn orders_change(&self, cat: &Catalog, read: usize, line: &str) -> bool {
        let module = &cat.actions()[read].module;
        // the words of the read: its template, its cues, the other nouns the language file gives for
        // what it shows, and the words of its name
        let mut own = self.own(cat, read);
        own.extend(cat.actions()[read].object_words.iter().cloned());
        own.extend(cat.actions()[read].name.split('_').map(str::to_string));
        // the verb forms of the changes of the module, but the words the read itself uses (`open`
        // ports); a verb of another module (`give` of the users) is no order to this read
        let verbs: BTreeSet<&String> = cat
            .actions()
            .iter()
            .filter(|a| &a.module == module && !a.read_only)
            .flat_map(|a| a.verb_forms.iter())
            .collect();
        let verb = |w: &str| {
            verbs.contains(&w.to_string())
                && !own.contains(w)
                && !own.contains(singular(w))
                && !own.contains(&format!("{w}s"))
        };
        let (mut open, mut after_be, mut prev) = (true, false, String::new());
        for w in line.split(|c: char| !c.is_alphanumeric() && !",;:.!?".contains(c) && c != '\'') {
            let w = w.trim().to_lowercase();
            let edge = w.trim_end_matches(|c: char| ",;:.!?".contains(c));
            let stops = edge.len() != w.len();
            let word = edge.trim_start_matches(|c: char| ",;:.!?".contains(c));
            if !word.is_empty() {
                if (open || after_be) && verb(word) {
                    return true;
                }
                if open {
                    // a word of courtesy, a modal or filler lets the clause go on: the order follows
                    let skip = !cat.auxiliary_words.contains(word)
                        && (cat.courtesy_words.contains(word)
                            || cat.filler_words.contains(word)
                            || cat.modal_words.contains(word)
                            || word == "to");
                    if !skip {
                        open = false;
                    }
                }
                // `should be deleted`, `need to be removed`: an obligation, not `can be updated`
                after_be = ["be", "been"].contains(&word) && cat.obligation_words.contains(&prev);
                prev = word.to_string();
            }
            if stops || ["and", "then", "also", "plus"].contains(&word) {
                open = true;
            }
        }
        // a value of an on or off choice of a change of the module (`bluetooth off`, `the firewall off please`)
        // outside a question or a look (`is bluetooth off?`, `list disabled services`): the request
        // sets a state, it does not ask for one
        let words: Vec<String> = line
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let look = asks(cat, line)
            || words.iter().any(|w| cat.question_words.contains(w))
            || words.iter().find(|w| !cat.courtesy_words.contains(*w)).is_some_and(|w| cat.look_words.contains(w));
        let choices: BTreeSet<String> = cat
            .actions()
            .iter()
            .filter(|a| &a.module == module && !a.read_only)
            .flat_map(|a| a.args.iter())
            .filter_map(|x| match &x.kind {
                Kind::Choice(cs) if x.kind.is_flag() => Some(cs),
                _ => None,
            })
            .flatten()
            .flat_map(|c| c.cues.iter().map(|w| w.to_lowercase()))
            .collect();
        !look && words.iter().any(|w| choices.contains(w))
    }

    /// A read passes behind a change in the embedding ranking only when the request is no command:
    /// a question, or one that does not open with a verb form of a changing action (one word
    /// before it is allowed: "please add").
    pub fn no_command(&self, cat: &Catalog, line: &str) -> bool {
        asks(cat, line)
            || !line
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .take(2)
                .any(|w| self.verbs.contains(&w.to_lowercase()))
    }
}

/// A word without its plural ending (`snapshots` is `snapshot`, `ss` and short words stay).
pub(crate) fn singular(w: &str) -> &str {
    match w.strip_suffix('s') {
        Some(s) if s.len() >= 3 && !s.ends_with('s') => s,
        _ => w,
    }
}
