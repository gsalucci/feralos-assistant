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
    /// The cue words of the other arguments and the object words of every change of those verbs (`network`,
    /// `ssid`, `device`): with [`Vocabulary::grammar`], the words that need no list read ([`redact_message`]).
    pub verb_words: BTreeSet<String>,
    /// The grammar words: stopwords, linking words, determiners, prepositions, courtesy words, joining
    /// words, particles, and the time and condition words of the language file (`tomorrow`, `unless`).
    /// No content.
    pub grammar: BTreeSet<String>,
    /// The verbs of the changes that take a secret, in every form (`set`, `change`, `connect`): the one verb
    /// the frame before a secret word may start with ([`frame_before`]).
    pub frame_verbs: BTreeSet<String>,
    /// The object phrases of the changes that take a secret (`wifi`, `wi fi network`, `new`, `user`): the
    /// one phrase the frame before a secret word may hold ([`frame_before`]).
    pub frame_phrases: Vec<Vec<String>>,
    /// The object phrases of the changes of the connecting verbs (`wifi network`, `bluetooth device`,
    /// `printer`): the one phrase the frame after such a verb may hold before the name ([`frame_after_verb`]).
    pub verb_phrases: Vec<Vec<String>>,
    /// The object words and the cue words of the other arguments of a change whose sentence opens its
    /// secret with `with` (`wifi`, `network`, `ssid`): on a line that holds one, a value opener (`with`,
    /// `using`, `=`, `:`) opens a value whose word is hidden whatever it is, and an opener the message
    /// ends with opens the hidden prompt.
    pub secret_objects: BTreeSet<String>,
    /// What the hidden prompt calls such a value (the first cue word of the secret argument: `password`).
    pub secret_noun: String,
    /// The determiners of the language file (`the`, `my`, `this`).
    pub determiners: BTreeSet<String>,
    /// The negation words of the language file (`don't`, `not`), as typed tokens: a change they negate opens no
    /// hidden prompt.
    pub negations: BTreeSet<String>,
    /// The words a line may say before its verb ([`frame_line`]): the openings of an order and of a look, the question,
    /// courtesy, modal, auxiliary, obligation and look words of the language file.
    pub leading: BTreeSet<String>,
    /// Of them, the words that open a look (`what`, `is`, `show`): the read actions are its frame.
    pub asking: BTreeSet<String>,
    /// The joining words (`and`, `then`): a verb may follow, a second order.
    pub joining: BTreeSet<String>,
    /// The filler words (`make`, `let`): one may open a causative order (`make sshd start at boot`).
    pub filler: BTreeSet<String>,
    /// The filler words that take an object of their own (`object_filler_words` of the language file).
    pub object_filler: BTreeSet<String>,
    /// The closed function words of the language file an order or a look places anywhere besides the grammar words:
    /// the words that mean all, the quantifiers and glue of a look, the state words, the ends of an order, the filler
    /// words, the units.
    pub function: BTreeSet<String>,
    /// The frame of each action ([`frame_line`]).
    pub frames: Vec<ActionFrame>,
}

