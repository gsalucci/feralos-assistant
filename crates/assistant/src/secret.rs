//! The secret path, item 5 of "Prompt injection": a request is redacted before the model, the
//! embedding model, a log or a screen reads it. What may be kept is a closed vocabulary computed
//! from the templates data and the names of the trusted lists; everything else on every line is
//! replaced (since the tenth critic round no word decides whether a line is redacted). A secret cue
//! word, or a verb of a change that takes a secret, only narrows what is kept.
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
    /// The words a line keeps before its first secret word besides the names of the trusted lists:
    /// the grammar words and the words of the changes that take a secret (their verbs in every form,
    /// their object words, the cue words of their other arguments). `office` in `use office for the wifi
    /// password` is none of them.
    pub secret_line: BTreeSet<String>,
    /// The object words and the cue words of the other arguments of a change whose sentence opens its
    /// secret with `with` (`wifi`, `network`, `ssid`): on a line that holds one, a value opener (`with`,
    /// `using`, `=`, `:`) opens a value whose word is hidden whatever it is, and an opener the message
    /// ends with opens the hidden prompt.
    pub secret_objects: BTreeSet<String>,
    /// What the hidden prompt calls such a value (the first cue word of the secret argument: `password`).
    pub secret_noun: String,
    /// The determiners of the language file (`the`, `my`, `this`).
    pub determiners: BTreeSet<String>,
}

/// A word with a digit is never a word of the vocabulary, also where a text of the data holds one (an example
/// `30d`, `sdb1`, `8080`): a number, an age, a size or an address is hidden wherever it stands, as a PIN is
/// one; no value shape is declared to be no secret. The one exception is a value of a choice that holds a letter
/// and a digit ([`choice_words`]: `ext4`, `fat32`), a word the person picks among a closed few.
fn number(w: &str) -> bool {
    w.chars().any(char::is_numeric)
}

fn words_of(s: &str) -> Vec<String> {
    read_line(s)
        .r
        .into_iter()
        .filter(|t| !t.sym && !number(&t.text))
        .map(|t| t.text)
        .collect()
}

