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
//! A change is certain only as an order of one action of its module (`takes`), and only when the
//! order names its object: an object word, or a value of the argument that is its object
//! (`object_args`); an action on the whole system declares that it has none (`reboot`). A word of the
//! verb family stands once, as the verb. A phrased choice (`ArgInfo::phrased`) is said only by a
//! phrase of its value, after the object or a value, or by the value itself where no text argument
//! of the action could hold it.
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
    /// A marker over one raw token of digits only (`secret::Hidden::digits`).
    digits: bool,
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
    let digits = hidden.map(|h| h.digits.clone()).unwrap_or_default();
    let mut m = 0;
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
                digits: marker && {
                    m += 1;
                    digits.get(m - 1).copied().unwrap_or(false)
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
    /// A value of a phrased choice (`ArgInfo::phrased`): said only by a phrase of its own, after
    /// the object or a value, or by the value itself (`ext4`).
    phrase: bool,
    /// The words of the value itself, for a choice of named values (`complain`): the value, not a
    /// loose word, even where the verb family holds it.
    own: Option<Vec<String>>,
    /// A value no request can say for certain: a name two entries of its list hold, a name with a
    /// word no name may hold for certain, a name outside the scanned list it must come from, or a
    /// text that may hold white space and holds a verb of a change or a joining word (`cafe and then
    /// reboot`). The request that sends it asks.
    blocked: bool,
    /// For a name of a system list, the other names of every list of the action's module, each as its
    /// words in the form the request is matched in ([`norm`]): one said over the same words asks
    /// (`wifi Cafe` and `Cafe`; the saved connection `Home WiFi` and the scanned network `Home`).
    others: Vec<Vec<String>>,
    /// A name another device controls (an entry of a broadcast list that its trusted list does not
    /// hold: a scanned network that is no saved connection, a nearby device not paired): the request's
    /// words never make it certain, so an order that says it asks for it, offering the entries.
    broadcast: bool,
}

/// A name or a text in the form the request is matched in: its words, cut at white space, ASCII
/// folded as the grammar folds a token (`JBL Flip ` and `jbl  flip` are one name).
pub(crate) fn norm(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|t| if t.is_ascii() { t.to_ascii_lowercase() } else { t.to_string() })
        .collect()
}

/// The runs of tokens `toks[a..b]` that say `words` (in [`norm`] form).
fn spans<'t>(toks: &'t [Tok], words: &'t [String]) -> impl Iterator<Item = (usize, usize)> + 't {
    (0..toks.len()).filter_map(move |k| {
        let run = toks.get(k..k + words.len()).filter(|_| !words.is_empty())?;
        run.iter().zip(words).all(|(t, w)| t.covers.is_none() && t.low == *w).then_some((k, k + words.len()))
    })
}

/// Is every word of a listed name one a name may hold for certain: no joining word (`and`, `then`),
/// no verb of a change as an order says it (its base form: `reboot`, not `trusted`), no order end
/// (`now`), no courtesy word, and only letters, digits and the signs a name holds inside a word
/// (`- _ . / @ + # & ' ~ ( ) [ ] : %`), never a sign that ends a sentence at its end (`Cafe.`). A
/// name a request could read as a second order (`Cafe and then reboot`, `JBL Flip and then forget`)
/// is no name for certain. Nor is a name with a word of the grammar (the twelfth fix round): a quantifier, a time,
/// condition or negation word, a particle (`every`, `everything`, `later`, `not`, `off`, `tomorrow`): `stop everything`
/// with a service named so is asked.
fn name_safe(cat: &Catalog, name: &str) -> bool {
    norm(name).iter().all(|w| {
        !(cat.joining_words.contains(w)
            || cat.all_words.contains(w)
            || cat.look_quantifiers.contains(w)
            || cat.time_words.contains(w)
            || cat.particle_words.contains(w)
            || cat.change_verbs.contains(w)
            || cat.order_ends.contains(w)
            || cat.courtesy_words.contains(w))
            && w.chars().all(|c| c.is_alphanumeric() || "-_./@+#&'~()[]:%".contains(c))
            && !w.ends_with(['.', ':'])
    })
}

/// The system list a name of `arg` comes from: its own, the one of its group (`uid` and `name` of a
/// user), or the scanned list it must be one of (`known`: the Wi-Fi networks).
pub(crate) fn list_key(arg: &ArgInfo, action: &ActionInfo) -> Option<String> {
    arg.list
        .clone()
        .or_else(|| {
            action
                .args
                .iter()
                .filter(|y| arg.one_of.contains(&y.name))
                .find_map(|y| y.list.clone())
        })
        .or_else(|| arg.known.clone())
}

/// The lists a request of `action` may say a name of: every list an argument of an action of its
/// module reads (its own, its group's, the scanned list it must be one of).
fn module_lists(cat: &Catalog, action: &ActionInfo) -> BTreeSet<String> {
    cat.actions()
        .iter()
        .filter(|b| b.module == action.module)
        .flat_map(|b| b.args.iter().filter_map(move |y| list_key(y, b)))
        .collect()
}

/// The entry of its system list a sent value names, read once for every check of the value.
struct Listed {
    entry: crate::lists::ListEntry,
    key: String,
    /// Another entry holds its name: of its list in the form the request is matched in (`JBL Flip`
    /// and `JBL Flip `), or of any list of the module by its look (`Cafe` and a Cyrillic `Сafe`).
    twins: bool,
    /// The other names of every list of the module, in [`norm`] form.
    others: Vec<Vec<String>>,
    /// The other names of the same value in a list another device fills that has a trusted list: a paired
    /// device by the name it gives itself (`socket::SOURCES`).
    aliases: Vec<String>,
}