/// What the frame grammar of a line ([`frame_line`]) reads as one action's: the verbs that start its order, the
/// words of its frame (its sentences, object words, the cue words, nouns and leads of its arguments, its states, its
/// module) and the closed values of its choices.
#[derive(Debug, Clone, Default)]
pub struct ActionFrame {
    module: String,
    read: bool,
    verbs: BTreeSet<String>,
    words: BTreeSet<String>,
    choices: BTreeSet<String>,
    /// The cue words, nouns and leads of its arguments: after a value opener such a word names the argument whose value
    /// follows (`with the gateway 10.1.2.1`, `using the protocol eSCL`).
    cues: BTreeSet<String>,
    /// The system lists its arguments read: a name of one of them is a closed value of this action.
    lists: BTreeSet<String>,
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

/// The words that introduce the name of the object (`the wifi network named Cafe`).
const NAMING: &[&str] = &["named", "called"];
/// The articles, read as determiners in the frame before a secret word (`set a new password`).
const ARTICLES: &[&str] = &["a", "an"];

/// The object phrases of an action ([`Vocabulary::frame_phrases`]): its object words, and for the object of each
/// of its sentences (the first slot of an argument that is no secret and no choice) the cue words and lead of that
/// argument and the words of the sentence right before the slot; each phrase the words after its last grammar
/// word, without the cue words of a secret, the naming words and the verbs, a hyphen read both ways (`wi fi`,
/// `wifi`).
fn object_phrases(a: &crate::catalog::ActionInfo, v: &Vocabulary) -> Vec<Vec<String>> {
    use crate::catalog::{Kind, Segment};
    let drop: BTreeSet<String> = a.args.iter().filter(|x| x.secret).flat_map(|x| x.cues.iter()).flat_map(|c| words_of(c)).collect();
    let mut src: Vec<String> = a.object_words.iter().cloned().collect();
    for segs in std::iter::once(&a.segments).chain(a.alt.iter().map(|(_, s)| s)) {
        let object = segs.iter().enumerate().find_map(|(k, s)| match s {
            Segment::Slot(n) => a.arg(n).filter(|x| !x.secret && !matches!(x.kind, Kind::Choice(_))).map(|x| (k, x)),
            Segment::Text(_) => None,
        });
        let Some((k, x)) = object else { continue };
        src.extend(x.cues.iter().chain(&x.lead).cloned());
        if let Some(Segment::Text(t)) = k.checked_sub(1).and_then(|p| segs.get(p)) {
            src.push(t.clone());
        }
    }
    let mut out = Vec::new();
    for s in src {
        for form in [s.clone(), s.replace('-', "")] {
            let ws = words_of(&form);
            let start = ws.iter().rposition(|w| v.grammar.contains(w)).map_or(0, |p| p + 1);
            let tail: Vec<String> =
                ws[start..].iter().filter(|w| !drop.contains(*w) && !NAMING.contains(&w.as_str()) && !v.frame_verbs.contains(*w)).cloned().collect();
            if !tail.is_empty() {
                out.push(tail);
            }
        }
    }
    out
}

/// The longest phrase of `phrases` that `words` start with: how many words it takes (0: none).
fn phrase_at(words: &[&str], phrases: &[Vec<String>]) -> usize {
    phrases.iter().filter(|p| p.len() <= words.len() && p.iter().zip(words).all(|(a, b)| a == b)).map(Vec::len).max().unwrap_or(0)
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
        // the texts of the recipes (`recipe_*`) are output only, never typed: their words (`private`, `picture`, `finished`) would
        // turn words a person types into vocabulary and change what the redaction hides
        let screens = cat.ui.iter().filter(|(k, _)| !k.starts_with("recipe_")).map(|(_, v)| v);
        data.extend(cat.module_labels.values().chain(screens).map(String::as_str));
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
        v.negations = cat.negation_words.clone();
        // the frame grammar of a line (the thirteenth fix round)
        // no filler word: some take an object of their own, so a verb after them may be a password (`use backup for bob`)
        for set in [&cat.question_words, &cat.courtesy_words, &cat.modal_words, &cat.auxiliary_words, &cat.obligation_words, &cat.look_words] {
            v.leading.extend(set.iter().flat_map(|w| words_of(w)));
        }
        v.leading.extend(cat.order_openings.iter().chain(&cat.look_openings).flatten().flat_map(|w| words_of(w)));
        // the first word of a look opening only (`show the list of` makes `the` no word that asks)
        let firsts = cat.look_openings.iter().filter_map(|o| o.first()).filter_map(|w| words_of(w).into_iter().next());
        v.asking = cat.question_words.iter().chain(&cat.look_words).flat_map(|w| words_of(w)).chain(firsts).collect();
        v.joining = cat.joining_words.iter().flat_map(|w| words_of(w)).collect();
        v.filler = cat.filler_words.iter().flat_map(|w| words_of(w)).collect();
        v.object_filler = cat.object_filler_words.iter().flat_map(|w| words_of(w)).collect();
        // a filler word may stand before the verb (`i need to reboot`, `just reboot`); one that takes an object only with
        // `to` between (`frame_line`)
        v.leading.extend(v.filler.iter().cloned());
        // the module's own name opens an order (`apk install htop`)
        v.leading.extend(cat.actions().iter().flat_map(|a| a.module.split('_')).map(String::from));
        let function = [&cat.all_words, &cat.look_quantifiers, &cat.look_glue, &cat.state_words, &cat.order_ends, &cat.filler_words].into_iter().flatten();
        v.function = function.chain(cat.unit_families.iter().flatten()).flat_map(|w| words_of(w)).chain(v.grammar.iter().cloned()).collect();
        for a in cat.actions() {
            let mut f = ActionFrame { module: a.module.clone(), read: a.read_only, ..Default::default() };
            let verbs = a.verb_family.iter().chain(&a.verb_forms).chain(a.verb_phrases.iter().map(|(v, _)| v));
            f.verbs = verbs.flat_map(|w| words_of(w)).collect();
            let mut words: Vec<&str> = a.object_words.iter().chain(a.verb_phrases.iter().map(|(_, p)| p)).map(String::as_str).collect();
            for seg in a.segments.iter().chain(a.alt.iter().flat_map(|(_, s)| s)) {
                if let crate::catalog::Segment::Text(t) = seg {
                    words.push(t);
                }
            }
            words.extend(a.states.iter().flat_map(|(k, m)| std::iter::once(k).chain(m.keys()).chain(m.values())).map(String::as_str));
            words.extend(a.module.split('_').chain(cat.module_labels.get(&a.module).map(String::as_str)));
            // the module is a closed value too, the manager the person picks (`install fd with nix`)
            f.choices.extend(a.module.split('_').map(String::from));
            for x in &a.args {
                if let Some(k) = crate::order::list_key(x, a) {
                    f.lists.extend(cat.list_sources.get(&k).and_then(|s| s.trusted.clone()));
                    f.lists.insert(k);
                }
                words.extend(x.cues.iter().chain(&x.noun).chain(&x.lead).chain(&x.unset).map(String::as_str));
                f.cues.extend(x.cues.iter().chain(&x.noun).chain(&x.lead).flat_map(|w| words_of(w)));
                // the words that say a position in a file (`the end of the log`) are the closed values of a cursor
                if matches!(x.kind, crate::catalog::Kind::Cursor) {
                    f.choices.extend(crate::ground::END_WORDS.iter().chain(crate::ground::FROM_WORDS).map(|w| w.to_string()));
                }
                if let crate::catalog::Kind::Choice(cs) = &x.kind {
                    for c in cs {
                        let said = std::iter::once(&c.label).chain(&c.cues).chain(&c.verbs).chain(c.phrases.iter().flatten());
                        f.choices.extend(said.flat_map(|w| choice_words(w)));
                    }
                }
            }
            f.words = words.into_iter().flat_map(words_of).collect();
            v.frames.push(f);
        }
        // the frame of the changes that take a secret (the twelfth fix round): their verbs and object phrases
        // before a secret word, the object phrases of the changes of the connecting verbs after such a verb
        let secret: Vec<_> = cat.actions().iter().filter(|a| a.args.iter().any(|x| x.secret)).collect();
        for a in &secret {
            v.frame_verbs.extend(a.verb_family.iter().chain(&a.verb_forms).flat_map(|w| words_of(w)));
        }
        let phrases = |acts: &[&crate::catalog::ActionInfo], v: &Vocabulary| {
            let mut out: Vec<Vec<String>> = acts.iter().flat_map(|a| object_phrases(a, v)).collect();
            out.sort();
            out.dedup();
            out
        };
        v.frame_phrases = phrases(&secret, &v);
        let connecting: Vec<_> = cat.actions().iter().filter(|a| a.verb_family.iter().any(|w| family.contains(w))).collect();
        v.verb_phrases = phrases(&connecting, &v);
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

    /// A grammar word or a word of a secret action itself: no list can change whether a line of a secret action keeps
    /// it ([`redact_message`] reads no list for a request of such words only).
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
        v.determiners = ["the", "my", "this", "a", "an"].map(String::from).into();
        v.frame_of_words();
        v
    }