/// The words of a value of a choice: a word of letters and digits too (`ext4`), never a number alone.
fn choice_words(s: &str) -> Vec<String> {
    read_line(s)
        .r
        .into_iter()
        .filter(|t| !t.sym && !t.text.chars().all(char::is_numeric))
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
                            v.words.extend(choice_words(w));
                        }
                    }
                }
            }
        }
        // the closed lists of the language file and every word the data gives an action: what the
        // redaction keeps on any line ("the closed vocabulary", rule 1 of the tenth critic round)
        let lists = [
            &cat.stopwords, &cat.all_words, &cat.question_words, &cat.look_words, &cat.courtesy_words, &cat.modal_words,
            &cat.obligation_words, &cat.determiners, &cat.order_ends, &cat.look_glue, &cat.look_quantifiers, &cat.state_words,
            &cat.state_question_openings, &cat.particle_words, &cat.time_words, &cat.auxiliary_words, &cat.preposition_words,
            &cat.filler_words, &cat.joining_words, &cat.change_verbs, &cat.change_forms,
        ];
        let mut data: Vec<&str> = lists.into_iter().flatten().map(String::as_str).collect();
        data.extend(cat.order_openings.iter().chain(&cat.look_openings).flatten().map(String::as_str));
        data.extend(cat.unit_families.iter().flatten().map(String::as_str));
        data.extend(cat.irregular_verbs.iter().flat_map(|(k, v)| std::iter::once(k).chain(v)).map(String::as_str));
        data.extend(cat.module_labels.values().chain(cat.ui.values()).map(String::as_str));
        for a in cat.actions() {
            data.extend(a.verb_family.iter().chain(&a.verb_forms).chain(&a.object_words).map(String::as_str));
            data.extend(a.verb_phrases.iter().flat_map(|(v, p)| [v.as_str(), p.as_str()]));
            data.extend(a.states.iter().flat_map(|(k, m)| std::iter::once(k).chain(m.keys()).chain(m.values())).map(String::as_str));
            data.extend(a.module.split('_'));
            for x in &a.args {
                data.extend(x.noun.iter().chain(&x.lead).chain(&x.unset).map(String::as_str));
                if let crate::catalog::Kind::Choice(cs) = &x.kind {
                    for c in cs {
                        v.words.extend(choice_words(&c.label).into_iter().chain(c.verbs.iter().chain(c.phrases.iter().flatten()).flat_map(|w| choice_words(w))));
                    }
                }
            }
        }
        for w in data {
            v.words.extend(words_of(w));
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
                let others = a.args.iter().filter(|x| !x.secret).flat_map(|x| x.cues.iter());
                // the forms of its verbs that are state words (`keep me connected to CafeGuest using X`)
                let states = a.verb_forms.iter().filter(|f| cat.state_words.contains(*f));
                v.secret_objects.extend(a.object_words.iter().chain(others).chain(states).flat_map(|w| words_of(w)));
                if let Some(c) = a.args.iter().find(|x| x.secret).and_then(|x| x.cues.first()).filter(|_| v.secret_noun.is_empty()) {
                    v.secret_noun = c.clone();
                }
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
        // a word that is a cue of another action's argument too (`network`, `named`) names no secret object
        let elsewhere: BTreeSet<String> = cat
            .actions()
            .iter()
            .filter(|a| !a.verb_family.iter().any(|w| family.contains(w)))
            .flat_map(|a| a.args.iter().flat_map(|x| x.cues.iter()))
            .flat_map(|w| words_of(w))
            .collect();
        v.secret_objects.retain(|w| !v.grammar.contains(w) && !elsewhere.contains(w));
        v.determiners = cat.determiners.iter().flat_map(|w| words_of(w)).collect();
        // the function words of a request hold no value: kept there too (`which`, `how`, `show`)
        v.secret_line = v.grammar.clone();
        for set in [&cat.question_words, &cat.look_words, &cat.modal_words, &cat.auxiliary_words, &cat.filler_words, &cat.obligation_words, &cat.all_words] {
            v.secret_line.extend(set.iter().flat_map(|w| words_of(w)));
        }
        for a in cat.actions().iter().filter(|a| a.args.iter().any(|x| x.secret)) {
            let cues = a.args.iter().filter(|x| !x.secret).flat_map(|x| x.cues.iter());
            let own = a.verb_family.iter().chain(&a.verb_forms).chain(&a.object_words).chain(cues);
            v.secret_line.extend(own.flat_map(|w| words_of(w)));
        }
        v
    }

    /// A word that starts the grammar of a line of a secret action ([`Vocabulary::secret_verbs`]):
    /// one of those words, a word that ends with one (a prefixed verb), a word one edit from one of six
    /// letters or more (`conect`, `conncet`, `connnect`, `connectin`), or one of the same length with two
    /// letters swapped (`jion`). The folded forms of a word are read too ([`action_tok`]).
    pub fn secret_action(&self, w: &str) -> bool {
        let sorted = |s: &str| {
            let mut c: Vec<char> = s.chars().collect();
            c.sort_unstable();
            c
        };
        let n = w.chars().count();
        self.secret_verbs.iter().any(|v| {
            let m = v.chars().count();
            w.ends_with(v.as_str())
                || (m >= 6 && n.abs_diff(m) <= 1 && crate::rules::edits(w, v) <= 1)
                || (n == m && n >= 4 && sorted(w) == sorted(v) && crate::rules::edits(w, v) == 1)
        })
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
        v.determiners = ["the", "my", "this"].map(String::from).into();
        // no change takes a secret here: the words before a secret word on its line are every word
        v.secret_line = v.words.union(&v.plain).cloned().collect();
        v
    }

    pub fn with_words(mut self, extra: &[&str]) -> Vocabulary {
        // an explicit vocabulary keeps every word before a secret word: so do its extra words
        let every = self.secret_line.is_superset(&self.words);
        for w in extra {
            self.words.extend(words_of(w));
            if every {
                self.secret_line.extend(words_of(w));
            }
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Redaction {
    pub lines: Vec<String>,
    /// The redaction changed a line, or the request names a secret object or opens the hidden prompt.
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
    /// [`Hidden::line`] holds every raw token of the line, a marker for each one hidden. Otherwise
    /// folding changed where the line breaks into tokens, and no token of it stands for one of the
    /// person's.
    pub plain: bool,
    /// The line the grammar of an order reads (`crate::order::order`), on this machine only: each raw
    /// token as the dialogue has it, every one the redaction hid replaced by a marker (a run of them by
    /// one). Never sent to a model, a log or a screen: what those get is the redacted line, which also
    /// drops the signs a kept token may carry.
    pub line: String,
    /// For each marker of [`Hidden::line`]: it covers one raw token of digits only. All the grammar learns of
    /// a hidden word, so that a hidden word that is no number (`1gib`) stands for no number argument.
    pub digits: Vec<bool>,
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
    /// The same tokens with their case, as typed.
    orig: Vec<String>,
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
    let orig: Vec<String> = line.split_whitespace().map(String::from).collect();
    let typed = orig.iter().map(|t| t.to_lowercase()).collect();
    let chars = chs.iter().map(|c| c.c).collect();
    Line { r, d, has_inv, raw_of, raw, typed, orig, chars }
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
    marks_of(lines, &|t| cue_tok(t, vocab))
}

/// Which words of each line (read the replace way) `hit` finds, read as [`cue_marks`] reads them.
fn marks_of(lines: &[Line], hit: &dyn Fn(&Tok) -> bool) -> Vec<Vec<bool>> {
    let mut marks: Vec<Vec<bool>> = lines.iter().map(|l| vec![false; l.r.len()]).collect();
    for (li, l) in lines.iter().enumerate() {
        for t in &l.r {
            if hit(t) {
                mark_overlap(&mut marks[li], &l.r, t);
            }
        }
        if l.has_inv {
            for t in &l.d {
                if hit(t) {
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
            if hit(&t) {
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
                if hit(&joined) {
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

/// Is this word a verb of a secret action ([`Vocabulary::secret_action`]), read as a cue word is: as
/// written and folded (look-alike letters, marks), whole and in each of its parts at a case boundary
/// (`connectTo`, `joinCafeGuest`), and backwards on a line with a direction override. [`marks_of`]
/// reads it with its invisible characters removed and its signs and digits read as letters too.
fn action_tok(t: &Tok, vocab: &Vocabulary) -> bool {
    if t.sym {
        return false;
    }
    let fold = |s: &str| skeleton(&s.chars().map(look_alike).collect::<String>()).filter(|c| !invisible_mark(*c)).collect::<String>().to_lowercase();
    let chars: Vec<char> = t.text.chars().collect();
    let mut cuts = t.starts.clone();
    cuts.push(chars.len());
    let mut forms = vec![t.text.clone()];
    forms.extend(cuts.windows(2).map(|w| chars[w[0]..w[1]].iter().collect::<String>()));
    if t.bidi {
        forms.push(t.text.chars().rev().collect());
    }
    let folded: Vec<String> = forms.iter().map(|f| fold(f)).collect();
    forms.iter().chain(&folded).any(|f| vocab.secret_action(f))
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
            // the password's place, right after the name: hidden whatever it is (`connect to CafeGuest
            // office`, a word of the action's own; A4 of the tenth critic round)
            Name => {
                self.at = Rest;
                false
            }
            Rest if w.listed.is_some() => name(self, w.listed.clone().unwrap_or_default(), true, Rest),
            // after it only grammar words: a word of the action there may be the password too (`join
            // CafeGuest wifi office`)
            Rest => vocab.grammar.contains(t),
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
            // a determiner points at the value (`with this`, `with the following:`): the value is still to come
            With if vocab.determiners.contains(t) => true,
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

/// A word the person typed that the redaction hid and that stands for an asked argument
/// (`crate::order::Reading::stood_for`): kept in memory for one comparison with the answer, never shown
/// or written (its `Debug` prints the marker).
#[derive(Clone, PartialEq, Default)]
pub struct RawWord(String);

impl std::fmt::Debug for RawWord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(HIDDEN)
    }
}

impl RawWord {
    /// The word as typed, signs that end a sentence or quote it taken off, case aside.
    pub fn new(w: &str) -> RawWord {
        RawWord(w.trim_matches(|c: char| ".,;!?\"'".contains(c)).to_lowercase())
    }

    /// Is `name` this word (case aside).
    pub fn is(&self, name: &str) -> bool {
        !self.0.is_empty() && self.0 == name.to_lowercase()
    }
}

/// What a hidden prompt asks for: the secret word the message named (when it is a word of the
/// vocabulary, else `secret`) and the listed user named after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub object: String,
    pub owner: Option<String>,
}

/// The characters a token may hold besides letters and digits and still reach the model, the logs and
/// the screen as typed (`/dev/sdd1`, `Wi-Fi`, `done.`); a token with any other character reaches them as
/// its kept words only, and a token of signs alone only when it is one sign of these.
const SAFE: &str = "/.-_,;:?!'\"()=";

/// The redacted request: the rules of item 5, in order, per word or symbol. `lines` are the lines
/// of step (b), before control characters are removed. `trusted` are the names of the system's own
/// lists ([`Catalog::entry_trusted`]) code matched in this request, `users` those of them that are user
/// names. A name another device chose is never kept: it is no word of the redacted line.
///
/// The redaction is an allow-list on every line, whatever it holds (the tenth critic round): every word
/// is hidden except the closed vocabulary ([`Vocabulary::of_catalog`]: the words of the templates, the
/// closed lists of the language file, no word with a digit) and the names of the trusted lists said in
/// full, on a line that holds content. A secret word or a word of a secret action
/// ([`Vocabulary::secret_action`]) narrows what is kept: before it, a word that stands before an opener
/// that leads to it is hidden (`office is my wifi password`), and on its own line every word but the
/// grammar words, the words of the changes that take a secret and the trusted names (`use office for the
/// wifi password`); from it on, the closed grammar of [`After`] only. On a line of a secret object
/// ([`Vocabulary::secret_objects`]), the word after a value opener is hidden whatever it is. A secret
/// word inside a trusted name said in full (a user `keycloak`, a package `pinentry`) is no secret word,
/// unless the whole name is one (`pass`, `passwd`).
///
/// The hidden prompt opens for a secret object without its one value ([`Post::given`]) and for a value
/// opener the message ends with (`with`, `using`, `=`, `:`, `is`, `will be`, a determiner after it) on a
/// message of a secret action or a secret object (`join CafeGuest using`).
pub fn redact(lines: &[String], vocab: &Vocabulary, trusted: &[String], users: &[String]) -> Redaction {
    let read = read_lines(lines);
    let mut marks = cue_marks(&read, vocab);
    let mut acts = marks_of(&read, &|t| action_tok(t, vocab));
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
            if !raw.is_empty() && raw.iter().all(|&k| plain_name[k]) {
                marks[i][j] = false;
                acts[i][j] = false;
            }
        }
        listed.push(at);
        covered.push(cover);
    }
    // where the grammar starts: the first secret word, or the first word of a secret action
    let order: Vec<(usize, usize)> = (0..read.len()).flat_map(|i| (0..read[i].r.len()).map(move |j| (i, j))).collect();
    let started = order.iter().find(|&&(i, j)| marks[i][j] || acts[i][j]).copied();
    let first = started.unwrap_or((usize::MAX, usize::MAX));
    let cue_line = started.filter(|&(i, j)| marks[i][j]).map(|(i, _)| i);
    // a value said before its secret word (`office is my wifi password`, `X\nthat is the passcode`):
    // every word before the last opener that comes before the start is hidden (`to` opens no such value)
    let cut = order
        .iter()
        .filter(|_| started.is_some())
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
    let object_line: Vec<bool> = read.iter().map(|l| l.r.iter().any(|x| vocab.secret_objects.contains(&x.text))).collect();
    let mut post = Post::new(After::Cue);
    let mut out = Vec::new();
    let mut hidden = Vec::new();
    let mut rewritten = false;
    for (i, l) in read.iter().enumerate() {
        let t = &l.r;
        let content = t.iter().any(|x| !x.sym && ((vocab.words.contains(&x.text) && !vocab.plain.contains(&x.text)) || named(i, &l.raw_tokens(x))));
        // per raw token: the words of it that are kept, and whether one of it is hidden
        let mut kept_in: Vec<Vec<usize>> = vec![Vec::new(); l.raw.len()];
        let mut hidden_in: Vec<bool> = vec![false; l.raw.len()];
        // a value opener on a line of a secret object: the next word that is no determiner is its value
        let mut open = false;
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
                    // vocabulary does not know (`Xk9connect`) or a misspelling (`conect`) hides it, and a
                    // hidden verb may hold the name (`joinCafeGuest`): the next word is the password's place
                    let kept = in_vocab(&x.text) || vocab.secret_verbs.contains(&x.text);
                    post.at = if kept { After::Verb } else { After::Name };
                    kept
                }
            } else {
                let value = open && !x.sym && !vocab.determiners.contains(&x.text);
                if value {
                    open = false;
                }
                if object_line[i] && (x.sym || VALUE_OPENERS.contains(&x.text.as_str())) {
                    open = true;
                }
                // before the first secret word on its line: the grammar, the words of the changes that take
                // a secret, the trusted names
                let own = cue_line != Some(i) || x.sym || vocab.secret_line.contains(&x.text) || named(i, &raw);
                !value && own && cut.is_none_or(|c| (i, j) >= c) && content && (x.sym || in_vocab(&x.text) || named(i, &raw))
            };
            for &k in &raw {
                if kept {
                    kept_in[k].push(j);
                } else {
                    hidden_in[k] = true;
                }
            }
        }
        // the line, token by token: a token one of whose words is hidden is a marker (one for a run of
        // them); any other is kept as typed when it holds only the signs of [`SAFE`] besides its words
        // (or is one such sign alone), else as its kept words
        let aligned = l.typed.len() == l.raw.len();
        let (mut parts, mut masked, mut covers, mut digits): (Vec<String>, Vec<String>, Vec<usize>, Vec<bool>) = Default::default();
        let mut as_typed = aligned;
        for k in 0..l.raw.len() {
            if hidden_in[k] {
                as_typed = false;
                if parts.last().is_none_or(|p| p != HIDDEN) {
                    parts.push(HIDDEN.into());
                }
                // the grammar's line keeps the signs that end a hidden token (`Europe/Rome?`: a question ends
                // no order), except one end sign of the last token: such a token is no marker, so the order is
                // not certain with it
                let o = l.orig.get(k).map_or("", String::as_str);
                let tail: String = o.chars().rev().take_while(|c| ".,;:!?".contains(*c)).collect::<Vec<_>>().into_iter().rev().collect();
                let end = k + 1 == l.raw.len() && (tail == "." || tail == "!");
                if !tail.is_empty() && !end && tail.len() < o.len() {
                    masked.push(format!("{HIDDEN}{tail}"));
                } else if masked.last().is_some_and(|p| p == HIDDEN) {
                    *covers.last_mut().expect("a marker") += 1;
                    *digits.last_mut().expect("a marker") = false;
                } else {
                    masked.push(HIDDEN.into());
                    covers.push(1);
                    digits.push(!o.is_empty() && o.chars().all(|c| c.is_ascii_digit()));
                }
                continue;
            }
            let words: Vec<&str> = kept_in[k].iter().map(|&j| t[j].text.as_str()).collect();
            let safe = aligned
                && l.typed[k] == l.raw[k]
                && l.raw[k].chars().all(|c| c.is_alphanumeric() || SAFE.contains(c))
                && (!words.is_empty() || l.raw[k].chars().count() == 1);
            if safe {
                parts.push(l.orig[k].clone());
            } else {
                as_typed = false;
                parts.extend(words.iter().map(|w| w.to_string()));
            }
            // the grammar's line: the token as the dialogue has it (control characters removed)
            let mut clean: String = l.orig.get(k).map_or_else(String::new, |o| o.chars().filter(|c| !c.is_control()).collect());
            // a token typed as the marker itself is no marker
            if clean == HIDDEN {
                clean = words.join("");
            }
            if !clean.is_empty() {
                masked.push(clean);
            }
        }
        if as_typed {
            hidden.push(None);
            out.push(lines[i].clone());
            continue;
        }
        rewritten = true;
        let text = parts.join(" ");
        hidden.push(Some(Hidden {
            covers,
            digits,
            plain: aligned,
            line: if aligned { masked.join(" ") } else { text.clone() },
        }));
        out.push(text);
    }
    // a value opener the message ends with, a determiner after it at most (`join CafeGuest using`, `… with
    // this`, `… it is:`), on a message of a secret action or a secret object: the value is still to come
    let all: Vec<&Tok> = read.iter().flat_map(|l| l.r.iter()).collect();
    let mut e = all.len();
    while e > 0 && vocab.determiners.contains(&all[e - 1].text) {
        e -= 1;
    }
    let ends_open = e > 0 && {
        let w = all[e - 1].text.as_str();
        all[e - 1].sym || VALUE_OPENERS.contains(&w) || w == "is" || (w == "be" && e > 1 && all[e - 2].text == "will")
    };
    let secret_action = acts.iter().flatten().any(|&a| a) || object_line.iter().any(|&o| o);
    let prompt = if post.secret && !post.given() {
        Some(Prompt { object: post.object.clone(), owner: post.owner.clone() })
    } else if !post.secret && ends_open && secret_action {
        let object = if vocab.secret_noun.is_empty() { SECRET_NOUN.to_string() } else { vocab.secret_noun.clone() };
        Some(Prompt { object, owner: None })
    } else {
        None
    };
    Redaction {
        lines: out,
        cue_found: rewritten || post.secret || prompt.is_some(),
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
    // every line is redacted (rule 1 of the tenth critic round); a name of a trusted list only keeps a
    // word that the vocabulary does not hold, or one a line of a secret action would not keep: when
    // every word is such a word, no list can change the result, and none is read (a request like
    // "change my password" then needs no login before its first screen)
    let read = read_lines(&raw_lines);
    let has_action = marks_of(&read, &|t| action_tok(t, vocab)).iter().flatten().any(|&a| a);
    let known = |x: &Tok| {
        x.sym || vocab.plain.contains(&x.text) || (vocab.words.contains(&x.text) && !has_action) || vocab.action_line(&x.text)
    };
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
    // a line the redaction left as typed reaches everything as the dialogue has it (step (c) applied)
    Message {
        redacted: keep.iter().map(|&i| if all.hidden[i].is_none() { clean[i].clone() } else { all.lines[i].clone() }).collect(),
        hidden: keep.iter().map(|&i| all.hidden[i].clone()).collect(),
        prompt: all.prompt,
        lines,
    }
}
