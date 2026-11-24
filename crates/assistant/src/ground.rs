//! Grounding, condition 3 of the contract: every argument that is sent is in the person's words
//! or was picked from a list code offered; an optional argument that is not grounded is not sent.
//! Code only: no model, no encoder; the same input gives the same result in every build.

use std::collections::BTreeSet;

use serde_json::Value;
use unicode_security::confusable_detection::skeleton;

use crate::catalog::{ActionInfo, ArgInfo, Args, Catalog, Class, Kind, Valid};
use crate::lists::{ListEntry, SystemLists};
use crate::text::{number_tokens, spans, word_range, words_at};

type Span = (usize, usize);

/// What condition 3 says about one proposed call.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Eval {
    /// The arguments that are grounded and will be sent.
    pub sent: Args,
    /// The arguments to ask about, in the action's order: required ones that are missing or not
    /// grounded, and optional ones of a changing action whose emitted value is not grounded.
    pub fill: Vec<String>,
    /// A user said as digits that the system lists as an account number and as a login name:
    /// neither is sent, the person is asked which is meant (the digits).
    pub which: Option<String>,
}

enum G {
    No,
    Yes(Value, Vec<Span>),
}

fn skel(s: &str) -> String {
    skeleton(s).collect()
}

/// A listed entry for the proposed value: by value, or by name (code point), never by look-alike.
fn listed<'a>(
    entries: &'a [crate::lists::ListEntry],
    v: &Value,
) -> Option<&'a crate::lists::ListEntry> {
    entries
        .iter()
        .find(|e| e.value == *v || v.as_str().is_some_and(|s| s == e.name))
}

fn ground_text(arg: &ArgInfo, v: &Value, line: &str, lists: &dyn SystemLists) -> G {
    let entries = arg.list.as_deref().and_then(|k| lists.entries(k));
    // a list the system cannot give is a check that cannot be made: nothing is grounded
    if arg.list.is_some() && entries.is_none() {
        return G::No;
    }
    if let Some(es) = &entries {
        // a name of the system list: equal to a listed one by code point, and said by the person
        let Some(e) = listed(es, v) else {
            return G::No;
        };
        let sp = spans(line, &e.name);
        return if sp.is_empty() {
            G::No
        } else {
            G::Yes(e.value.clone(), sp)
        };
    }
    match v.as_str() {
        Some(s) if !s.trim().is_empty() => {
            let sp = spans(line, s);
            if sp.is_empty() {
                G::No
            } else {
                G::Yes(v.clone(), sp)
            }
        }
        _ => G::No,
    }
}

fn ground_number(
    arg: &ArgInfo,
    v: &Value,
    min: u64,
    max: u64,
    line: &str,
    lists: &dyn SystemLists,
) -> G {
    let entries = arg.list.as_deref().and_then(|k| lists.entries(k));
    if arg.list.is_some() && entries.is_none() {
        return G::No;
    }
    if let Some(es) = &entries {
        let Some(e) = listed(es, v) else {
            return G::No;
        };
        // a listed number is said by the name of its entry or by the number itself, except in a
        // group of which a call names one: a name is then the name argument, never a number
        let mut sp = if arg.one_of.is_empty() {
            spans(line, &e.name)
        } else {
            Vec::new()
        };
        if sp.is_empty() {
            let t = e.value.as_u64().map(|n| n.to_string()).unwrap_or_default();
            sp = number_tokens(line)
                .into_iter()
                .filter(|x| x.0 == t)
                .map(|x| (x.1, x.2))
                .collect();
        }
        return if sp.is_empty() {
            G::No
        } else {
            G::Yes(e.value.clone(), sp)
        };
    }
    let Some(n) = v.as_u64().filter(|n| (min..=max).contains(n)) else {
        return G::No;
    };
    let text = n.to_string();
    let sp: Vec<Span> = number_tokens(line)
        .into_iter()
        .filter(|t| t.0 == text)
        .map(|t| (t.1, t.2))
        .collect();
    if sp.is_empty() {
        G::No
    } else {
        G::Yes(v.clone(), sp)
    }
}

