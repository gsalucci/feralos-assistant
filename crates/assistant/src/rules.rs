//! The data rules of the contract, each a function of the catalog that returns what it finds wrong.
//! `assistant check` runs them all; the tests run each one and also break the data on purpose.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::catalog::{Catalog, Class, Consequence, Kind, ReadbackSpec, Segment, UI_KEYS};

pub type Rule = fn(&Catalog) -> Vec<String>;

pub const RULES: &[(&str, Rule)] = &[
    ("coverage", coverage),
    ("slots", slots),
    ("skeletons", skeletons),
    ("hygiene", hygiene),
    ("destructive", destructive),
    ("consequences", consequences),
    ("readbacks", readbacks),
    ("secrets", secrets),
    ("default_effects", default_effects),
    ("slot_words", slot_words),
    ("cues", cues),
    ("positions", positions),
    ("lists", lists),
    ("list_sources", list_sources),
    ("validity", validity),
    ("ui", ui),
    ("modules", modules),
    ("verb_families", verb_families),
    ("verb_values", verb_values),
    ("order_words", order_words),
    ("states", states),
    ("look_objects", look_objects),
    ("router_files", router_files),
];

pub fn check_all(cat: &Catalog) -> Vec<String> {
    RULES
        .iter()
        .flat_map(|(name, f)| f(cat).into_iter().map(move |m| format!("{name}: {m}")))
        .collect()
}

/// Where a stem matches in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Only at the start of a word or of a part of it (after a separator, or at a case boundary):
    /// the short stems, which would otherwise hit "alpine", "spinning" and "monkey".
    Start,
    /// Anywhere inside a word: the long stems, which no ordinary word holds by accident.
    Anywhere,
    /// The whole word or a whole part of it: words other words start with (`code`, `codec`;
    /// `login`, `logind`).
    Whole,
}

/// The stems of the contract's secret cue words ("Prompt injection", item 5), each with its rule:
/// a stem of four letters or fewer matches at the start of a word only, a longer one anywhere, and
/// a word other words start with only whole (`code`, `login`).
pub const SECRET_STEMS: &[(&str, Place)] = &[
    ("pass", Place::Start),
    // `pw`, `pwd`, `pword`
    ("pw", Place::Start),
    ("pwd", Place::Start),
    ("psw", Place::Start),
    ("otp", Place::Whole),
    ("totp", Place::Whole),
    ("wpa", Place::Start),
    ("code", Place::Whole),
    ("codes", Place::Whole),
    ("login", Place::Whole),
    ("logins", Place::Whole),
    ("key", Place::Start),
    ("psk", Place::Start),
    ("pin", Place::Start),
    ("cred", Place::Start),
    ("auth", Place::Start),
    ("passwd", Place::Anywhere),
    ("password", Place::Anywhere),
    ("passphrase", Place::Anywhere),
    ("passcode", Place::Anywhere),
    ("token", Place::Anywhere),
    ("secret", Place::Anywhere),
    ("credential", Place::Anywhere),
    ("apikey", Place::Anywhere),
    ("sshkey", Place::Anywhere),
];

/// The words that open the value position after a secret cue word (starting values, awaiting the
/// owner): the first one that follows a cue word opens it, with any opener directly after it.
pub const SECRET_OPENERS: &[&str] = &[
    "is", "are", "was", "were", "be", "as", "to", "equals", "becomes", "=", ":",
];

/// The secret words a misspelling is read as (`pasword`, `psswd`, `p4ssword`, `passwrod`).
const SPELLED: &[&str] = &["password", "passwd", "passphrase", "passcode"];

/// The edits (a letter added, removed, changed, or two swapped) from `a` to `b`.
pub(crate) fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// A misspelled secret word: five letters or more and one edit from one of [`SPELLED`], or seven or
/// more and two edits from one of eight letters or more. Over-hiding is the price (`postcode`).
fn misspelled(w: &str) -> bool {
    let n = w.chars().count();
    n >= 5 && SPELLED.iter().filter(|s| n.abs_diff(s.len()) <= 2).any(|s| {
        let d = edits(w, s);
        d <= 1 || (n >= 7 && s.len() >= 8 && d <= 2)
    })
}

/// A word that is a secret word whole: a stem itself (`pass`, `pin`, `otp`) or a misspelled secret
/// word. A listed name that is one stays a secret word where a request says it (`secret::redact`).
pub fn whole_secret_word(w: &str) -> bool {
    misspelled(w) || SECRET_STEMS.iter().any(|(s, _)| *s == w)
}

/// Does a word, given as its parts (cut at case boundaries; a separator already ended the word),
/// hold a stem by its rule, or is it a misspelled secret word.
pub fn stem_hit(parts: &[String]) -> bool {
    let whole: String = parts.concat();
    misspelled(&whole)
        || parts.iter().any(|p| misspelled(p))
        || SECRET_STEMS.iter().any(|(s, place)| match place {
            // a case boundary inside the word (pAsS) must not hide a stem: read every tail of the parts joined
            Place::Start => (0..parts.len()).any(|i| parts[i..].concat().starts_with(s)),
            Place::Anywhere => whole.contains(s),
            Place::Whole => whole == *s || parts.iter().any(|p| p == s),
        })
}