    /// No change takes a secret in an explicit vocabulary: each of its words is a verb and an object phrase of
    /// the frame before a secret word.
    fn frame_of_words(&mut self) {
        self.frame_verbs = self.words.clone();
        self.frame_phrases = self.words.iter().map(|w| vec![w.clone()]).collect();
        self.frames = vec![ActionFrame { module: String::new(), read: true, verbs: self.words.clone(), words: self.words.clone(), choices: BTreeSet::new(), cues: BTreeSet::new(), lists: [ANY_LIST.to_string()].into() }];
    }

    pub fn with_words(mut self, extra: &[&str]) -> Vocabulary {
        let explicit = self.secret_verbs.is_empty() && self.frame_verbs == self.words;
        for w in extra {
            self.words.extend(words_of(w));
        }
        if explicit {
            self.frame_of_words();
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
    /// For each marker of [`Hidden::line`]: it covers one raw token that the frame of the line hid as an object word
    /// ([`frame_line`]: after a verb or a question opening, no value after an opener, none behind a dash flag), on a
    /// message with no secret word and no connecting verb. Only such a word may stand for a plain value
    /// (`crate::dialogue`, `fill_hidden`); every other hidden word is asked again.
    pub slots: Vec<bool>,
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
    let mut marks = marks_of(lines, &|t| cue_tok(t, vocab));
    for (m, l) in marks.iter_mut().zip(lines) {
        for j in 0..l.r.len() {
            if product_code(&l.r, j) {
                m[j] = false;
            }
        }
    }
    marks
}

/// `code` as part of a product name (`Visual Studio Code`, `VS Code`, `vscode`): the word right after `studio` or `vs`,
/// as written in plain letters, with no value after it (no opener, `=`, `:` or digit). A value after it (`studio code is
/// 1234`, `vs code=1234`) keeps it a cue word.
fn product_code(toks: &[Tok], j: usize) -> bool {
    let t = &toks[j];
    let named = if t.text == "code" {
        j > 0 && !toks[j - 1].sym && matches!(toks[j - 1].text.as_str(), "studio" | "vs")
    } else {
        t.text == "vscode"
    };
    named
        && !t.sym
        && !t.bidi
        && toks.get(j + 1).is_none_or(|n| {
            !n.sym
                && !SECRET_OPENERS.contains(&n.text.as_str())
                && !VALUE_OPENERS.contains(&n.text.as_str())
                && !n.text.chars().any(|c| c.is_ascii_digit())
        })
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

/// A word with its look-alike letters folded and its marks removed, lowercased.
fn fold_word(s: &str) -> String {
    skeleton(&s.chars().map(look_alike).collect::<String>()).filter(|c| !invisible_mark(*c)).collect::<String>().to_lowercase()
}

/// The two-word forms of the secret word `login` that state its value (`bob signs in with office`, the twelfth fix
/// round): a form of `sign` or `log`, then `in` or `on`, then a value opener (`with`, `using`), read folded; the two
/// words are marked as secret words. Without the opener it is a question about who signs in (`who can log in on this
/// computer`), no secret.
fn login_marks(lines: &[Line], marks: &mut [Vec<bool>]) {
    const VERBS: &[&str] = &["sign", "signs", "signed", "signing", "log", "logs", "logged", "logging"];
    for (i, l) in lines.iter().enumerate() {
        let w: Vec<String> = l.r.iter().map(|t| if t.sym { String::new() } else { fold_word(&t.text) }).collect();
        for j in 0..w.len().saturating_sub(2) {
            if VERBS.contains(&w[j].as_str()) && matches!(w[j + 1].as_str(), "in" | "on") && VALUE_OPENERS.contains(&w[j + 2].as_str()) {
                marks[i][j] = true;
                marks[i][j + 1] = true;
            }
        }
    }
}

/// Is this word a verb of a secret action ([`Vocabulary::secret_action`]), read as a cue word is: as
/// written and folded (look-alike letters, marks), whole and in each of its parts at a case boundary
/// (`connectTo`, `joinCafeGuest`), and backwards on a line with a direction override. [`marks_of`]
/// reads it with its invisible characters removed and its signs and digits read as letters too.
fn action_tok(t: &Tok, vocab: &Vocabulary) -> bool {
    if t.sym {
        return false;
    }
    let fold = fold_word;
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

/// The frame before a secret word on its line (the twelfth fix round), read backwards from it: `[a verb of a
/// change that takes a secret, or an opener] [determiner] [a trusted name] [one object phrase]` (`change my wifi
/// password`, `is my wifi password`, `reset bob password`). How many words at the end of `before` it reads; every
/// word before them is hidden, also a word of the vocabulary (`use could for the wifi password`). `named` says
/// whether the word at an index lies in a name of a trusted list said in full.
fn frame_before(before: &[&Tok], named: &dyn Fn(usize) -> bool, vocab: &Vocabulary) -> usize {
    let words: Vec<&str> = before.iter().map(|t| if t.sym { "" } else { t.text.as_str() }).collect();
    let n = words.len();
    let ends = |p: &Vec<String>| p.len() <= n && p.iter().zip(&words[n - p.len()..]).all(|(a, b)| a == b);
    let mut e = n - vocab.frame_phrases.iter().filter(|p| ends(p)).map(Vec::len).max().unwrap_or(0);
    while e > 0 && !before[e - 1].sym && named(e - 1) {
        e -= 1;
    }
    if e > 0 && (vocab.determiners.contains(words[e - 1]) || ARTICLES.contains(&words[e - 1])) {
        e -= 1;
    }
    if e > 0 && (vocab.frame_verbs.contains(words[e - 1]) || (words[e - 1] != "to" && SECRET_OPENERS.contains(&words[e - 1]))) {
        e -= 1;
    }
    n - e
}

/// The frame after a connecting verb (the twelfth fix round): `[to] [determiner] [one object phrase of the changes of
/// the verb] [named or called]`, in this order, each at most once (`connect to the wifi network named`, `connect the
/// bluetooth device`). How many words of `after` it reads; the next word is the name whatever it is, and the one after
/// it the password's place (`connect to the wifi network speaker office` hides both).
fn frame_after_verb(after: &[&Tok], vocab: &Vocabulary) -> usize {
    let words: Vec<&str> = after.iter().take_while(|t| !t.sym).map(|t| t.text.as_str()).collect();
    let (mut k, mut step) = (0, 0);
    while k < words.len() {
        let m = if step < 3 { phrase_at(&words[k..], &vocab.verb_phrases) } else { 0 };
        if step < 1 && words[k] == "to" {
            (k, step) = (k + 1, 1);
        } else if step < 2 && vocab.determiners.contains(words[k]) {
            (k, step) = (k + 1, 2);
        } else if m > 0 {
            (k, step) = (k + m, 3);
        } else if step < 4 && NAMING.contains(&words[k]) {
            (k, step) = (k + 1, 4);
        } else {
            break;
        }
    }
    k
}

/// The frame of a line of a message with no secret word and no verb of a secret action (the thirteenth fix round): a
/// password may stand there with no word that says so (`bob = kernel`, `reset bob to kernel`, `bob gets kernel`), and
/// a password may be any word of the vocabulary, so only what the grammar reads as the frame of an action or as a
/// closed value is kept, per word of the line (`true`: kept):
///
/// `[LEADING]* [VERB] OBJECT*`, where LEADING is a word of [`Vocabulary::leading`] (`please`, `can you`, `what is`,
/// `show`), VERB a verb of an action, whose actions are then the frame (a look opening makes the read actions the
/// frame), and each OBJECT word is kept when it is a function word ([`Vocabulary::function`]), a word of the frame of those actions or a closed
/// value: a name said in full of a trusted list an argument of those actions reads, a value of a choice of theirs or
/// the name of their module (`nix`, `apk`)
/// (with no frame no name is kept: `bob = home` hides the connection `Home` too). After a value opener (`=`,
/// `:`, `is`, `to`, `as`, `with`, `using`, a dash flag such as `-p`), its determiners and a cue word of an argument of
/// those actions with a word after it, the one word is a value (after a dash flag, nothing but a hidden value):
/// kept only when it is a closed value, and when it is not, it and every word after it on the line but the function
/// words are hidden (on a line that asks, a form of `be` is the question's own and opens no value). With no
/// verb and no look opening no word of an action is read, unless the line is the name of a read (`flatpak remotes`):
/// only the function words are kept. A
/// joining word lets a verb start a second order.
fn frame_line(l: &Line, named: &dyn Fn(usize) -> BTreeSet<String>, vocab: &Vocabulary) -> (Vec<bool>, Vec<bool>) {
    let t = &l.r;
    let n = t.len();
    let word = |j: usize| if t[j].sym { "" } else { t[j].text.as_str() };
    // a dash flag: the first word of a raw token that starts with `-` (`-p`, `--password`)
    let flag = |j: usize| {
        let raw = l.raw_tokens(&t[j]);
        raw.first().is_some_and(|&k| l.raw[k].starts_with('-') && (j == 0 || l.raw_tokens(&t[j - 1]).first() != Some(&k)))
    };
    // `=` opens a value wherever it stands, `:` only at the end of a token (`pw:`), never inside one (an address
    // `http://…`, a time `10:01`)
    let sign_opens = |j: usize| {
        t[j].sym && (t[j].text == "=" || t.get(j + 1).is_none_or(|x| l.raw_tokens(x).first() != l.raw_tokens(&t[j]).first()))
    };
    let mut keep = vec![false; n];
    // the words hidden as an object word of an opened frame (the second value returned)
    let mut object = vec![false; n];
    let mut k = 0;
    // the leading words, and those of them that are verbs of an action (`show`, `give`, `make`)
    // `taker`: the last leading word takes an object of its own, so the next word is that object, no verb (`use backup
    // for bob`), unless `to` comes between (`i need to reboot`)
    let (mut asks, mut said, mut taker) = (false, Vec::new(), false);
    while k < n && !t[k].sym && !flag(k) && vocab.leading.contains(word(k)) {
        keep[k] = true;
        asks |= vocab.asking.contains(word(k));
        taker = vocab.object_filler.contains(word(k)) || (taker && word(k) != "to");
        said.push(word(k));
        k += 1;
    }
    let frame = |verbs: &[&str]| -> Vec<&ActionFrame> {
        vocab.frames.iter().filter(|f| verbs.iter().any(|v| f.verbs.contains(*v)) || (asks && f.read)).collect()
    };
    let mut on = frame(&said);
    // a line with no verb and no look opening that is the name of a read, every word of it a function word or a word of
    // the frame of a read of one module and no word a value opener (`flatpak remotes`): that read is its frame
    let rest_words: Vec<&str> = (k..n).map(word).collect();
    let plain = (k..n).all(|j| !t[j].sym && !flag(j) && !SECRET_OPENERS.contains(&word(j)) && !VALUE_OPENERS.contains(&word(j)));
    if on.is_empty() && k < n && plain && !vocab.frames.iter().any(|f| f.verbs.contains(word(k))) {
        let reads = |m: &str| -> Vec<&ActionFrame> { vocab.frames.iter().filter(|f| f.read && f.module == m).collect() };
        let named_read = vocab.frames.iter().filter(|f| f.read).map(|f| f.module.as_str()).find(|m| {
            rest_words.iter().all(|w| vocab.function.contains(*w) || reads(m).iter().any(|f| f.words.contains(*w)))
        });
        if let Some(m) = named_read {
            on = reads(m);
        }
    }
    let (mut verb_next, mut value, mut rest) = (!taker, false, false);
    // the value opened by a dash flag: the frame says its closed values in words, never after a flag (`-p admin`)
    let mut flagged = false;
    // a causative order, a filler word that takes an object, a name and the verb (`make sshd start at boot`): only when
    // every word between them is a listed name an argument of the verb's actions reads
    if taker && k < n {
        let e = (k..n).find(|&j| t[j].sym || named(j).is_empty()).unwrap_or(n);
        if e > k && e < n && !t[e].sym && vocab.frames.iter().any(|f| f.verbs.contains(word(e))) {
            let verb = frame(&[word(e)]);
            if (k..e).all(|j| verb.iter().any(|f| !f.lists.is_disjoint(&named(j)) || f.lists.contains(ANY_LIST))) {
                (k..=e).for_each(|j| keep[j] = true);
                on.extend(verb);
                (k, verb_next) = (e + 1, false);
            }
        }
    }
    for j in k..n {
        let w = word(j);
        let lists = named(j);
        let closed = !t[j].sym && on.iter().any(|f| f.choices.contains(w) || !f.lists.is_disjoint(&lists) || (f.lists.contains(ANY_LIST) && !lists.is_empty()));
        // after a value that is no closed value only the function words are kept: the rest may be the password's, a closed
        // value of the frame too (`set the hostname to Zq9first backup`)
        if rest {
            keep[j] = t[j].sym || vocab.function.contains(w);
            continue;
        }
        if verb_next && !t[j].sym && !flag(j) && vocab.frames.iter().any(|f| f.verbs.contains(w)) {
            // a second order adds its frame (`delete the user bob but keep their files`)
            on.extend(frame(&[w]));
            (keep[j], verb_next) = (true, false);
            continue;
        }
        verb_next = false;
        if value {
            // its determiners and the cue word of the argument whose value follows (`with the gateway …`): a cue word with
            // nothing after it, or after a dash flag, is the value itself (`add the user bob -p office`)
            let cue = !flagged && j + 1 < n && on.iter().any(|f| f.cues.contains(w));
            if !t[j].sym && (vocab.determiners.contains(w) || cue) {
                keep[j] = true;
                continue;
            }
            // only a closed value: a verb gives its frame by its word alone, so a password may follow the verb of an
            // action that takes none (`the new one for bob is kernel`)
            value = false;
            let kept = closed && !flagged;
            (keep[j], rest) = (kept, !kept);
            continue;
        }
        // a copula on a line that asks is the question's own (`which services are running`), no value opener
        let copula = asks && COPULAS.contains(&w);
        if sign_opens(j) || flag(j) || (SECRET_OPENERS.contains(&w) && !copula) || VALUE_OPENERS.contains(&w) {
            (keep[j], value, flagged) = (!flag(j), true, flag(j));
            continue;
        }
        verb_next = vocab.joining.contains(w);
        keep[j] = closed || vocab.function.contains(w) || on.iter().any(|f| f.words.contains(w) || f.verbs.contains(w));
        object[j] = !keep[j] && !t[j].sym && !on.is_empty();
    }
    (keep, object)
}

/// The value openers that are forms of `be`: on a line that asks they are the question's own.
const COPULAS: &[&str] = &["is", "are", "was", "were", "be"];

/// The list key of a name given without its list (`redact`), and the one list of an explicit vocabulary's frame: the
/// name is a closed value of any action.
const ANY_LIST: &str = "*";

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
/// `wifi`, [`Vocabulary::secret_action`]) starts the grammar of a line of a secret action: its frame
/// ([`frame_after_verb`]), then the name of the network or device, hidden unless it is a name of a trusted
/// list said in full, then one word in the password's place, hidden whatever it is, then nothing (the
/// twelfth fix round); `with` or `using` opens the value anywhere on it. Every other word is hidden.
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
    /// A value opener on the line of a secret action (`join CafeGuest using`, `… with it`): a secret value is asked.
    opened: bool,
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
    /// A word of the frame after a connecting verb ([`frame_after_verb`]).
    frame: bool,
    /// A secret word on its own, or a word in a token that holds one (`wifi` in `wifi_password`): a word marked only by
    /// being read joined with a word of another line (`data` before `password`) or in a login phrase is no such word.
    own: bool,
}

impl Post {
    fn new(at: After) -> Post {
        Post { at, name: None, secret: false, opened: false, object: String::new(), owner: None }
    }

    /// A secret word: a new object starts (right after another secret word it is the same one: `wifi
    /// password`, `p@ssw0rd` read in two parts).
    fn restart(&mut self, w: &Word<'_>, vocab: &Vocabulary) {
        self.secret = true;
        self.owner = None;
        // a word of a login phrase (`signs in`) is no cue word: the prompt names a secret
        self.object = if cue_tok(w.x, vocab) && (vocab.words.contains(&w.x.text) || vocab.cues.contains(&w.x.text)) {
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
        // a word marked a secret word only by being read joined with a word of another line (`data` before `\npassword`)
        // or as part of a login phrase is kept nowhere: it may be the value (the twelfth fix round)
        let cue_kept = in_vocab && w.cue && w.own;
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
                cue_kept
            }
            _ if w.cue => {
                let was = self.at;
                self.restart(w, vocab);
                self.at = Cue;
                // a secret word of the vocabulary is no secret itself, except after a value or a
                // word that fits nowhere, where it may be part of the value
                cue_kept && !matches!(was, Value(_) | Broken)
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
                (self.at, self.opened) = (With, true);
                true
            }
            Verb | Name | Rest if sym => {
                (self.at, self.opened) = (Sign, true);
                true
            }
            // the frame after the verb ([`frame_after_verb`]), then the name of the network or device: kept only
            // as a name of a trusted list said in full
            Verb if w.frame => true,
            Verb if w.listed.is_some() => name(self, w.listed.clone().unwrap_or_default(), true, Name),
            Verb => name(self, w.raw.clone(), false, Name),
            // the password's place, right after the name: hidden whatever it is (`connect to CafeGuest
            // office`, a word of the action's own; A4 of the tenth critic round)
            Name => {
                self.at = Rest;
                false
            }
            // after it nothing but an opener: any word there may be the password, a grammar word or a trusted
            // name too (`join Cafe Guest tomorrow`, the twelfth fix round)
            Rest => false,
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
}

/// A token of a negated clause: letters and digits, an apostrophe, and `. - _ @` only inside a word (`john.doe`,
/// `www-data`); the last token of the message may end with one `.` or `!`. Any other sign ends the clause.
fn clause_token(token: &str, last: bool) -> bool {
    let t = if last { token.strip_suffix(['.', '!']).unwrap_or(token) } else { token };
    let inner = |c: char| ".-_@".contains(c);
    !t.is_empty()
        && !t.starts_with(inner)
        && !t.ends_with(inner)
        && t.chars().all(|c| c.is_alphanumeric() || c == '\'' || c == '\u{2019}' || inner(c))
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
    /// The word as typed, signs that end a sentence or quote it taken off.
    pub fn new(w: &str) -> RawWord {
        RawWord(w.trim_matches(|c: char| ".,;!?\"'".contains(c)).to_string())
    }

    /// Is `name` this word, letter for letter: a name of a network or a device is case sensitive (`cafeguest` is no
    /// `CafeGuest`).
    pub fn is(&self, name: &str) -> bool {
        !self.0.is_empty() && self.0 == name
    }

    /// The one place a hidden word becomes a value: the text of a plain argument, which the call carries and the
    /// confirmation shows (`crate::dialogue`, `fill_hidden`). `None` for a word with nothing in it.
    pub fn value(&self) -> Option<serde_json::Value> {
        (!self.0.is_empty()).then(|| serde_json::Value::String(self.0.clone()))
    }
}

/// What a hidden prompt asks for: the secret word the message named (when it is a word of the
/// vocabulary, else `secret`) and the listed user named after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub object: String,
    pub owner: Option<String>,
}

/// The signs a kept token may hold besides letters and digits and still reach the model, the logs and the screen as
/// typed, on a line of a message with a secret word or a connecting verb: those the frame reads (`is:`); a token with
/// any other sign reaches them as its kept words (`password!` as `password`). A token of signs alone is a marker on
/// every line (since the thirteenth fix round).
const SAFE: &str = "=:";
/// The same on a line kept to its own frame ([`frame_line`]): a kept token keeps these signs too (`/dev/sdd1`, `Wi-Fi`,
/// `done.`), since only a word the frame reads is kept at all.
const FRAME_SIGNS: &str = "/.-_,;:?!'\"()=";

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
/// that leads to it is hidden (`office is my wifi password`); from it on, the closed grammar of [`After`] only.
/// Since the twelfth fix round a line kept to the frame (every line of a message with a secret word, the line of a
/// connecting verb and each line next to it) keeps only the frame: before a secret word on its line the frame read
/// backwards from it ([`frame_before`]: `[hidden] the wifi password` for `use could for the wifi password`), nothing on a
/// line before the start, no word marked a secret word only by a reading joined across lines, no sign but `=` and
/// `:`, and a token of signs alone is a marker. On a line of a secret object
/// ([`Vocabulary::secret_objects`]), the word after a value opener is hidden whatever it is. A secret
/// word inside a trusted name said in full (a user `keycloak`, a package `pinentry`) is no secret word,
/// unless the whole name is one (`pass`, `passwd`).
///
/// Since the thirteenth fix round a message with neither a secret word nor a verb of a secret action keeps, line by line,
/// only the frame of [`frame_line`]: a password may stand there with no word that says so (`bob = kernel`).
///
/// The hidden prompt opens for every secret word, whatever stands after it (since the thirteenth fix round: a value the
/// request gives is never used, and a stand-in such as `to this` must not leave the next line in the clear), for a value
/// opener on the line of a secret action (`join CafeGuest using it`) and for a value opener the message ends with (`with`,
/// `using`, `=`, `:`, `is`, `will be`, a determiner after it) on a message of a secret action or a secret object; never
/// for a change a negation word negates (`don't change the password of bob`).
pub fn redact(lines: &[String], vocab: &Vocabulary, trusted: &[String], users: &[String]) -> Redaction {
    let keyed: Vec<(String, String)> = trusted.iter().map(|n| (n.clone(), ANY_LIST.to_string())).collect();
    redact_keyed(lines, vocab, &keyed, users)
}

/// [`redact`] with the list of each trusted name (`(name, list key)`): a name is a closed value only of an action
/// that reads its list ([`frame_line`]).
fn redact_keyed(lines: &[String], vocab: &Vocabulary, keyed: &[(String, String)], users: &[String]) -> Redaction {
    let trusted: Vec<String> = keyed.iter().map(|(n, _)| n.clone()).collect();
    let read = read_lines(lines);
    let mut marks = cue_marks(&read, vocab);
    login_marks(&read, &mut marks);
    let mut acts = marks_of(&read, &|t| action_tok(t, vocab));
    let names: Vec<Vec<String>> = trusted.iter().map(|n| n.split_whitespace().map(str::to_lowercase).collect()).collect();
    // per line and raw token: the longest trusted name said from it, and whether a name that is no
    // secret word whole covers it
    let mut listed: Vec<Vec<Option<BTreeSet<usize>>>> = Vec::new();
    let mut covered: Vec<Vec<bool>> = Vec::new();
    // per line and raw token: the lists of the trusted names said over it
    let mut keys_at: Vec<Vec<BTreeSet<String>>> = Vec::new();
    for (i, l) in read.iter().enumerate() {
        // the raw tokens as a name is compared to them: a sign that ends a sentence taken off
        let bare: Vec<String> = l.raw.iter().map(|r| r.trim_end_matches(|c: char| ".,;!?".contains(c)).to_string()).collect();
        let mut at: Vec<Option<BTreeSet<usize>>> = vec![None; bare.len()];
        let mut plain_name = vec![false; bare.len()];
        let mut cover = vec![false; bare.len()];
        let mut keys = vec![BTreeSet::new(); bare.len()];
        for ((n, whole), (_, key)) in names.iter().zip(&trusted).zip(keyed) {
            for k in 0..bare.len() {
                if n.is_empty() || bare.get(k..k + n.len()) != Some(n.as_slice()) {
                    continue;
                }
                let span: BTreeSet<usize> = (k..k + n.len()).collect();
                span.iter().for_each(|&s| cover[s] = true);
                span.iter().for_each(|&s| {
                    keys[s].insert(key.clone());
                });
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
        keys_at.push(keys);
    }
    // where the grammar starts: the first secret word, or the first word of a secret action
    let order: Vec<(usize, usize)> = (0..read.len()).flat_map(|i| (0..read[i].r.len()).map(move |j| (i, j))).collect();
    let started = order.iter().find(|&&(i, j)| marks[i][j] || acts[i][j]).copied();
    let first = started.unwrap_or((usize::MAX, usize::MAX));
    // the lines kept to the frame of the change that takes a secret (the twelfth fix round): every line of a
    // message with a secret word, a line of a connecting verb and each line next to it (an empty line between
    // counts for nothing); there no word is kept that the frame does not read, vocabulary word or sign alike
    let own: Vec<Vec<bool>> = read
        .iter()
        .map(|l| {
            let raws: Vec<BTreeSet<usize>> = l.r.iter().map(|t| l.raw_tokens(t)).collect();
            let hit: Vec<bool> = l.r.iter().enumerate().map(|(k, t)| cue_tok(t, vocab) && !product_code(&l.r, k)).collect();
            (0..l.r.len()).map(|j| (0..l.r.len()).any(|k| hit[k] && (k == j || !raws[k].is_disjoint(&raws[j])))).collect()
        })
        .collect();
    // since the thirteenth fix round every line is kept to a frame: every line of a message with a connecting verb, not
    // only the lines next to it (`office\nfoo\nconnect to CafeGuest`), and every line of a message with neither a
    // secret word nor a connecting verb to its own frame ([`frame_line`])
    let users: BTreeSet<String> = users.iter().map(|n| n.to_lowercase()).collect();
    let named = |i: usize, raw: &BTreeSet<usize>| !raw.is_empty() && raw.iter().all(|&k| covered[i][k]);
    let frames: Vec<Option<(Vec<bool>, Vec<bool>)>> = read
        .iter()
        .enumerate()
        .map(|(i, l)| {
            // the lists of the names said over every raw token of the word
            let lists = |j: usize| {
                let raw = l.raw_tokens(&l.r[j]);
                if !named(i, &raw) {
                    return BTreeSet::new();
                }
                raw.iter().map(|&k| keys_at[i][k].clone()).reduce(|a, b| a.intersection(&b).cloned().collect()).unwrap_or_default()
            };
            started.is_none().then(|| frame_line(l, &lists, vocab))
        })
        .collect();
    // before the start, on its line, the frame read backwards from a secret word; nothing before a verb
    let frame_from = started.map_or(0, |(i, j)| {
        if !marks[i][j] {
            return j;
        }
        let before: Vec<&Tok> = read[i].r[..j].iter().collect();
        j - frame_before(&before, &|k| named(i, &read[i].raw_tokens(before[k])), vocab)
    });
    // after a connecting verb, the frame up to the name
    let after: Vec<(usize, usize)> = order.iter().filter(|&&p| started.is_some_and(|s| !marks[s.0][s.1]) && p > first).copied().collect();
    let toks: Vec<&Tok> = after.iter().map(|&(i, j)| &read[i].r[j]).collect();
    let framed: BTreeSet<(usize, usize)> = after[..frame_after_verb(&toks, vocab)].iter().copied().collect();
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
    let in_vocab = |w: &str| vocab.words.contains(w) || vocab.plain.contains(w);
    let object_line: Vec<bool> = read.iter().map(|l| l.r.iter().any(|x| vocab.secret_objects.contains(&x.text))).collect();
    let mut post = Post::new(After::Cue);
    // a negation cancels the hidden prompt only for one closed clause (the thirteenth critic round): every word after
    // the start, on its line, is the grammar of a secret object with no value (`of bob`, `to`), never a second object,
    // a word that fits nowhere or a value; the frame of a connecting verb is no such grammar, so it is never negated
    let mut clause = true;
    let mut prev = After::Cue;
    let mut out = Vec::new();
    let mut hidden = Vec::new();
    let mut rewritten = false;
    for (i, l) in read.iter().enumerate() {
        let t = &l.r;
        let content = t.iter().any(|x| !x.sym && ((vocab.words.contains(&x.text) && !vocab.plain.contains(&x.text)) || named(i, &l.raw_tokens(x))));
        // per raw token: the words of it that are kept, and whether one of it is hidden
        let mut kept_in: Vec<Vec<usize>> = vec![Vec::new(); l.raw.len()];
        let mut hidden_in: Vec<bool> = vec![false; l.raw.len()];
        // per raw token: a word of the reading lies in it (a token of signs alone has none)
        let mut worded: Vec<bool> = vec![false; l.raw.len()];
        // per raw token: every word of it was hidden as an object word of the frame (`Hidden::slots`)
        let mut object_only: Vec<bool> = vec![true; l.raw.len()];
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
                let listed = listed[i].get(from).cloned().flatten();
                let w = Word { x, cue: marks[i][j], line: i, raw: raw.clone(), listed, whole, frame: framed.contains(&(i, j)), own: own[i][j] };
                let kept = post.keeps(&w, &users, vocab);
                // the same object said in two words (`wifi password`) is one object
                let object = matches!(post.at, After::Of | After::The | After::User | After::Owner | After::Will | After::Opener);
                clause &= i == first.0 && (object || (post.at == After::Cue && prev == After::Cue));
                prev = post.at;
                kept
            } else if (i, j) == first {
                if marks[i][j] {
                    let w = Word { x, cue: true, line: i, raw: raw.clone(), listed: None, whole: String::new(), frame: false, own: own[i][j] };
                    post.restart(&w, vocab);
                    content && in_vocab(&x.text) && own[i][j]
                } else {
                    // the verb itself is kept, as a word of the vocabulary or one of its forms; a prefix the
                    // vocabulary does not know (`Xk9connect`) or a misspelling (`conect`) hides it, and a
                    // hidden verb may hold the name (`joinCafeGuest`): the next word is the password's place
                    // a word marked only by a reading joined across lines (`office` of `office\nfoo\nconnect`) is no verb
                    let kept = action_tok(x, vocab) && (in_vocab(&x.text) || vocab.secret_verbs.contains(&x.text));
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
                // on a line kept to the frame, before the start: the frame read backwards from the secret word
                // on its line, nothing on a line before it
                let own = match &frames[i] {
                    Some(f) => f.0[j],
                    None => i == first.0 && j >= frame_from,
                };
                !value && own && cut.is_none_or(|c| (i, j) >= c) && content && (x.sym || in_vocab(&x.text) || named(i, &raw))
            };
            for &k in &raw {
                worded[k] = true;
                if kept {
                    kept_in[k].push(j);
                } else {
                    hidden_in[k] = true;
                }
                if kept || !frames[i].as_ref().is_some_and(|f| f.1[j]) {
                    object_only[k] = false;
                }
            }
        }
        // the line, token by token: a token one of whose words is hidden is a marker (one for a run of
        // them); any other is kept as typed when it holds only the signs of [`SAFE`] besides its words, else as its
        // kept words
        let aligned = l.typed.len() == l.raw.len();
        let (mut parts, mut masked, mut covers, mut digits, mut slots): (Vec<String>, Vec<String>, Vec<usize>, Vec<bool>, Vec<bool>) = Default::default();
        let mut as_typed = aligned;
        for k in 0..l.raw.len() {
            // a token of signs alone may be the password (`!`): no frame reads it
            if hidden_in[k] || !worded[k] {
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
                    *slots.last_mut().expect("a marker") = false;
                } else {
                    masked.push(HIDDEN.into());
                    covers.push(1);
                    digits.push(!o.is_empty() && o.chars().all(|c| c.is_ascii_digit()));
                    slots.push(worded[k] && object_only[k]);
                }
                continue;
            }
            let words: Vec<&str> = kept_in[k].iter().map(|&j| t[j].text.as_str()).collect();
            let signs = if frames[i].is_some() { FRAME_SIGNS } else { SAFE };
            let safe = aligned && l.typed[k] == l.raw[k] && l.raw[k].chars().all(|c| c.is_alphanumeric() || signs.contains(c)) && !words.is_empty();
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
            slots,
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
    // a negated change (`don't change the password of bob`, `never set the password of bob to`) asks for no secret: the
    // word right before the frame of its secret word is a negation word, and the negation's scope is the rest of the
    // message, one closed clause (the thirteenth critic round): no second object, value or word that fits nowhere
    // (`clause`), no other line, no sign but inside a word (a comma, full stop, semicolon, dash or colon ends the scope;
    // a joining word fits nowhere), and no secret word at its end (`never change my wifi password` asks). A
    // connecting verb is never negated (`clause`): `cannot connect to Cafe using` asks.
    let negated = clause
        && post.at != After::Cue
        && started.is_some_and(|(i, _)| {
            let neg = if frame_from > 0 { read[i].raw_tokens(&read[i].r[frame_from - 1]) } else { BTreeSet::new() };
            let last = read[i].raw.len().saturating_sub(1);
            neg.iter().any(|&k| vocab.negations.contains(&read[i].raw[k].replace('\u{2019}', "'")))
                && neg.first().is_some_and(|&from| (from..=last).all(|k| clause_token(&read[i].raw[k], k == last)))
        });
    // a secret word or a value opener on the line of a secret action asks for the secret at the hidden prompt, whatever
    // follows (`to this`, `as follows`, `$PW`, a value typed): a value typed in the request is never used, so
    // the hidden prompt costs no extra value, and no line typed next is ever read in the clear (the thirteenth fix round)
    // a message that ends right after a value opener (`is`, `as`, `to`, `=`, `:`, ...) opens the prompt even under a negation (the
    // fourteenth critic round): a negated clause that ends there may still be followed by the value on the next line, and a
    // secret on a screen is worse than an extra question
    let ends_at_opener = ends_open || all.get(e.wrapping_sub(1)).is_some_and(|t| t.text == "to" || t.text == "as" || SECRET_OPENERS.contains(&t.text.as_str()));
    let prompt = if negated && !(ends_at_opener && started.is_some()) {
        None
    } else if post.secret {
        Some(Prompt { object: post.object.clone(), owner: post.owner.clone() })
    } else if post.opened || (ends_open && secret_action) {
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
    let mut all_known = read.iter().all(|l| l.r.iter().all(known));
    // a message with neither a secret word nor a connecting verb keeps a word of the vocabulary only by its frame, where a
    // listed name may decide it (`restart the bluetooth service`, the thirteenth fix round): its lists are read unless
    // its frames keep every word without them (`list the disks and partitions`)
    if all_known && !has_action && !cue_marks(&read, vocab).iter().flatten().any(|&m| m) {
        all_known = redact_keyed(&raw_lines, vocab, &[], &[]).hidden.iter().all(Option::is_none);
    }
    // a user name after `of` or `for` is the one word after a secret object that is kept: the users
    // are read for it even when every word is in the vocabulary (`the password of root`)
    let owner = read.iter().any(|l| l.r.iter().any(|x| x.text == "of" || x.text == "for"));
    let (mut users, mut trusted) = (Vec::new(), Vec::<(String, String)>::new());
    // a list that still needs a login is not read for the redaction: the password is asked later, when an action needs
    // ursine, and a word that would have been kept as a listed name is hidden for now (the conservative side)
    let keys = if lists.ready() { cat.list_keys() } else { Default::default() };
    for key in keys.into_iter().filter(|k| !all_known || (owner && k == USERS)) {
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
                    trusted.push((e.name, key.clone()));
                }
            }
        }
    }
    let all = redact_keyed(&raw_lines, vocab, &trusted, &users);
    // a line the redaction left as typed reaches everything as the dialogue has it (step (c) applied)
    Message {
        redacted: keep.iter().map(|&i| if all.hidden[i].is_none() { clean[i].clone() } else { all.lines[i].clone() }).collect(),
        hidden: keep.iter().map(|&i| all.hidden[i].clone()).collect(),
        prompt: all.prompt,
        lines,
    }
}
