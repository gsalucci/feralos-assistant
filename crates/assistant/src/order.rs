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
//!   word (`turn the computer off`).
//! - OBJECT-PART: determiners (`the`, `my`), the action's object words, values, and cue words of
//!   an argument followed directly by its value (`as ext4`, `on /dev/sda`, `to Europe/Rome`).
//! - END: nothing, or one `.` or `!`.
//!
//! A value is a run of the request's tokens equal to the value the call sends, as typed: the
//! name a system list holds, the digits of a number, a cue word of the chosen fixed value, a text
//! the model proposed and grounding found. An argument the request does not give is asked and
//! stands for no word. A hidden marker is the value of a secret argument only when it hides one
//! raw token and stands right after a cue of that argument or a word that opens a secret value.
//! Outside a value only a word of these closed lists of the language file can be placed (letters and
//! digits, a hyphen inside some: `wi-fi`), so any other sign or letter asks.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::catalog::{ActionInfo, ArgInfo, Args, Catalog, Kind, Valid};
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
                low: t.to_lowercase(),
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

/// The phrases that name the object of an action, each as its words, longest first: its
/// `object_words`, the noun phrase an argument's sentence puts before its slot when it opens with
/// a determiner (`the saved network connection`, `the service`: the action's own words for it), and
/// for a read its own name, its sentence up to the first slot or sign (`the disks and
/// partitions`). The determiner they open with is a word of its own.
fn objects(cat: &Catalog, action: &ActionInfo) -> Vec<Vec<String>> {
    let strip = |s: &str| -> Option<Vec<String>> {
        let w = words(s.split([',', ':', ';']).next().unwrap_or(""));
        let mut rest: Vec<String> = w
            .iter()
            .skip_while(|x| cat.determiners.contains(*x))
            .cloned()
            .collect();
        // a preposition the slot came after is no part of the name (`the flatpak remotes of`)
        while rest
            .last()
            .is_some_and(|x| cat.preposition_words.contains(x) || cat.determiners.contains(x))
        {
            rest.pop();
        }
        (rest.len() < w.len() && !rest.is_empty()).then_some(rest)
    };
    let mut out: Vec<Vec<String>> = action.object_words.iter().map(|w| words(w)).collect();
    out.extend(
        action
            .args
            .iter()
            .filter_map(|a| a.lead.as_deref())
            .filter_map(strip),
    );
    if action.read_only {
        out.extend(strip(
            action.sentence.split(['{', '.']).next().unwrap_or(""),
        ));
    }
    out.sort_by_key(|o| std::cmp::Reverse(o.len()));
    out.dedup();
    out
}