fn name_words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// An argument whose name holds a secret cue word.
pub fn name_holds_secret_cue(name: &str) -> bool {
    name_words(name)
        .iter()
        .any(|w| stem_hit(std::slice::from_ref(w)))
}

fn slot_names(segments: &[Segment]) -> Vec<&str> {
    segments
        .iter()
        .filter_map(|s| match s {
            Segment::Slot(n) => Some(n.as_str()),
            Segment::Text(_) => None,
        })
        .collect()
}

fn coverage(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        if a.sentence.trim().is_empty() {
            out.push(format!("{} has no sentence", a.name));
        }
        for x in &a.args {
            match &x.derived_from {
                Some(from) if a.arg(from).is_none() => out.push(format!(
                    "{}.{} copies {from}, which does not exist",
                    a.name, x.name
                )),
                Some(_) => {}
                None if x.ask.trim().is_empty() => {
                    out.push(format!("{}.{} has no question", a.name, x.name))
                }
                None => {}
            }
            if let Kind::Number { min, max } | Kind::NumberList { min, max } = &x.kind {
                if min > max {
                    out.push(format!("{}.{}: minimum above maximum", a.name, x.name));
                }
            }
        }
    }
    out
}

fn slots(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        // every sentence of the action (the main one and the ones chosen by an argument)
        let mut set: BTreeSet<&str> = BTreeSet::new();
        for segs in std::iter::once(&a.segments).chain(a.alt.iter().map(|(_, s)| s)) {
            let slots = slot_names(segs);
            let one: BTreeSet<&str> = slots.iter().copied().collect();
            if one.len() != slots.len() {
                out.push(format!("{}: a slot is used twice", a.name));
            }
            set.extend(one);
        }
        for x in a.args.iter().filter(|x| x.derived_from.is_none()) {
            if !set.contains(x.name.as_str()) {
                out.push(format!(
                    "{}: the template has no slot for {}",
                    a.name, x.name
                ));
            }
        }
        for s in &set {
            if !a
                .args
                .iter()
                .any(|x| x.name == *s && x.derived_from.is_none())
            {
                out.push(format!("{}: the slot {{{s}}} has no argument", a.name));
            }
        }
    }
    out
}

fn skeletons(cat: &Catalog) -> Vec<String> {
    // every sentence of every action: the main one and each alternative, because the sentence
    // shown must parse back to the action that showed it
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    for a in cat.actions() {
        let all = std::iter::once((a.name.clone(), &a.segments)).chain(
            a.alt
                .iter()
                .map(|(k, segs)| (format!("{} (sentence_by {k})", a.name), segs)),
        );
        for (label, segs) in all {
            let sk = crate::catalog::skeleton_of(segs);
            if let Some(other) = seen.insert(sk.clone(), label.clone()) {
                out.push(format!("{other} and {label} share the skeleton {sk:?}"));
            }
        }
    }
    out
}

fn bad_text(t: &str) -> Option<char> {
    ['[', ']', '\u{2039}', '\u{203A}', '{', '}', '\n', '\r']
        .into_iter()
        .find(|c| t.contains(*c))
}

fn hygiene(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        let mut texts: Vec<&str> = a
            .segments
            .iter()
            .chain(a.alt.iter().flat_map(|(_, s)| s))
            .filter_map(|s| match s {
                Segment::Text(t) => Some(t.as_str()),
                Segment::Slot(_) => None,
            })
            .collect();
        match &a.consequence {
            Some(Consequence::Line(l)) => texts.push(l),
            Some(Consequence::ByValue { lines, .. }) => {
                texts.extend(lines.iter().filter_map(|(_, l)| l.as_deref()))
            }
            _ => {}
        }
        texts.extend(a.args.iter().filter_map(|x| x.default_effect.as_deref()));
        for t in texts {
            if let Some(c) = bad_text(t) {
                out.push(format!("{}: {t:?} holds {c:?}", a.name));
            }
        }
        if a.args.iter().any(|x| x.name == "hidden") {
            out.push(format!("{}: an argument is named hidden", a.name));
        }
    }
    out
}

/// Every action that changes something has a verb family (the grammar of a certain change opens with
/// a word of the family, and a read gives way to a request that holds one); a family
/// holds verb forms only: one lowercase word of letters per entry; a read has none.
fn verb_families(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        if a.read_only {
            if !a.verb_family.is_empty() || !a.verb_phrases.is_empty() {
                out.push(format!("{} is a read and has a verb family", a.name));
            }
            continue;
        }
        if a.verb_family.is_empty() && a.verb_phrases.is_empty() {
            out.push(format!("{} has no verb family", a.name));
        }
        let letters = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase());
        for (v, p) in &a.verb_phrases {
            if !letters(v) || !cat.particle_words.contains(p) {
                out.push(format!(
                    "{}: {:?} in the verb family is not a verb and one particle word",
                    a.name,
                    format!("{v} {p}")
                ));
            }
        }
        let verbs: Vec<&String> = a.verb_family.iter().chain(a.verb_phrases.iter().map(|x| &x.0)).collect();
        for w in &a.verb_family {
            if !letters(w) {
                out.push(format!(
                    "{}: {w:?} in the verb family is not one lowercase word of letters",
                    a.name
                ));
            }
        }
        // a family holds base forms only: a past or third-person form (`restarted`, `restarts`) is
        // a report, not an order (`the computer restarted`)
        for w in verbs.iter().filter(|w| letters(w)) {
            let form_of = verbs.iter().find(|b| *b != w && cat.forms_of(b).contains(*w));
            if form_of.is_some() || !base_form(cat, w) {
                out.push(format!("{}: {w:?} in the verb family is no base form", a.name));
            }
        }
    }
    out
}

