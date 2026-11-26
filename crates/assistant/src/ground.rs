//! Grounding, condition 3 of the contract: every argument that is sent is in the person's words
//! or was picked from a list code offered; an optional argument that is not grounded is not sent.
//! Code only: no model, no encoder; the same input gives the same result in every build.

use std::collections::BTreeSet;

use serde_json::{json, Value};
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

/// The parts of a word, cut at every character that is no letter or digit and between letters and
/// digits (`2000mib` is `2000`, `mib`), lowercase.
fn letters_and_digits(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<bool> = None;
    for c in s.to_lowercase().chars() {
        if !c.is_alphanumeric() {
            last = None;
            continue;
        }
        let digit = c.is_ascii_digit();
        match (last == Some(digit), out.last_mut()) {
            (true, Some(part)) => part.push(c),
            _ => out.push(c.to_string()),
        }
        last = Some(digit);
    }
    out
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
    // a boot word turns "start" into the choice `enable` and "stop" into `disable`: the request
    // is then about the start at boot, not about starting or stopping now
    let at = |v: &str| choices.iter().position(|c| c.value == json!(v));
    let boot = BOOT_WORDS.iter().any(|w| have.contains(*w));
    if let (true, Some(enable), Some(disable)) = (boot, at("enable"), at("disable")) {
        let off = said(disable) || at("stop").is_some_and(said);
        return if me == if off { disable } else { enable } {
            G::Yes(v.clone(), Vec::new())
        } else {
            G::No
        };
    }
    if said(me) && (0..choices.len()).all(|j| j == me || !said(j)) {
        G::Yes(v.clone(), Vec::new())
    } else {
        G::No
    }
}

/// Words that say "when the computer starts": with them, "start" asks for the choice `enable`
/// and "stop" for the choice `disable`, where a fixed list has both ("make sshd start at boot").
const BOOT_WORDS: &[&str] = &["boot", "startup", "automatically", "autostart"];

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

/// The line with the text of these values and every quoted text blanked out, character for
/// character: a word inside a value (the name `hold-tray`, the full name `'Bob, make him an admin'`)
/// is part of that value, never a cue of a choice the request makes.
pub fn without_values(line: &str, values: &[String]) -> String {
    let mut chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut blank = |s: usize, e: usize| chars[s..e.min(n)].iter_mut().for_each(|c| *c = ' ');
    for v in values {
        for (s, e) in spans(line, v) {
            blank(s, e);
        }
    }
    // a quote opens after a space or at the start and closes before anything but a letter or a
    // digit, so the apostrophe of `don't` opens nothing
    let src: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < src.len() {
        let q = src[i];
        let opens = ['"', '\'', '`', '\u{2018}', '\u{201c}'].contains(&q) && (i == 0 || src[i - 1].is_whitespace());
        let close = |c: char| match q {
            '\u{2018}' => c == '\u{2019}',
            '\u{201c}' => c == '\u{201d}',
            _ => c == q,
        };
        let end = (i + 1..src.len()).find(|&j| close(src[j]) && src.get(j + 1).is_none_or(|n| !n.is_alphanumeric()));
        match end.filter(|_| opens) {
            Some(j) => {
                blank(i, j + 1);
                i = j + 1;
            }
            None => i += 1,
        }
    }
    chars.into_iter().collect()
}

