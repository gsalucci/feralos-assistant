//! The secret path, item 5 of "Prompt injection": a request is redacted before the model, the
//! embedding model, a log or a screen reads it. What may be kept is a closed vocabulary computed
//! from the templates data; everything else on a line that holds a secret cue word is replaced.
//!
//! The cue test is made on a folded form of each word (compatibility folding, combining marks
//! removed, every other invisible character a word break and also read removed, look-alike characters mapped to their skeleton, the reversed word
//! when the line holds a direction override, letters spaced one by one joined), because a secret
//! must not leave through a cue word that the reader still reads but the stem list does not.
//! What is kept is never copied from the input: only the vocabulary word itself.

use std::collections::BTreeSet;

use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;
use unicode_script::{Script, UnicodeScript};
use unicode_security::confusable_detection::skeleton;

use crate::catalog::Catalog;
use crate::rules::{stem_hit, SECRET_OPENERS};

/// The words that link a value to its name; always part of the vocabulary and never content.
pub const LINKING: &[&str] = &["is", "are", "to", "for", "my", "that"];
pub const HIDDEN: &str = "[hidden]";
/// The system list of the user names, the one list a word after a secret object is kept from.
const USERS: &str = "list_users.users";

/// The closed vocabulary a redacted request may keep.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    /// Words of the templates, the cue lists and the synonym lists.
    pub words: BTreeSet<String>,
    /// Stopwords and linking words: kept, but they are no content.
    pub plain: BTreeSet<String>,
    /// Per-action cue words (the usual spellings of a secret argument's name).
    pub cues: BTreeSet<String>,
    /// The verbs of a change whose sentence opens its secret argument with `with` or `using`
    /// (`Connect to the Wi-Fi network {ssid} with the password {password}`), in every form the language
    /// makes of them (`connect`, `connecting`, `joined`) but a state word (`connected`). A word that
    /// is one of them, or ends with one (`reconnect`, `disconnected`, `rejoin`), starts the grammar
    /// of [`After::Verb`] ([`Vocabulary::secret_action`]).
    pub secret_verbs: BTreeSet<String>,
    /// The words such a line keeps besides [`Vocabulary::grammar`]: the cue words of the other
    /// arguments and the object words of every change of those verbs (`network`, `ssid`, `device`).
    pub verb_words: BTreeSet<String>,
    /// The grammar words: stopwords, linking words, determiners, prepositions, courtesy words, joining
    /// words, particles, and the time and condition words of the language file (`tomorrow`, `unless`).
    /// No content; the only words a line of a secret action keeps besides its own words.
    pub grammar: BTreeSet<String>,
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
        let mut family = BTreeSet::new();
        for a in cat.actions() {
            let opened = a.segments.windows(2).any(|w| match (&w[0], &w[1]) {
                (crate::catalog::Segment::Text(t), crate::catalog::Segment::Slot(n)) => {
                    a.arg(n).is_some_and(|x| x.secret)
                        && t.split_whitespace().next().is_some_and(|f| VALUE_OPENERS.contains(&f.to_lowercase().as_str()))
                }
                _ => false,
            });
            if opened {
                family.extend(a.verb_family.iter().cloned());
                // a form the language reads as a state (`connected`: `is wifi connected`) is no verb here;
                // the object words (`wifi`) start nothing: measured in `docs/designs/dialogue-result.md`,
                // the tenth round
                v.secret_verbs.extend(a.verb_forms.iter().filter(|f| !cat.state_words.contains(*f)).cloned());
            }
        }
        for a in cat.actions().iter().filter(|a| a.verb_family.iter().any(|w| family.contains(w))) {
            let cues = a.args.iter().filter(|x| !x.secret).flat_map(|x| x.cues.iter());
            v.verb_words.extend(cues.chain(a.object_words.iter()).flat_map(|w| words_of(w)));
        }
        for s in &cat.stopwords {
            v.plain.extend(words_of(s));
        }
        v.plain.extend(LINKING.iter().map(|s| s.to_string()));
        v.plain.extend(cat.time_words.iter().cloned());
        v.grammar = v.plain.clone();
        for set in [&cat.determiners, &cat.preposition_words, &cat.courtesy_words, &cat.joining_words, &cat.particle_words] {
            v.grammar.extend(set.iter().flat_map(|w| words_of(w)));
        }
        v
    }

    /// A word that starts the grammar of a line of a secret action ([`Vocabulary::secret_verbs`]):
    /// one of those words, or a word that ends with one (a prefixed verb).
    pub fn secret_action(&self, w: &str) -> bool {
        self.secret_verbs.iter().any(|v| w.ends_with(v.as_str()))
    }

    /// A word a line of a secret action keeps: a grammar word or a word of the action itself.
    fn action_line(&self, w: &str) -> bool {
        self.grammar.contains(w) || self.verb_words.contains(w) || self.secret_verbs.contains(w)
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
    /// Line for line, what the redaction did to the person's words: `None` for a line it left as
    /// typed.
    pub hidden: Vec<Option<Hidden>>,
    /// The request names a secret object and the closed grammar of [`After`] found no value for it
    /// (`set the password of bob to`, `… bob now`, `… to the following`): the reply is a hidden
    /// prompt for that value. A value given as the last word of the message, on its line or a later
    /// one (`my wifi password is:` and a line with the value), asks for nothing.
    pub prompt: Option<Prompt>,
}