/// What the verb of an order says about a choice (`order::order`): each entry of the family is
/// listed in the `verbs` of the one value it says (`deactivate`: off) or in `neutral_verbs` (`turn`),
/// never in two, and only entries of the family are listed. Every entry is sorted so for an on or
/// off choice, for a choice that lists any verb, and for a choice one of whose cue words is an entry
/// of the family (`delete` is a cue of deleting the files of a user and the verb that deletes the
/// user): the verb then says the value only where the data says so.
/// The words of an order: an object word holds no cue word of a value of one of the action's choices
/// (`at boot` of `service_action` would say "enable" while it is placed as the object, so `start nginx at
/// boot` starts it now), and `runs_now` names choices of the action and values they have.
fn order_words(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        for arg in &a.args {
            let Kind::Choice(cs) = &arg.kind else { continue };
            for o in &a.object_words {
                for c in cs.iter().filter(|c| o.split_whitespace().any(|w| c.cues.iter().any(|x| x.to_lowercase() == w))) {
                    out.push(format!(
                        "{}: the object word {o:?} holds a cue word of the value {} of {}",
                        a.name,
                        crate::catalog::value_key(&c.value),
                        arg.name
                    ));
                }
            }
        }
        // a word of the verb family is said once, as the verb: no lead or phrase holds one (an object
        // word may: `take a snapshot`, and the order refuses the verb said again in it)
        let fam: BTreeSet<&str> = a
            .verb_family
            .iter()
            .map(String::as_str)
            .chain(a.verb_phrases.iter().map(|(v, _)| v.as_str()))
            .collect();
        let lower = |w: &str| w.is_ascii() && !w.chars().any(|c| c.is_ascii_uppercase());
        for arg in &a.args {
            if let Some(w) = arg.lead.as_deref().and_then(|l| l.split_whitespace().find(|w| fam.contains(&w.to_lowercase().as_str()))) {
                out.push(format!("{}.{}: the lead holds {w:?} of the verb family", a.name, arg.name));
            }
            // only a choice with a default can be asked in its stead when unsaid (`ask_unsaid`)
            if arg.ask_unsaid && !(arg.phrased && arg.default_choice().is_some()) {
                out.push(format!("{}.{}: ask_unsaid on no phrased choice with a default", a.name, arg.name));
            }
            let Kind::Choice(cs) = &arg.kind else { continue };
            // a phrased choice (`ArgInfo::phrased`: a choice of a destructive change, one with a default,
            // every yes or no choice, and one whose cue words or values a text argument could hold) is
            // said by phrases of two words or more that name what it is about (a noun of the argument),
            // never by a word of the family
            let phrased = arg.phrased;
            for c in cs {
                if !phrased && !c.phrases.is_empty() {
                    out.push(format!("{}.{}: phrases on a choice the order says by cue words", a.name, arg.name));
                }
                for p in c.phrases.iter().filter(|_| phrased) {
                    let text = p.join(" ");
                    let noun = arg.nouns.iter().any(|n| format!(" {text} ").contains(&format!(" {n} ")));
                    if p.len() < 2 || !lower(&text) || !noun {
                        out.push(format!(
                            "{}.{}: the phrase {text:?} is not two lowercase words or more with a noun of the argument",
                            a.name, arg.name
                        ));
                    }
                    if let Some(w) = p.iter().find(|w| fam.contains(w.as_str())) {
                        out.push(format!("{}.{}: the phrase {text:?} holds {w:?} of the verb family", a.name, arg.name));
                    }
                    // a phrase inside a phrase of another value says both (`admin rights` in `without
                    // admin rights`)
                    for q in cs.iter().filter(|o| o.value != c.value).flat_map(|o| &o.phrases) {
                        if q.windows(p.len()).any(|w| w == p.as_slice()) {
                            out.push(format!("{}.{}: the phrase {text:?} stands inside {:?} of another value", a.name, arg.name, q.join(" ")));
                        }
                    }
                }
            }
        }
        // what an order names: an object word, the first argument of a sentence that is no choice,
        // or what `order_objects` declares (none, `[]`, only for an action that takes no such argument)
        if !a.read_only {
            let other = a.args.iter().any(|y| !matches!(y.kind, Kind::Choice(_)) && y.derived_from.is_none() && !y.secret);
            match a.order_object.as_deref() {
                Some([]) if other => out.push(format!("{}: order_objects: none, and it takes an argument", a.name)),
                Some([]) => {}
                Some(ns) => {
                    for n in ns.iter().filter(|n| a.arg(n).is_none()) {
                        out.push(format!("{}: order_objects: {n} is no argument", a.name));
                    }
                }
                None if a.object_words.iter().all(|o| cat.preposition_words.contains(o.split(' ').next().unwrap_or("")))
                    && crate::order::object_args(a).is_empty() =>
                {
                    out.push(format!("{}: an order of it names no object (object_words or order_objects)", a.name))
                }
                None => {}
            }
        }
        for (name, values) in a.runs_now.iter().flatten() {
            match a.arg(name).map(|x| &x.kind) {
                Some(Kind::Choice(cs)) => {
                    for v in values.iter().filter(|v| !cs.iter().any(|c| crate::catalog::value_key(&c.value) == **v)) {
                        out.push(format!("{}: runs_now: {v:?} is no value of {name}", a.name));
                    }
                }
                _ => out.push(format!("{}: runs_now: {name} is no choice of the action", a.name)),
            }
        }
    }
    out
}