fn listed(
    cat: &Catalog,
    arg: &ArgInfo,
    action: &ActionInfo,
    v: &Value,
    lists: &dyn SystemLists,
) -> Option<Listed> {
    let key = list_key(arg, action)?;
    let entries = lists.entries(&key)?;
    let entry = entries
        .iter()
        .find(|e| e.value == *v || v.as_str().is_some_and(|s| s == e.name))?
        .clone();
    let name = norm(&entry.name);
    let look = crate::secret::look_key(&entry.name);
    let all: Vec<crate::lists::ListEntry> = module_lists(cat, action).iter().flat_map(|k| lists.entries(k).unwrap_or_default()).collect();
    let twins = entries.iter().filter(|x| norm(&x.name) == name).count() > 1
        || all.iter().any(|x| x.name != entry.name && crate::secret::look_key(&x.name) == look);
    let aliased = cat.list_sources.get(&key).is_some_and(|s| s.broadcast() && s.trusted.is_some());
    let aliases: Vec<String> =
        entries.iter().filter(|x| aliased && x.value == entry.value && x.name != entry.name).map(|x| x.name.clone()).collect();
    let others = all
        .iter()
        .filter(|x| !aliases.contains(&x.name))
        .map(|x| norm(&x.name))
        .filter(|n| *n != name && !n.is_empty())
        .collect();
    Some(Listed { entry, key, twins, others, aliases })
}

fn listed_name(arg: &ArgInfo, listed: Option<&Listed>) -> Option<Vec<String>> {
    // (a name two entries hold is said all the same: [`blocked`] makes the call that sends it ask, and
    // another call tried with it still takes the request)
    let l = listed?;
    let e = &l.entry;
    let mut out = vec![e.name.clone()];
    out.extend(l.aliases.iter().cloned());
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
fn said_as(arg: &ArgInfo, v: &Value, listed: Option<&Listed>) -> Vec<Vec<String>> {
    let texts: Vec<String> = match (listed_name(arg, listed), v) {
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

fn values<'a>(cat: &Catalog, action: &'a ActionInfo, sent: &Args, lists: &dyn SystemLists) -> Vec<Val<'a>> {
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
                if a.phrased {
                    let mut said = c.phrases.clone();
                    // the value itself, unless a text argument of the action could hold it (`admin`)
                    let own = c
                        .value
                        .as_str()
                        .map(words)
                        .filter(|w| !w.iter().any(|x| crate::catalog::holds_text(&action.args, x)));
                    said.extend(own.clone());
                    out.push(Val { arg: a, said, word: true, phrase: true, own, blocked: false, others: Vec::new(), broadcast: false });
                    continue;
                }
                // a cue word of two values of the choice says neither (`daemon`: services or system)
                let shared = |w: &String| cs.iter().any(|o| o.value != c.value && o.cues.contains(w));
                let mut said: Vec<Vec<String>> = c.cues.iter().filter(|w| !shared(w)).map(|w| words(w)).collect();
                let label = words(&c.label);
                if !matches!(label.as_slice(), [w] if shared(w)) {
                    said.push(label);
                }
                out.push(Val {
                    arg: a,
                    said,
                    word: true,
                    phrase: false,
                    own: None,
                    blocked: false,
                    others: Vec::new(),
                    broadcast: false,
                });
            }
            (Kind::TextList | Kind::NumberList { .. }, Value::Array(items)) => {
                out.extend(items.iter().map(|x| text_val(cat, action, a, x, lists)));
            }
            _ => out.push(text_val(cat, action, a, v, lists)),
        }
    }
    out
}

/// One sent value that is a text, a name or a number, its list read once (`listed`).
fn text_val<'a>(cat: &Catalog, action: &ActionInfo, a: &'a ArgInfo, v: &Value, lists: &dyn SystemLists) -> Val<'a> {
    let l = listed(cat, a, action, v, lists);
    Val {
        arg: a,
        said: said_as(a, v, l.as_ref()),
        word: false,
        phrase: false,
        own: None,
        blocked: blocked(cat, action, a, v, lists, l.as_ref()),
        broadcast: l.as_ref().is_some_and(|l| !cat.entry_trusted(&l.key, &l.entry.name, lists)),
        others: l.map(|l| l.others).unwrap_or_default(),
    }
}

/// Is a sent text or name a value no request can say for certain ([`Val::blocked`]): a name two entries
/// of its list hold, or one with a word that is not [`name_safe`]; a value outside the scanned list of
/// its argument (`known`) when that list was read;
/// or, not from that list, a text that may hold white space (a free text of one line, or a shape of
/// `shape::SPACED`) with a word of a verb of any change or of `joining_words` (`cafe and then reboot`).
fn blocked(cat: &Catalog, action: &ActionInfo, arg: &ArgInfo, v: &Value, lists: &dyn SystemLists, listed: Option<&Listed>) -> bool {
    // a name two entries hold, or one with a word no name may hold for certain, of every list
    if listed.is_some_and(|l| l.twins || !name_safe(cat, &l.entry.name)) {
        return true;
    }
    let Some(s) = v.as_str() else { return false };
    // a text that is a cue word of a choice of the same action may mean that value instead
    // (`create a user admin`: the name, or the rights)
    let cue = s.to_lowercase();
    if action.args.iter().any(|y| matches!(&y.kind, Kind::Choice(cs) if cs.iter().any(|c| c.cues.contains(&cue)))) {
        return true;
    }
    if let Some(known) = arg.known.as_deref().and_then(|k| lists.entries(k)) {
        return !known.iter().any(|e| e.name == s);
    }
    let spaced = !arg.multiline
        && match &arg.valid {
            Some(Valid::Free) => true,
            Some(Valid::Shape(n)) => crate::shape::SPACED.contains(&n.as_str()),
            _ => false,
        };
    spaced && words(s).iter().any(|w| cat.change_forms.contains(w) || cat.joining_words.contains(w))
}