/// What the redaction of one line did to the raw tokens of the line (its words as typed, cut at
/// white space), so that the grammar of an order can read the redacted line as the person typed
/// it without ever reading the secret.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hidden {
    /// For each hidden marker of the redacted line, in order: how many raw tokens it covers.
    pub covers: Vec<usize>,
    /// Every raw token outside the markers is one word the redacted line keeps as it was typed
    /// (lowercased), and every raw token a marker touches is hidden whole. Otherwise the redacted
    /// line dropped or split something the person typed (a sign, a comma, an apostrophe) and no
    /// token of it stands for one of the person's.
    pub plain: bool,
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

/// A name as it looks ("Look-alike characters" of the contract, applied to every list): compatibility
/// folded (full-width letters), marks removed (`Chargé`), every invisible character removed (a
/// zero-width space, a soft hyphen), look-alike letters mapped to their skeleton (a Cyrillic `С`),
/// lowercased, its words cut at white space. Two names of one key look the same to a person.
pub fn look_key(s: &str) -> String {
    let plain: String = fold_line(s).into_iter().filter(|c| !c.inv).map(|c| look_alike(c.c)).collect();
    let folded: String = skeleton(&plain).filter(|c| !invisible_mark(*c)).collect::<String>().to_lowercase();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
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
    /// For each character of the folded line, the raw token (a run of characters between white
    /// space) it belongs to; `None` for white space.
    raw_of: Vec<Option<usize>>,
    /// The raw tokens of the folded line, lowercased.
    raw: Vec<String>,
    /// The raw tokens of the line as typed (cut at white space, lowercased, not folded).
    typed: Vec<String>,
    /// The characters of the folded line.
    chars: Vec<char>,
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
    let (mut raw_of, mut raw) = (Vec::new(), Vec::<String>::new());
    let mut last_space = true;
    for ch in &chs {
        if ch.c.is_whitespace() {
            raw_of.push(None);
        } else {
            if last_space {
                raw.push(String::new());
            }
            raw.last_mut().expect("a raw token").extend(ch.c.to_lowercase());
            raw_of.push(Some(raw.len() - 1));
        }
        last_space = ch.c.is_whitespace();
    }
    // the tokens as typed: a word that folding changed (`café`) is no word of the redacted line
    let typed = line.split_whitespace().map(str::to_lowercase).collect();
    let chars = chs.iter().map(|c| c.c).collect();
    Line { r, d, has_inv, raw_of, raw, typed, chars }
}

impl Line {
    /// The raw tokens a word of the replace reading lies in.
    fn raw_tokens(&self, t: &Tok) -> BTreeSet<usize> {
        (t.lo..t.hi).filter_map(|i| self.raw_of.get(i).copied().flatten()).collect()
    }

    /// The runs `lo..hi` of the folded line inside one raw token, cut at `=` and `:`.
    fn runs(&self) -> Vec<(usize, usize)> {
        let key = |i: usize| self.raw_of[i].filter(|_| !matches!(self.chars[i], '=' | ':'));
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.chars.len() {
            let Some(k) = key(i) else {
                i += 1;
                continue;
            };
            let lo = i;
            while i < self.chars.len() && key(i) == Some(k) {
                i += 1;
            }
            out.push((lo, i));
        }
        out
    }
}