fn plain_words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn ground_choice(choices: &[crate::catalog::Choice], v: &Value, line: &str) -> G {
    let have: BTreeSet<String> = words_at(line).into_iter().map(|w| w.0).collect();
    let only = |i: usize| -> Vec<String> {
        choices[i]
            .cues
            .iter()
            .flat_map(|c| plain_words(c))
            .filter(|w| {
                !choices.iter().enumerate().any(|(j, o)| {
                    j != i && o.cues.iter().flat_map(|c| plain_words(c)).any(|x| x == *w)
                })
            })
            .collect()
    };
    let Some(me) = choices.iter().position(|c| c.value == *v) else {
        return G::No;
    };
    let said = |i: usize| only(i).iter().any(|w| have.contains(w));
    if said(me) && (0..choices.len()).all(|j| j == me || !said(j)) {
        G::Yes(v.clone(), Vec::new())
    } else {
        G::No
    }
}

const END_WORDS: &[&str] = &[
    "end", "last", "latest", "newest", "tail", "recent", "new", "bottom",
];
const FROM_WORDS: &[&str] = &[
    "before", "from", "since", "after", "offset", "byte", "position",
];

fn ground_cursor(v: &Value, line: &str) -> G {
    let have: BTreeSet<String> = words_at(line).into_iter().map(|w| w.0).collect();
    let any = |ws: &[&str]| ws.iter().any(|w| have.contains(*w));
    match v.get("mode").and_then(Value::as_str) {
        Some("end") if any(END_WORDS) => G::Yes(v.clone(), Vec::new()),
        Some("before" | "from") if any(FROM_WORDS) => {
            let Some(n) = v.get("offset").and_then(Value::as_u64) else {
                return G::No;
            };
            let t = n.to_string();
            if number_tokens(line).iter().any(|x| x.0 == t) {
                G::Yes(v.clone(), Vec::new())
            } else {
                G::No
            }
        }
        _ => G::No,
    }
}

/// Every string and number inside a JSON value is said by the person; nothing else is accepted.
fn json_said(v: &Value, line: &str) -> bool {
    match v {
        Value::String(s) => !spans(line, s).is_empty(),
        Value::Number(n) => n
            .as_u64()
            .is_some_and(|n| number_tokens(line).iter().any(|t| t.0 == n.to_string())),
        Value::Array(a) => !a.is_empty() && a.iter().all(|x| json_said(x, line)),
        Value::Object(o) => !o.is_empty() && o.values().all(|x| json_said(x, line)),
        _ => false,
    }
}

fn ground_settings(keys: &[String], v: &Value, line: &str) -> G {
    let Some(o) = v.as_object().filter(|o| !o.is_empty()) else {
        return G::No;
    };
    let have: BTreeSet<String> = words_at(line).into_iter().map(|w| w.0).collect();
    for (k, x) in o {
        if !keys.is_empty() && !keys.contains(k) {
            return G::No;
        }
        if !plain_words(k).iter().all(|w| have.contains(w)) || !json_said(x, line) {
            return G::No;
        }
    }
    G::Yes(v.clone(), Vec::new())
}

fn ground_one(arg: &ArgInfo, v: &Value, line: &str, lists: &dyn SystemLists) -> G {
    let g = ground_kind(arg, v, line, lists);
    // validity: a value that is in the person's words must also have the shape the parameter has
    if let (G::Yes(val, _), Some(Valid::Shape(s))) = (&g, &arg.valid) {
        let all_ok = match val {
            Value::String(x) => crate::shape::ok(s, x),
            Value::Array(items) => items
                .iter()
                .all(|i| i.as_str().is_some_and(|x| crate::shape::ok(s, x))),
            _ => false,
        };
        if !all_ok {
            return G::No;
        }
    }
    g
}

