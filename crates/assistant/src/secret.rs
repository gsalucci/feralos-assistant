//! The secret path, item 5 of "Prompt injection": a request is redacted before the model, the
//! embedding model, a log or a screen reads it. What may be kept is a closed vocabulary computed
//! from the templates data; everything else on a line that holds a secret cue word is replaced.
//!
//! The cue test is made on a folded form of each word (compatibility folding, combining marks
//! removed, every other invisible character a word break and also read removed, look-alike characters mapped to their skeleton, the reversed word
//! when the line holds a direction override, letters spaced one by one joined), because a secret
//! must not leave through a cue word that the reader still reads but the stem list does not.
//! What is kept is never copied from the input: only the vocabulary word itself, except the owner
//! tail (`owner_tail`), the words after the one cue of a line whose value was taken before it.

use std::collections::BTreeSet;

use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;
use unicode_script::{Script, UnicodeScript};
use unicode_security::confusable_detection::skeleton;

use crate::catalog::Catalog;
use crate::rules::{stem_hit, OWNER_PREPOSITIONS, SECRET_OPENERS, TAIL_BREAKS, TAKEN_BY};

/// The words that link a value to its name; always part of the vocabulary and never content.
pub const LINKING: &[&str] = &["is", "are", "to", "for", "my", "that"];
pub const HIDDEN: &str = "[hidden]";

/// The closed vocabulary a redacted request may keep.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    /// Words of the templates, the cue lists and the synonym lists.
    pub words: BTreeSet<String>,
    /// Stopwords and linking words: kept, but they are no content.
    pub plain: BTreeSet<String>,
    /// Per-action cue words (the usual spellings of a secret argument's name).
    pub cues: BTreeSet<String>,
}

fn words_of(s: &str) -> Vec<String> {
    read_line(s)
        .r
        .into_iter()
        .filter(|t| !t.sym)
        .map(|t| t.text)
        .collect()
}

impl Vocabulary {
    /// From the templates data of a catalog.
    pub fn of_catalog(cat: &Catalog) -> Vocabulary {
        let mut v = Vocabulary::default();
        for a in cat.actions() {
            for seg in a.segments.iter().chain(a.alt.iter().flat_map(|(_, s)| s)) {
                if let crate::catalog::Segment::Text(t) = seg {
                    v.words.extend(words_of(t));
                }
            }
            for x in &a.args {
                for c in &x.cues {
                    v.words.extend(words_of(c));
                    if x.secret {
                        v.cues.extend(words_of(c));
                    }
                }
                if let crate::catalog::Kind::Choice(cs) = &x.kind {
                    for c in cs {
                        for w in &c.cues {
                            v.words.extend(words_of(w));
                        }
                    }
                }
            }
        }
        for s in &cat.stopwords {
            v.plain.extend(words_of(s));
        }
        v.plain.extend(LINKING.iter().map(|s| s.to_string()));
        v
    }

    /// Explicit parts, for tests and for other language packs.
    pub fn explicit(words: &[&str], stopwords: &[&str], cues: &[&str]) -> Vocabulary {
        let mut v = Vocabulary::default();
        for w in words {
            v.words.extend(words_of(w));
        }
        for w in stopwords {
            v.plain.extend(words_of(w));
        }
        v.plain.extend(LINKING.iter().map(|s| s.to_string()));
        for w in cues {
            v.cues.extend(words_of(w));
        }
        v
    }