fn verb_values(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    // the entries that say a direction (`enable`, `turn on`: the `verbs` of an on or off value) and
    // the words that say none without their particle (`turn`, `switch`, `set`: `neutral_verbs`)
    let choices = || cat.actions().iter().flat_map(|a| &a.args).filter_map(|x| match &x.kind {
        Kind::Choice(cs) => Some((x, cs)),
        _ => None,
    });
    let on_off = |cs: &Vec<crate::catalog::Choice>| cs.iter().any(|c| c.label == "on") && cs.iter().any(|c| c.label == "off");
    let said_by = |label: &str| -> BTreeSet<&String> {
        choices().filter(|(_, cs)| on_off(cs)).flat_map(|(_, cs)| cs.iter().filter(|c| c.label == label).flat_map(|c| &c.verbs)).collect()
    };
    let (on, off) = (said_by("on"), said_by("off"));
    let neutral: BTreeSet<&String> = choices().filter(|(_, cs)| on_off(cs)).flat_map(|(x, _)| &x.neutral_verbs).filter(|w| !w.contains(' ')).collect();
    // an action whose family says one direction that no choice of it carries is that direction
    // itself (`apparmor_notifications_enable`): a word that says none without its particle is no verb
    // of it (`switch the apparmor notifications` turned them on)
    for a in cat.actions().iter().filter(|a| !a.read_only) {
        let listed = |w: &String| a.args.iter().any(|x| matches!(&x.kind, Kind::Choice(cs) if cs.iter().any(|c| c.verbs.contains(w))));
        let entries: Vec<String> = a.verb_family.iter().cloned().chain(a.verb_phrases.iter().map(|(v, p)| format!("{v} {p}"))).collect();
        let says = |d: &BTreeSet<&String>| entries.iter().any(|w| d.contains(w) && !listed(w));
        if says(&on) != says(&off) {
            for w in a.verb_family.iter().filter(|w| neutral.contains(w)) {
                out.push(format!("{}: {w:?} says no direction without its particle, and the action is one direction", a.name));
            }
        }
    }
    for a in cat.actions().iter().filter(|a| !a.read_only) {
        let family: Vec<String> = a
            .verb_family
            .iter()
            .cloned()
            .chain(a.verb_phrases.iter().map(|(v, p)| format!("{v} {p}")))
            .collect();
        for arg in &a.args {
            let Kind::Choice(cs) = &arg.kind else {
                if !arg.neutral_verbs.is_empty() {
                    out.push(format!("{}.{}: neutral_verbs on no choice", a.name, arg.name));
                }
                continue;
            };
            let listed: Vec<&String> = cs
                .iter()
                .flat_map(|c| &c.verbs)
                .chain(&arg.neutral_verbs)
                .collect();
            for w in listed.iter().filter(|w| !family.contains(**w)) {
                out.push(format!("{}.{}: {w:?} is no entry of the verb family", a.name, arg.name));
            }
            let on_off = arg.kind.is_flag()
                && cs.iter().any(|c| c.label == "on")
                && cs.iter().any(|c| c.label == "off");
            let cued = family.iter().any(|w| cs.iter().any(|c| c.cues.contains(w)));
            if !(on_off || cued || !listed.is_empty()) {
                continue;
            }
            for w in &family {
                match listed.iter().filter(|x| **x == w).count() {
                    1 => {}
                    0 => out.push(format!(
                        "{}.{}: the verb {w:?} says no value and is not neutral",
                        a.name, arg.name
                    )),
                    _ => out.push(format!("{}.{}: the verb {w:?} is listed twice", a.name, arg.name)),
                }
            }
        }
    }
    out
}

/// An object word of a read that holds a verb of a change family (`open ports`, `snapshot stats`) is
/// reached only through a look that opens with one of its openings: alone, after a courtesy or after
/// a word of the module, the question grammar refuses it (`open the firewall` orders a change).
fn look_objects(cat: &Catalog) -> Vec<String> {
    let none = crate::lists::StaticLists(Default::default());
    let mut out = Vec::new();
    for a in cat.actions().iter().filter(|a| a.read_only) {
        for o in a.object_words.iter().filter(|o| o.split_whitespace().any(|w| cat.change_verbs.contains(w))) {
            let module = a.module.split('_').next().unwrap_or("");
            for line in [o.clone(), format!("the {o}"), format!("please {o}"), format!("{module} {o}")] {
                if crate::order::look(cat, a, &line, None, &Default::default(), &none).is_ok() {
                    out.push(format!("{}: the object word {o:?} holds a verb of a change and {line:?} is a look", a.name));
                }
            }
        }
    }
    out
}