/// The OBJECT-PART of an order, `toks[from..end]`: every token placed, or the first one that is not.
fn object_part(
    cat: &Catalog,
    action: &ActionInfo,
    toks: &[Tok],
    from: usize,
    end: usize,
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<(), String> {
    let vals = values(action, sent, lists);
    let secrets: Vec<&ArgInfo> = action
        .args
        .iter()
        .filter(|a| a.secret && a.derived_from.is_none())
        .collect();
    let mut secret_used = vec![false; secrets.len()];
    let objects = objects(cat, action);
    let cue_of = |a: &ArgInfo, w: &str| a.cues.iter().any(|c| c.to_lowercase() == w);
    let mut k = from;
    'next: while k < end {
        let t = &toks[k];
        if t.covers.is_none() && cat.determiners.contains(&t.low) {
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
            k += o.len();
            continue;
        }
        // a value, after the cue words of its argument (a determiner may stand among them after the
        // first: `of the user 1001`) or alone
        for v in &vals {
            let mut j = k;
            let cue_or_det = |j: usize| {
                cue_of(v.arg, &toks[j].low) || (j > k && cat.determiners.contains(&toks[j].low))
            };
            while j < end && toks[j].covers.is_none() && cue_or_det(j) {
                j += 1;
            }
            if let Some(n) = value_at(cat, toks, j, end, v) {
                k = j + n;
                continue 'next;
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
    Ok(())
}

/// The order grammar of a change: `Ok` when the whole request is an order of `action` that says
/// no more than the values in `sent`; otherwise the first token the grammar does not place.
/// `line` is the request as typed, or as the redaction wrote it when `hidden` says what it did.
pub fn order(
    cat: &Catalog,
    action: &ActionInfo,
    line: &str,
    hidden: Option<&Hidden>,
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<(), String> {
    let toks = tokens(line, hidden, &['.', '!'])?;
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
    let verb = low(i);
    let mut end = toks.len();
    if verb.is_empty() {
        return Err(toks.get(i).map_or("(no verb)".into(), |t| t.text.clone()));
    }
    if action
        .verb_phrases
        .iter()
        .any(|(v, p)| v == verb && low(i + 1) == p)
    {
        i += 2;
    } else if action
        .verb_phrases
        .iter()
        .any(|(v, p)| v == verb && end > i + 2 && low(end - 1) == p)
    {
        // a separable phrase: its particle is the last word (`turn the computer off`)
        end -= 1;
        i += 1;
    } else if action.verb_family.contains(verb) {
        i += 1;
    } else {
        return Err(toks[i].text.clone());
    }
    object_part(cat, action, &toks, i, end, sent, lists)
}

/// The question grammar of a read: `Ok` when every token is a word that opens a look
/// (`look_openings`: `what`, `show`, `tell me`), a word of `look_glue` (`the`, `of`), a word of
/// the read's module name or object words, the read's own name whole (its sentence up to the first
/// slot: `the disks and partitions`), or a value the read takes exactly as proposed; a
/// preposition of the glue only before an object word, a module word or a value. The request opens
/// the look with one of its words or names an object of the read (`flatpak remotes`); the name of
/// the module alone (`bluetooth`, `nix packages`) is no question. An opening of an order may come
/// first (`could you list the users`). The end may also be one `?` (ASCII). A read takes no secret: a
/// hidden marker is no word of a look and no value, so it asks.
pub fn look(
    cat: &Catalog,
    action: &ActionInfo,
    line: &str,
    hidden: Option<&Hidden>,
    sent: &Args,
    lists: &dyn SystemLists,
) -> Result<(), String> {
    let toks = tokens(line, hidden, &['.', '!', '?'])?;
    let vals = values(action, sent, lists);
    let module: BTreeSet<String> = action.module.split('_').map(str::to_string).collect();
    let objects = objects(cat, action);
    let end = toks.len();
    // what each token is: an object (an object word, a module word or a value) or anything else
    let mut object = vec![false; end];
    let mut placed = vec![false; end];
    let mut opened = false;
    // the courtesy of an order may open a look too (`could you list the users`)
    let mut k = cat
        .order_openings
        .iter()
        .filter(|o| (0..o.len()).all(|j| toks.get(j).is_some_and(|t| t.low == o[j])))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    placed[..k].iter_mut().for_each(|p| *p = true);
    while k < end {
        let low = toks[k].low.as_str();
        if let Some(o) = cat
            .look_openings
            .iter()
            .find(|o| (0..o.len()).all(|j| toks.get(k + j).is_some_and(|t| t.low == o[j])))
        {
            placed[k..k + o.len()].iter_mut().for_each(|p| *p = true);
            opened = true;
            k += o.len();
            continue;
        }
        if let Some(o) = objects
            .iter()
            .find(|o| (0..o.len()).all(|j| toks.get(k + j).is_some_and(|t| t.low == o[j])))
        {
            for j in k..k + o.len() {
                (placed[j], object[j]) = (true, true);
            }
            // an object of the read names it: `flatpak remotes` is a look, `flatpak` alone is not
            opened = true;
            k += o.len();
            continue;
        }
        if module.contains(low) {
            (placed[k], object[k]) = (true, true);
            k += 1;
            continue;
        }
        if let Some(n) = vals.iter().find_map(|v| value_at(cat, &toks, k, end, v)) {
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
        // otherwise it is a particle (`bluetooth on`)
        let attaches = || {
            (k + 1..end)
                .find(|&j| !(cat.determiners.contains(&toks[j].low) || toks[j].low == "all"))
                .is_some_and(|j| object[j])
        };
        if !placed[k] || (!object[k] && cat.preposition_words.contains(low) && !attaches()) {
            return Err(toks[k].text.clone());
        }
    }
    if !opened {
        return Err(toks.first().map_or("(nothing)".into(), |t| t.text.clone()));
    }
    Ok(())
}