    pub fn with_words(mut self, extra: &[&str]) -> Vocabulary {
        for w in extra {
            self.words.extend(words_of(w));
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Redaction {
    pub lines: Vec<String>,
    /// Some line holds a secret cue word; the request was redacted.
    pub cue_found: bool,
}

#[derive(Debug, Clone)]
struct Tok {
    /// Lowercase, folded for compatibility, marks removed.
    text: String,
    /// `=` or `:`.
    sym: bool,
    /// Character indexes where a part of the word starts: its start and every case boundary
    /// (`myPin` starts a part at `Pin`).
    starts: Vec<usize>,
    /// The line holds a direction override: its words are also read backwards.
    bidi: bool,
    /// The characters of the folded line this word covers, `lo..hi`, so that a word found by
    /// reading (5) marks the words of the other reading it overlaps.
    lo: usize,
    hi: usize,
}

/// A character of a folded line: `inv` is an invisible one (a format or control character).
#[derive(Debug, Clone, Copy)]
struct Ch {
    c: char,
    inv: bool,
}

/// Steps (a) and (b) of the fold: compatibility folding, then every combining mark removed. An
/// invisible character (zero-width, format, direction or control) stays, flagged: reading (1)
/// replaces it by a space, reading (5) removes it.
fn fold_line(line: &str) -> Vec<Ch> {
    line.nfkd()
        .map(squared_letter)
        .filter(|c| {
            !matches!(
                get_general_category(*c),
                GeneralCategory::NonspacingMark
                    | GeneralCategory::EnclosingMark
                    | GeneralCategory::SpacingMark
            )
        })
        .map(|c| Ch {
            c,
            inv: matches!(
                get_general_category(c),
                GeneralCategory::Format | GeneralCategory::Control
            ),
        })
        .collect()
}

/// The squared, negative circled, negative squared and regional indicator letters (U+1F130 to
/// U+1F1FF) have no compatibility decomposition; read each as its Latin letter.
fn squared_letter(c: char) -> char {
    let i = match c as u32 {
        u @ 0x1F130..=0x1F149 => u - 0x1F130,
        u @ 0x1F150..=0x1F169 => u - 0x1F150,
        u @ 0x1F170..=0x1F189 => u - 0x1F170,
        u @ 0x1F1E6..=0x1F1FF => u - 0x1F1E6,
        _ => return c,
    };
    (b'a' + i as u8) as char
}

/// Letters the confusable table leaves alone that read as a Latin letter: Greek, hooked and
/// small-capital forms.
fn look_alike(c: char) -> char {
    match c {
        'κ' | 'ƙ' | 'ᴋ' => 'k',
        'ᴘ' | 'ρ' => 'p',
        'ᴀ' | 'α' => 'a',
        'ʙ' => 'b',
        'ᴄ' => 'c',
        'ᴅ' => 'd',
        'ᴇ' | 'ε' => 'e',
        'ɢ' => 'g',
        'ʜ' => 'h',
        'ɪ' | 'ι' => 'i',
        'ʟ' => 'l',
        'ᴍ' => 'm',
        'ɴ' => 'n',
        'ᴏ' | 'ο' => 'o',
        'ʀ' => 'r',
        'ꜱ' => 's',
        'ᴛ' | 'τ' => 't',
        'ᴜ' | 'υ' => 'u',
        'ᴠ' | 'ν' => 'v',
        'ᴡ' => 'w',
        'χ' => 'x',
        'ʏ' => 'y',
        'ᴢ' => 'z',
        c => c,
    }
}

fn is_bidi(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn invisible_mark(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::Format
            | GeneralCategory::NonspacingMark
            | GeneralCategory::EnclosingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::Control
    )
}

/// Words (runs of letters and digits, case boundaries marked before any letter is lowercased)
/// and the symbols `=` and `:`; everything else separates. An invisible character separates
/// too (`skip_inv` false, reading (1)) or is not there at all (`skip_inv` true, reading (5)).
/// Letters spaced one by one (three or more) are joined into one word.
fn tokenize(chs: &[Ch], bidi: bool, skip_inv: bool) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut cur = String::new();
    let mut starts = vec![0usize];
    let mut prev_lower = false;
    let (mut lo, mut hi) = (0usize, 0usize);
    let flush =
        |cur: &mut String, starts: &mut Vec<usize>, out: &mut Vec<Tok>, lo: usize, hi: usize| {
            if !cur.is_empty() {
                out.push(Tok {
                    text: std::mem::take(cur),
                    sym: false,
                    starts: std::mem::replace(starts, vec![0]),
                    bidi,
                    lo,
                    hi,
                });
            }
        };
    for (i, ch) in chs.iter().enumerate() {
        let c = ch.c;
        if ch.inv {
            if !skip_inv {
                flush(&mut cur, &mut starts, &mut out, lo, hi);
                prev_lower = false;
            }
        } else if c.is_alphanumeric() {
            if cur.is_empty() {
                lo = i;
            }
            if c.is_uppercase() && prev_lower {
                starts.push(cur.chars().count());
            }
            prev_lower = c.is_lowercase();
            cur.extend(c.to_lowercase());
            hi = i + 1;
        } else if c == '=' || c == ':' {
            flush(&mut cur, &mut starts, &mut out, lo, hi);
            prev_lower = false;
            out.push(Tok {
                text: c.to_string(),
                sym: true,
                starts: vec![0],
                bidi,
                lo: i,
                hi: i + 1,
            });
        } else {
            flush(&mut cur, &mut starts, &mut out, lo, hi);
            prev_lower = false;
        }
    }
    flush(&mut cur, &mut starts, &mut out, lo, hi);
    // join runs of three or more one-character words
    let mut joined: Vec<Tok> = Vec::new();
    let mut i = 0;
    while i < out.len() {
        let one = |t: &Tok| !t.sym && t.text.chars().count() == 1;
        if one(&out[i]) {
            let mut j = i;
            while j < out.len() && one(&out[j]) {
                j += 1;
            }
            if j - i >= 3 {
                joined.push(Tok {
                    text: out[i..j].iter().map(|t| t.text.as_str()).collect(),
                    sym: false,
                    starts: vec![0],
                    bidi,
                    lo: out[i].lo,
                    hi: out[j - 1].hi,
                });
                i = j;
                continue;
            }
        }
        joined.push(out[i].clone());
        i += 1;
    }
    joined
}

/// One line read both ways of the fold: `r` replaces an invisible character by a space (the
/// reading the redaction is made on), `d` removes it (reading (5)). Without an invisible
/// character the two are equal, so `d` is then not read separately.
struct Line {
    r: Vec<Tok>,
    d: Vec<Tok>,
    has_inv: bool,
}

fn read_line(line: &str) -> Line {
    let bidi = line.chars().any(is_bidi);
    let chs = fold_line(line);
    let r = tokenize(&chs, bidi, false);
    let has_inv = chs.iter().any(|c| c.inv);
    let d = if has_inv {
        tokenize(&chs, bidi, true)
    } else {
        r.clone()
    };
    Line { r, d, has_inv }
}

/// Latin letters outside ASCII that survive folding stand for every ASCII letter (a word is only
/// ever hidden more, never less). shortcut: at most three such letters per part are expanded
/// (26^3 words), more are left as they are; upgrade when a real word needs a fourth.
fn any_letter(s: &str) -> Vec<String> {
    let mut outs = vec![String::new()];
    let mut wild = 0;
    for c in s.chars() {
        if c.is_ascii() || !c.is_alphabetic() || c.script() != Script::Latin || wild >= 3 {
            outs.iter_mut().for_each(|o| o.push(c));
        } else {
            wild += 1;
            outs = outs
                .iter()
                .flat_map(|o| ('a'..='z').map(move |l| format!("{o}{l}")))
                .collect();
        }
    }
    outs
}

/// Every choice of one variant per part; each part has at most 17,576 variants and a word has
/// few parts, so the product stays small.
fn product(parts: &[Vec<String>]) -> Vec<Vec<String>> {
    parts.iter().fold(vec![Vec::new()], |acc, vs| {
        acc.iter()
            .flat_map(|a| {
                vs.iter().map(move |v| {
                    let mut n = a.clone();
                    n.push(v.clone());
                    n
                })
            })
            .collect()
    })
}

/// Mark the words of `line` (the replace reading) that the word `t` of either reading overlaps.
fn mark_overlap(marks: &mut [bool], rtoks: &[Tok], t: &Tok) {
    for (k, x) in rtoks.iter().enumerate() {
        if x.lo < t.hi && x.hi > t.lo {
            marks[k] = true;
        }
    }
}

/// Which words of each line (read the replace way) are cue words. A word broken by a line break
/// (`pa` and `ss` on two lines, `k`, `e`, `y` on three) is read joined, in each way of the fold
/// on its own, and every piece is marked; a line that holds no letter and no digit is skipped.
fn cue_marks(lines: &[Line], vocab: &Vocabulary) -> Vec<Vec<bool>> {
    let mut marks: Vec<Vec<bool>> = lines.iter().map(|l| vec![false; l.r.len()]).collect();
    for (li, l) in lines.iter().enumerate() {
        for t in &l.r {
            if cue_tok(t, vocab) {
                mark_overlap(&mut marks[li], &l.r, t);
            }
        }
        if l.has_inv {
            for t in &l.d {
                if cue_tok(t, vocab) {
                    mark_overlap(&mut marks[li], &l.r, t);
                }
            }
        }
    }
    for reading_d in [false, true] {
        let ways: Vec<&Vec<Tok>> = lines
            .iter()
            .map(|l| if reading_d { &l.d } else { &l.r })
            .collect();
        if reading_d && !lines.iter().any(|l| l.has_inv) {
            break;
        }
        for i in 0..ways.len() {
            let Some(last) = ways[i].last().filter(|t| !t.sym) else {
                continue;
            };
            let mut text = last.text.clone();
            let mut pieces: Vec<(usize, &Tok)> = vec![(i, last)];
            let mut j = i + 1;
            // shortcut: a word broken over at most eight pieces, upgrade when a longer break is seen
            while j < ways.len() && pieces.len() < 8 {
                if ways[j].iter().all(|t| t.sym) {
                    j += 1; // no letter and no digit: skipped, neither a piece nor a stop
                    continue;
                }
                let Some(first) = ways[j].first().filter(|t| !t.sym) else {
                    break;
                };
                text.push_str(&first.text);
                pieces.push((j, first));
                let joined = Tok {
                    text: text.clone(),
                    sym: false,
                    starts: vec![0],
                    bidi: last.bidi,
                    lo: 0,
                    hi: 0,
                };
                if cue_tok(&joined, vocab) {
                    for &(l, p) in &pieces {
                        mark_overlap(&mut marks[l], &lines[l].r, p);
                    }
                }
                if ways[j].len() != 1 {
                    break;
                }
                j += 1;
            }
        }
    }
    marks
}

fn cue_tok(t: &Tok, vocab: &Vocabulary) -> bool {
    if t.sym {
        return false;
    }
    let chars: Vec<char> = t.text.chars().collect();
    let parts = |f: &dyn Fn(&str) -> String| -> Vec<String> {
        let mut cuts = t.starts.clone();
        cuts.push(chars.len());
        cuts.windows(2)
            .map(|w| f(&chars[w[0]..w[1]].iter().collect::<String>()))
            .collect()
    };
    let fold = |s: &str| {
        let s: String = s.chars().map(look_alike).collect();
        // the skeleton of a letter with a hook or accent is the letter plus a combining mark
        skeleton(&s)
            .filter(|c| !invisible_mark(*c))
            .collect::<String>()
            .to_lowercase()
    };
    let rev = |s: &str| s.chars().rev().collect::<String>();
    let mut forms: Vec<Vec<String>> = vec![parts(&|s| s.to_string()), parts(&fold)];
    // a Latin letter no table knows (kra, p with hook) may stand for any letter: try them all
    let folded: Vec<Vec<String>> = parts(&fold).iter().map(|p| any_letter(p)).collect();
    if folded.iter().any(|v| v.len() > 1) {
        forms.extend(product(&folded));
    }
    if t.bidi {
        forms.push(vec![rev(&t.text)]);
        forms.push(parts(&rev));
    }
    forms
        .iter()
        .any(|segs| stem_hit(segs) || vocab.cues.contains(&segs.concat()))
        || vocab.cues.contains(&t.text)
}

/// Is this word a secret cue word: it holds one of the stems, equals `pw`, or is a per-action cue
/// of the templates (after folding), read as written or with its invisible characters removed.
pub fn is_cue_word(word: &str, vocab: &Vocabulary) -> bool {
    let l = read_line(word);
    l.r.iter().chain(l.d.iter()).any(|t| cue_tok(t, vocab))
}

fn read_lines(lines: &[String]) -> Vec<Line> {
    lines.iter().map(|l| read_line(l)).collect()
}

/// Does any line hold a secret cue word. The lines are those of step (b) of input hygiene (the
/// raw message split at line breaks, control characters still in place).
pub fn has_cue(lines: &[String], vocab: &Vocabulary) -> bool {
    cue_marks(&read_lines(lines), vocab)
        .iter()
        .flatten()
        .any(|&m| m)
}

/// The owner tail of a line: the index from which every word is kept, unknown ones too. It exists
/// only when the value of the line's one cue was taken before it (`X is the key`: an unknown word,
/// then one of `TAKEN_BY`, then vocabulary words only, then the cue), the cue is one run of words
/// followed by `for` or `of`, the rest of the line has no other cue, opener, symbol, belonging
/// word or `TAIL_BREAKS` word, and the line holds no invisible character and no direction override
/// (its words are then read as written, left to right). `known` says a word is a vocabulary word.
/// Every other shape keeps the rule as it was: what cannot be told from a secret stays hidden.
fn owner_tail(l: &Line, marks: &[bool], known: &dyn Fn(&Tok) -> bool) -> Option<usize> {
    let t = &l.r;
    if l.has_inv || t.iter().any(|x| x.bidi) {
        return None;
    }
    let first = marks.iter().position(|&m| m)?;
    let last = marks.iter().rposition(|&m| m)?;
    if !marks[first..=last].iter().all(|&m| m) {
        return None;
    }
    let is_open = |x: &Tok| SECRET_OPENERS.contains(&x.text.as_str());
    let mut j = first;
    while j > 0 && !t[j - 1].sym && !is_open(&t[j - 1]) && known(&t[j - 1]) {
        j -= 1;
    }
    if j == 0 || !TAKEN_BY.contains(&t[j - 1].text.as_str()) {
        return None;
    }
    let taken = &t[..j - 1];
    if !taken
        .last()
        .is_some_and(|x| !x.sym && !is_open(x) && !known(x))
    {
        return None;
    }
    let tail = &t[last + 1..];
    let owner = |x: &Tok| OWNER_PREPOSITIONS.contains(&x.text.as_str());
    let ok = tail.first().is_some_and(owner)
        && tail.iter().filter(|x| owner(x)).count() == 1
        && tail
            .iter()
            .all(|x| !x.sym && !is_open(x) && !TAIL_BREAKS.contains(&x.text.as_str()));
    ok.then_some(last + 1)
}

/// The redacted request: the rules of item 5, in order, per word or symbol. `lines` are the lines
/// of step (b), before control characters are removed. `names` are the names code matched in
/// this request against the system lists.
pub fn redact(lines: &[String], vocab: &Vocabulary, names: &[String]) -> Redaction {
    let read = read_lines(lines);
    let marks = cue_marks(&read, vocab);
    let cue_line: Vec<bool> = marks.iter().map(|m| m.contains(&true)).collect();
    if !cue_line.iter().any(|&c| c) {
        return Redaction {
            lines: lines.to_vec(),
            cue_found: false,
        };
    }
    let local: BTreeSet<String> = names.iter().flat_map(|n| words_of(n)).collect();
    let in_vocab =
        |w: &str| vocab.words.contains(w) || vocab.plain.contains(w) || local.contains(w);
    let opener = |t: &Tok| SECRET_OPENERS.contains(&t.text.as_str());
    let mut carry = false;
    let mut out = Vec::new();
    for (i, l) in read.iter().enumerate() {
        let t = &l.r;
        let mut value_start = t.len();
        if cue_line[i] {
            carry = false;
            let first_cue = marks[i].iter().position(|&m| m).unwrap_or(0);
            if let Some(o) = (first_cue + 1..t.len()).find(|&j| opener(&t[j])) {
                let mut e = o;
                while e + 1 < t.len() && opener(&t[e + 1]) {
                    e += 1;
                }
                value_start = e + 1;
                carry = value_start >= t.len();
            }
        } else if carry {
            value_start = 0;
        }
        let content = t.iter().any(|x| {
            !x.sym
                && (vocab.words.contains(&x.text) || local.contains(&x.text))
                && !vocab.plain.contains(&x.text)
        });
        let tail = if cue_line[i] && content {
            owner_tail(l, &marks[i], &|x: &Tok| in_vocab(&x.text))
        } else {
            None
        };
        let mut parts: Vec<&str> = Vec::new();
        for (j, x) in t.iter().enumerate() {
            let kept = j < value_start
                && content
                && (x.sym || in_vocab(&x.text) || tail.is_some_and(|s| j >= s));
            let item = if kept { x.text.as_str() } else { HIDDEN };
            if item == HIDDEN && parts.last() == Some(&HIDDEN) {
                continue;
            }
            parts.push(item);
        }
        out.push(parts.join(" "));
    }
    Redaction {
        lines: out,
        cue_found: true,
    }
}

/// A message as everything after the person sees it: the lines the dialogue works on (step (c)
/// of input hygiene applied, empty lines gone) and, line for line, what the model, the embedding
/// model, the logs and the screens receive of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub lines: Vec<String>,
    pub redacted: Vec<String>,
}

/// One function for the dialogue, the measurements and the tests, so that all of them key on the
/// same text. The redaction reads the lines of step (b), before control characters are removed;
/// the names the system lists that the lines say are kept.
pub fn redact_message(
    cat: &Catalog,
    vocab: &Vocabulary,
    lists: &dyn crate::lists::SystemLists,
    raw: &str,
) -> Message {
    let raw_lines = crate::text::raw_lines(raw);
    let clean: Vec<String> = raw_lines
        .iter()
        .map(|l| crate::text::clean_line(l))
        .collect();
    let keep: Vec<usize> = (0..clean.len()).filter(|&i| !clean[i].is_empty()).collect();
    let lines: Vec<String> = keep.iter().map(|&i| clean[i].clone()).collect();
    if !has_cue(&raw_lines, vocab) {
        return Message {
            redacted: lines.clone(),
            lines,
        };
    }
    let mut names = Vec::new();
    for key in cat.list_keys() {
        for e in lists.entries(&key).unwrap_or_default() {
            if clean
                .iter()
                .any(|l| !crate::text::spans(l, &e.name).is_empty())
            {
                names.push(e.name);
            }
        }
    }
    let all = redact(&raw_lines, vocab, &names).lines;
    Message {
        redacted: keep.iter().map(|&i| all[i].clone()).collect(),
        lines,
    }
}
