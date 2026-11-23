//! The secret path, item 5 of "Prompt injection": a request is redacted before the model, the
//! embedding model, a log or a screen reads it. What may be kept is a closed vocabulary computed
//! from the templates data; everything else on a line that holds a secret cue word is replaced.
//!
//! The cue test is made on a folded form of each word (compatibility folding, invisible characters
//! and combining marks removed, look-alike characters mapped to their skeleton, the reversed word
//! when the line holds a direction override, letters spaced one by one joined), because a secret
//! must not leave through a cue word that the reader still reads but the stem list does not.
//! What is kept is never copied from the input: only the vocabulary word itself.

use std::collections::BTreeSet;

use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;
use unicode_script::{Script, UnicodeScript};
use unicode_security::confusable_detection::skeleton;

use crate::catalog::Catalog;
use crate::rules::stem_hit;

/// The words that link a value to its name; always part of the vocabulary and never content.
pub const LINKING: &[&str] = &["is", "are", "to", "for", "my", "that"];
/// What opens the value position after a cue word.
const OPENERS: &[&str] = &["is", "are", "to", "=", ":"];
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
    tokenize(s)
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
    /// Lowercase, folded for compatibility, invisible characters removed.
    text: String,
    /// `=` or `:`.
    sym: bool,
    /// Character indexes where a part of the word starts: its start and every case boundary
    /// (`myPin` starts a part at `Pin`).
    starts: Vec<usize>,
    /// The line holds a direction override: its words are also read backwards.
    bidi: bool,
}

fn invisible(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::Format
            | GeneralCategory::NonspacingMark
            | GeneralCategory::EnclosingMark
            | GeneralCategory::Control
    )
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

/// Words (runs of letters and digits, lowercased) and the symbols `=` and `:`; everything else
/// separates. Letters spaced one by one (three or more) are joined into one word.
fn tokenize(line: &str) -> Vec<Tok> {
    let bidi = line.chars().any(is_bidi);
    let mut out: Vec<Tok> = Vec::new();
    let mut cur = String::new();
    let mut starts = vec![0usize];
    let mut prev_lower = false;
    let flush = |cur: &mut String, starts: &mut Vec<usize>, out: &mut Vec<Tok>| {
        if !cur.is_empty() {
            out.push(Tok {
                text: std::mem::take(cur),
                sym: false,
                starts: std::mem::replace(starts, vec![0]),
                bidi,
            });
        }
    };
    for c in line.nfkd().filter(|c| !invisible(*c)) {
        if c.is_alphanumeric() {
            if c.is_uppercase() && prev_lower {
                starts.push(cur.chars().count());
            }
            prev_lower = c.is_lowercase();
            cur.extend(c.to_lowercase());
        } else if c == '=' || c == ':' {
            flush(&mut cur, &mut starts, &mut out);
            prev_lower = false;
            out.push(Tok {
                text: c.to_string(),
                sym: true,
                starts: vec![0],
                bidi,
            });
        } else {
            flush(&mut cur, &mut starts, &mut out);
            prev_lower = false;
        }
    }
    flush(&mut cur, &mut starts, &mut out);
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

/// Which words of each line are cue words. A word broken by a line break (`pa` and `ss` on two
/// lines, `k`, `e`, `y` on three) is read joined: the pieces on each line are marked.
fn cue_marks(toks: &[Vec<Tok>], vocab: &Vocabulary) -> Vec<Vec<bool>> {
    let mut marks: Vec<Vec<bool>> = toks
        .iter()
        .map(|t| t.iter().map(|x| cue_tok(x, vocab)).collect())
        .collect();
    for i in 0..toks.len() {
        let Some(last) = toks[i].last().filter(|t| !t.sym) else {
            continue;
        };
        let mut text = last.text.clone();
        let mut pieces = vec![(i, toks[i].len() - 1)];
        let mut j = i + 1;
        // shortcut: a word broken over at most eight lines, upgrade when a longer break is seen
        while j < toks.len() && pieces.len() < 8 {
            let Some(first) = toks[j].first().filter(|t| !t.sym) else {
                break;
            };
            text.push_str(&first.text);
            pieces.push((j, 0));
            let joined = Tok {
                text: text.clone(),
                sym: false,
                starts: vec![0],
                bidi: last.bidi,
            };
            if cue_tok(&joined, vocab) {
                for &(l, k) in &pieces {
                    marks[l][k] = true;
                }
            }
            if toks[j].len() != 1 {
                break;
            }
            j += 1;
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
            .filter(|c| !invisible(*c))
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
        .any(|segs| stem_hit(segs) || segs.iter().any(|s| vocab.cues.contains(s)))
        || vocab.cues.contains(&t.text)
}

/// Is this word a secret cue word: it holds one of the stems, equals `pw`, or is a per-action cue
/// of the templates (after folding).
pub fn is_cue_word(word: &str, vocab: &Vocabulary) -> bool {
    tokenize(word).iter().any(|t| cue_tok(t, vocab))
}

/// Does any line hold a secret cue word.
pub fn has_cue(lines: &[String], vocab: &Vocabulary) -> bool {
    let toks: Vec<Vec<Tok>> = lines.iter().map(|l| tokenize(l)).collect();
    cue_marks(&toks, vocab).iter().flatten().any(|&m| m)
}

/// The redacted request: the rules of item 5, in order, per word or symbol.
/// `names` are the names code matched in this request against the system lists.
pub fn redact(lines: &[String], vocab: &Vocabulary, names: &[String]) -> Redaction {
    let toks: Vec<Vec<Tok>> = lines.iter().map(|l| tokenize(l)).collect();
    let marks = cue_marks(&toks, vocab);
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
    let mut carry = false;
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let mut value_start = t.len();
        if cue_line[i] {
            carry = false;
            let first_cue = marks[i].iter().position(|&m| m).unwrap_or(0);
            if let Some(o) =
                (first_cue + 1..t.len()).find(|&j| OPENERS.contains(&t[j].text.as_str()))
            {
                let mut e = o;
                while e + 1 < t.len() && OPENERS.contains(&t[e + 1].text.as_str()) {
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
        let mut parts: Vec<&str> = Vec::new();
        for (j, x) in t.iter().enumerate() {
            let kept = j < value_start && content && (x.sym || in_vocab(&x.text));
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

/// The request as everything after the person sees it: redacted when a line holds a cue word,
/// with the names the system lists that the lines say kept. One function for the dialogue, the
/// measurements and the tests, so that all of them key on the same text.
pub fn redact_request(
    cat: &Catalog,
    vocab: &Vocabulary,
    lists: &dyn crate::lists::SystemLists,
    lines: &[String],
) -> Vec<String> {
    if !has_cue(lines, vocab) {
        return lines.to_vec();
    }
    let mut names = Vec::new();
    for key in cat.list_keys() {
        for e in lists.entries(&key).unwrap_or_default() {
            if lines
                .iter()
                .any(|l| !crate::text::spans(l, &e.name).is_empty())
            {
                names.push(e.name);
            }
        }
    }
    redact(lines, vocab, &names).lines
}
