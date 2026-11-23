//! The independent reading of condition 4 (a code score by word overlap), the similar pairs, and
//! the order and cut of the "choose" list. All code, all frozen by the contract.

use std::collections::BTreeSet;

use crate::catalog::Catalog;
use crate::similar::{action_words, similar_pairs};

/// The longest "choose" list (the contract: five candidate actions).
pub const LIST_LEN: usize = 5;

pub struct Scorer {
    words: Vec<BTreeSet<String>>,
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
        Scorer { words, partners }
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
    for &t in &tops_of {
        add(&mut list, t);
    }
    for &t in &tops_of {
        for &p in scorer.partners(t) {
            add(&mut list, p);
        }
    }
    if let Some(first) = ranked.first() {
        for &i in first.iter().skip(1) {
            add(&mut list, i);
        }
    }
    list.truncate(LIST_LEN);
    list
}
