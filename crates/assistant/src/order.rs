//! The grammar of a certain request (`docs/designs/interaction-contract.md`, "The grammar of a
//! certain request"). A change is certain only when the whole request is an order of exactly this
//! shape, and a read only when it is a question of exactly the shape of [`look`]; anything else
//! asks. Nothing here lists a word that makes a request uncertain: a word the grammar does not
//! place is enough. Code only; the words of the language come from the templates.
//!
//! The order: `[OPENING] VERB-PHRASE OBJECT-PART [END]`, the request cut at white space.
//! - OPENING: one entry of `order_openings` (`please`, `could you`, `could you please`), or the
//!   module's own name as the first word when a verb follows (`apk install htop`).
//! - VERB-PHRASE: a verb of the action's family in its base form, or a phrase of the family with
//!   its particle right after the verb (`power off`), or the verb with its particle as the last
//!   word (`turn the computer off`). It says the value of a choice only where the language file
//!   lists the verb in that value's `verbs` (`deactivate`: off); a sent value it contradicts asks.
//! - OBJECT-PART: determiners (`the`, `my`), the action's object words (an object word another
//!   action also has, whose family holds the same verb, names neither: `turn the radio off`),
//!   values, and an argument's lead (with the preposition its sentence gives it: `of the printer`)
//!   and cue words followed directly by its value (`as ext4`, `on /dev/sda`, `to Europe/Rome`). The
//!   object is said once (one object word without a preposition, one with), a determiner stands
//!   alone, an argument after `of` is an owner and no object (the order says an object word of its
//!   own), and a free text follows its lead or a cue word.
//! - END: nothing, or one `.` or `!`, after one word of `order_ends` (`now`) when the action runs at
//!   once (`runs_now` of the language file) and takes no free text.
//!
//! A change is certain only as an order of one action of its module (`takes`).
//!
//! A value is a run of the request's tokens equal to the value the call sends, as typed: the
//! name a system list holds, the digits of a number, a cue word of the chosen fixed value, a text
//! the model proposed and grounding found. Each value the call sends is said once, by the verb
//! or in the object part; a choice said only in a word used as something else (the verb `delete`
//! is a cue of deleting a user's files) is asked. An argument the request does not give is asked
//! and stands for no word. A hidden marker is the value of a secret argument only when it hides one
//! raw token and stands right after a cue of that argument or a word that opens a secret value.
//! Outside a value only a word of these closed lists of the language file can be placed (letters and
//! digits, a hyphen inside some: `wi-fi`), so any other sign or letter asks.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::catalog::{ActionInfo, ArgInfo, Args, Catalog, Kind, Segment, Valid};
use crate::lists::SystemLists;
use crate::secret::{Hidden, HIDDEN};

/// One token of the request as the grammar reads it.
struct Tok {
    /// As typed.
    text: String,
    low: String,
    /// The raw tokens a hidden marker covers; `None` for any other token.
    covers: Option<usize>,
}

/// The request cut at white space, the end sign taken off. An error when the redaction changed
/// what the person typed in a way no token stands for (a sign it dropped, a word it split).
fn tokens(line: &str, hidden: Option<&Hidden>, ends: &[char]) -> Result<Vec<Tok>, String> {
    if hidden.is_some_and(|h| !h.plain) {
        return Err("(a sign the redaction dropped)".into());
    }
    let mut covers = hidden
        .map(|h| h.covers.clone())
        .unwrap_or_default()
        .into_iter();
    let mut out: Vec<Tok> = line
        .split_whitespace()
        .map(|t| {
            let marker = hidden.is_some() && t == HIDDEN;
            Tok {
                text: t.to_string(),
                // only ASCII is folded, so a letter outside it matches no word (U+212A is no `k`)
                low: if t.is_ascii() { t.to_ascii_lowercase() } else { t.to_string() },
                covers: if marker {
                    Some(covers.next().unwrap_or(0))
                } else {
                    None
                },
            }
        })
        .collect();
    // END: one end sign, alone or at the end of the last word (`reboot.`); a second stays and asks
    if let Some(last) = out.last_mut() {
        let one = last.text.chars().last().filter(|c| ends.contains(c));
        if one.is_some() && last.covers.is_none() {
            last.text.pop();
            last.low.pop();
        }
    }
    out.retain(|t| !t.text.is_empty());
    Ok(out)
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_lowercase).collect()
}

/// One value the call sends, as the request may say it.
struct Val<'a> {
    arg: &'a ArgInfo,
    /// Each way the value may be said, as tokens.
    said: Vec<Vec<String>>,
    /// A cue word of a fixed value: compared lowercase. Any other value is compared as typed.
    word: bool,
}