/// The states of a read (`order::look`): only a read has them, each is a word of the closed
/// `state_words` and names a field of the answer. That the field is in ursine's answer is held by
/// `order_grammar::a_state_a_read_declares_is_a_field_of_its_answer`, which builds the answers
/// from ursine's own types.
fn states(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions().iter().filter(|a| !a.states.is_empty()) {
        if !a.read_only {
            out.push(format!("{}: states on a change", a.name));
        }
        let module: Vec<&str> = a.module.split('_').collect();
        // the path of the entries of each list the read's own answer holds (`services`)
        let lists: Vec<(&str, &str)> = crate::socket::SOURCES
            .iter()
            .filter(|s| s.1 == a.name)
            .map(|s| (s.0, s.3))
            .collect();
        for (key, states) in &a.states {
            let paths: Vec<&str> = lists.iter().filter(|l| l.0 == key).map(|l| l.1).collect();
            if !(a.object_words.contains(key) || module.contains(&key.as_str()) || !paths.is_empty()) {
                out.push(format!(
                    "{}: the states of {key:?}, which is no object word, word of the module or list of the read",
                    a.name
                ));
            }
            for (w, field) in states {
                if !cat.state_words.contains(w) {
                    out.push(format!("{}: {w:?} is no word of state_words", a.name));
                }
                // `[]` steps into the entries of a list; every other step is a field
                let steps: Vec<&str> = field.split('.').collect();
                let bad = |(i, s): (usize, &&str)| {
                    let name = s.strip_suffix("[]").unwrap_or(s);
                    name.is_empty() && !(i == 0 && *s == "[]")
                };
                if field.is_empty() || steps.iter().enumerate().any(bad) {
                    out.push(format!("{}: the state {w:?} of {key:?} names no field", a.name));
                }
                // a state of an entry is a field of that entry (`list_services.services`: `services[].state`)
                let of_entry = |p: &&str| {
                    let p = if p.is_empty() { "[].".to_string() } else { format!("{p}[].") };
                    field.starts_with(&p)
                };
                if !paths.is_empty() && !paths.iter().any(of_entry) {
                    out.push(format!("{}: the state {w:?} of the list {key:?} is no field of its entries", a.name));
                }
            }
        }
    }
    out
}

/// Is `w` the base form of a verb:a verb of the irregular table is one (`bring`, `build`); one of
/// its listed forms is not (`built`, `drove`); a word that ends as a regular past or participle
/// (`-ed`), a present participle (`-ing`) or a third person (`-s`, not `-ss`) is not, unless the
/// language lists it as a base form that ends so (`suffixed_base_forms`: `shred`, `ping`, `mkfs`).
pub fn base_form(cat: &Catalog, w: &str) -> bool {
    if cat.irregular_verbs.contains_key(w) || cat.suffixed_base_forms.contains(w) {
        return true;
    }
    let ending = w.ends_with("ed") || w.ends_with("ing") || (w.ends_with('s') && !w.ends_with("ss"));
    !ending && !cat.irregular_verbs.values().flatten().any(|f| f == w)
}

fn destructive(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for a in cat.actions() {
        if !a.destructive {
            if a.confirm_target.is_some() || a.confirm_word.is_some() {
                out.push(format!(
                    "{} is not destructive and names a confirmation",
                    a.name
                ));
            }
            continue;
        }
        match a.confirm_target.as_deref() {
            None => out.push(format!("{} has no confirm_target", a.name)),
            Some("confirm_word") => {}
            Some(t) => match a.arg(t) {
                None => out.push(format!("{}: confirm_target {t} is no argument", a.name)),
                Some(x)
                    if !matches!(x.kind, Kind::Text | Kind::Number { .. } | Kind::Choice(_))
                        || x.secret =>
                {
                    out.push(format!("{}: {t} cannot be typed again", a.name));
                }
                Some(_) => {}
            },
        }
        match a.confirm_word.as_deref() {
            None => out.push(format!("{} has no confirm_word", a.name)),
            Some(w) if w.is_empty() || !w.chars().all(|c| c.is_ascii_lowercase()) => {
                out.push(format!(
                    "{}: confirm_word {w:?} is not one plain word",
                    a.name
                ));
            }
            Some(w) => {
                if let Some(other) = seen.insert(w, &a.name) {
                    out.push(format!("{other} and {} share the confirm_word {w}", a.name));
                }
            }
        }
    }
    out
}

fn consequences(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions().iter().filter(|a| !a.read_only) {
        match &a.consequence {
            None => out.push(format!(
                "{} has neither a consequence line nor none",
                a.name
            )),
            Some(Consequence::None) => {}
            Some(Consequence::Line(l)) if l.trim().is_empty() => {
                out.push(format!("{}: empty consequence", a.name))
            }
            Some(Consequence::Line(_)) => {}
            Some(Consequence::ByValue { arg, lines }) => match a.arg(arg) {
                Some(x) => {
                    if let Kind::Choice(cs) = &x.kind {
                        for c in cs {
                            if !lines.iter().any(|(v, _)| *v == c.value) {
                                out.push(format!("{}: no line for {arg}={}", a.name, c.value));
                            }
                        }
                        if !x.required && !lines.iter().any(|(v, _)| v.is_null()) {
                            out.push(format!("{}: no line for {arg} not set", a.name));
                        }
                        for (v, _) in lines {
                            if !v.is_null() && !cs.iter().any(|c| c.value == *v) {
                                out.push(format!(
                                    "{}: a line for {v}, which {arg} cannot be",
                                    a.name
                                ));
                            }
                        }
                    } else {
                        out.push(format!("{}: {arg} is no flag or fixed list", a.name));
                    }
                }
                None => out.push(format!(
                    "{}: consequence names {arg}, which is no argument",
                    a.name
                )),
            },
        }
    }
    for a in cat.actions().iter().filter(|a| a.read_only) {
        match (&a.consequence, a.writes_when.as_slice()) {
            (None, []) => {}
            (Some(_), []) => out.push(format!("{} is a read and has a consequence", a.name)),
            // a read whose call writes when a flag is true says so for that value, and only there
            (Some(Consequence::ByValue { arg, lines }), [flag])
                if arg == flag
                    && lines
                        .iter()
                        .all(|(v, l)| (*v == Value::Bool(true)) == l.is_some())
                    && lines.len() == 3 => {}
            _ => out.push(format!(
                "{}: a read that writes when {} is true needs a consequence line for exactly that value",
                a.name,
                a.writes_when.join(", ")
            )),
        }
    }
    out
}