fn ground_kind(arg: &ArgInfo, v: &Value, line: &str, lists: &dyn SystemLists) -> G {
    if arg.secret {
        return G::No;
    }
    match &arg.kind {
        Kind::Text => ground_text(arg, v, line, lists),
        Kind::TextList | Kind::NumberList { .. } => {
            let Some(items) = v.as_array().filter(|a| !a.is_empty()) else {
                return G::No;
            };
            let mut out = Vec::new();
            let mut all = Vec::new();
            for it in items {
                let g = match &arg.kind {
                    Kind::NumberList { min, max } => {
                        ground_number(arg, it, *min, *max, line, lists)
                    }
                    _ => ground_text(arg, it, line, lists),
                };
                match g {
                    G::Yes(val, sp) => {
                        out.push(val);
                        all.extend(sp);
                    }
                    G::No => return G::No,
                }
            }
            G::Yes(Value::Array(out), all)
        }
        Kind::Number { min, max } => ground_number(arg, v, *min, *max, line, lists),
        Kind::Choice(cs) => ground_choice(cs, v, line),
        Kind::Settings { keys } => ground_settings(keys, v, line),
        Kind::Json => {
            if json_said(v, line) {
                G::Yes(v.clone(), Vec::new())
            } else {
                G::No
            }
        }
        Kind::Cursor => ground_cursor(v, line),
    }
}

/// Distance in words from a word to a span (zero is never returned for a word inside the span).
fn word_gap(words: &[(String, usize, usize)], i: usize, span: Span) -> Option<(usize, bool)> {
    let (first, last) = word_range(words, span.0, span.1)?;
    if i < first {
        Some((first - i, true))
    } else if i > last {
        Some((i - last, false))
    } else {
        None
    }
}

/// Condition 3 on one proposed call of `action` against one line of the person's words.
pub fn evaluate(
    cat: &Catalog,
    action: &ActionInfo,
    proposed: &Args,
    line: &str,
    lists: &dyn SystemLists,
) -> Eval {
    let _ = cat;
    let args: Vec<&ArgInfo> = action
        .args
        .iter()
        .filter(|a| a.derived_from.is_none())
        .collect();
    let mut grounded: Vec<Option<(Value, Vec<Span>)>> = args
        .iter()
        .map(|a| match proposed.get(&a.name) {
            Some(v) if !v.is_null() => match ground_one(a, v, line, lists) {
                G::Yes(val, sp) => Some((val, sp)),
                G::No => None,
            },
            _ => None,
        })
        .collect();
    let emitted: Vec<bool> = args
        .iter()
        .map(|a| proposed.get(&a.name).is_some_and(|v| !v.is_null()))
        .collect();
    // position: two or more emitted arguments of one class are told apart by their cue words
    let words = words_at(line);
    for class in [Class::Text, Class::Number] {
        let group: Vec<usize> = (0..args.len())
            .filter(|&i| emitted[i] && args[i].kind.class() == class && !args[i].secret)
            .collect();
        if group.len() < 2 {
            continue;
        }
        let cues: Vec<Vec<String>> = group
            .iter()
            .map(|&i| args[i].cues.iter().flat_map(|c| plain_words(c)).collect())
            .collect();
        // each cue word labels the nearest span within two words (a tie goes to the span after
        // it, so "from 100 to 2000" labels 100 with "from" and 2000 with "to")
        let all: Vec<Span> = group
            .iter()
            .filter_map(|&i| grounded[i].as_ref())
            .flat_map(|g| g.1.iter().copied())
            .collect();
        let mut labels: Vec<(Span, usize)> = Vec::new();
        for (wi, (w, _, _)) in words.iter().enumerate() {
            let owners: Vec<usize> = (0..group.len()).filter(|&g| cues[g].contains(w)).collect();
            if owners.len() != 1 {
                continue;
            }
            let best = all
                .iter()
                .filter_map(|&s| word_gap(&words, wi, s).map(|(d, before)| (d, !before, s)))
                .filter(|x| x.0 <= 2)
                .min();
            if let Some((_, _, s)) = best {
                labels.push((s, owners[0]));
            }
        }
        for (gi, &i) in group.iter().enumerate() {
            let Some((val, sp)) = grounded[i].take() else {
                continue;
            };
            let kept: Vec<Span> = sp
                .into_iter()
                .filter(|s| {
                    labels.iter().any(|l| l.0 == *s && l.1 == gi)
                        && !labels.iter().any(|l| l.0 == *s && l.1 != gi)
                })
                .collect();
            if !kept.is_empty() {
                grounded[i] = Some((val, kept));
            }
        }
    }
    // one span grounds at most one argument
    let mut used: Vec<Span> = Vec::new();
    for g in grounded.iter_mut() {
        let Some((val, sp)) = g.take() else {
            continue;
        };
        if sp.is_empty() {
            *g = Some((val, sp));
        } else if let Some(&s) = sp.iter().find(|s| !used.contains(s)) {
            used.push(s);
            *g = Some((val, vec![s]));
        }
    }
    // a group of which a call names exactly one: said once it is sent; said twice or never, the
    // person is asked once, about its first member, and nothing of the group is sent
    let said_in = |group: &[String]| {
        (0..args.len())
            .filter(|&i| group.contains(&args[i].name) && grounded[i].is_some())
            .count()
    };
    let mut out = Eval::default();
    for (i, a) in args.iter().enumerate() {
        if !a.one_of.is_empty() {
            match (said_in(&a.one_of), &grounded[i]) {
                (1, Some((val, _))) => {
                    if let Some(d) = digits_both_ways(action, a, val, lists) {
                        out.which = Some(d);
                        if !out.fill.contains(&a.one_of[0]) {
                            out.fill.push(a.one_of[0].clone());
                        }
                        continue;
                    }
                    out.sent.insert(a.name.clone(), val.clone());
                }
                (1, None) => {}
                _ if a.one_of[0] == a.name => out.fill.push(a.name.clone()),
                _ => {}
            }
            continue;
        }
        match &grounded[i] {
            Some((val, _)) => {
                out.sent.insert(a.name.clone(), val.clone());
            }
            None if a.required => out.fill.push(a.name.clone()),
            None if emitted[i] && !action.read_only => out.fill.push(a.name.clone()),
            None => {}
        }
    }
    out
}