fn listed_name(
    arg: &ArgInfo,
    action: &ActionInfo,
    v: &Value,
    lists: &dyn SystemLists,
) -> Option<Vec<String>> {
    // the list of the argument, or the one of its group (`uid` and `name` of a user)
    let key = arg.list.clone().or_else(|| {
        action
            .args
            .iter()
            .filter(|y| arg.one_of.contains(&y.name))
            .find_map(|y| y.list.clone())
    })?;
    let entries = lists.entries(&key)?;
    let e = entries
        .iter()
        .find(|e| e.value == *v || v.as_str().is_some_and(|s| s == e.name))?;
    let mut out = vec![e.name.clone()];
    if let Some(n) = e
        .value
        .as_u64()
        .filter(|_| matches!(arg.kind, Kind::Number { .. } | Kind::NumberList { .. }))
    {
        out.push(n.to_string());
    }
    Some(out)
}

/// The ways one sent value (an item of a list is a value of its own) may stand in the request.
fn said_as(
    arg: &ArgInfo,
    action: &ActionInfo,
    v: &Value,
    lists: &dyn SystemLists,
) -> Vec<Vec<String>> {
    let texts: Vec<String> = match (listed_name(arg, action, v, lists), v) {
        (Some(names), _) => names,
        (None, Value::String(s)) => vec![s.clone()],
        (None, Value::Number(n)) => n.as_u64().map(|n| n.to_string()).into_iter().collect(),
        _ => Vec::new(),
    };
    texts
        .iter()
        .map(|t| t.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|t| !t.is_empty())
        .collect()
}

fn values<'a>(action: &'a ActionInfo, sent: &Args, lists: &dyn SystemLists) -> Vec<Val<'a>> {
    let mut out = Vec::new();
    for a in action
        .args
        .iter()
        .filter(|a| a.derived_from.is_none() && !a.secret)
    {
        let Some(v) = sent.get(&a.name) else { continue };
        match (&a.kind, v) {
            (Kind::Choice(cs), _) => {
                let Some(c) = cs.iter().find(|c| c.value == *v) else {
                    continue;
                };
                let mut said: Vec<Vec<String>> = c.cues.iter().map(|w| words(w)).collect();
                said.push(words(&c.label));
                out.push(Val {
                    arg: a,
                    said,
                    word: true,
                });
            }
            (Kind::TextList | Kind::NumberList { .. }, Value::Array(items)) => {
                out.extend(items.iter().map(|x| Val {
                    arg: a,
                    said: said_as(a, action, x, lists),
                    word: false,
                }));
            }
            _ => out.push(Val {
                arg: a,
                said: said_as(a, action, v, lists),
                word: false,
            }),
        }
    }
    out
}

/// The length of the value at `k` (a unit after a number that the argument is a size in counted),
/// when the tokens from `k` say it.
fn value_at(cat: &Catalog, toks: &[Tok], k: usize, end: usize, v: &Val<'_>) -> Option<usize> {
    let free = v.arg.multiline || v.arg.valid == Some(Valid::Free);
    v.said.iter().find_map(|s| {
        let run = toks.get(k..k + s.len()).filter(|_| k + s.len() <= end)?;
        let same = run.iter().zip(s).all(|(t, w)| {
            t.covers.is_none()
                && if v.word {
                    t.low == w.to_lowercase()
                } else {
                    t.text == *w
                }
        });
        if !same {
            return None;
        }
        let mut n = s.len();
        // a unit after a number, when the argument is a size in that unit (`end_mib`: `2000 mib`)
        let kind = v.arg.name.rsplit('_').next().unwrap_or("");
        let number = s.len() == 1 && s[0].chars().all(|c| c.is_ascii_digit());
        if let Some(u) = toks.get(k + n).filter(|_| number && k + n < end) {
            if cat
                .unit_families
                .iter()
                .any(|f| f.contains(kind) && f.contains(&u.low))
            {
                n += 1;
            }
        }
        // a free text cannot say where it ends: it must be the last thing the request says
        (!free || k + n == end).then_some(n)
    })
}

/// The strip of a name: the words up to the first `,` `:` `;`, without the determiners it opens with
/// and without a preposition or determiner it ends with (`the flatpak remotes of`).
fn name_words(cat: &Catalog, s: &str) -> Option<Vec<String>> {
    let w = words(s.split([',', ':', ';']).next().unwrap_or(""));
    let mut rest: Vec<String> = w
        .iter()
        .skip_while(|x| cat.determiners.contains(*x))
        .cloned()
        .collect();
    while rest
        .last()
        .is_some_and(|x| cat.preposition_words.contains(x) || cat.determiners.contains(x))
    {
        rest.pop();
    }
    (rest.len() < w.len() && !rest.is_empty()).then_some(rest)
}