/// The texts of the values an answer proposes for the arguments that are no choice, and the names
/// of the action's system lists the line says: what [`without_values`] blanks before a choice is
/// read from its cue words.
fn value_spans_of(action: &ActionInfo, proposed: &Args, line: &str, lists: &dyn SystemLists) -> Vec<String> {
    let mut texts = Vec::new();
    for a in action.args.iter().filter(|a| !matches!(a.kind, Kind::Choice(_))) {
        if let Some(v) = proposed.get(&a.name) {
            value_texts(v, &mut texts);
        }
        let entries = a.list.as_deref().and_then(|k| lists.entries(k)).unwrap_or_default();
        texts.extend(entries.into_iter().map(|e| e.name).filter(|n| !spans(line, n).is_empty()));
    }
    texts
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
    // a choice is read from the words of the request outside every value it carries
    let masked = without_values(line, &value_spans_of(action, proposed, line, lists));
    let mut grounded: Vec<Option<(Value, Vec<Span>)>> = args
        .iter()
        .map(|a| match proposed.get(&a.name) {
            Some(v) if !v.is_null() => match ground_one(a, v, if matches!(a.kind, Kind::Choice(_)) { &masked } else { line }, lists) {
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
    // role repair: a value the line holds but its own argument cannot take (wrong shape) goes to
    // the one other required, still empty argument whose strict shape it has (never a word)
    for i in 0..args.len() {
        let Some(s) = proposed.get(&args[i].name).and_then(|v| v.as_str()) else {
            continue;
        };
        if grounded[i].is_some() || args[i].secret || s.trim().is_empty() {
            continue;
        }
        let sp = spans(line, s);
        if sp.is_empty() {
            continue;
        }
        let fits: Vec<usize> = (0..args.len())
            .filter(|&j| {
                j != i
                    && args[j].required
                    && !args[j].secret
                    && grounded[j].is_none()
                    && args[j].one_of.is_empty()
                    && matches!(args[j].kind, Kind::Text)
                    && args[j].list.is_none()
                    && matches!(&args[j].valid, Some(Valid::Shape(n))
                        if ["url", "path", "ip", "port_proto"].contains(&n.as_str())
                            && crate::shape::ok(n, s))
            })
            .collect();
        if let [j] = fits[..] {
            grounded[j] = Some((Value::String(s.to_string()), sp));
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
    cat: &Catalog,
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
    let own = own_words(action);
    let verbs_and_cues = said_by_actions(cat);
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
            // a word of the action's own texts ("block port 23") is no name the request states
            .filter(|e| !own.contains(&e.name.to_lowercase()))
            // nor is a word some action has as a verb or a cue, as when the request is no choice
            .filter(|e| !verbs_and_cues.contains(&e.name.to_lowercase()))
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
    // tcp first; a protocol the line says with the port is the only one offered
    let both = ["tcp", "udp"].map(|p| format!("{port}/{p}"));
    let said: Vec<String> = both
        .iter()
        .filter(|v| !spans(line, v).is_empty())
        .cloned()
        .collect();
    let offered = if said.is_empty() { both.to_vec() } else { said };
    fill.iter()
        .filter_map(|n| action.arg(n))
        .filter(|x| x.valid == Some(Valid::Shape("port_proto".into())) && x.kind == Kind::Text)
        .map(|x| (x.name.clone(), offered.clone()))
        .collect()
}

/// The words of a line as typed, without the punctuation around them.
fn tokens(line: &str) -> Vec<&str> {
    line.split_whitespace()
        .map(|t| t.trim_matches(|c: char| ".,;:!?\"'()".contains(c)))
        .filter(|t| !t.is_empty())
        .collect()
}

/// The lowercase words the texts of an action hold: its sentences, and the words that lead to,
/// stand for and point at its arguments and their fixed values. None of them names an entry.
fn own_words(action: &ActionInfo) -> BTreeSet<String> {
    let mut texts: Vec<&str> = vec![&action.sentence];
    texts.extend(action.verb_forms.iter().map(String::as_str));
    texts.extend(action.object_words.iter().map(String::as_str));
    for x in &action.args {
        texts.extend(x.cues.iter().map(String::as_str));
        texts.extend(
            [&x.lead, &x.noun, &x.unset]
                .into_iter()
                .flatten()
                .map(String::as_str),
        );
        if let Kind::Choice(cs) = &x.kind {
            texts.extend(cs.iter().map(|c| c.label.as_str()));
            texts.extend(cs.iter().flat_map(|c| c.cues.iter().map(String::as_str)));
        }
    }
    texts.into_iter().flat_map(plain_words).collect()
}

/// The lowercase words of these values: no word of the line that is one of them names
/// something else.
fn carried_words(sent: &Args) -> BTreeSet<String> {
    let mut texts = Vec::new();
    sent.values().for_each(|v| value_texts(v, &mut texts));
    texts.iter().flat_map(|t| plain_words(t)).collect()
}

/// The list an asked argument reads (its own, or the one of its group), and the argument and
/// value an entry of it is put in as: the name for the text member, the listed value otherwise.
fn listed_slot<'a>(action: &'a ActionInfo, x: &'a ArgInfo) -> Option<(String, &'a ArgInfo, bool)> {
    let members = || {
        action
            .args
            .iter()
            .filter(|y| y.name == x.name || x.one_of.contains(&y.name))
    };
    let key = members().find_map(|y| y.list.clone())?;
    if members().any(|y| y.secret) {
        return None;
    }
    match members().find(|y| y.kind == Kind::Text) {
        Some(text) => Some((key, text, true)),
        None if matches!(x.kind, Kind::Number { .. }) => Some((key, x, false)),
        None => None,
    }
}

fn slot_value(e: &ListEntry, by_name: bool) -> Value {
    if by_name {
        Value::String(e.name.clone())
    } else {
        e.value.clone()
    }
}

/// Does a sent value (or one of the values of a sent list) hold this entry?
fn says(v: &Value, e: &ListEntry, name: &str) -> bool {
    match v {
        Value::Array(items) => items.iter().any(|x| says(x, e, name)),
        _ => *v == e.value || v.as_str().is_some_and(|s| s.to_lowercase() == name),
    }
}

/// A name the system lists for an argument of `action` that the answer sent, that the line says
/// whole, and that the answer does not send: `stop sshd and cupsd` answered by the stop of `sshd`
/// drops `cupsd`. No reading of the code makes such a change certain.
pub fn dropped_listed(
    action: &ActionInfo,
    sent: &Args,
    line: &str,
    lists: &dyn SystemLists,
) -> bool {
    let words = crate::router::request_words(line);
    let keys = action.args.iter().filter(|a| sent.contains_key(&a.name));
    keys.filter_map(|a| a.list.as_ref()).any(|key| {
        lists.entries(key).unwrap_or_default().iter().any(|e| {
            let name = e.name.to_lowercase();
            words.contains(&name) && !sent.values().any(|v| says(v, e, &name))
        })
    })
}

/// A value of a list as an asked argument takes it: the argument that is filled and the value.
pub type Settled = (String, Value);

/// The words some action has as a verb or as a cue: a word of the request that is one of them is as
/// likely a word of the request (`block every connection`) as the name of a listed value (the zone
/// `block`), so it settles no value by itself.
fn said_by_actions(cat: &Catalog) -> BTreeSet<String> {
    cat.actions()
        .iter()
        .flat_map(|a| {
            let cues = a.args.iter().flat_map(|x| x.cues.iter());
            a.verb_forms.iter().chain(cues).flat_map(|c| plain_words(c))
        })
        .collect()
}

/// The words of the line that point at one of these entries (three letters or more, a whole word of
/// its name: `cups` of `cups-browsed`, not `system` of `systemd-networkd`): the words that name the
/// object an asked value will be, which the question for it settles. Two words that point at
/// different entries name two objects (`the network service and the cups service`), and none of
/// them is the one object the question settles.
pub fn pointing_words(entries: &[ListEntry], line: &str) -> Vec<String> {
    let hits: Vec<(String, Vec<usize>)> = plain_words(line)
        .into_iter()
        .filter(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit()))
        .map(|w| {
            let at: Vec<usize> = (0..entries.len()).filter(|&i| plain_words(&entries[i].name).contains(&w)).collect();
            (w, at)
        })
        .filter(|h| !h.1.is_empty())
        .collect();
    if hits.iter().any(|h| h.1 != hits[0].1) {
        return Vec::new();
    }
    hits.into_iter().map(|h| h.0).collect()
}

/// For each asked argument with a system list, the entries the words of the line point at
/// without naming one whole: "cups" points at `cupsd` and `cups-browsed`. A word counts when it
/// has three letters or more, is no stopword, no word of the action's own texts, no number and no
/// word of a value that is sent; a word the templates know (`known`) points only at an entry that
/// begins with it, any other also at one that holds it. Two asked arguments that read one list
/// get nothing. The entries are ordered as `crate::lists::matching` orders them; with each
/// asked argument goes the argument and value its one entry would be sent as, when a word that
/// no action has as a verb or a cue points at it.
pub fn near_listed(
    cat: &Catalog,
    action: &ActionInfo,
    fill: &[String],
    sent: &Args,
    line: &str,
    lists: &dyn SystemLists,
    known: &dyn Fn(&str) -> bool,
) -> std::collections::BTreeMap<String, (Vec<ListEntry>, Option<Settled>)> {
    let (own, carried) = (own_words(action), carried_words(sent));
    let words: Vec<(String, bool)> = tokens(line)
        .into_iter()
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit()))
        .filter(|w| !cat.stopwords.contains(w) && !own.contains(w) && !carried.contains(w))
        .filter(|w| !w.contains(&crate::secret::HIDDEN.to_lowercase()))
        .map(|w| {
            let begins = known(&w);
            (w, begins)
        })
        .collect();
    let slots: Vec<(&ArgInfo, String, &ArgInfo, bool)> = fill
        .iter()
        .filter_map(|n| action.arg(n))
        .filter_map(|x| listed_slot(action, x).map(|(key, to, by_name)| (x, key, to, by_name)))
        .collect();
    let said = said_by_actions(cat);
    let mut out = std::collections::BTreeMap::new();
    for (x, key, to, by_name) in &slots {
        if words.is_empty() || slots.iter().filter(|s| s.1 == *key).count() != 1 {
            continue;
        }
        let entries = lists.entries(key).unwrap_or_default();
        // a name of several words the line says whole (`ssh-keygen`, which the redaction of a
        // line with a cue word writes as two words) wins over every entry a part points at
        let said_words = plain_words(line);
        let whole: Vec<ListEntry> = entries
            .iter()
            .filter(|e| {
                let name = plain_words(&e.name);
                name.len() > 1 && said_words.windows(name.len()).any(|run| run == name)
            })
            .cloned()
            .collect();
        if let [e] = whole.as_slice() {
            let one = Some((to.name.clone(), slot_value(e, *by_name)));
            out.insert(x.name.clone(), (whole, one));
            continue;
        }
        let found = crate::lists::matching(&entries, &words);
        // a word that some action knows as a verb or as a cue settles no value by itself: it is
        // as likely a word of the request ("block every connection") as a name (the zone `block`)
        let names: Vec<(String, bool)> = words
            .iter()
            .filter(|w| !said.contains(&w.0))
            .cloned()
            .collect();
        let sure = crate::lists::matching(&entries, &names);
        let one = match (found.as_slice(), sure.as_slice()) {
            ([e], [_]) => Some((to.name.clone(), slot_value(e, *by_name))),
            _ => None,
        };
        if !found.is_empty() {
            out.insert(x.name.clone(), (found, one));
        }
    }
    out
}

/// "my", "me", "mine": the user an action asks for is the person who is logged in.
const SELF_WORDS: &[&str] = &["my", "me", "mine", "myself"];
pub(crate) const USERS_LIST: &str = "list_users.users";

/// The asked user argument and what it is filled with when the line says "my", "me" or "mine"
/// and names nobody else: the login user of the conversation, as the user list of the system
/// holds them. Nothing when the line holds a word that could be another name (one the templates
/// do not know and no sent value carries), or when the list does not hold the login user.
pub fn own_user(
    action: &ActionInfo,
    fill: &[String],
    sent: &Args,
    line: &str,
    login: &str,
    lists: &dyn SystemLists,
    known: &dyn Fn(&str) -> bool,
) -> Option<(String, Settled)> {
    let words: Vec<String> = tokens(line).into_iter().map(str::to_lowercase).collect();
    let carried = carried_words(sent);
    let other = |w: &String| {
        !known(w) && !carried.contains(w) && !w.chars().all(|c| c.is_ascii_digit()) && w != login
    };
    if !words.iter().any(|w| SELF_WORDS.contains(&w.as_str())) || words.iter().any(other) {
        return None;
    }
    fill.iter().filter_map(|n| action.arg(n)).find_map(|x| {
        let (key, to, by_name) = listed_slot(action, x).filter(|s| s.0 == USERS_LIST)?;
        let entries = lists.entries(&key)?;
        let e = entries.iter().find(|e| e.name == login)?;
        Some((x.name.clone(), (to.name.clone(), slot_value(e, by_name))))
    })
}

/// The words after which a searched text stands, and the words that end it.
const SEARCH_CUES: &[&str] = &[
    "about",
    "for",
    "containing",
    "contains",
    "matching",
    "mentioning",
];
const SEARCH_ENDS: &[&str] = &["in", "on", "from", "of", "at", "inside", "within"];

/// A pick of an action the model gave no value for: an asked free text that one of the words
/// "about", "for", "containing", "contains", "matching", "mentioning" is a cue of (the text a
/// search looks for) takes the quoted text of the line, or else the words after the last such cue
/// word up to a word that leads to another value ("in", "from"), as if the model had emitted it,
/// so that condition 3 can ground it (`evaluate` decides). So "what does the log say about
/// sshd" does not ask which text to search for. Returns whether a value was put in.
pub fn carry_search(action: &ActionInfo, proposed: &mut Args, fill: &[String], line: &str) -> bool {
    let toks = tokens(line);
    let quoted = ['"', '\'', '`']
        .iter()
        .find_map(|q| {
            let mut parts = line.split(*q);
            parts.next()?;
            parts.next().filter(|_| parts.next().is_some())
        })
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut changed = false;
    for x in fill.iter().filter_map(|n| action.arg(n)) {
        let free = x.kind == Kind::Text && x.valid == Some(Valid::Free) && !x.secret;
        let cue = |t: &&str| -> bool {
            let w = t.to_lowercase();
            SEARCH_CUES.contains(&w.as_str()) && x.cues.contains(&w)
        };
        if !free || x.multiline || proposed.get(&x.name).is_some_and(|v| !v.is_null()) {
            continue;
        }
        let after = toks.iter().rposition(cue).map(|i| {
            let rest = toks[i + 1..].iter();
            let words: Vec<&str> = rest
                .take_while(|t| !SEARCH_ENDS.contains(&t.to_lowercase().as_str()))
                .copied()
                .collect();
            words.join(" ")
        });
        let Some(text) = quoted
            .map(String::from)
            .or(after)
            .filter(|s| !s.is_empty() && !s.contains(crate::secret::HIDDEN))
        else {
            continue;
        };
        proposed.insert(x.name.clone(), Value::String(text));
        changed = true;
    }
    changed
}

/// The words that join two objects a request names (`install hello and ripgrep`, `hello as well as
/// ripgrep`, `hello along with ripgrep`).
const JOINERS: [&str; 7] = ["and", "or", "plus", "&", ",", "well", "along"];

/// The converse of condition 3 for everything the line names: the values and objects of the request
/// that the candidate neither carries nor knows. `unclaimed` gives the values stated by their
/// shape (an address, a quoted text, a path); on top of those, every word of the line that looks
/// like a value (a number, a path, a word no template knows) must be carried by an argument or be
/// a word of the action (its own texts, a stopword, a word of courtesy), whole or in each of its
/// parts (`1-3`, `100mib`); and a plural noun whose singular is a word of the action, with no
/// carried list of two or more to go with it (`partitions`, `accounts`, `packages` next to one
/// carried value), says more than one object. A request that says more than the candidate carries
/// is not certain, whatever the action: `delete partition 1 and partition 2` answered by the
/// delete of partition 1, `install hello and also ripgrep` answered by hello, `delete partitions 1
/// to 3`. General: no action, argument or module is named here.
///
/// A change goes by the accounting rule instead ([`unaccounted_by_change`]): every word of the line
/// must be accounted for, whatever routed the request (the embedding reading, a code reading, a
/// listed value).
pub fn unaccounted(
    cat: &Catalog,
    action: &ActionInfo,
    line: &str,
    carried: &[(&str, &Value)],
    known: &dyn Fn(&str) -> bool,
    pointing: &[String],
) -> Vec<String> {
    if !action.read_only {
        return unaccounted_by_change(cat, action, line, carried, known, pointing);
    }
    let values: Vec<&Value> = carried.iter().map(|c| c.1).collect();
    let values = values.as_slice();
    let mut out = unclaimed(line, values.iter().copied());
    let mut texts = Vec::new();
    values.iter().for_each(|v| value_texts(v, &mut texts));
    let carried: BTreeSet<String> = texts
        .iter()
        .flat_map(|t| plain_words(t).into_iter().chain([t.to_lowercase()]))
        .collect();
    let mut own = own_words(action);
    // the words of the action's name are its own too (`status`, `stats`, `diff`)
    own.extend(action.name.split('_').map(str::to_string));
    let hidden = crate::secret::HIDDEN.to_lowercase();
    let accounted = |t: &str| {
        carried.contains(t)
            || texts
                .iter()
                .any(|c| !spans(c, t).is_empty() || !spans(t, c).is_empty())
    };
    // the words of the modules' names, labels and description lines name this system's things too
    let module_known: BTreeSet<String> = cat
        .module_labels
        .iter()
        .flat_map(|(m, l)| {
            let name = plain_words(&m.replace('_', " "));
            let desc = plain_words(crate::router::description(m));
            name.into_iter().chain(plain_words(l)).chain(desc)
        })
        .collect();
    // a word of the action, of courtesy or of the language's function words names no object
    let plain = |t: &str| {
        own.contains(t) || own.contains(crate::choose::singular(t)) || own.contains(&format!("{t}s")) || own.contains(&format!("{t}es"))
            || cat.politeness_words.contains(t)
            || cat.filler_words.contains(t)
            || cat.stopwords.contains(t)
            || [
                &cat.courtesy_words, &cat.question_words, &cat.preposition_words,
                &cat.auxiliary_words, &cat.all_words, &cat.series_words, &cat.pronoun_words,
                &cat.helper_words, &cat.particle_words, &cat.modal_words, &cat.vague_words,
            ]
            .iter()
            .any(|set| set.contains(t))
    };
    // a number or a path is always a value; any other word is one unless something in the system
    // knows it: a template, a module line or label, a function word. A request that holds one
    // (`the users of my github account`) asks for something this system has no word for.
    // (a word in another form of one the system knows: `switched` for `switch`, `queued`, `waiting`)
    let know = |t: &str| {
        let forms = [
            Some(t),
            Some(crate::choose::singular(t)),
            t.strip_suffix("es"),
            t.strip_suffix("ed"),
            t.strip_suffix("d"),
            t.strip_suffix("ing"),
            t.strip_suffix("ly"),
        ];
        forms.into_iter().flatten().filter(|w| w.len() >= 3).any(|w| {
            known(w) || module_known.contains(w) || known(&format!("{w}e")) || module_known.contains(&format!("{w}e"))
        })
    };
    // a read takes no secret: a hidden marker hides words of the request, which the read cannot carry
    let value_like = |t: &str| {
        t.contains(&hidden)
            || (!plain(t) && (t.chars().any(|c| c.is_ascii_digit()) || t.contains('/') || !know(t)))
    };
    // the parts of a word, split at every non-alphanumeric character and between letters and digits
    let parts = |t: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut last: Option<bool> = None;
        for c in t.chars() {
            if !c.is_alphanumeric() {
                last = None;
                continue;
            }
            let digit = c.is_ascii_digit();
            if last == Some(digit) {
                out.last_mut().expect("a part").push(c);
            } else {
                out.push(c.to_string());
            }
            last = Some(digit);
        }
        out
    };
    // the words as typed, a comma standing for a joiner of its own
    let toks: Vec<String> = line
        .split_whitespace()
        .flat_map(|t| t.split_inclusive(','))
        .flat_map(|t| {
            let (w, comma) = t.strip_suffix(',').map_or((t, false), |w| (w, true));
            [Some(w), comma.then_some(",")]
        })
        .flatten()
        .map(|t| {
            let t = t
                .trim_matches(|c: char| ".;:!?\"'`()".contains(c))
                .to_lowercase();
            // `what's` is `what`, a possessive is its owner
            let one = t.strip_suffix("'s").or_else(|| t.strip_suffix("\u{2019}s"));
            one.map_or(t.clone(), str::to_string)
        })
        .filter(|t| !t.is_empty())
        .collect();
    let joiner = |t: &str| JOINERS.contains(&t);
    let pending = |t: &str| value_like(t) && !accounted(t);
    // every word the request says must be accounted for: a number or a path the candidate does not
    // carry, a second object, a word nothing in the system knows
    for t in &toks {
        if joiner(t) || !pending(t) {
            continue;
        }
        let ps = parts(t);
        if ps.len() > 1 && ps.iter().all(|p| !value_like(p) || accounted(p)) {
            continue;
        }
        out.push(t.clone());
    }
    out
}