/// The letter a sign or a digit stands for in a word written with them (`p@ssw0rd`); a letter is
/// itself, any other character is dropped.
fn sign_letter(c: char) -> Option<char> {
    match c {
        '@' | '4' => Some('a'),
        '$' | '5' => Some('s'),
        '0' => Some('o'),
        '1' | '!' => Some('i'),
        '3' => Some('e'),
        '7' => Some('t'),
        '|' => Some('l'),
        c if c.is_alphabetic() => Some(c),
        _ => None,
    }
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
        // a sign or a digit for a letter (`p@ssw0rd`, `pa$$word`, `P@55w0rd`, `pa55`): each token as
        // typed, cut at `=` and `:`, read with its signs and digits as the letters they stand for
        for (lo, hi) in l.runs() {
            let typed: Vec<char> = (lo..hi).map(|i| l.chars[i]).collect();
            if typed.iter().all(|c| c.is_alphabetic()) {
                continue;
            }
            let text: String = typed.into_iter().filter_map(sign_letter).flat_map(char::to_lowercase).collect();
            let t = Tok { text, sym: false, starts: vec![0], bidi: false, lo, hi };
            if cue_tok(&t, vocab) {
                mark_overlap(&mut marks[li], &l.r, &t);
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

/// Is this word a secret cue word: it holds one of the stems, is a misspelled secret word, or is a per-action cue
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

/// The words that open the value after a secret object besides [`SECRET_OPENERS`] (`set the
/// password of bob with admin`). Kept on the redacted line, never a cue of the order grammar. After
/// the name of a line of a connecting verb (`connect to Cafe with x`) they open the value too.
pub const VALUE_OPENERS: &[&str] = &["with", "using"];

/// The words a hidden prompt names its value by when the secret word itself is none of them.
const SECRET_NOUN: &str = "secret";

/// Where a word after the start of the grammar stands: the closed grammar
/// `SECRET-WORD [of|for [the] [user] NAME] OPENER [= or :] VALUE`, or
/// `with|using [the|my] SECRET-WORD [= or :] VALUE`, with VALUE one word and the last of the message;
/// OPENER is one of [`SECRET_OPENERS`] or [`VALUE_OPENERS`], or `will be`. NAME is one token as typed
/// (`john.doe`, `www-data`), kept when the users list holds it whole. A secret word after `with` or
/// `using` is a secret object as any other: its value must follow.
///
/// A word of a change whose secret argument its sentence opens with `with` (`connect`, `join`,
/// `wifi`, [`Vocabulary::secret_action`]) starts the grammar of a line of a secret action: grammar
/// words and the action's own words ([`Vocabulary::action_line`]), then the name of the network or
/// device, hidden unless it is a name of a trusted list said in full, then one word in the password's
/// place, hidden whatever it is, then grammar words and the action's own words again; `with` or `using`
/// opens the value anywhere on it. Every other word is hidden.
#[derive(Clone, Copy, PartialEq, Debug)]
enum After {
    /// Right after a secret word.
    Cue,
    /// After `of` or `for`, `the`, `user`: the name follows.
    Of,
    The,
    User,
    /// After the name: an opener follows.
    Owner,
    /// After `will`: `be` follows.
    Will,
    /// After an opener word of [`SECRET_OPENERS`] or `will be`: a sign or the value follows.
    Opener,
    /// After `with` or `using`: a determiner, a secret word, a sign or the value follows.
    With,
    /// After the secret word that `with` or `using` opened (`with the password`): the value follows.
    CueOpened,
    /// After a sign (`=`, `:`) that opens the value.
    Sign,
    /// The value, `n` words of it so far: every word is hidden.
    Value(usize),
    /// A word the grammar has no place for: every word is hidden, and no value was given.
    Broken,
    /// On the line of a secret action, before the name of the network or device.
    Verb,
    /// After that name: the next word stands in the password's place.
    Name,
    /// After the password's place.
    Rest,
}

/// The words after the start of the grammar.
struct Post {
    at: After,
    /// The line and raw tokens of the name being read, and whether it is kept.
    name: Option<(usize, BTreeSet<usize>, bool)>,
    /// A secret word (not only a word of a secret action) stood in the message.
    secret: bool,
    /// A secret object whose grammar ended without its one value before another began.
    missing: bool,
    /// The last secret word, as a hidden prompt names it, and the listed user named after it.
    object: String,
    owner: Option<String>,
}

/// One word after the start of the grammar, with what [`Post::keeps`] needs of it.
struct Word<'w> {
    x: &'w Tok,
    /// A secret word (a cue mark).
    cue: bool,
    /// The line and the raw tokens it lies in.
    line: usize,
    raw: BTreeSet<usize>,
    /// The raw tokens a name of a trusted list said from here covers, longest first (`Home WiFi`).
    listed: Option<BTreeSet<usize>>,
    /// The raw token as typed, lowercased, signs around it removed: what a user name is compared to.
    whole: String,
}

impl Post {
    fn new(at: After) -> Post {
        Post { at, name: None, secret: false, missing: false, object: String::new(), owner: None }
    }

    /// A secret word: a new object starts (right after another secret word it is the same one: `wifi
    /// password`, `p@ssw0rd` read in two parts); the one before it got its value only when it stood at
    /// exactly one word.
    fn restart(&mut self, w: &Word<'_>, vocab: &Vocabulary) {
        if self.secret && !matches!(self.at, After::Value(1) | After::Cue) {
            self.missing = true;
        }
        self.secret = true;
        self.owner = None;
        self.object = if vocab.words.contains(&w.x.text) || vocab.cues.contains(&w.x.text) {
            w.x.text.clone()
        } else {
            SECRET_NOUN.into()
        };
    }

    /// Is the word kept, and the state after it.
    fn keeps(&mut self, w: &Word<'_>, users: &BTreeSet<String>, vocab: &Vocabulary) -> bool {
        let t = w.x.text.as_str();
        let sym = w.x.sym;
        let in_vocab = !sym && (vocab.words.contains(t) || vocab.plain.contains(t));
        // the rest of a name already begun (`john.doe`: `doe`)
        if let Some((line, raw, kept)) = &self.name {
            if *line == w.line && !w.raw.is_empty() && w.raw.is_subset(raw) {
                return *kept;
            }
            self.name = None;
        }
        let opener = !sym && SECRET_OPENERS.contains(&t);
        let with = !sym && VALUE_OPENERS.contains(&t);
        let name = |me: &mut Post, raw: BTreeSet<usize>, kept: bool, at: After| {
            me.name = Some((w.line, raw, kept));
            me.at = at;
            kept
        };
        use After::*;
        match self.at {
            // a secret word where the value stands is the value (`my password is password`)
            Opener | Sign | CueOpened if w.cue => {
                self.at = Value(1);
                false
            }
            // `with the password`: a secret object whose value must follow; on a line of a secret
            // action it is the first one (`connect to Cafe with the password`)
            With if w.cue => {
                if !self.secret {
                    self.restart(w, vocab);
                }
                self.at = CueOpened;
                in_vocab
            }
            _ if w.cue => {
                let was = self.at;
                self.restart(w, vocab);
                self.at = Cue;
                // a secret word of the vocabulary is no secret itself, except after a value or a
                // word that fits nowhere, where it may be part of the value
                in_vocab && !matches!(was, Value(_) | Broken)
            }
            Value(n) => {
                self.at = Value(n + 1);
                false
            }
            Broken => false,
            Cue if t == "of" || t == "for" => {
                self.at = Of;
                true
            }
            Of if t == "the" => {
                self.at = The;
                true
            }
            Of | The if t == "user" => {
                self.at = User;
                true
            }
            Of | The | User if opener || with => {
                self.at = if with { With } else { Opener };
                true
            }
            Of | The | User if !sym => {
                let user = users.contains(&w.whole);
                if user {
                    self.owner = Some(w.whole.clone());
                }
                name(self, w.raw.clone(), user, Owner)
            }
            Verb | Name | Rest if with => {
                self.at = With;
                true
            }
            Verb | Name | Rest if sym => {
                self.at = Sign;
                true
            }
            // the name of the network or device: kept only as a name of a trusted list said in full
            Verb if w.listed.is_some() => name(self, w.listed.clone().unwrap_or_default(), true, Name),
            Verb if vocab.action_line(t) => true,
            Verb => name(self, w.raw.clone(), false, Name),
            Name if vocab.verb_words.contains(t) || vocab.secret_verbs.contains(t) => true,
            // the password's place
            Name => {
                self.at = Rest;
                false
            }
            Rest if w.listed.is_some() => name(self, w.listed.clone().unwrap_or_default(), true, Rest),
            Rest => vocab.action_line(t),
            Cue | Owner if t == "will" => {
                self.at = Will;
                true
            }
            Will if t == "be" => {
                self.at = Opener;
                true
            }
            Cue | Owner if with => {
                self.at = With;
                true
            }
            Cue | Owner if opener => {
                self.at = Opener;
                true
            }
            With if t == "the" || t == "my" => true,
            Cue | Owner | Opener | With | CueOpened if sym => {
                self.at = Sign;
                true
            }
            Opener | With | CueOpened | Sign if !sym => {
                self.at = Value(1);
                false
            }
            _ => {
                self.at = Broken;
                false
            }
        }
    }

    /// Every secret object of the message got its one value, the last word of the message.
    fn given(&self) -> bool {
        !self.missing && self.at == After::Value(1)
    }
}

/// What a hidden prompt asks for: the secret word the message named (when it is a word of the
/// vocabulary, else `secret`) and the listed user named after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub object: String,
    pub owner: Option<String>,
}

/// The redacted request: the rules of item 5, in order, per word or symbol. `lines` are the lines
/// of step (b), before control characters are removed. `trusted` are the names of the system's own
/// lists ([`Catalog::entry_trusted`]) code matched in this request, `users` those of them that are user
/// names. A name another device chose is never kept: it is no word of the redacted line.
///
/// The redaction is an allow-list. When the message holds a secret word or a word of a secret action
/// ([`Vocabulary::secret_action`]), every word is hidden except the closed vocabulary and the names of
/// the trusted lists said in full, on a line that holds content: before the first such word, a word of
/// the vocabulary (unless it stands before an opener that leads to that word: `office is my wifi
/// password`), and from it on the closed grammar of [`After`] only. A secret word inside a trusted name
/// said in full (a user `keycloak`, a package `pinentry`) is no secret word, unless the whole name is
/// one (`pass`, `passwd`); a word of the vocabulary that holds a secret word with another meaning
/// (`authentication`) is none either, unless it is a secret word exactly.
pub fn redact(lines: &[String], vocab: &Vocabulary, trusted: &[String], users: &[String]) -> Redaction {
    let read = read_lines(lines);
    let mut marks = cue_marks(&read, vocab);
    let names: Vec<Vec<String>> = trusted.iter().map(|n| n.split_whitespace().map(str::to_lowercase).collect()).collect();
    // per line and raw token: the longest trusted name said from it, and whether a name that is no
    // secret word whole covers it
    let mut listed: Vec<Vec<Option<BTreeSet<usize>>>> = Vec::new();
    let mut covered: Vec<Vec<bool>> = Vec::new();
    for (i, l) in read.iter().enumerate() {
        // the raw tokens as a name is compared to them: a sign that ends a sentence taken off
        let bare: Vec<String> = l.raw.iter().map(|r| r.trim_end_matches(|c: char| ".,;!?".contains(c)).to_string()).collect();
        let mut at: Vec<Option<BTreeSet<usize>>> = vec![None; bare.len()];
        let mut plain_name = vec![false; bare.len()];
        let mut cover = vec![false; bare.len()];
        for (n, whole) in names.iter().zip(trusted) {
            for k in 0..bare.len() {
                if n.is_empty() || bare.get(k..k + n.len()) != Some(n.as_slice()) {
                    continue;
                }
                let span: BTreeSet<usize> = (k..k + n.len()).collect();
                span.iter().for_each(|&s| cover[s] = true);
                if !crate::rules::whole_secret_word(&whole.to_lowercase()) {
                    span.iter().for_each(|&s| plain_name[s] = true);
                }
                if at[k].as_ref().is_none_or(|s| s.len() < span.len()) {
                    at[k] = Some(span);
                }
            }
        }
        for (j, t) in l.r.iter().enumerate() {
            let raw = l.raw_tokens(t);
            let in_name = !raw.is_empty() && raw.iter().all(|&k| plain_name[k]);
            // a word the vocabulary knows with another meaning holds a secret word only by a stem or a
            // spelling: it is none (`authentication`); a secret word exactly stays one
            let other_meaning = (vocab.words.contains(&t.text) || vocab.plain.contains(&t.text))
                && !vocab.cues.contains(&t.text)
                && !crate::rules::exact_secret_word(&t.text);
            if in_name || other_meaning {
                marks[i][j] = false;
            }
        }
        listed.push(at);
        covered.push(cover);
    }
    // where the grammar starts: the first secret word, or the first word of a secret action
    let action = |i: usize, j: usize| !read[i].r[j].sym && vocab.secret_action(&read[i].r[j].text);
    let order: Vec<(usize, usize)> = (0..read.len()).flat_map(|i| (0..read[i].r.len()).map(move |j| (i, j))).collect();
    let Some(&first) = order.iter().find(|&&(i, j)| marks[i][j] || action(i, j)) else {
        return Redaction {
            lines: lines.to_vec(),
            cue_found: false,
            hidden: vec![None; lines.len()],
            prompt: None,
        };
    };
    // a value said before its secret word (`office is my wifi password`, `X\nthat is the passcode`):
    // every word before the last opener that comes before the start is hidden (`to` opens no such value)
    let cut = order
        .iter()
        .take_while(|&&p| p < first)
        .filter(|&&(i, j)| {
            let t = &read[i].r[j];
            t.text != "to" && SECRET_OPENERS.contains(&t.text.as_str())
        })
        .last()
        .copied();
    let users: BTreeSet<String> = users.iter().map(|n| n.to_lowercase()).collect();
    let named = |i: usize, raw: &BTreeSet<usize>| !raw.is_empty() && raw.iter().all(|&k| covered[i][k]);
    let in_vocab = |w: &str| vocab.words.contains(w) || vocab.plain.contains(w);
    let mut post = Post::new(After::Cue);
    let mut out = Vec::new();
    let mut hidden = Vec::new();
    let mut any_hidden = false;
    for (i, l) in read.iter().enumerate() {
        let t = &l.r;
        let content = t.iter().any(|x| !x.sym && ((vocab.words.contains(&x.text) && !vocab.plain.contains(&x.text)) || named(i, &l.raw_tokens(x))));
        let mut parts: Vec<&str> = Vec::new();
        // per raw token: the words of it that are kept and that are hidden
        let mut kept_in: Vec<Vec<usize>> = vec![Vec::new(); l.raw.len()];
        let mut hidden_in: Vec<bool> = vec![false; l.raw.len()];
        let mut groups: Vec<BTreeSet<usize>> = Vec::new();
        for (j, x) in t.iter().enumerate() {
            let raw = l.raw_tokens(x);
            let kept = if (i, j) > first {
                let from = raw.first().copied().unwrap_or(0);
                let whole = raw
                    .iter()
                    .map(|&k| l.raw[k].trim_matches(|c: char| ",;!?".contains(c)).to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                let w = Word { x, cue: marks[i][j], line: i, raw: raw.clone(), listed: listed[i].get(from).cloned().flatten(), whole };
                post.keeps(&w, &users, vocab)
            } else if (i, j) == first {
                if marks[i][j] {
                    let w = Word { x, cue: true, line: i, raw: raw.clone(), listed: None, whole: String::new() };
                    post.restart(&w, vocab);
                    content && in_vocab(&x.text)
                } else {
                    // the verb itself is kept, as a word of the vocabulary or one of its forms; a prefix the
                    // vocabulary does not know (`Xk9connect`) hides it
                    post.at = After::Verb;
                    in_vocab(&x.text) || vocab.secret_verbs.contains(&x.text)
                }
            } else {
                cut.is_none_or(|c| (i, j) >= c) && content && (x.sym || in_vocab(&x.text) || named(i, &raw))
            };
            let item = if kept { x.text.as_str() } else { HIDDEN };
            any_hidden |= !kept;
            for &k in &raw {
                if kept {
                    kept_in[k].push(j);
                } else {
                    hidden_in[k] = true;
                }
            }
            if item == HIDDEN && parts.last() == Some(&HIDDEN) {
                groups.last_mut().expect("a marker").extend(raw);
                continue;
            }
            if item == HIDDEN {
                groups.push(raw);
            }
            parts.push(item);
        }
        let plain = l.typed.len() == l.raw.len() && (0..l.raw.len()).all(|k| match (hidden_in[k], kept_in[k].as_slice()) {
            (true, kept) => kept.is_empty(),
            (false, [j]) => !t[*j].sym && l.typed.get(k) == Some(&t[*j].text),
            (false, _) => false,
        });
        // every line of a redacted request is rewritten from its words, a cue line or not
        hidden.push(Some(Hidden {
            covers: groups.iter().map(BTreeSet::len).collect(),
            plain,
        }));
        out.push(parts.join(" "));
    }
    // a line of a secret action that names no secret and hides nothing is left as it was typed
    if !post.secret && !any_hidden {
        return Redaction {
            lines: lines.to_vec(),
            cue_found: false,
            hidden: vec![None; lines.len()],
            prompt: None,
        };
    }
    let prompt = (post.secret && !post.given()).then(|| Prompt { object: post.object.clone(), owner: post.owner.clone() });
    Redaction {
        lines: out,
        cue_found: true,
        hidden,
        prompt,
    }
}

/// A message as everything after the person sees it: the lines the dialogue works on (step (c)
/// of input hygiene applied, empty lines gone) and, line for line, what the model, the embedding
/// model, the logs and the screens receive of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub lines: Vec<String>,
    pub redacted: Vec<String>,
    /// Line for line, what the redaction did to the words of the line (`None`: nothing).
    pub hidden: Vec<Option<Hidden>>,
    /// The message names a secret object and gives no value for it ([`Redaction::prompt`]).
    pub prompt: Option<Prompt>,
}

/// One function for the dialogue, the measurements and the tests, so that all of them key on the
/// same text. The redaction reads the lines of step (b), before control characters are removed;
/// the names of the system's own lists that the lines say are kept.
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
    let action = |l: &String| words_of(l).iter().any(|w| vocab.secret_action(w));
    let has_action = raw_lines.iter().any(action);
    if !has_cue(&raw_lines, vocab) && !has_action {
        return Message {
            redacted: lines.clone(),
            prompt: None,
            hidden: vec![None; lines.len()],
            lines,
        };
    }
    // a name of a trusted list only keeps a word that the vocabulary does not hold, or one a line of a
    // secret action would not keep: when every word is such a word, no list can change the result,
    // and none is read (a request like "change my password" then needs no login before its first screen)
    let known = |x: &Tok| {
        x.sym || vocab.plain.contains(&x.text) || (vocab.words.contains(&x.text) && !has_action) || vocab.action_line(&x.text)
    };
    let read = read_lines(&raw_lines);
    let all_known = read.iter().all(|l| l.r.iter().all(known));
    // a user name after `of` or `for` is the one word after a secret object that is kept: the users
    // are read for it even when every word is in the vocabulary (`the password of root`)
    let owner = read.iter().any(|l| l.r.iter().any(|x| x.text == "of" || x.text == "for"));
    let (mut users, mut trusted) = (Vec::new(), Vec::new());
    for key in cat.list_keys().into_iter().filter(|k| !all_known || (owner && k == USERS)) {
        for e in lists.entries(&key).unwrap_or_default() {
            if clean
                .iter()
                .any(|l| !crate::text::spans(l, &e.name).is_empty())
            {
                if key == USERS {
                    users.push(e.name.clone());
                }
                // a name another device chose is never kept
                if cat.entry_trusted(&key, &e.name, lists) {
                    trusted.push(e.name);
                }
            }
        }
    }
    let all = redact(&raw_lines, vocab, &trusted, &users);
    Message {
        redacted: keep.iter().map(|&i| all.lines[i].clone()).collect(),
        hidden: keep.iter().map(|&i| all.hidden[i].clone()).collect(),
        prompt: all.prompt,
        lines,
    }
}