fn readbacks(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions().iter().filter(|a| !a.read_only) {
        match &a.readback {
            None => out.push(format!("{} has neither a readback nor none", a.name)),
            Some(ReadbackSpec::None) => {}
            Some(ReadbackSpec::Status) => {}
            Some(ReadbackSpec::Read(rb)) => {
                let Some(r) = cat.action(&rb.action) else {
                    out.push(format!("{}: readback {} does not exist", a.name, rb.action));
                    continue;
                };
                if !r.read_only {
                    out.push(format!("{}: readback {} is not read-only", a.name, r.name));
                }
                if r.module != a.module {
                    out.push(format!(
                        "{}: readback {} is of module {}",
                        a.name, r.name, r.module
                    ));
                }
                for (read_arg, from) in &rb.args {
                    if r.arg(read_arg).is_none() {
                        out.push(format!("{}: {} has no argument {read_arg}", a.name, r.name));
                    }
                    match a.arg(from) {
                        None => out.push(format!(
                            "{}: readback takes {from}, which the action lacks",
                            a.name
                        )),
                        Some(x) if x.secret => {
                            out.push(format!("{}: readback takes the secret {from}", a.name))
                        }
                        Some(_) => {}
                    }
                }
                match rb.filter.as_deref().map(|f| a.arg(f)) {
                    Some(None) => out.push(format!(
                        "{}: the readback filters by an argument the action lacks",
                        a.name
                    )),
                    Some(Some(x)) if x.secret => {
                        out.push(format!("{}: the readback filters by the secret {}", a.name, x.name))
                    }
                    _ => {}
                }
                for x in r.args.iter().filter(|x| x.required) {
                    if !rb.args.contains_key(&x.name) {
                        out.push(format!(
                            "{}: required {} of {} is not taken from the action",
                            a.name, x.name, r.name
                        ));
                    }
                }
                if r.args
                    .iter()
                    .any(|x| x.secret && rb.args.contains_key(&x.name))
                {
                    out.push(format!("{}: the readback takes a secret argument", a.name));
                }
            }
        }
    }
    for a in cat.actions().iter().filter(|a| a.read_only) {
        if a.readback.is_some() {
            out.push(format!("{} is a read and has a readback", a.name));
        }
    }
    out
}

fn secrets(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        for x in &a.args {
            if x.secret && x.not_secret {
                out.push(format!(
                    "{}.{} is both secret and not_secret",
                    a.name, x.name
                ));
            }
            if name_holds_secret_cue(&x.name) && !(x.secret || x.not_secret) {
                out.push(format!(
                    "{}.{} holds a secret cue word and is neither secret nor not_secret",
                    a.name, x.name
                ));
            }
            if x.secret && x.cues.is_empty() {
                out.push(format!(
                    "{}.{} is secret and lists none of the usual spellings of its name",
                    a.name, x.name
                ));
            }
            if x.secret && x.list.is_some() {
                out.push(format!("{}.{}: a secret has no list", a.name, x.name));
            }
        }
    }
    out
}

const PLACEHOLDERS: &[&str] = &[
    "", "todo", "tbd", "default", "none", "n/a", "-", "unknown", "nothing",
];

/// Every argument a sentence shows has the plain words a screen puts in its slot when it has no
/// value: `noun` when it is still to be given, `unset` when it is optional and left out; and the
/// `lead` these stand in for is what a sentence of the action says just before the slot.
fn slot_words(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        for x in a.args.iter().filter(|x| x.derived_from.is_none()) {
            let asked = x.required || !x.one_of.is_empty() || !x.required_when.is_empty();
            if asked && x.noun.as_deref().is_none_or(|n| n.trim().is_empty()) {
                out.push(format!("{}.{} has no noun", a.name, x.name));
            }
            let optional = !x.required && x.one_of.is_empty();
            // an empty `unset` takes the slot and its lead out of a line that shows no value; it
            // needs the lead, and for a change the line that says what leaving it out does
            let silent = x.unset.as_deref() == Some("")
                && x.lead.is_some()
                && (a.read_only || x.default_effect.is_some());
            if optional && !silent && x.unset.as_deref().is_none_or(|n| n.trim().is_empty()) {
                out.push(format!(
                    "{}.{} is optional and has no unset",
                    a.name, x.name
                ));
            }
            let Some(lead) = &x.lead else { continue };
            let sentences = std::iter::once(&a.segments).chain(a.alt.iter().map(|s| &s.1));
            let led = sentences.flat_map(|s| s.windows(2)).any(|w| {
                matches!(&w[0], Segment::Text(t) if t.ends_with(&format!("{lead} ")))
                    && w[1] == Segment::Slot(x.name.clone())
            });
            if !led {
                out.push(format!(
                    "{}.{}: no sentence says the lead {lead:?} before the slot",
                    a.name, x.name
                ));
            }
        }
    }
    out
}

