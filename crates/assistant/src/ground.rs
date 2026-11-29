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
    /// The arguments a word the redaction hid stands for, with that word (in memory only): set by the
    /// grammar of a certain order, compared with the answer by the form.
    pub stood_for: Vec<(String, crate::secret::RawWord)>,
    /// A hidden word of the request was carried into `sent` as the value of an asked argument (`Dialogue::fill_hidden`):
    /// matched by code, so the call never runs directly and its confirmation shows the value.
    pub filled: bool,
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
        // a name of the system list: equal to a listed one by code point, and said by the person; of the
        // entries of that value, the one the person said (a paired device by its address or by the name it
        // gives itself: `socket::SOURCES`)
        if listed(es, v).is_none() {
            return G::No;
        }
        let mut said = es.iter().filter(|e| e.value == *v || v.as_str().is_some_and(|s| s == e.name)).map(|e| (e, spans(line, &e.name)));
        return match said.find(|(_, sp)| !sp.is_empty()) {
            Some((e, sp)) => G::Yes(e.value.clone(), sp),
            None => G::No,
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

/// A phrased choice (`ArgInfo::phrased`): a phrase of a
/// value or the value itself said whole and in a row (`and their files`, `without a preview`)
/// grounds that value and no other; with none said, the cue words decide as for any choice (the
/// person who picked the action from a list and says `firewall off`). The order grammar alone says whether a request is certain: there only the phrase counts.
fn ground_phrased(choices: &[crate::catalog::Choice], v: &Value, line: &str, widens: Option<&Value>) -> G {
    let toks: Vec<String> = line
        .split_whitespace()
        .map(|t| t.trim_end_matches(['.', '!', '?', ',']).to_ascii_lowercase())
        .collect();
    let says = |c: &crate::catalog::Choice| {
        c.phrases
            .iter()
            .cloned()
            .chain(c.value.as_str().map(|s| vec![s.to_ascii_lowercase()]))
            .any(|p| !p.is_empty() && toks.windows(p.len()).any(|w| w == p.as_slice()))
    };
    let Some(me) = choices.iter().find(|c| c.value == *v) else {
        return G::No;
    };
    let other = choices.iter().any(|c| c.value != *v && says(c));
    if says(me) || other {
        return if other { G::No } else { G::Yes(v.clone(), Vec::new()) };
    }
    // the value that widens a destructive action (`ArgInfo::widens`) is the person's own phrase or nothing: no cue word
    // (`delete` of `delete the user bob`) says it, and neither does the model's proposal
    if widens == Some(v) {
        return G::No;
    }
    ground_choice(choices, v, line)
}

/// Words that say "when the computer starts": with them, "start" asks for the choice `enable`
/// and "stop" for the choice `disable`, where a fixed list has both ("make sshd start at boot").
const BOOT_WORDS: &[&str] = &["boot", "startup", "automatically", "autostart"];

pub(crate) const END_WORDS: &[&str] = &[
    "end", "last", "latest", "newest", "tail", "recent", "new", "bottom",
];
pub(crate) const FROM_WORDS: &[&str] = &[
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
    // a search text of several words is never sent: ursine searches one word at a time, so it is asked before any call
    if arg.one_word && v.as_str().is_some_and(several_words) {
        return G::No;
    }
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

/// A text of several words (ursine searches one word at a time).
pub fn several_words(s: &str) -> bool {
    s.split_whitespace().nth(1).is_some()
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
        Kind::Choice(cs) if arg.phrased => ground_phrased(cs, v, line, arg.widens.as_ref()),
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
/// A name another device controls (a scanned network that is no saved connection, a nearby device
/// not paired), or a value such a list does not hold, is never sent on the request's words, however it
/// was read: it is asked, the entries the words point at offered (`near_listed`) with what tells them
/// apart. Rule N of `docs/designs/dialogue-result.md`.
pub fn ask_broadcast(cat: &Catalog, action: &ActionInfo, ev: &mut Eval, lists: &dyn SystemLists) {
    for a in &action.args {
        let Some(key) = crate::order::list_key(a, action).filter(|k| cat.list_sources.get(k).is_some_and(|s| s.broadcast())) else {
            continue;
        };
        let entries = lists.entries(&key).unwrap_or_default();
        let untrusted = |v: &Value| {
            entries
                .iter()
                .find(|e| e.value == *v || v.as_str() == Some(e.name.as_str()))
                .is_none_or(|e| !cat.entry_trusted(&key, &e.name, lists))
        };
        let asked = ev.sent.get(&a.name).is_some_and(|v| match v {
            Value::Array(items) => items.iter().any(untrusted),
            v => untrusted(v),
        });
        if asked {
            ev.sent.remove(&a.name);
            if !ev.fill.contains(&a.name) {
                let place = |n: &String| action.args.iter().position(|x| x.name == *n);
                let at = ev.fill.partition_point(|n| place(n) < place(&a.name));
                ev.fill.insert(at, a.name.clone());
            }
        }
    }
}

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
    // a default the request does not say is the default, whether or not the model wrote it: it is
    // left out as if never proposed (a choice asked unsaid, `ask_unsaid`, is grounded, or asked, as any)
    let proposed: &Args = &proposed
        .iter()
        .filter(|(k, v)| {
            !action.arg(k).is_some_and(|a| {
                a.phrased
                    && !a.ask_unsaid
                    && a.default_choice().is_some_and(|c| c.value == **v)
                    && matches!(ground_one(a, v, &masked, lists), G::No)
            })
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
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
        // a word the redaction hid stands where a value may: a cue word next to it labels it, not a value
        // further off (`the snapshot root.20261101 to [hidden]`: `to` is the target's)
        let all: Vec<Span> = group
            .iter()
            .filter_map(|&i| grounded[i].as_ref())
            .flat_map(|g| g.1.iter().copied())
            .chain(crate::text::spans(line, crate::secret::HIDDEN))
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
        // a word the redaction hid may be such a value too: it counts, and is never carried
        let hidden = |i: usize| tokens[i] == crate::secret::HIDDEN;
        let fits: Vec<usize> = (0..tokens.len())
            .filter(|&i| hidden(i) || (crate::shape::ok(shape, tokens[i]) && !known(&tokens[i].to_lowercase())))
            .collect();
        let cued: Vec<usize> = fits
            .iter()
            .copied()
            .filter(|&i| i > 0 && x.cues.contains(&tokens[i - 1].to_lowercase()))
            .collect();
        let ((&[i], _) | (_, &[i])) = (fits.as_slice(), cued.as_slice()) else {
            continue;
        };
        if hidden(i) {
            continue;
        }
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

/// For each asked argument with a system list, the entries the words of the line point at
/// without naming one whole: "cups" points at `cupsd` and `cups-browsed`. A word counts when it
/// has three letters or more, is no stopword, no word of the action's own texts, no number and no
/// word of a value that is sent; a word the templates know (`known`) points only at an entry that
/// begins with it, any other also at one that holds it. Two asked arguments that read one list
/// get nothing. The entries are ordered as `crate::lists::matching` orders them. They are offered,
/// never settled: a word that is part of a name, or the words of a name of several words without
/// its signs (`kern log` for `kern.log`), is not the name.
pub fn near_listed(
    cat: &Catalog,
    action: &ActionInfo,
    fill: &[String],
    sent: &Args,
    line: &str,
    lists: &dyn SystemLists,
    known: &dyn Fn(&str) -> bool,
) -> std::collections::BTreeMap<String, Vec<ListEntry>> {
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
    let slots: Vec<(&ArgInfo, String)> = fill
        .iter()
        .filter_map(|n| action.arg(n))
        .filter_map(|x| listed_slot(action, x).map(|(key, _, _)| key).or_else(|| x.known.clone()).map(|key| (x, key)))
        .collect();
    let mut out = std::collections::BTreeMap::new();
    for (x, key) in &slots {
        if words.is_empty() || slots.iter().filter(|s| s.1 == *key).count() != 1 {
            continue;
        }
        let entries = lists.entries(key).unwrap_or_default();
        // a name of several words the line says whole (`ssh-keygen`, which the redaction of a
        // line with a cue word writes as two words) is the one entry offered, before every entry a
        // part points at
        let said_words = plain_words(line);
        let whole: Vec<ListEntry> = entries
            .iter()
            .filter(|e| {
                let name = plain_words(&e.name);
                name.len() > 1 && said_words.windows(name.len()).any(|run| run == name)
            })
            .cloned()
            .collect();
        // a name another device gives may look like one of the system's own: every entry a word of the
        // request is part of, by its look (`home` offers `home` and `MyHomeNet`; `cafe` a Cyrillic `Сafe`)
        let broadcast = cat.list_sources.get(key).is_some_and(|s| s.broadcast());
        let found = if broadcast {
            entries
                .iter()
                .filter(|e| {
                    let look = crate::secret::look_key(&e.name).replace(' ', "");
                    words.iter().any(|(w, _)| look.contains(&crate::secret::look_key(w)))
                })
                .cloned()
                .collect()
        } else if whole.len() == 1 {
            whole
        } else {
            crate::lists::matching(&entries, &words)
        };
        if !found.is_empty() {
            out.insert(x.name.clone(), found);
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
            .filter(|s| !s.is_empty() && !s.contains(crate::secret::HIDDEN) && !(x.one_word && several_words(s)))
        else {
            continue;
        };
        proposed.insert(x.name.clone(), Value::String(text));
        changed = true;
    }
    changed
}