/// The digits of a user value that the system user list also holds as a login name: the number of
/// an account (a number member) or a login name made of digits (a text member), either of them.
pub fn digits_both_ways(
    action: &ActionInfo,
    arg: &ArgInfo,
    val: &Value,
    lists: &dyn SystemLists,
) -> Option<String> {
    let digits = match val {
        Value::Number(n) => n.as_u64()?.to_string(),
        Value::String(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => s.clone(),
        _ => return None,
    };
    let key = action
        .args
        .iter()
        .filter(|y| arg.one_of.contains(&y.name))
        .find_map(|y| y.list.as_deref())?;
    lists
        .entries(key)?
        .iter()
        .any(|e| e.name == digits)
        .then_some(digits)
}

/// Two names that look alike but are not equal by code point.
pub fn look_alike(a: &str, b: &str) -> bool {
    a != b && skel(a) == skel(b)
}

fn value_texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Number(n) => out.push(n.to_string()),
        Value::Array(a) => a.iter().for_each(|x| value_texts(x, out)),
        Value::Object(o) => o.values().for_each(|x| value_texts(x, out)),
        _ => {}
    }
}

/// The converse of condition 3: the values the line states by their shape (`stated_values`: an
/// address, a hardware address, a number with a unit, a quoted text, a path) that none of these
/// argument values carries, as a whole span one way or the other. A hidden secret is no such value.
pub fn unclaimed<'v>(line: &str, values: impl Iterator<Item = &'v Value>) -> Vec<String> {
    let mut texts = Vec::new();
    values.for_each(|v| value_texts(v, &mut texts));
    crate::text::stated_values(line)
        .into_iter()
        .filter(|s| !s.contains(crate::secret::HIDDEN))
        .filter(|s| {
            !texts
                .iter()
                .any(|t| !spans(t, s).is_empty() || !spans(s, t).is_empty())
        })
        .collect()
}