fn default_effects(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions().iter().filter(|a| !a.read_only) {
        for x in a
            .args
            .iter()
            .filter(|x| !x.required && x.derived_from.is_none())
        {
            match x.default_effect.as_deref() {
                None => out.push(format!(
                    "{}.{} is optional and has no default_effect",
                    a.name, x.name
                )),
                Some(d)
                    if d.split_whitespace().count() < 3
                        || PLACEHOLDERS.contains(&d.trim().to_lowercase().as_str()) =>
                {
                    out.push(format!(
                        "{}.{}: default_effect {d:?} says nothing",
                        a.name, x.name
                    ));
                }
                Some(_) => {}
            }
        }
    }
    out
}

fn cues(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        for x in &a.args {
            let Kind::Choice(cs) = &x.kind else { continue };
            let mut seen: BTreeMap<&str, &Value> = BTreeMap::new();
            for c in cs {
                if c.cues.is_empty() {
                    out.push(format!(
                        "{}.{}: the value {} has no cue word",
                        a.name, x.name, c.value
                    ));
                }
                if x.kind.is_flag() {
                    for w in &c.cues {
                        if let Some(prev) = seen.insert(w, &c.value) {
                            out.push(format!(
                                "{}.{}: the cue word {w:?} selects both {prev} and {}",
                                a.name, x.name, c.value
                            ));
                        }
                    }
                }
            }
            let labels: BTreeSet<&str> = cs.iter().map(|c| c.label.as_str()).collect();
            if labels.len() != cs.len() {
                out.push(format!("{}.{}: two values share a label", a.name, x.name));
            }
            // a cue is a whole name, never a name without its number (`ext` is ext2, ext3 or ext4)
            let label_words: Vec<String> = cs
                .iter()
                .flat_map(|c| c.label.split(|ch: char| !ch.is_alphanumeric()))
                .map(str::to_lowercase)
                .collect();
            for w in cs.iter().flat_map(|c| &c.cues) {
                let numbered = |l: &&String| {
                    l.strip_prefix(w.as_str())
                        .is_some_and(|r| r.starts_with(|ch: char| ch.is_ascii_digit()))
                };
                if let Some(l) = label_words.iter().find(numbered) {
                    out.push(format!("{}.{}: the cue word {w:?} is the start of {l:?}", a.name, x.name));
                }
            }
        }
    }
    out
}

fn positions(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        let grounded: Vec<_> = a
            .args
            .iter()
            .filter(|x| x.derived_from.is_none() && !x.secret)
            .collect();
        for class in [Class::Text, Class::Number] {
            let same: Vec<_> = grounded
                .iter()
                .filter(|x| x.kind.class() == class)
                .collect();
            if same.len() >= 2 {
                for x in same {
                    if x.cues.is_empty() {
                        out.push(format!(
                            "{}.{} shares its type with another argument and has no cue words",
                            a.name, x.name
                        ));
                    }
                }
            }
        }
    }
    out
}

fn lists(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    for a in cat.actions() {
        for (x, key) in a.args.iter().flat_map(|x| [&x.list, &x.known].into_iter().flatten().map(move |k| (x, k))) {
            // a list of a recipe is read by the recipe runner, not by an ursine read
            if key.starts_with(crate::recipe::LIST_PREFIX) {
                if !crate::recipe::RECIPE_LISTS.contains(&key.as_str()) {
                    out.push(format!("{}.{}: {key} is no list the recipe runner provides", a.name, x.name));
                }
                continue;
            }
            let read = key.split('.').next().unwrap_or("");
            match cat.action(read) {
                None => out.push(format!("{}.{}: list {key} names no action", a.name, x.name)),
                Some(r) if !r.read_only || r.module != a.module => {
                    out.push(format!(
                        "{}.{}: {read} is no read of module {}",
                        a.name, x.name, a.module
                    ));
                }
                Some(_) => {}
            }
            if !key.contains('.') {
                out.push(format!("{}.{}: list {key} has no `.what`", a.name, x.name));
            }
        }
    }
    out
}