/// The accounting rule of a change: the words of the line that nothing accounts for. A change is
/// certain only when it is ordered and every word is accounted for, whatever routed the request.
///
/// The order: the request opens with a verb of the action's family in its base form (`reboot`,
/// `delete`), or with a phrase of the family with its own particle (`power off`, `turn the computer
/// off`; not `power up`), or with a helper verb and a verb of the family after it (`run the initramfs
/// rebuild`). Before it only `please` and the courtesy opening `can you`, `could you`, `would you`,
/// `will you` (then `please` again) may stand. A past or third-person form (`the computer restarted`,
/// `my computer restarts`), a subject or an owner before the verb (`my`, `the`, `that`, `you`,
/// `thanks`, `hi`) and a request with no verb (`the printer hp`) are reports or names, not orders.
///
/// After the order, a word is accounted for by one of these:
/// - a word of the action: its sentence, its `object_words`, the lead, noun and cues of an
///   argument the candidate carries, the label of the carried choice (its cue words only when the
///   line says no word of the label: `bounce nginx`, but `restart nginx on reboot` leaves `reboot`);
/// - a word of its module's name (never of its label or description line: `off` and `computer` of
///   the system's line do not account for `and switch off the computer`);
/// - a word that points at an entry of the system list an asked value is read from (`stop the cups
///   service` points at `cups-browsed`): the question for the value settles it;
/// - a value the candidate carries, whole or a word of it, and a unit after a carried number that
///   the argument carrying it is named by (`end_mib`: `mib` and `mebibytes`, not `mb`);
/// - a word of courtesy or an article (the closed list `courtesy_words`); a pronoun object (`it`,
///   `them`, `that` with no noun after it) never for a destructive action, whose object the request
///   must name;
/// - a hidden marker where a secret value of the action stands: after a cue of the secret and a
///   word or sign that opens its value (`password of bob to [hidden]`), at most one per secret
///   argument; any other marker hides words of the request (`[hidden] change the password`);
/// - `something` where the candidate asks for the value (not for a destructive action);
/// - a preposition (`preposition_words`) that attaches a word accounted for (`on /dev/sda`).
///
/// A form of a verb of the family outside the order, a form of a verb of another change of the
/// module and a form of a cue of a choice the candidate does not carry are never accounted for:
/// they order a second operation (`and switch off the computer`) or report one (`start nginx, it
/// stopped`). Anything else is a meaning the candidate does not carry: a time (`next week`), a
/// condition (`if it crashes`), a question (`should i`, a question mark of any script without the
/// courtesy opening), a refusal or an undo (`cancel`), a second object (`and bob`). General: no
/// action, argument or module is named here.
///
/// A plural of a word of the action or of its module beside one carried value says more than one
/// object (`install the packages hello`, `delete the accounts alice`); `known` says whether a template
/// knows a word (`initramfs` is no plural).
fn unaccounted_by_change(
    cat: &Catalog,
    action: &ActionInfo,
    line: &str,
    carried: &[(&str, &Value)],
    known: &dyn Fn(&str) -> bool,
    pointing: &[String],
) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    let low_words = |s: &str| -> Vec<String> {
        // a slot of a sentence (`{name}`) is no word of it
        let mut out = String::new();
        let mut inside = false;
        for c in s.chars() {
            match c {
                '{' => inside = true,
                '}' => inside = false,
                c if !inside => out.push(c),
                _ => {}
            }
        }
        plain_words(&out)
    };
    let mut texts = Vec::new();
    carried.iter().for_each(|c| value_texts(c.1, &mut texts));
    let line_words: BTreeSet<String> = plain_words(line).into_iter().collect();
    // the words of an action that say what it does, and of a choice
    let choice_words = |c: &crate::catalog::Choice| -> Vec<String> {
        let label = low_words(&c.label);
        if label.iter().any(|w| line_words.contains(w)) {
            label
        } else {
            label.into_iter().chain(c.cues.iter().map(|w| w.to_lowercase())).collect()
        }
    };
    let is_carried = |x: &ArgInfo| carried.iter().find(|c| c.0 == x.name).map(|c| c.1);
    let mut own: BTreeSet<String> = low_words(&action.sentence).into_iter().collect();
    own.extend(action.object_words.iter().cloned());
    // the operations the candidate does not carry: the other values of its choices
    let mut foreign: BTreeSet<String> = BTreeSet::new();
    for x in &action.args {
        let value = is_carried(x);
        match &x.kind {
            Kind::Choice(cs) => {
                for c in cs {
                    if value == Some(&c.value) {
                        own.extend(choice_words(c));
                    } else {
                        foreign.extend(c.cues.iter().map(|w| w.to_lowercase()));
                    }
                }
                own.extend(x.lead.iter().flat_map(|t| low_words(t)));
            }
            _ if value.is_some() => {
                own.extend(x.cues.iter().map(|w| w.to_lowercase()));
                own.extend([&x.lead, &x.noun].into_iter().flatten().flat_map(|t| low_words(t)));
            }
            _ => {}
        }
    }
    // the verbs of the module's other changes: the first word of the sentence, the verb family and
    // the cues of a choice (`restart` is the system's word for its reboot, not for its time zone)
    for other in cat
        .actions()
        .iter()
        .filter(|a| a.module == action.module && a.name != action.name && !a.read_only)
    {
        foreign.extend(low_words(&other.sentence).into_iter().take(1));
        foreign.extend(other.verb_forms.iter().cloned());
        for x in &other.args {
            if let Kind::Choice(cs) = &x.kind {
                foreign.extend(cs.iter().flat_map(|c| c.cues.iter().map(|w| w.to_lowercase())));
            }
        }
    }
    // every form of those words and of the verbs of the action's own family: outside the order they
    // say a second operation or report one, and no other rule accounts for them (`and switch off the
    // computer`, `start nginx, it stopped`, `on` of a switch beside `drop the connection`)
    let mut operations: BTreeSet<String> = action.verb_forms.clone();
    for w in &foreign {
        operations.extend(cat.forms_of(w));
    }
    let module_name: BTreeSet<String> = low_words(&action.module.replace('_', " ")).into_iter().collect();
    // the label and the description line name the objects of the module's other actions: they
    // tell a plural apart below, they account for no word
    let module_full: BTreeSet<String> = module_name
        .iter()
        .cloned()
        .chain(cat.module_labels.get(&action.module).map(|l| low_words(l)).unwrap_or_default())
        .chain(low_words(crate::router::description(&action.module)))
        .collect();
    let by_value = |t: &str| texts.iter().any(|c| c.to_lowercase() == t || !spans(c, t).is_empty());
    // the singular of a word of the action says one of it (`a fixed address`, `addresses`)
    // (not through the verb family: `reboots` of the services' family says no `reboot`)
    let own_or_plural = |t: &str| {
        own.contains(t)
            || [format!("{t}s"), format!("{t}es")]
                .iter()
                .any(|p| own.contains(p) && !action.verb_forms.contains(p))
    };
    let word_ok = |t: &str| {
        own_or_plural(t) || (module_name.contains(t) && !operations.contains(t)) || by_value(t)
            || cat.courtesy_words.contains(t)
            || pointing.iter().any(|w| w == t)
    };
    // a unit after a carried number (`2000 MiB`) is part of the value, when the argument that
    // carries the number is a size in that unit (its name ends in the unit: `end_mib`); a number
    // that is an index or a count (`partition 1`) has none (`the 1 gb partition`)
    let unit_of = |num: &str, unit: &str| {
        num.chars().all(|c| c.is_ascii_digit())
            && carried.iter().any(|(name, v)| {
                let kind = name.rsplit('_').next().unwrap_or("");
                let mut own_texts = Vec::new();
                value_texts(v, &mut own_texts);
                own_texts.iter().any(|x| x == num)
                    && cat.unit_families.iter().any(|f| f.contains(kind) && f.contains(unit))
            })
    };
    // a word of several parts (`root.20261101`, `100mib`) is accounted for when it is whole or
    // when every part is
    let token_ok = |t: &str| word_ok(t) || {
        let ps = letters_and_digits(t);
        ps.len() > 1
            && ps.iter().enumerate().all(|(k, p)| {
                word_ok(p) || (k > 0 && unit_of(&ps[k - 1], p))
            })
    };
    // the words as typed, a hidden marker kept apart, with whether a `:` or `=` stands before each
    let (mut toks, mut marker, mut sign) = (Vec::<String>::new(), Vec::<bool>::new(), Vec::<bool>::new());
    let mut pending = false;
    for raw in line.split_whitespace() {
        if raw.contains(crate::secret::HIDDEN) {
            toks.push(crate::secret::HIDDEN.to_string());
            marker.push(true);
            sign.push(pending);
            pending = false;
            continue;
        }
        let t = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '/').to_lowercase();
        // a possessive is its owner (`alice's`)
        let t = t.strip_suffix("'s").or_else(|| t.strip_suffix("\u{2019}s")).map_or(t.clone(), str::to_string);
        if t.chars().any(char::is_alphanumeric) {
            toks.push(t);
            marker.push(false);
            sign.push(pending);
            pending = raw.ends_with(':') || raw.ends_with('=');
        } else {
            pending = raw.contains(':') || raw.contains('=');
        }
    }
    // the courtesy opening: `please`, then `can you`, `could you`, `would you` or `will you`, then
    // `please`; any other modal (`should you`, `may i`) asks, and so does a question mark without it
    let at = toks.iter().take_while(|t| t.as_str() == "please").count();
    let opening = toks.get(at).is_some_and(|m| cat.modal_words.contains(m))
        && toks.get(at + 1).is_some_and(|n| n == "you");
    let start = if opening {
        at + 2 + toks.iter().skip(at + 2).take_while(|t| t.as_str() == "please").count()
    } else {
        at
    };
    // the name of the module may stand before the verb, as on a command line (`apk install htop`)
    let start = start + toks.iter().skip(start).take_while(|t| module_name.contains(t.as_str())).count();
    // the order and its particle, or a helper verb and the family's verb after it
    let particle_of = |v: &str| {
        action
            .verb_phrases
            .iter()
            .filter(|(pv, _)| pv == v)
            .find_map(|(_, p)| (start + 1..toks.len()).find(|&j| toks[j] == *p))
    };
    let order: Vec<usize> = match toks.get(start) {
        None => Vec::new(),
        Some(v) => match particle_of(v) {
            Some(j) => vec![start, j],
            None if action.verb_family.contains(v) => vec![start],
            None if cat.helper_words.contains(v)
                && toks.get(start + 1).is_some_and(|n| !cat.pronoun_words.contains(n)) =>
            {
                (start + 1..toks.len())
                    .find(|&k| action.verb_family.contains(&toks[k]))
                    .map_or(Vec::new(), |k| vec![start, k])
            }
            None => Vec::new(),
        },
    };
    // where a secret value of the action stands: after a cue of the secret and a word or sign that
    // opens its value
    let secrets = action.args.iter().filter(|x| x.secret && x.derived_from.is_none()).count();
    let secret_cue = |t: &String| {
        action.args.iter().any(|x| x.secret && x.cues.contains(t))
            || crate::rules::stem_hit(std::slice::from_ref(t))
    };
    let value_slot = |i: usize| {
        i > 0
            && (sign[i] || crate::rules::SECRET_OPENERS.contains(&toks[i - 1].as_str()))
            && toks[..i].iter().any(secret_cue)
    };
    // a pronoun object (`reboot it`, `delete them`, `reboot that`): a determiner has its noun after it
    let pronoun = |i: usize| {
        ["it", "them", "they"].contains(&toks[i].as_str())
            || (["this", "that", "these", "those"].contains(&toks[i].as_str())
                && toks.get(i + 1).is_none_or(|n| {
                    cat.courtesy_words.contains(n) || cat.preposition_words.contains(n)
                }))
    };
    // `something` leaves the choice to the assistant: it is what a candidate that asks for the value
    // does, but never for an action that destroys something
    let vague_ok = !action.destructive && carried.iter().any(|c| c.1.is_null());
    let mut out = Vec::new();
    let mut markers = 0;
    for (i, t) in toks.iter().enumerate() {
        if i < start || order.contains(&i) {
            continue;
        }
        if i == start {
            // no order opens the request
            out.push(t.clone());
            continue;
        }
        if marker[i] {
            if markers < secrets && value_slot(i) {
                markers += 1;
            } else {
                out.push(t.clone());
            }
            continue;
        }
        if (action.destructive && pronoun(i)) || (operations.contains(t) && !own.contains(t) && !by_value(t)) {
            out.push(t.clone());
            continue;
        }
        let attached = cat.preposition_words.contains(t)
            && toks[i + 1..]
                .iter()
                .find(|n| !cat.courtesy_words.contains(*n))
                .is_some_and(|n| !cat.preposition_words.contains(n) && token_ok(n));
        // the word that opens a secret value (`to [hidden]`)
        let opens_secret = marker.get(i + 1) == Some(&true) && value_slot(i + 1);
        let unit = i > 0 && unit_of(&toks[i - 1], t);
        if opens_secret {
            continue;
        }
        if !(attached || unit || (vague_ok && cat.vague_words.contains(t)) || token_ok(t)) {
            out.push(t.clone());
        }
    }
    // a question mark of any script (`？`, `¿`) asks unless the courtesy opening comes first
    if !opening && line.nfkc().any(|c| matches!(c, '?' | '¿' | '\u{2E2E}')) {
        out.push("?".to_string());
    }
    // a plural of a word of the action or its module beside one carried value says more than one
    // object (`install the packages hello`, `delete partitions 1 to 3`)
    // (nothing is carried when the value is asked: `upgrade nix packages` names no second object)
    let one_value = carried.iter().any(|c| match c.1 {
        Value::Null | Value::Bool(_) => false,
        Value::Array(a) => a.len() == 1,
        _ => true,
    }) && !carried
        .iter()
        .any(|c| matches!(c.1, Value::Array(a) if a.len() >= 2));
    for t in &toks {
        let one = crate::choose::singular(t);
        if one_value
            && one != t.as_str()
            && t.chars().all(char::is_alphabetic)
            && !own.contains(t.as_str())
            && (own.contains(one) || module_full.contains(one) || (module_full.contains(t.as_str()) && known(one)))
            && !out.contains(t)
        {
            out.push(t.clone());
        }
    }
    out
}