/// A pick of an action the model gave no value for: an argument that would be asked takes the one
/// name of its system list that the line says, as if the model had emitted it, so that condition
/// 3 can ground it (`evaluate` decides, with every rule it has). Nothing is taken when the line
/// says two listed names, when two asked arguments read the same list, or when the list cannot be
/// read. Returns whether a value was put in.
pub fn carry_listed(
    action: &ActionInfo,
    proposed: &mut Args,
    fill: &[String],
    line: &str,
    lists: &dyn SystemLists,
) -> bool {
    let group = |x: &ArgInfo| -> Vec<&ArgInfo> {
        action
            .args
            .iter()
            .filter(|y| y.name == x.name || x.one_of.contains(&y.name))
            .collect()
    };
    let key_of = |x: &ArgInfo| group(x).iter().find_map(|y| y.list.clone());
    let mut changed = false;
    for x in fill.iter().filter_map(|n| action.arg(n)) {
        let members = group(x);
        let emitted = |y: &&ArgInfo| proposed.get(&y.name).is_some_and(|v| !v.is_null());
        let Some(key) = key_of(x).filter(|_| !members.iter().any(|y| y.secret || emitted(y)))
        else {
            continue;
        };
        let shared = fill
            .iter()
            .filter_map(|n| action.arg(n))
            .filter(|y| key_of(y).as_ref() == Some(&key))
            .count();
        let said: Vec<ListEntry> = lists
            .entries(&key)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| !spans(line, &e.name).is_empty())
            .collect();
        let ([e], 1) = (said.as_slice(), shared) else {
            continue;
        };
        // a name is the text member's value; an argument that is a listed number takes its value
        let (to, v) = match members.iter().find(|y| y.kind == Kind::Text) {
            Some(t) => (t.name.clone(), Value::String(e.name.clone())),
            None if matches!(x.kind, Kind::Number { .. }) => (x.name.clone(), e.value.clone()),
            None => continue,
        };
        proposed.insert(to, v);
        changed = true;
    }
    changed
}

/// A pick of an action the model gave no value for: an asked text argument that has a shape and
/// no system list takes the one word of the line that has that shape and is no word the
/// templates know (`known`), or of several such words the one right after a cue word of the
/// argument, as if the model had emitted it, so that condition 3 can ground it (`evaluate`
/// decides, with every rule it has). So "create a user fatest1" does not ask for the name again.
/// Returns whether a value was put in.
pub fn carry_stated(
    action: &ActionInfo,
    proposed: &mut Args,
    fill: &[String],
    line: &str,
    known: &dyn Fn(&str) -> bool,
) -> bool {
    let tokens: Vec<&str> = line
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| ".,;:!?\"'()".contains(c)))
        .collect();
    let mut changed = false;
    for x in fill.iter().filter_map(|n| action.arg(n)) {
        let Some(Valid::Shape(shape)) = &x.valid else {
            continue;
        };
        if x.kind != Kind::Text || x.secret || x.list.is_some() || !x.one_of.is_empty() {
            continue;
        }
        if proposed.get(&x.name).is_some_and(|v| !v.is_null()) {
            continue;
        }
        let fits: Vec<usize> = (0..tokens.len())
            .filter(|&i| crate::shape::ok(shape, tokens[i]) && !known(&tokens[i].to_lowercase()))
            .collect();
        let cued: Vec<usize> = fits
            .iter()
            .copied()
            .filter(|&i| i > 0 && x.cues.contains(&tokens[i - 1].to_lowercase()))
            .collect();
        let ((&[i], _) | (_, &[i])) = (fits.as_slice(), cued.as_slice()) else {
            continue;
        };
        proposed.insert(x.name.clone(), Value::String(tokens[i].to_string()));
        changed = true;
    }
    changed
}

/// Answers the question for an asked argument can offer, by argument: for a port with its
/// protocol, the one port number the line says with each usual protocol ("open port 8080" offers
/// `8080/tcp` and `8080/udp`), so that the number is not typed again.
pub fn suggestions(
    action: &ActionInfo,
    fill: &[String],
    line: &str,
) -> std::collections::BTreeMap<String, Vec<String>> {
    let ports: Vec<String> = number_tokens(line)
        .into_iter()
        .map(|t| t.0)
        .filter(|n| crate::shape::ok("port_proto", &format!("{n}/tcp")))
        .collect();
    let [port] = ports.as_slice() else {
        return Default::default();
    };
    fill.iter()
        .filter_map(|n| action.arg(n))
        .filter(|x| x.valid == Some(Valid::Shape("port_proto".into())) && x.kind == Kind::Text)
        .map(|x| {
            (
                x.name.clone(),
                vec![format!("{port}/tcp"), format!("{port}/udp")],
            )
        })
        .collect()
}