/// Every system list declares where its names come from (`list_sources` of `structure.json`): the
/// lists of the arguments and every list `socket::SOURCES` reads. A broadcast list (names another
/// device controls) names its trusted list and its detail lists, all read by `SOURCES`, and the
/// language file holds its two words; a detail list is the list of no argument.
fn list_sources(cat: &Catalog) -> Vec<String> {
    let mut out = Vec::new();
    let sources: BTreeSet<&str> = crate::socket::SOURCES.iter().map(|s| s.0).collect();
    // a list of the recipe runner is read by no ursine row, and only a recipe that uses it must declare it
    let read: BTreeSet<&str> = sources.iter().copied().chain(crate::recipe::RECIPE_LISTS.iter().copied()).collect();
    let used = cat.list_keys();
    for key in used.iter().map(String::as_str).chain(sources.iter().copied()) {
        if !cat.list_sources.contains_key(key) {
            out.push(format!("{key}: no source declared (trusted, broadcast or detail)"));
        }
    }
    for (key, s) in &cat.list_sources {
        if !read.contains(key.as_str()) {
            out.push(format!("{key}: declared, but no row of SOURCES reads it"));
        }
        match s.source.as_str() {
            "broadcast" => {
                for k in s.trusted.iter().chain(&s.details) {
                    if !read.contains(k.as_str()) {
                        out.push(format!("{key}: {k} is read by no row of SOURCES"));
                    }
                }
                if let Some(t) = &s.trusted {
                    if cat.list_sources.get(t).map(|x| x.source.as_str()) != Some("trusted") {
                        out.push(format!("{key}: its trusted list {t} is not declared trusted"));
                    }
                }
                for d in &s.details {
                    if cat.list_sources.get(d).map(|x| x.source.as_str()) != Some("detail") {
                        out.push(format!("{key}: {d} is not declared a detail list"));
                    }
                    let k = format!("entry_detail_{}", d.rsplit('.').next().unwrap_or(d));
                    if cat.ui.get(&k).is_none_or(|v| v.trim().is_empty()) {
                        out.push(format!("{key}: the language file has no text for {k}"));
                    }
                }
                match &s.label {
                    None => out.push(format!("{key}: a broadcast list has no label")),
                    Some(l) => {
                        // the word for a trusted entry only where a trusted list can make one
                        for w in ["trusted", "broadcast"].into_iter().filter(|w| *w == "broadcast" || s.trusted.is_some()) {
                            let k = format!("entry_{w}_{l}");
                            if cat.ui.get(&k).is_none_or(|v| v.trim().is_empty()) {
                                out.push(format!("{key}: the language file has no text for {k}"));
                            }
                        }
                    }
                }
            }
            "trusted" | "detail" => {
                if s.trusted.is_some() || !s.details.is_empty() || s.label.is_some() {
                    out.push(format!("{key}: only a broadcast list has a trusted list, details or a label"));
                }
                if s.source == "detail" && used.contains(key) {
                    out.push(format!("{key}: a detail list is the list of an argument"));
                }
            }
            other => out.push(format!("{key}: source {other:?} is none of trusted, broadcast, detail")),
        }
    }
    out
}

fn ui(cat: &Catalog) -> Vec<String> {
    UI_KEYS
        .iter()
        .filter(|k| cat.ui.get(**k).is_none_or(|v| v.trim().is_empty()))
        .map(|k| format!("the language file has no text for {k}"))
        .collect()
}

fn modules(cat: &Catalog) -> Vec<String> {
    let mut out: Vec<String> = cat
        .modules()
        .iter()
        .filter(|m| {
            cat.module_labels
                .get(*m)
                .is_none_or(|l| l.trim().is_empty())
        })
        .map(|m| format!("no label for module {m}"))
        .collect();
    if cat.stopwords.len() < 10 {
        out.push("the stopword list is missing or too short".into());
    }
    out
}

/// Every parameter has a validity decision (a system list, a shape, free text or its own type), and
/// the decision fits the parameter: a list for an argument that has one, a shape the code knows, free
/// only for text, typed only for a number, a fixed list or a flag.
fn validity(cat: &Catalog) -> Vec<String> {
    use crate::catalog::Valid;
    let mut out = Vec::new();
    for a in cat.actions() {
        for x in &a.args {
            let at = format!("{}.{}", a.name, x.name);
            let text = matches!(x.kind, Kind::Text | Kind::TextList);
            match (&x.valid, x.derived_from.is_some()) {
                (None, _) => out.push(format!("{at}: no validity decision")),
                (Some(Valid::Derived), false) => {
                    out.push(format!("{at}: derived but copies nothing"))
                }
                (Some(_), true) => {}
                (Some(Valid::List), _) if x.list.is_none() => {
                    out.push(format!("{at}: list without a list key"))
                }
                (Some(Valid::Shape(s)), _) if !crate::shape::SHAPES.contains(&s.as_str()) => {
                    out.push(format!("{at}: unknown shape {s}"))
                }
                (Some(Valid::Shape(_)), _) if x.list.is_some() => {
                    out.push(format!("{at}: shape on a listed argument"))
                }
                (Some(Valid::Typed), _) if text => out.push(format!("{at}: text decided as typed")),
                (Some(Valid::Free | Valid::Shape(_)), _)
                    if matches!(x.kind, Kind::Choice(_) | Kind::Number { .. }) =>
                {
                    out.push(format!("{at}: a typed value decided as free or shaped"))
                }
                (Some(v), _) if x.list.is_some() && *v != Valid::List => {
                    out.push(format!("{at}: a listed argument must be decided as list"))
                }
                _ => {}
            }
        }
    }
    out
}

/// The router's data files say each module, word rule, shape and group once (`router::repeated_lines`):
/// their readers keep the first line and would drop a second one without a word.
fn router_files(_: &Catalog) -> Vec<String> {
    crate::router::DATA_FILES
        .iter()
        .flat_map(|(name, text)| crate::router::repeated_lines(text).into_iter().map(move |e| format!("{name}: {e}")))
        .collect()
}