/// The first value that another name of its list shadows: that name is said over words of the
/// request that overlap the ones that say the value (`connect to wifi Cafe` with the networks `Cafe`
/// and `wifi Cafe`; `connect the speaker JBL` with the devices `JBL` and `speaker JBL`), so the
/// request may name either.
fn shadowed(toks: &[Tok], vals: &[Val<'_>]) -> Option<String> {
    let v = vals.iter().find(|v| {
        let mine: Vec<(usize, usize)> = v
            .said
            .iter()
            .map(|s| norm(&s.join(" ")))
            .flat_map(|s| spans(toks, &s).collect::<Vec<_>>())
            .collect();
        v.others
            .iter()
            .any(|o| spans(toks, o).any(|(a, b)| mine.iter().any(|&(c, d)| a < d && c < b)))
    })?;
    Some(format!("(another name of the list of {} is said over the same words)", v.arg.name))
}

/// The length of the value at `k` (a unit after a number that the argument is a size in counted),
/// when the tokens from `k` say it. The longest way of saying it is tried first, so a phrase is
/// never cut short by another that opens it (`for my user only`, not `for my user`).
fn value_at(cat: &Catalog, toks: &[Tok], k: usize, end: usize, v: &Val<'_>) -> Option<usize> {
    let free = v.arg.multiline || v.arg.valid == Some(Valid::Free);
    let mut said: Vec<&Vec<String>> = v.said.iter().collect();
    said.sort_by_key(|s| std::cmp::Reverse(s.len()));
    said.into_iter().find_map(|s| {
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
    /// Choice arguments whose sent value is their default and that the request does not say: they
    /// are not sent, so the default holds whether or not the model wrote it (`apply the theme`).
    pub defaulted: Vec<String>,
    /// Arguments a word the redaction hid stands for, each with the place of its marker among the
    /// markers of the line (0 for the first): their values are asked (they are in `unstated` too), and
    /// the order stays certain only when the answer is that word (`crate::form::Form::set_stood_for`).
    pub stood_for: Vec<(String, usize)>,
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
    object_args: &[&str],
    verb: &str,
    sent: &Args,
    lists: &dyn SystemLists,
    hid: &mut Vec<(String, usize)>,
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
    // a word of the verb family is said once, as the verb: never as a cue or a value of a choice
    // (`remove the user bob delete`, `users delete delete bob`)
    let fam = |j: usize| {
        toks[j].covers.is_none()
            && (action.verb_family.contains(&toks[j].low) || action.verb_phrases.iter().any(|(v, _)| *v == toks[j].low))
    };
    // the object is said once: one object word that opens with no preposition, one that does
    // (`the nix package htop into my profile`); `reboot the machine computer` asks
    let (mut plain, mut with_prep) = (false, false);
    // an object word or a value said before: a phrase of a choice comes after one (`delete the user
    // bob and their files`), unless its argument is the object of the action (`upgrade all packages`)
    let mut before = false;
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
            // the verb is said once: an object word that holds it again asks (`snapshot the snapshot`)
            if *said || o.iter().any(|w| w == verb) {
                return Err(t.text.clone());
            }
            *said = true;
            before = true;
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
            // a phrase of a choice stands after the object or a value (the value itself may stand
            // anywhere: `set the static address …`), unless the choice is the object
            let early = v.phrase && !before && !object_args.contains(&v.arg.name.as_str());
            let led = leads[i].as_deref().and_then(|c| lead_at(cat, toks, k, end, c));
            for start in [led, Some(k)].into_iter().flatten() {
                let mut j = start;
                let cue_or_det = |j: usize| {
                    !fam(j) && (cue_of(v.arg, &toks[j].low) || (j > k && cat.determiners.contains(&toks[j].low)))
                };
                while j < end && toks[j].covers.is_none() && cue_or_det(j) {
                    j += 1;
                }
                if free(v) && j == k {
                    continue;
                }
                // a phrase is whole, its cue words in it (`as an admin`)
                if v.phrase && j > start && value_at(cat, toks, start, end, v).is_some() {
                    j = start;
                }
                match value_at(cat, toks, j, end, v) {
                    // a word that says a choice is never a word of the verb family, unless it is the
                    // value itself (`set the profile x to complain`)
                    Some(n)
                        if !((v.word && (j..j + n).any(fam)) || early)
                            || v.own.as_ref().is_some_and(|o| toks[j..j + n].iter().map(|t| &t.low).eq(o.iter())) =>
                    {
                        placed[i] = true;
                        before = true;
                        k = j + n;
                        continue 'next;
                    }
                    _ => {}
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
            // the cue word right before may have been read as an object word (`change my password [hidden]`)
            let prev = toks[..j].iter().rev().find(|t| t.covers.is_some() || !cat.determiners.contains(&t.low));
            let opened = j > k || prev.is_some_and(|t| t.covers.is_none() && opens(&t.low));
            if opened && j < end && toks[j].covers == Some(1) && said_before {
                secret_used[i] = true;
                k = j + 1;
                continue 'next;
            }
        }
        // a word the redaction hid (`install [hidden]`, `connect to the wifi network [hidden]`): one raw
        // token, once per argument, for an argument that takes one word and that the call does not send:
        // after its cue words, or alone where it is the object of the order or its list is one another
        // device fills. Its value is asked (Rule N for such a list), so the hidden word is never read, and the
        // order stays certain only when the answer is that word (`Reading::stood_for`, rule 4 of the tenth
        // critic round: `connect to wifi tmrw` never drops `tmrw` unseen)
        let broadcast_arg = |a: &ArgInfo| list_key(a, action).is_some_and(|key| cat.list_sources.get(&key).is_some_and(|s| s.broadcast()));
        let open = action.args.iter().filter(|a| {
            !a.secret
                && a.derived_from.is_none()
                && !a.multiline
                && !matches!(a.kind, Kind::Choice(_))
                && !hid.iter().any(|(n, _)| *n == a.name)
                // a list the system cannot give is a check that cannot be made: no word stands for its value
                && list_key(a, action).is_none_or(|key| lists.entries(&key).is_some())
                && (broadcast_arg(a) || (!sent.contains_key(&a.name) && !a.one_of.iter().any(|m| sent.contains_key(m))))
        });
        for a in open {
            // the words that place a value of this argument: its cue words, or its whole lead right before it
            // (`to the last`), as for a value said ([`value_at`]); the word before may have been read as an
            // object word (`port`): it places the value too
            let led = lead_cue(cat, action, a).and_then(|c| lead_at(cat, toks, k, end, &c));
            let mut j = led.unwrap_or(k);
            while j < end && toks[j].covers.is_none() && (cue_of(a, &toks[j].low) || cat.determiners.contains(&toks[j].low)) {
                j += 1;
            }
            let prev = toks[..j].iter().rev().find(|t| t.covers.is_some() || !cat.determiners.contains(&t.low));
            let cued = led.is_some() || toks[k..j].iter().any(|t| cue_of(a, &t.low)) || prev.is_some_and(|t| t.covers.is_none() && cue_of(a, &t.low));
            // a number is stood for only by a hidden token of digits (`1gib` is no partition number)
            let number = matches!(a.kind, Kind::Number { .. } | Kind::NumberList { .. });
            let marker = toks[..j].iter().filter(|t| t.covers.is_some()).count();
            if number && !toks.get(j).is_some_and(|t| t.digits) {
                continue;
            }
            if j < end && toks[j].covers == Some(1) && (cued || broadcast_arg(a) || object_args.contains(&a.name.as_str())) {
                hid.push((a.name.clone(), marker));
                // a unit after the hidden number, when the argument is a size in that unit (`2000 mib`)
                let kind = a.name.rsplit('_').next().unwrap_or("");
                if toks.get(j + 1).is_some_and(|u| j + 1 < end && u.covers.is_none() && cat.unit_families.iter().any(|f| f.contains(kind) && f.contains(&u.low))) {
                    j += 1;
                }
                if let Some(i) = vals.iter().position(|v| v.arg.name == a.name) {
                    placed[i] = true;
                }
                before = true;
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
/// of a choice is said in the object part, by a cue word of its own or, for a phrased choice, only by a
/// phrase of its own or the value itself, or it is asked ([`Reading::unstated`]); any other value is
/// said in the object part, or the request asks.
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
    let reading = order_of(cat, action, &toks, sent, lists, true)?;
    let other = cat.actions().iter().find(|b| {
        !b.read_only
            && b.module == action.module
            && b.name != action.name
            && takes(cat, b, &toks, sent, lists, COMBINATIONS)
    });
    match other {
        Some(b) => Err(format!("(also an order of {})", b.name)),
        None => Ok(reading),
    }
}

/// How many calls of another change [`takes`] tries before it gives up and the request asks.
const COMBINATIONS: usize = 4096;

/// Is the request an order of `b` with some values `b` could take from it, whether or not it names
/// the object of `b`: for each argument, none (asked), a name of its system list the request says,
/// any value of a choice, a text the call sends or digits the request says, each where the argument
/// takes that kind of value and its shape accepts it (`nix add github:owner/repo`: a package, or the
/// address of a repository; `apk add htop`: a package, or a repository with the tag htop). More
/// than `limit` calls to try: not known to be no order of `b`, so `true`.
fn takes(cat: &Catalog, b: &ActionInfo, toks: &[Tok], sent: &Args, lists: &dyn SystemLists, limit: usize) -> bool {
    tries(b, toks, sent, lists, limit, |call| order_of(cat, b, toks, call, lists, false).is_ok())
}

/// Is `ok` true of some call of `b` with values it could take from the request ([`takes`]): for each
/// argument, none, the value `sent` holds under its name, a name of its system list the request says,
/// any value of a choice, a text the call sends or digits the request says, where its shape accepts
/// them. More than `limit` calls to try: `true`, as the request is not known to be none of them.
fn tries(b: &ActionInfo, toks: &[Tok], sent: &Args, lists: &dyn SystemLists, limit: usize, mut ok: impl FnMut(&Args) -> bool) -> bool {
    let said = |name: &str| {
        let w: Vec<&str> = name.split_whitespace().collect();
        !w.is_empty() && toks.windows(w.len()).any(|run| run.iter().zip(&w).all(|(t, x)| t.text == *x))
    };
    let mut texts: Vec<Value> = sent
        .values()
        .flat_map(|v| v.as_array().map_or_else(|| vec![v], |a| a.iter().collect()))
        .filter(|v| v.is_string())
        .cloned()
        .collect();
    let digits: Vec<&str> = toks
        .iter()
        .filter(|t| t.covers.is_none() && !t.text.is_empty() && t.text.bytes().all(|c| c.is_ascii_digit()))
        .map(|t| t.text.as_str())
        .collect();
    texts.extend(digits.iter().map(|d| Value::String(d.to_string())));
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
            match lists.entries(l) {
                Some(es) => vs.extend(es.into_iter().filter(|e| said(&e.name)).map(|e| one(e.value))),
                // a list not read: any text the call sends may be one of its names
                None => vs.extend(texts.iter().filter(|v| fits(y, v)).map(|v| one(v.clone()))),
            }
        }
        match &y.kind {
            Kind::Choice(cs) => vs.extend(cs.iter().map(|c| c.value.clone())),
            Kind::Text | Kind::TextList if list.is_none() => {
                vs.extend(texts.iter().filter(|v| fits(y, v)).map(|v| one(v.clone())))
            }
            Kind::Number { min, max } | Kind::NumberList { min, max } if list.is_none() => vs.extend(
                digits
                    .iter()
                    .filter_map(|d| d.parse::<u64>().ok())
                    .filter(|n| (*min..=*max).contains(n))
                    .map(|n| one(n.into())),
            ),
            _ => {}
        }
        vs.extend(sent.get(&y.name).filter(|v| !vs.contains(v)).cloned());
        vs.dedup();
        options.push((&y.name, vs));
    }
    // every combination, each argument also left out
    let mut pick = vec![0usize; options.len()];
    for _ in 0..limit {
        let call: Args = options
            .iter()
            .zip(&pick)
            .filter(|(_, &p)| p > 0)
            .map(|((n, vs), &p)| (n.to_string(), vs[p - 1].clone()))
            .collect();
        if ok(&call) {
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

/// The arguments whose value names the object of an order of `action` ([`order_of`]): the ones
/// `order_objects` of the language file declares (none for an action on the whole system), or else
/// the first argument of each of its sentences that is no choice (`name` and `uid` of `delete_user`).
pub fn object_args(action: &ActionInfo) -> Vec<&str> {
    if let Some(o) = &action.order_object {
        return o.iter().map(String::as_str).collect();
    }
    std::iter::once(&action.segments)
        .chain(action.alt.iter().map(|x| &x.1))
        .filter_map(|segs| {
            segs.iter().find_map(|s| match s {
                Segment::Slot(n) => action.arg(n).filter(|y| !matches!(y.kind, Kind::Choice(_))).map(|y| y.name.as_str()),
                Segment::Text(_) => None,
            })
        })
        .collect()
}

fn order_of(
    cat: &Catalog,
    action: &ActionInfo,
    toks: &[Tok],
    sent: &Args,
    lists: &dyn SystemLists,
    named: bool,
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
    // the manager's name said after the order (`install tmux with apk`): `with`, `using` or `via` and the action's own
    // manager of a package module (`packages_apk`: `apk`), as the very end; a free text could end with the same words
    let manager = action.module.strip_prefix("packages_").unwrap_or_default();
    let no_free_text = !action.args.iter().any(|a| a.multiline || a.valid == Some(Valid::Free));
    if no_free_text && end > at + 3 && low(end - 1) == manager && ["with", "using", "via"].contains(&low(end - 2)) {
        end -= 2;
    }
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
    let vals = values(cat, action, &sent, lists);
    // a value no request names for certain asks; another change tried with it still takes the
    // request (it is not known to be no order of it), so it never makes this one certain
    if let Some(v) = vals.iter().find(|v| named && v.blocked) {
        return Err(format!("(the value of {} is not certain)", v.arg.name));
    }
    if let Some(why) = shadowed(toks, &vals).filter(|_| named) {
        return Err(why);
    }
    let mut placed: Vec<bool> = vals.iter().map(|v| by_verb.contains(&v.arg.name.as_str())).collect();
    let object_args = object_args(action);
    let mut hid = Vec::new();
    let object = object_part(cat, action, toks, i, end, &vals, &mut placed, &objects, &object_args, verb, &sent, lists, &mut hid)?;
    // an argument that names the owner of the object is no object: `cancel the printer hp` says no jobs
    if !object && action.args.iter().any(|a| owner(action, a)) {
        return Err("(the object is not said)".into());
    }
    // the order names its object: an object word, or a value of an argument that is the object
    // (`delete the user bob`), never only the module's name (`apparmor delete`) or a value the verb
    // says; an action on the whole system names none (`reboot`, declared in `order_objects`)
    let none = action.order_object.as_ref().is_some_and(Vec::is_empty);
    let by_value = vals
        .iter()
        .zip(&placed)
        .any(|(v, p)| *p && !by_verb.contains(&v.arg.name.as_str()) && object_args.contains(&v.arg.name.as_str()))
        || hid.iter().any(|(n, _)| object_args.contains(&n.as_str()));
    if named && !none && !object && !by_value {
        return Err("(the object is not named)".into());
    }
    // every value is said once in its own words; a choice no word of its own says is asked
    for (v, p) in vals.iter().zip(&placed) {
        if *p || (v.said.is_empty() && !v.word) {
            continue;
        }
        if !v.word {
            return Err(format!("(the value of {} is not said)", v.arg.name));
        }
        // a default the request does not say is the default, sent or not, unless it is asked unsaid
        if v.phrase && !v.arg.ask_unsaid && v.arg.default_choice().is_some_and(|c| Some(&c.value) == sent.get(&v.arg.name)) {
            reading.defaulted.push(v.arg.name.clone());
            continue;
        }
        if !reading.unstated.contains(&v.arg.name) {
            reading.unstated.push(v.arg.name.clone());
        }
    }
    // a name another device controls (a scanned network that is no saved connection, a nearby device
    // not paired) is never made certain by the request's words: the order takes the words, and the
    // value is asked, the entries they point at offered with what tells them apart
    for v in vals.iter().filter(|v| named && v.broadcast) {
        if !reading.unstated.contains(&v.arg.name) {
            reading.unstated.push(v.arg.name.clone());
        }
    }
    for (n, _) in &hid {
        if !reading.unstated.contains(n) {
            reading.unstated.push(n.clone());
        }
    }
    reading.stood_for = hid;
    // a choice asked unsaid (the user's installation or the system's, a preview or the real run) is said
    // or asked, also when the model left it out (`update every flatpak`)
    for a in action.args.iter().filter(|a| a.ask_unsaid && !sent.contains_key(&a.name)) {
        if !reading.unstated.contains(&a.name) {
            reading.unstated.push(a.name.clone());
        }
    }
    Ok(reading)
}

/// The question grammar of a read: `[COURTESY] [OPENING] BODY [END]`.
/// - OPENING: one opening of a look (`look_openings`: `what`, `show`, `tell me`, `are there`), the
///   longest that stands there; a second one asks (`who is bluetooth on?`, `show show the users`).
/// - BODY: words of the read's module name, its object words, its own name whole (its sentence up to
///   the first slot and before the lead of that slot: `the disks and partitions`), values it takes
///   exactly as proposed, alone or right after their argument's lead (`the jobs of the printer hp`);
///   between them only a determiner or a word of `look_quantifiers` (`all`, `any`) before an object,
///   and a preposition of `look_glue` (`of`, `on`, `in`, `for`) that attaches one. After `what`,
///   `which` or `who`, `is` or `are` may stand once right after an object (`which ports are open in
///   the firewall`).
/// - END, in a question (it opens with `is`, `are` or `do`, or with a question word and ends with
///   `?`): one state word the read declares for the object right before it (`states`: `is bluetooth
///   on?`, `is the firewall enabled?`), after `is` or `are` when the question asks which, and then
///   only a state of the entries of a list (`which services are running?`; `which firewall is
///   running?` asks). An entry of a list the read's own answer holds may stand right before a state
///   declared for that list (`is nginx running?`). After `what` or `which`, an opening that closes the
///   question may end it instead (`which users are there`, `what printers do i have`).
///
/// The request opens the look with an opening or an object of the read (`flatpak remotes`): the name
/// of the module alone (`bluetooth`, `nix packages`) is no question, and a request that opens with
/// `is` or `are` alone is one only with a state (`is the users` asks). A word of the module's name,
/// which every read of the module takes, names no read (`show nix`) unless it is an object word of the
/// read. Each word of an object, of the module's name or of the state, and each value, is said once,
/// and no determiner stands right after another one. A read takes no secret: a hidden marker asks. An
/// object word that holds a verb of a change is placed only after an opening (`open the firewall`
/// orders). A read is direct only as the one action the request could be: a question that is also a
/// question of another read of any module, an order of another change of the module, or a question of
/// this read with other values, each with the texts and digits of the request offered to its
/// arguments, names neither (`are any devices connected?`: the known ones or the nearby ones; `show nix
/// firefox`: the search text or the registry entry).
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
    look_of(cat, action, &toks, question, sent, lists, true)?;
    // a read is direct only as the one action the request is a look or an order of: every text the
    // call sends and every run of digits is offered to every argument of every other read (of any
    // module: `status` alone is the system's, the firewall's or AppArmor's), every other change of
    // the module, and every other argument of this read (`show nix firefox`: the search text or
    // the registry entry)
    // (another action is tried without reading its system lists, which would ask the daemon for lists
    // the request needs none of: any text the call sends may be a name of a list not read)
    let unread = crate::lists::StaticLists(Default::default());
    let other = cat.actions().iter().find(|b| {
        let mine = b.name == action.name;
        let lists: &dyn SystemLists = if mine { lists } else { &unread };
        if b.read_only {
            tries(b, &toks, sent, lists, COMBINATIONS, |call| {
                let said = look_of(cat, b, &toks, question, call, lists, false);
                if mine {
                    said == Ok(true) && call.iter().any(|(k, v)| sent.get(k) != Some(v))
                } else {
                    said.is_ok()
                }
            })
        } else {
            b.module == action.module && takes(cat, b, &toks, sent, lists, COMBINATIONS)
        }
    });
    match other {
        Some(b) if b.name == action.name => Err("(also a question with other values)".into()),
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
    this_read: bool,
) -> Result<bool, String> {
    let vals = values(cat, action, sent, lists);
    // a value no request names for certain asks; another call tried with it still takes the
    // request (it is not known to be no reading of it), so it never makes this one certain
    // a read takes no name another device controls either: it would show what that device says
    if let Some(v) = vals.iter().find(|v| this_read && (v.blocked || v.broadcast)) {
        return Err(format!("(the value of {} is not certain)", v.arg.name));
    }
    if let Some(why) = shadowed(toks, &vals).filter(|_| this_read) {
        return Err(why);
    }
    let leads: Vec<Option<Vec<String>>> = vals.iter().map(|v| lead_cue(cat, action, v.arg)).collect();
    let module: BTreeSet<String> = action.module.split('_').map(str::to_string).collect();
    let objects = objects(cat, action);
    let end = toks.len();
    let tok = |j: usize| toks.get(j).filter(|t| t.covers.is_none()).map_or("", |t| t.low.as_str());
    let opening_at = |k: usize| {
        cat.look_openings
            .iter()
            .filter(|o| (0..o.len()).all(|j| tok(k + j) == o[j]))
            .max_by_key(|o| o.len())
    };
    // `is`, `are`: a word that asks for a state and opens a look alone
    let copula = |w: &str| {
        cat.state_question_openings.contains(w) && cat.look_openings.iter().any(|o| o.len() == 1 && o[0] == w)
    };
    // the courtesy of an order may open a look too (`could you list the users`), then one opening,
    // the longest that stands there (`are there`, not `are`)
    let mut k = cat
        .order_openings
        .iter()
        .filter(|o| (0..o.len()).all(|j| tok(j) == o[j]))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let opening = opening_at(k);
    k += opening.map_or(0, Vec::len);
    let body = k;
    let one = opening.filter(|o| o.len() == 1).map(|o| o[0].as_str());
    // `what`, `which`, `who`: a question about which entries are so (`which services are running?`)
    let wh = one.is_some_and(|w| cat.question_words.contains(w) && !cat.state_question_openings.contains(w));
    // `is`, `are` alone ask whether the object is in a state: a question only with that state
    let yes_no = one.is_some_and(copula);
    // the end: in a question, one state word, the last token, right after its object (after `is` or
    // `are` in a question of `wh`); or, after `wh`, an opening of a question that closes it (`which
    // users are there`, `what printers do i have`)
    let mut body_end = end;
    let mut state_at = None;
    if question && end > body && cat.state_words.contains(tok(end - 1)) {
        if !wh {
            (body_end, state_at) = (end - 1, Some(end - 1));
        } else if end >= body + 2 && copula(tok(end - 2)) {
            (body_end, state_at) = (end - 2, Some(end - 1));
        }
    }
    if state_at.is_none() && wh {
        let closing = cat
            .look_openings
            .iter()
            .filter(|o| o.len() > 1 && cat.state_question_openings.contains(&o[0]) && end >= body + o.len())
            .find(|o| (0..o.len()).all(|j| tok(end - o.len() + j) == o[j]));
        if let Some(o) = closing {
            body_end = end - o.len();
        }
    }
    // the entries of the lists the read's own answer holds (`nginx` of `list_services.services`),
    // each with its list: only right before the state
    let own: Vec<(Vec<String>, &str, String)> = if state_at.is_some() && !wh {
        // each list once: a list may come from two fields of the answer (the saved connections)
        // (a detail list, which only tells two entries apart on a choice, is none)
        let detail = |k: &str| cat.list_sources.get(k).is_some_and(|s| s.source == "detail");
        let keys: BTreeSet<&str> = crate::socket::SOURCES.iter().filter(|s| s.1 == action.name && !detail(s.0)).map(|s| s.0).collect();
        keys.into_iter()
            .flat_map(|k| {
                let names = lists.entries(k).unwrap_or_default().into_iter().map(|e| e.name);
                names.map(move |n| (n.split_whitespace().map(str::to_string).collect(), k, n))
            })
            .filter(|(n, _, _): &(Vec<String>, &str, String)| !n.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    let mut object = vec![false; end];
    let mut placed = vec![false; end];
    placed[..body].iter_mut().for_each(|p| *p = true);
    placed[body_end..].iter_mut().for_each(|p| *p = true);
    let mut opened = opening.is_some();
    let mut named = false;
    // each word of an object of the read or of its module, and its state, is said once (`show the
    // users users`, `is nginx running running?`); each value once too
    let mut said: BTreeSet<String> = BTreeSet::new();
    let mut value_said = vec![false; vals.len()];
    let mut copula_said = false;
    // the object said last, as `states` names it (an object phrase, a word of the module's name or a
    // list of the answer); a value has no state
    let mut last: Vec<String> = Vec::new();
    'next: while k < body_end {
        let low = tok(k);
        // in a question of `wh`, `is` or `are` once, right after an object (`which ports are open in
        // the firewall`); any other opening is a second one, which no question has (`who is bluetooth on?`)
        if wh && !copula_said && k > 0 && object[k - 1] && copula(low) {
            (copula_said, placed[k]) = (true, true);
            k += 1;
            continue;
        }
        // a verb of a change family is an object of a read only in a look that opens with one of
        // its openings (`what are the open ports?`): `open the firewall`, `snapshot` and `init
        // services` order a change
        if let Some(o) = objects
            .iter()
            .filter(|o| opening.is_some() || !o.iter().any(|w| cat.change_verbs.contains(w)))
            .find(|o| (0..o.len()).all(|j| tok(k + j) == o[j]))
            .filter(|o| !o.iter().any(|w| said.contains(w)))
        {
            said.extend(o.iter().cloned());
            for j in k..k + o.len() {
                (placed[j], object[j]) = (true, true);
            }
            // an object of the read names it, and opens the look unless it is the module's name:
            // `flatpak remotes` is a look, `flatpak` and `users` alone are not
            named = true;
            opened |= !o.iter().all(|w| module.contains(w));
            last = vec![o.join(" ")];
            k += o.len();
            continue;
        }
        if module.contains(low) && said.insert(low.to_string()) {
            // a word of the module names no read: every read of the module takes it
            (placed[k], object[k]) = (true, true);
            last = vec![low.to_string()];
            k += 1;
            continue;
        }
        for (i, v) in vals.iter().enumerate().filter(|(i, _)| !value_said[*i]) {
            let led = leads[i].as_deref().and_then(|c| lead_at(cat, toks, k, body_end, c));
            for start in [led, Some(k)].into_iter().flatten() {
                if let Some(n) = value_at(cat, toks, start, body_end, v) {
                    value_said[i] = true;
                    for j in k..start + n {
                        (placed[j], object[j]) = (true, true);
                    }
                    named = true;
                    last.clear();
                    k = start + n;
                    continue 'next;
                }
            }
        }
        // an entry of the read's own answer, right before the state (`is nginx running?`), with every
        // list of the answer that holds it (`eth0`: a saved connection and a device)
        let entries: Vec<&(Vec<String>, &str, String)> = own
            .iter()
            .filter(|(name, _, _)| {
                k + name.len() == body_end
                    && toks[k..body_end].iter().zip(name).all(|(t, w)| t.covers.is_none() && t.text == *w)
            })
            .collect();
        if let Some((name, _, _)) = entries.first() {
            // as for a value: a name with a word no name may hold for certain, another name of a list
            // of the answer said over the same words (`nginx` and `nginx `, `my nginx`), a name another
            // entry of any list of the answer looks the same as, or a name another device gives, asks
            for (n, list, full) in &entries {
                let me = norm(&n.join(" "));
                let other = own.iter().filter(|(o, _, _)| norm(&o.join(" ")) != me).any(|(o, _, _)| {
                    spans(toks, &norm(&o.join(" "))).any(|(a, b)| a < body_end && k < b)
                });
                let look = crate::secret::look_key(full);
                let twins = own.iter().filter(|(o, l, _)| l == list && norm(&o.join(" ")) == me).count() > 1
                    || own.iter().any(|(_, _, f)| f != full && crate::secret::look_key(f) == look);
                if other || twins || !name_safe(cat, full) || !cat.entry_trusted(list, full, lists) {
                    return Err(toks[k].text.clone());
                }
            }
            for j in k..k + name.len() {
                (placed[j], object[j]) = (true, true);
            }
            last = entries.iter().map(|(_, list, _)| list.to_string()).collect();
            k += name.len();
            continue;
        }
        k += 1;
    }
    // the state: declared for the object right before it, a field of the entries of a list when the
    // question asks which (`which services are running?`, not `which firewall is running?`), and a
    // word not said already
    if let Some(s) = state_at {
        let w = tok(s);
        // the one field the objects right before it declare for the word (an entry of two lists of the
        // answer whose states differ names neither)
        let fields: BTreeSet<&String> = last
            .iter()
            .filter(|_| body_end > body && object[body_end - 1])
            .filter_map(|key| action.states.get(key)?.get(w))
            .collect();
        let field = fields.first().filter(|_| fields.len() == 1);
        match field {
            Some(f) if !said.contains(w) && (!wh || f.contains("[]")) => named = true,
            _ => return Err(toks[s].text.clone()),
        }
    }
    // any other word is glue in its place: a determiner (never right after another one) or a word of
    // `look_quantifiers` (`all`, `any`) before an object, a preposition of `look_glue` that attaches
    // one (`on /dev/sda`, `of the services`, `updates for any nix packages`)
    let lead_in = |w: &str| cat.determiners.contains(w) || cat.look_quantifiers.contains(w);
    let attaches = |j: usize| (j + 1..body_end).find(|&i| !lead_in(tok(i))).is_some_and(|i| object[i]);
    for j in body..body_end {
        if placed[j] {
            continue;
        }
        let w = tok(j);
        let twice = cat.determiners.contains(w) && j > 0 && cat.determiners.contains(tok(j - 1));
        if !(lead_in(w) || cat.look_glue.contains(w)) || twice || !attaches(j) {
            return Err(toks[j].text.clone());
        }
    }
    if yes_no && state_at.is_none() {
        return Err(toks.first().map_or("(nothing)".into(), |t| t.text.clone()));
    }
    if !(opened && named) {
        return Err(toks.first().map_or("(nothing)".into(), |t| t.text.clone()));
    }
    // every value of the call said
    Ok(value_said.iter().all(|s| *s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More calls of the other change than the cap (4096) to try: the request is not known to be
    /// no order of it, so it counts as one and the request asks. Seventy digits offered to the two
    /// sizes of a new partition make 71 × 71 × 2 calls; five make few enough to try them all.
    #[test]
    fn more_combinations_than_the_cap_count_as_an_order() {
        let cat = Catalog::builtin().unwrap();
        let b = cat.action("partition_create").unwrap();
        let lists = crate::lists::StaticLists(
            [("list_disks.devices".to_string(), vec![crate::lists::ListEntry { name: "/dev/sda".into(), value: "/dev/sda".into() }])]
                .into_iter()
                .collect(),
        );
        let digits = |n: usize| (1..=n).map(|d| d.to_string()).collect::<Vec<_>>().join(" ");
        let many = tokens(&format!("create a partition on /dev/sda {}", digits(70)), None, &['.', '!']).unwrap();
        let few = tokens(&format!("create a partition on /dev/sda {}", digits(5)), None, &['.', '!']).unwrap();
        let none = Args::new();
        assert!(takes(&cat, b, &many, &none, &lists, COMBINATIONS), "the cap counts as an order");
        assert!(!takes(&cat, b, &few, &none, &lists, COMBINATIONS), "five digits are no order of it");
        // the same request under a cap of one call: given up at once, so an order
        assert!(takes(&cat, b, &few, &none, &lists, 1));
    }

    /// The digits a request says are offered to every number of the other change, and a text the call
    /// sends to every text it takes in its shape, whether or not the request names that change's
    /// object (the fifth critic round: only the object took a text before).
    #[test]
    fn typed_texts_and_digits_are_offered_to_every_argument() {
        let cat = Catalog::builtin().unwrap();
        let lists = crate::lists::StaticLists(
            [("list_disks.devices".to_string(), vec![crate::lists::ListEntry { name: "/dev/sda".into(), value: "/dev/sda".into() }])]
                .into_iter()
                .collect(),
        );
        let none = Args::new();
        let sizes = tokens("create a partition on /dev/sda from 1 to 2000", None, &['.', '!']).unwrap();
        assert!(takes(&cat, cat.action("partition_create").unwrap(), &sizes, &none, &lists, COMBINATIONS));
        let tag: Args = [("package".to_string(), Value::from("edge"))].into_iter().collect();
        let add = tokens("apk add edge", None, &['.', '!']).unwrap();
        assert!(takes(&cat, cat.action("add_apk_repository").unwrap(), &add, &tag, &lists, COMBINATIONS));
    }

    /// The digits a request says are offered as a text too, to a text argument whose shape takes them
    /// (`1002` is a host name), even when the call sends no text.
    #[test]
    fn digits_are_offered_as_a_text() {
        let cat = Catalog::builtin().unwrap();
        let lists = crate::lists::StaticLists(Default::default());
        let toks = tokens("set the hostname to 1002", None, &['.', '!']).unwrap();
        assert!(takes(&cat, cat.action("set_hostname").unwrap(), &toks, &Args::new(), &lists, COMBINATIONS));
    }

    /// Every phrase of every phrased choice is matched whole: the longest way of saying a value is
    /// tried first, so no phrase is cut short by another that opens it (`for my user only`).
    #[test]
    fn every_declared_phrase_can_match() {
        let cat = Catalog::builtin().unwrap();
        let lists = crate::lists::StaticLists(Default::default());
        let mut short = Vec::new();
        for a in cat.actions() {
            for arg in a.args.iter().filter(|x| x.phrased) {
                let Kind::Choice(cs) = &arg.kind else { continue };
                for c in cs {
                    let sent: Args = [(arg.name.clone(), c.value.clone())].into_iter().collect();
                    let vals = values(&cat, a, &sent, &lists);
                    let v = vals.iter().find(|v| v.arg.name == arg.name).expect("a value");
                    for p in &c.phrases {
                        let toks = tokens(&p.join(" "), None, &[]).unwrap();
                        if value_at(&cat, &toks, 0, toks.len(), v) != Some(toks.len()) {
                            short.push(format!("{}.{}: {:?}", a.name, arg.name, p.join(" ")));
                        }
                    }
                }
            }
        }
        assert!(short.is_empty(), "{short:?}");
    }
}