/// The phrases that name the object of an action, each as its words, longest first: its
/// `object_words`, and for a read its own name, its sentence up to the first slot or sign (`the
/// disks and partitions`). The determiner they open with is a word of its own. An argument's lead
/// is no object: it is a cue of its value ([`lead_cue`]).
fn objects(cat: &Catalog, action: &ActionInfo) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = action.object_words.iter().map(|w| words(w)).collect();
    if action.read_only {
        // the name stops before the lead of the slot that follows it: `the queued print jobs`, not
        // `the queued print jobs of the printer`, which names no printer
        let head = action.sentence.split(['{', '.']).next().unwrap_or("").to_lowercase();
        let slot = action.sentence.split_once('{').and_then(|(_, r)| r.split_once('}')).map(|(s, _)| s);
        let lead = slot
            .and_then(|s| action.args.iter().find(|a| a.name == s))
            .and_then(|a| a.lead.as_deref())
            .map(|l| l.trim().to_lowercase());
        let head = lead
            .and_then(|l| head.trim_end().strip_suffix(l.as_str()).filter(|h| h.ends_with(' ')).map(str::to_string))
            .unwrap_or(head);
        out.extend(name_words(cat, &head));
    }
    out.sort_by_key(|o| std::cmp::Reverse(o.len()));
    out.dedup();
    out
}

/// The lead of an argument as the sentence says it right before the slot, without determiners:
/// with the preposition it comes after (`of the source subvolumes`, `in the firewall zone`), or alone
/// when it is the object of the sentence's verb (`Remove the printer`). It names the argument only
/// right before its value: `delete the source subvolumes root` says no snapshots.
fn lead_cue(cat: &Catalog, action: &ActionInfo, arg: &ArgInfo) -> Option<Vec<String>> {
    let lead = arg.lead.as_deref()?.trim().to_lowercase();
    let prefix = before_slot(action, arg)?.trim_end().strip_suffix(&lead)?.to_string();
    let name: Vec<String> = words(lead.split([',', ':', ';']).next().unwrap_or(""))
        .into_iter()
        .filter(|w| !cat.determiners.contains(w))
        .collect();
    if name.is_empty() {
        return None;
    }
    let prep = words(&prefix)
        .pop()
        .filter(|w| cat.preposition_words.contains(w));
    Some(prep.into_iter().chain(name).collect())
}

/// The sentence's text right before the slot of `arg`, lowercase.
fn before_slot(action: &ActionInfo, arg: &ArgInfo) -> Option<String> {
    std::iter::once(&action.segments)
        .chain(action.alt.iter().map(|x| &x.1))
        .find_map(|segs| {
            segs.windows(2).find_map(|w| match (&w[0], &w[1]) {
                (Segment::Text(t), Segment::Slot(s)) if *s == arg.name => Some(t.to_lowercase()),
                _ => None,
            })
        })
}

/// Does `arg` name the owner of what the action changes, not the thing itself: its sentence puts `of`
/// right before it or its lead (`the queued print jobs of the printer {printer}`, `partition number
/// {number} of {device}`)? Then the order must say the object in an object word of its own.
fn owner(action: &ActionInfo, arg: &ArgInfo) -> bool {
    before_slot(action, arg).is_some_and(|t| {
        let t = t.trim_end();
        let lead = arg.lead.as_deref().map(|l| l.trim().to_lowercase());
        let t = lead.as_deref().and_then(|l| t.strip_suffix(l)).unwrap_or(t);
        words(t).last().is_some_and(|w| w == "of")
    })
}

/// The end of the lead `cue` at `k` (determiners of the request may stand anywhere in it).
fn lead_at(cat: &Catalog, toks: &[Tok], k: usize, end: usize, cue: &[String]) -> Option<usize> {
    let mut j = k;
    for w in cue {
        while j < end && toks[j].covers.is_none() && cat.determiners.contains(&toks[j].low) {
            j += 1;
        }
        (j < end && toks[j].covers.is_none() && toks[j].low == *w).then_some(())?;
        j += 1;
    }
    Some(j)
}

/// What the grammar read of a change besides the values sent (`order`).
#[derive(Debug, Default, PartialEq)]
pub struct Reading {
    /// Values of a choice the verb of the order says (`deactivate bluetooth`: off) that the call
    /// did not send: they are sent.
    pub implied: Vec<(String, Value)>,
    /// Choice arguments whose sent value the request says only in a word the grammar used for
    /// something else (the verb `delete` is a cue of deleting the files of a user): they are asked.
    pub unstated: Vec<String>,
}

/// The OBJECT-PART of an order, `toks[from..end]`: every token placed, or the first one that is
/// not. `placed[i]` is set for each value of `vals` the part says. `Ok(true)` when it says the
/// object in an object word that opens with no preposition (`jobs`, not `into my profile`).
#[allow(clippy::too_many_arguments)]
fn object_part(
    cat: &Catalog,
    action: &ActionInfo,
    toks: &[Tok],
    from: usize,
    end: usize,
    vals: &[Val<'_>],
    placed: &mut [bool],
    objects: &[Vec<String>],
) -> Result<bool, String> {
    let secrets: Vec<&ArgInfo> = action
        .args
        .iter()
        .filter(|a| a.secret && a.derived_from.is_none())
        .collect();
    let mut secret_used = vec![false; secrets.len()];
    let leads: Vec<Option<Vec<String>>> = vals.iter().map(|v| lead_cue(cat, action, v.arg)).collect();
    let cue_of = |a: &ArgInfo, w: &str| a.cues.iter().any(|c| c.to_lowercase() == w);
    let det = |j: usize| toks[j].covers.is_none() && cat.determiners.contains(&toks[j].low);
    let prep = |j: usize| toks[j].covers.is_none() && cat.preposition_words.contains(&toks[j].low);
    // at most one determiner, and only right before a word it can stand before: never before another
    // determiner, a preposition or the end (`reboot the computer my`)
    if let Some(j) = (from..end).find(|&j| det(j) && (j + 1 == end || det(j + 1) || prep(j + 1))) {
        return Err(toks[j].text.clone());
    }
    // `of` ties a value to the word before it, never to the verb (`delete of the source subvolumes root`)
    if from < end && toks[from].covers.is_none() && toks[from].low == "of" {
        return Err(toks[from].text.clone());
    }
    // the object is said once: one object word that opens with no preposition, one that does
    // (`the nix package htop into my profile`); `reboot the machine computer` asks
    let (mut plain, mut with_prep) = (false, false);
    let mut k = from;
    'next: while k < end {
        let t = &toks[k];
        if det(k) {
            k += 1;
            continue;
        }
        if let Some(o) = objects.iter().find(|o| {
            toks.get(k..k + o.len()).is_some_and(|run| {
                k + o.len() <= end
                    && run
                        .iter()
                        .zip(o.iter())
                        .all(|(t, w)| t.covers.is_none() && t.low == *w)
            })
        }) {
            let said = if cat.preposition_words.contains(&o[0]) { &mut with_prep } else { &mut plain };
            if *said {
                return Err(t.text.clone());
            }
            *said = true;
            k += o.len();
            continue;
        }
        // a value, after its argument's lead and cue words (a determiner may stand among them
        // after the first: `of the user 1001`), or alone; each value once (`delete snapshot x x` asks).
        // A free text comes only after its lead or a cue word (`set the crontab to 0 3 * * * backup`)
        let free = |v: &Val<'_>| v.arg.multiline || v.arg.valid == Some(Valid::Free);
        for (i, v) in vals.iter().enumerate() {
            if placed[i] {
                continue;
            }
            let led = leads[i].as_deref().and_then(|c| lead_at(cat, toks, k, end, c));
            for start in [led, Some(k)].into_iter().flatten() {
                let mut j = start;
                let cue_or_det = |j: usize| {
                    cue_of(v.arg, &toks[j].low) || (j > k && cat.determiners.contains(&toks[j].low))
                };
                while j < end && toks[j].covers.is_none() && cue_or_det(j) {
                    j += 1;
                }
                if free(v) && j == k {
                    continue;
                }
                if let Some(n) = value_at(cat, toks, j, end, v) {
                    placed[i] = true;
                    k = j + n;
                    continue 'next;
                }
            }
        }
        // a hidden marker: the secret value right after a cue of its argument or a word that
        // opens a secret value (`password of bob to [hidden]`), one raw token, once per argument
        for (i, s) in secrets.iter().enumerate().filter(|(i, _)| !secret_used[*i]) {
            let opens = |w: &str| cue_of(s, w) || crate::rules::SECRET_OPENERS.contains(&w);
            let mut j = k;
            while j < end && toks[j].covers.is_none() && opens(&toks[j].low) {
                j += 1;
            }
            let said_before = toks[..j]
                .iter()
                .any(|x| cue_of(s, &x.low) || crate::rules::stem_hit(std::slice::from_ref(&x.low)));
            if j > k && j < end && toks[j].covers == Some(1) && said_before {
                secret_used[i] = true;
                k = j + 1;
                continue 'next;
            }
        }
        return Err(t.text.clone());
    }
    Ok(plain)
}

/// The order grammar of a change: `Ok` when the whole request is an order of `action` that says
/// no more than the values in `sent`, and says each of them once in its own words; otherwise the
/// first token the grammar does not place. `line` is the request as typed, or as the redaction
/// wrote it when `hidden` says what it did.
///
/// The verb says a value of a choice only where the language file lists it in that value's
/// `verbs` (`deactivate`: off, `restart`: restart): a sent value it does not say makes the request
/// no order (`activate the firewall off`), and an unsent one is read from it. Any other sent value
/// of a choice is said by a cue word of its own in the object part, or it is asked
/// ([`Reading::unstated`]); any other value is said in the object part, or the request asks.
///
/// A change is certain only as an order of one action of its module: when the request is also an
/// order of another change of the module, with values that change would take from the request, it
/// names neither (`nix remove`: the unused store files or a repository; `wipe /dev/sda`: format
/// it or delete a partition). An action that would ask for a value still takes the request.
pub fn order(
    cat: &Catalog,
    action: &ActionInfo,
    line: &str,
    hidden: Option<&Hidden>,
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<Reading, String> {
    let toks = tokens(line, hidden, &['.', '!'])?;
    let reading = order_of(cat, action, &toks, sent, lists)?;
    let other = cat.actions().iter().find(|b| {
        !b.read_only
            && b.module == action.module
            && b.name != action.name
            && takes(cat, b, &toks, sent, lists)
    });
    match other {
        Some(b) => Err(format!("(also an order of {})", b.name)),
        None => Ok(reading),
    }
}

/// Is the request an order of `b` with some values `b` could take from it: for each argument, none
/// (asked), a name of its system list the request says, any value of a choice, or, for the object of `b` (the first argument of its sentence that is no choice), a text
/// the call sends that has its shape (`nix add htop`: a package or a repository named htop; `apk add
/// htop` names no repository address).
fn takes(cat: &Catalog, b: &ActionInfo, toks: &[Tok], sent: &Args, lists: &dyn SystemLists) -> bool {
    let said = |name: &str| {
        let w: Vec<&str> = name.split_whitespace().collect();
        !w.is_empty() && toks.windows(w.len()).any(|run| run.iter().zip(&w).all(|(t, x)| t.text == *x))
    };
    let texts: Vec<&Value> = sent
        .values()
        .flat_map(|v| v.as_array().map_or_else(|| vec![v], |a| a.iter().collect()))
        .filter(|v| v.is_string())
        .collect();
    let object = b.segments.iter().find_map(|s| match s {
        Segment::Slot(n) => b.arg(n).filter(|y| !matches!(y.kind, Kind::Choice(_))),
        Segment::Text(_) => None,
    });
    let fits = |y: &ArgInfo, v: &Value| match (&y.valid, v.as_str()) {
        (Some(Valid::Shape(s)), Some(t)) => crate::shape::ok(s, t),
        _ => true,
    };
    let mut options: Vec<(&str, Vec<Value>)> = Vec::new();
    for y in b.args.iter().filter(|y| y.derived_from.is_none() && !y.secret) {
        let mut vs: Vec<Value> = Vec::new();
        let list = y.list.clone().or_else(|| {
            b.args.iter().filter(|z| y.one_of.contains(&z.name)).find_map(|z| z.list.clone())
        });
        let many = matches!(y.kind, Kind::TextList | Kind::NumberList { .. });
        let one = |v: Value| if many { Value::Array(vec![v]) } else { v };
        if let Some(l) = &list {
            for e in lists.entries(l).into_iter().flatten().filter(|e| said(&e.name)) {
                vs.push(one(e.value.clone()));
            }
        }
        match &y.kind {
            Kind::Choice(cs) => vs.extend(cs.iter().map(|c| c.value.clone())),
            _ if list.is_none() && object.is_some_and(|o| o.name == y.name) => {
                vs.extend(texts.iter().filter(|v| fits(y, v)).map(|v| one((*v).clone())))
            }
            _ => {}
        }
        vs.dedup();
        options.push((&y.name, vs));
    }
    // shortcut: a number of `b` that is no listed name is only ever left out (asked); no two changes of a
    // module share a verb where one takes a number the other does not, offer the digits the request
    // says once two do
    // every combination, each argument also left out; a few arguments with few values each
    let mut pick = vec![0usize; options.len()];
    for _ in 0..4096 {
        let call: Args = options
            .iter()
            .zip(&pick)
            .filter(|(_, &p)| p > 0)
            .map(|((n, vs), &p)| (n.to_string(), vs[p - 1].clone()))
            .collect();
        if order_of(cat, b, toks, &call, lists).is_ok() {
            return true;
        }
        let Some(i) = (0..pick.len()).find(|&i| pick[i] < options[i].1.len()) else {
            return false;
        };
        pick[i] += 1;
        pick[..i].iter_mut().for_each(|p| *p = 0);
    }
    // more combinations than were tried: not known to be no order of `b`, so the request asks
    true
}

fn order_of(
    cat: &Catalog,
    action: &ActionInfo,
    toks: &[Tok],
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<Reading, String> {
    let low = |i: usize| {
        toks.get(i)
            .filter(|t| t.covers.is_none())
            .map_or("", |t| t.low.as_str())
    };
    let mut i = cat
        .order_openings
        .iter()
        .filter(|o| (0..o.len()).all(|k| low(k) == o[k]))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let module: BTreeSet<String> = action.module.split('_').map(str::to_string).collect();
    if i == 0 && module.contains(low(0)) {
        i = 1;
    }
    let at = i;
    let verb = low(at);
    let mut end = toks.len();
    // END: one word that says the order runs now (`reboot now`), unless a free text could end with it;
    // only an order of a change that runs at once takes it (checked below, with the values)
    let free = action.args.iter().any(|a| a.multiline || a.valid == Some(Valid::Free));
    let now = !free && end > at + 1 && cat.order_ends.contains(low(end - 1));
    if now {
        end -= 1;
    }
    if verb.is_empty() {
        return Err(toks.get(i).map_or("(no verb)".into(), |t| t.text.clone()));
    }
    let entry = if action
        .verb_phrases
        .iter()
        .any(|(v, p)| v == verb && low(i + 1) == p)
    {
        i += 2;
        format!("{verb} {}", low(i - 1))
    } else if action
        .verb_phrases
        .iter()
        .any(|(v, p)| v == verb && end > i + 2 && low(end - 1) == p)
    {
        // a separable phrase: its particle is the last word (`turn the computer off`)
        end -= 1;
        i += 1;
        format!("{verb} {}", low(end))
    } else if action.verb_family.contains(verb) {
        i += 1;
        verb.to_string()
    } else {
        return Err(toks[i].text.clone());
    };
    // the values the verb says, and the sent values it contradicts
    let mut sent = sent.clone();
    let mut reading = Reading::default();
    let mut by_verb: Vec<&str> = Vec::new();
    for a in &action.args {
        let Kind::Choice(cs) = &a.kind else { continue };
        let Some(c) = cs.iter().find(|c| c.verbs.contains(&entry)) else {
            continue;
        };
        match sent.get(&a.name) {
            Some(v) if *v != c.value => return Err(toks[at].text.clone()),
            Some(_) => {}
            None => {
                sent.insert(a.name.clone(), c.value.clone());
                reading.implied.push((a.name.clone(), c.value.clone()));
            }
        }
        by_verb.push(&a.name);
    }
    // an object word another action also has, whose family holds this verb, names neither of them
    // (`turn the radio off`: Wi-Fi or Bluetooth)
    let objects: Vec<Vec<String>> = objects(cat, action)
        .into_iter()
        .filter(|o| {
            let phrase = o.join(" ");
            !cat.actions().iter().any(|b| {
                b.name != action.name
                    && !b.read_only
                    && b.object_words.contains(&phrase)
                    && (b.verb_family.contains(&entry)
                        || b.verb_phrases.iter().any(|(v, p)| format!("{v} {p}") == entry))
            })
        })
        .collect();
    // `now` only where every call of the action runs at once, or the values sent do (`restart`,
    // not `enable`, which sets what happens at boot: `enable sshd now` asks)
    let at_once = action.runs_now.as_ref().is_some_and(|m| {
        m.iter().all(|(arg, ok)| sent.get(arg).is_some_and(|v| ok.contains(&crate::catalog::value_key(v))))
    });
    if now && !at_once {
        return Err(toks[end].text.clone());
    }
    let vals = values(action, &sent, lists);
    let mut placed: Vec<bool> = vals.iter().map(|v| by_verb.contains(&v.arg.name.as_str())).collect();
    let object = object_part(cat, action, toks, i, end, &vals, &mut placed, &objects)?;
    // an argument that names the owner of the object is no object: `cancel the printer hp` says no jobs
    if !object && action.args.iter().any(|a| owner(action, a)) {
        return Err("(the object is not said)".into());
    }
    // every value is said once in its own words; a choice the verb's own cue settled is asked
    for (v, p) in vals.iter().zip(&placed) {
        if *p || v.said.is_empty() {
            continue;
        }
        if !v.word {
            return Err(format!("(the value of {} is not said)", v.arg.name));
        }
        if !reading.unstated.contains(&v.arg.name) {
            reading.unstated.push(v.arg.name.clone());
        }
    }
    Ok(reading)
}

/// The question grammar of a read: `Ok` when every token is a word that opens a look
/// (`look_openings`: `what`, `show`, `tell me`), a word of `look_glue` (`the`, `of`), a word of
/// the read's module name, an object word of the read, the read's own name whole (its sentence up
/// to the first slot: `the disks and partitions`), or a value the read takes exactly as proposed,
/// alone or right after its argument's lead (`the jobs of the printer hp`); a preposition of the
/// glue only before one of these words of the object. The request opens the look with one of its
/// words or names an object of the read (`flatpak remotes`): the name of the module alone
/// (`bluetooth`, `nix packages`) is no question. An opening of an order may come first (`could you
/// list the users`). The end may also be one `?` (ASCII). A read takes no secret: a hidden marker is
/// no word of a look and no value, so it asks. A question that is also a question of another read of
/// the module, with the same values, names neither of them (`show the bluetooth devices`: the known
/// ones or the nearby ones). A word of the module's name, which every read of the module takes,
/// names no read (`show nix`, `show the apk packages`), unless it is an object word of the read
/// (`users` of `list_users`), which still opens no look alone. The longest opening that stands at a
/// place is taken (`are there`, `do i have`, `what's`).
///
/// In a question (it opens with a word of `state_question_openings`, `is` `are` `do`, or with
/// a word of `question_words` and ends with `?`) one word of the read's `states` may stand after an
/// object of the read, and it names the read: `is bluetooth on?`, `is the firewall enabled?`. An
/// entry of a list the read's own answer holds may stand right before such a state when the state is
/// a field of that entry (`is nginx running?`; not `is /etc/apparmor.d/usr.bin.foo enabled?`, whose
/// `enabled` is AppArmor's). Anywhere else a state word asks as before (`bluetooth off`).
/// A request that opens with `is` or `are` alone is a question only with such a state (`is the users`
/// asks). Each word of an opening, of an object or of the module's name, and each value, is said once,
/// and no determiner stands right after another one.
pub fn look(
    cat: &Catalog,
    action: &ActionInfo,
    line: &str,
    hidden: Option<&Hidden>,
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<Reading, String> {
    let toks = tokens(line, hidden, &['.', '!', '?'])?;
    // a state word stands only in a question: one that opens with `is`, `are`, `do` or `does`, or
    // with a question word and ends with `?` (`which services are running?`, never `give me
    // bluetooth off?`, and never `bluetooth off`, which orders)
    let first = toks.first().filter(|t| t.covers.is_none()).map_or("", |t| t.low.as_str());
    let question = cat.state_question_openings.contains(first)
        || (line.trim_end().ends_with('?') && cat.question_words.contains(first));
    look_of(cat, action, &toks, question, sent, lists)?;
    let other = cat.actions().iter().find(|b| {
        b.read_only
            && b.module == action.module
            && b.name != action.name
            && look_of(cat, b, &toks, question, sent, lists).is_ok()
    });
    match other {
        Some(b) => Err(format!("(also a question of {})", b.name)),
        None => Ok(Reading::default()),
    }
}

fn look_of(
    cat: &Catalog,
    action: &ActionInfo,
    toks: &[Tok],
    question: bool,
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<(), String> {
    let vals = values(action, sent, lists);
    let leads: Vec<Option<Vec<String>>> = vals.iter().map(|v| lead_cue(cat, action, v.arg)).collect();
    let module: BTreeSet<String> = action.module.split('_').map(str::to_string).collect();
    let objects = objects(cat, action);
    let end = toks.len();
    let state_of = |t: &Tok| {
        t.covers
            .is_none()
            .then(|| action.states.get(&t.low))
            .flatten()
            .filter(|_| question)
    };
    // the entries of the lists the read's own answer holds (`nginx` of `list_services`), each with
    // the field of the answer it stands in; read only for a question that holds a state of the read
    let own: Vec<(Vec<String>, &str)> = if toks.iter().any(|t| state_of(t).is_some()) {
        crate::socket::SOURCES
            .iter()
            .filter(|s| s.1 == action.name)
            .flat_map(|s| {
                let names = lists.entries(s.0).unwrap_or_default().into_iter().map(|e| e.name);
                names.map(move |n| (n.split_whitespace().map(str::to_string).collect(), s.3))
            })
            .filter(|(n, _): &(Vec<String>, &str)| !n.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    // what each token is: an object (an object word, a module word or a value), a state, or
    // anything else
    let mut object = vec![false; end];
    let mut state = vec![false; end];
    let mut placed = vec![false; end];
    let (mut opened, mut named) = (false, false);
    // each word of an opening, and each word of an object of the read or of its module, is said once
    // (`show the users users`, `is is bluetooth on` ask); each value once too
    let (mut opening_said, mut object_said) = (BTreeSet::new(), BTreeSet::new());
    let mut value_said = vec![false; vals.len()];
    // the courtesy of an order may open a look too (`could you list the users`)
    let mut k = cat
        .order_openings
        .iter()
        .filter(|o| (0..o.len()).all(|j| toks.get(j).is_some_and(|t| t.low == o[j])))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    placed[..k].iter_mut().for_each(|p| *p = true);
    // a request that opens with `is` or `are` alone asks whether the read's object is in a state:
    // it is a question only with that state (`is bluetooth on?`, never `is the users`)
    let yes_no = toks.get(k).is_some_and(|t| cat.state_question_openings.contains(&t.low))
        && cat.look_openings.iter().any(|o| o.len() == 1 && toks[k].low == o[0])
        && !cat.look_openings.iter().any(|o| o.len() > 1 && (0..o.len()).all(|j| toks.get(k + j).is_some_and(|t| t.low == o[j])));
    'next: while k < end {
        let low = toks[k].low.as_str();
        // the longest opening that stands here (`are there`, not `are`)
        if let Some(o) = cat
            .look_openings
            .iter()
            .filter(|o| (0..o.len()).all(|j| toks.get(k + j).is_some_and(|t| t.low == o[j])))
            .max_by_key(|o| o.len())
            .filter(|o| !o.iter().any(|w| opening_said.contains(w)))
        {
            opening_said.extend(o.iter().cloned());
            placed[k..k + o.len()].iter_mut().for_each(|p| *p = true);
            opened = true;
            k += o.len();
            continue;
        }
        // a state the answer of the read shows, once, after an object of the read, in a question
        // (`is bluetooth on?`, `is the firewall enabled?`): it names the read, also when it is an object word of the read (`is nginx running?`)
        if state_of(&toks[k]).is_some() && !state.contains(&true) && object[..k].contains(&true) {
            (placed[k], state[k], named) = (true, true, true);
            k += 1;
            continue;
        }
        if let Some(o) = objects
            .iter()
            .find(|o| (0..o.len()).all(|j| toks.get(k + j).is_some_and(|t| t.low == o[j])))
            .filter(|o| !o.iter().any(|w| object_said.contains(w)))
        {
            object_said.extend(o.iter().cloned());
            for j in k..k + o.len() {
                (placed[j], object[j]) = (true, true);
            }
            // an object of the read names it, and opens the look unless it is the module's name:
            // `flatpak remotes` is a look, `flatpak` and `users` alone are not
            named = true;
            opened |= !o.iter().all(|w| module.contains(w));
            k += o.len();
            continue;
        }
        if module.contains(low) && object_said.insert(low.to_string()) {
            // a word of the module names no read: every read of the module takes it. A preposition
            // of the glue attaches to it (`which ports are open in the firewall`)
            (placed[k], object[k]) = (true, true);
            k += 1;
            continue;
        }
        for (i, v) in vals.iter().enumerate().filter(|(i, _)| !value_said[*i]) {
            let led = leads[i].as_deref().and_then(|c| lead_at(cat, toks, k, end, c));
            for start in [led, Some(k)].into_iter().flatten() {
                if let Some(n) = value_at(cat, toks, start, end, v) {
                    value_said[i] = true;
                    for j in k..start + n {
                        (placed[j], object[j]) = (true, true);
                    }
                    named = true;
                    k = start + n;
                    continue 'next;
                }
            }
        }
        // an entry of the read's own answer, right before a state the answer shows in the field the
        // entry stands in (`is nginx running?`)
        let entry = own.iter().find_map(|(name, field)| {
            let run = toks.get(k..k + name.len())?;
            let said = run.iter().zip(name).all(|(t, w)| t.covers.is_none() && t.text == *w);
            let shown = toks.get(k + name.len()).and_then(state_of).is_some_and(|f| {
                field.is_empty() || f == field || f.starts_with(&format!("{field}."))
            });
            (said && shown).then_some(name.len())
        });
        if let Some(n) = entry {
            for j in k..k + n {
                (placed[j], object[j]) = (true, true);
            }
            k += n;
            continue;
        }
        placed[k] = cat.look_glue.contains(low);
        k += 1;
    }
    for k in 0..end {
        let low = toks[k].low.as_str();
        // a preposition of the glue attaches an object after it (`on /dev/sda`, `of the services`):
        // otherwise it is a particle (`bluetooth on`) or, in a question, a state (`is bluetooth on?`)
        let attaches = || {
            (k + 1..end)
                .find(|&j| !(cat.determiners.contains(&toks[j].low) || toks[j].low == "all"))
                .is_some_and(|j| object[j])
        };
        // a determiner right after another one says nothing (`show the the users`, `the my crontab`)
        let twice = cat.determiners.contains(low) && k > 0 && cat.determiners.contains(&toks[k - 1].low);
        if !placed[k] || twice || (!object[k] && !state[k] && cat.preposition_words.contains(low) && !attaches()) {
            return Err(toks[k].text.clone());
        }
    }
    if yes_no && !state.contains(&true) {
        return Err(toks.first().map_or("(nothing)".into(), |t| t.text.clone()));
    }
    if !(opened && named) {
        return Err(toks.first().map_or("(nothing)".into(), |t| t.text.clone()));
    }
    Ok(())
}
