//! `evalrun trainset --out <dir> [--seed <n>] [--share <percent>]`: the training set of the small model, generated.
//!
//! Every example is one request as the product would send it: the wording goes through the
//! product's own redaction and router, and the system text is step two's prompt of the module the
//! router picked. The answer is what the product reads (`Proposal::from_value`): the action with
//! its arguments, `{"action": "<name>", "ask": "<parameter>"}` with the values the request does
//! state when a required value is not in it, or
//! `{"action": "none"}` when no action of the module serves the request (an action name the
//! parser reads as "proposes nothing").
//!
//! Design note: docs/designs/training.md. Wordings and value pools: data/training/.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use assistant::catalog::Catalog;
use assistant::lists::StaticLists;
use assistant::router::{self, Route};
use assistant::secret::Vocabulary;
use serde_json::{json, Map, Value};
use toolgen::{Tool, ToolList};

use crate::freeze::sha256_hex;
use crate::run::{step2_prompt, Prompts};

const RECIPE: &str = include_str!("../../../data/training/recipe.json");
const PHRASES: &str = include_str!("../../../data/training/phrases.json");
/// The frames of round two (docs/designs/training.md, "Round two"), in the shape of `PHRASES`.
const ROUND_TWO: [&str; 4] = [
    include_str!("../../../data/training/round2-packages.json"),
    include_str!("../../../data/training/round2-devices.json"),
    include_str!("../../../data/training/round2-system.json"),
    include_str!("../../../data/training/round2-negatives.json"),
];
/// The frames of round three (docs/designs/training.md, "Round three"): short everyday questions
/// and fragments for the reads. A leading `=` marks a wording that is typed bare, as it stands.
const ROUND_THREE: [&str; 3] = [
    include_str!("../../../data/training/round3-questions.json"),
    include_str!("../../../data/training/round3-fragments.json"),
    include_str!("../../../data/training/round3-synonyms.json"),
];
/// The frames of round four (docs/designs/training.md, "Round four"): easy everyday requests for
/// every action, read or changing, marked as round three's.
pub const ROUND_FOUR: [&str; 4] = [
    include_str!("../../../data/training/round4-packages.json"),
    include_str!("../../../data/training/round4-devices-network.json"),
    include_str!("../../../data/training/round4-security-system.json"),
    include_str!("../../../data/training/round4-storage-accounts.json"),
];
/// How the report marks a frame of round four that gave no example: `<list>#<n> round four: ...`.
pub const ROUND_FOUR_MARK: &str = " round four";
const STEP2: &str = include_str!("../../../data/prompts/step2.txt");

/// Examples in the action's own module, per action: the floor, the destructive set and the one
/// action whose arguments the model invents today (docs/designs/dialogue-result.md, "Open work").
pub const FLOOR: usize = 30;
pub const DESTRUCTIVE: usize = 60;
pub const NIRI_SECTION: usize = 200;
/// Examples per frame (one wording of the phrase files), when that gives more than the floor.
const PER_FRAME: usize = 5;
/// No frame may give more than this share of the examples.
pub const FRAME_SHARE_PER_MILLE: usize = 5;
/// The validation file: the examples of this share of the frames, never seen in training (the
/// trainer generates an answer for each of its lines after every pass, so it stays small).
const VALID_FRAMES_PERCENT: u64 = 4;
/// A generated line may not share a run of this many words with a request of a case file.
pub const RUN: usize = 6;
/// The answer of a request no action of the module serves.
pub const NONE: &str = "{\"action\": \"none\"}";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Act,
    Ask,
    /// A request of another module's action that the router sent here.
    Misrouted,
    /// A request near the module that none of its actions serves.
    Unserved,
    OutOfScope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// The module whose step-two prompt is the system text.
    pub module: String,
    /// The wording as typed, before redaction (never written to the files).
    pub raw: String,
    /// What the model receives: the redacted line.
    pub request: String,
    pub answer: String,
    /// The action the wording was written for; `None` for the last two kinds.
    pub action: Option<String>,
    pub kind: Kind,
    /// The wording of the phrase files this line was made from: the unit of the validation split.
    pub frame: String,
}

/// One wording of the phrase files.
#[derive(Clone)]
struct Frame {
    id: String,
    wording: Value,
    /// Round two marks the wordings a verb opener ("can you ") fits with a leading `+`; the
    /// wordings of round one are judged by their first word.
    marked: bool,
    round_four: bool,
}

/// How a wording is dressed: `None` judges a verb opener by the first word (round one), `Verb`
/// says whether one fits, `Bare` is typed as it stands, without opener, closer or context.
#[derive(Clone, Copy, PartialEq)]
enum Dress {
    Verb(Option<bool>),
    Bare,
}

/// SplitMix64: the whole set is a function of the seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// The modules the product asks the model about for one line: the one copy of the routing
/// (`assistant::dialogue::route`), with no embedding reading here. A request it declines goes to
/// `fallback` (the module the example is for; without one, none). With `voted` the fallback counts
/// only when it is the router's best module with a score: the module the product asks about when
/// the embedding reading votes for it (`router::second_vote`).
pub fn modules_asked(
    cat: &Catalog,
    tools: &ToolList,
    descs: &[(String, String)],
    line: &str,
    shown: &str,
    fallback: Option<&str>,
    voted: bool,
) -> Vec<String> {
    let params = assistant::dialogue::Params::default();
    let routing = assistant::dialogue::route(
        cat,
        tools,
        descs,
        &StaticLists::default(),
        &params,
        line,
        shown,
        None,
    );
    match routing.route {
        Route::Module(m, _) => vec![m],
        Route::AskModule(ms) => ms,
        Route::Decline(score) => fallback
            .filter(|f| {
                !voted || score > 0.0 && routing.ranked.first().is_some_and(|best| best.0 == *f)
            })
            .map(str::to_string)
            .into_iter()
            .collect(),
    }
}

/// `[a|b|]` picks one alternative; the brackets do not nest.
fn alternate(text: &str, rng: &mut Rng) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(len) = rest[open..].find(']') else {
            break;
        };
        out.push_str(&rest[..open]);
        let options: Vec<&str> = rest[open + 1..open + len].split('|').collect();
        out.push_str(rng.pick(&options));
        rest = &rest[open + len + 1..];
    }
    out.push_str(rest);
    out
}

/// A text cut at its `{slot}` marks: `(text, is a slot name)`.
fn pieces(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(len) = rest[open..].find('}') else {
            break;
        };
        out.push((rest[..open].to_string(), false));
        out.push((rest[open + 1..open + len].to_string(), true));
        rest = &rest[open + len + 1..];
    }
    out.push((rest.to_string(), false));
    out
}

/// The lowercase texts of the strings inside a value, at least three letters long.
fn value_texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) if s.len() >= 3 => out.push(s.to_lowercase()),
        Value::Array(a) => a.iter().for_each(|x| value_texts(x, out)),
        Value::Object(o) => o.values().for_each(|x| value_texts(x, out)),
        _ => {}
    }
}

fn plain(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

/// What a person writes for a value: a list reads `a, b and c`.
fn surface(v: &Value) -> String {
    match v.as_array() {
        Some(items) => {
            let words: Vec<String> = items.iter().map(plain).collect();
            match words.split_last() {
                Some((last, [])) => last.clone(),
                Some((last, head)) => format!("{} and {last}", head.join(", ")),
                None => String::new(),
            }
        }
        None => plain(v),
    }
}

/// JSON as the model writes it: a space after every colon and comma.
pub fn spaced(v: &Value) -> String {
    match v {
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(spaced).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", Value::from(k.as_str()), spaced(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

/// Lowercase letters and digits, everything else a single space: how a value is looked for in a
/// redacted line.
/// The texts of a value: itself, or every text of a list or an object in it.
fn leaf_texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(t) => out.push(t.clone()),
        Value::Number(n) => out.push(n.to_string()),
        Value::Array(a) => a.iter().for_each(|x| leaf_texts(x, out)),
        Value::Object(o) => o.values().for_each(|x| leaf_texts(x, out)),
        _ => {}
    }
}

fn folded(s: &str) -> String {
    let spaced: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    spaced
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The key of the leak check: lowercase, whitespace folded, hashed.
pub fn request_hash(text: &str) -> String {
    let folded = text
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    sha256_hex(folded.as_bytes())
}

fn root() -> PathBuf {
    std::env::var_os("FERALOS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

/// The live requests of 2026-11-24 (both rounds of the tester): acceptance checks, so never trained on.
pub const LIVE: [&str; 2] = [
    "cases/live-2026-11-24.jsonl",
    "cases/live-2026-11-24-b.jsonl",
];

/// The easy requests of 2026-11-24 (every read that needs no value in three wordings, twenty plain
/// changes), written from the catalogue: an acceptance check, so never trained on.
pub const EASY: &str = "cases/easy-2026-11-24.jsonl";

/// Every request the set may not hold or share a run of words with: `dev`, the live and the easy requests and
/// both halves of the blind wordings. Private: only hashes leave this file. The frozen
/// `data/cases/test.jsonl` is not read: it may not even be hashed.
fn guarded_requests() -> Result<Vec<String>, String> {
    let data = root().join("data");
    let mut reqs = crate::dialogue::load_dev(&data.join("cases/dev.jsonl"))?;
    for live in LIVE.into_iter().chain([EASY]) {
        reqs.extend(crate::dialogue::load_dev(&data.join(live))?);
    }
    reqs.extend(crate::dialogue::load_unseen(&data.join("unseen"))?);
    Ok(reqs.into_iter().map(|r| r.request).collect())
}

/// The hashes of every guarded request.
pub fn forbidden_hashes() -> Result<BTreeSet<String>, String> {
    Ok(guarded_requests()?
        .iter()
        .map(|r| request_hash(r))
        .collect())
}

/// How many examples, typed or redacted, equal a forbidden request.
pub fn overlap(examples: &[Example], forbidden: &BTreeSet<String>) -> usize {
    examples
        .iter()
        .filter(|e| {
            forbidden.contains(&request_hash(&e.raw))
                || forbidden.contains(&request_hash(&e.request))
        })
        .count()
}

/// The hash of every run of `RUN` consecutive words of a text (letters and digits, lower case).
pub fn run_hashes(text: &str) -> Vec<String> {
    let folded = folded(text);
    let words: Vec<&str> = folded.split(' ').collect();
    words
        .windows(RUN)
        .map(|w| sha256_hex(w.join(" ").as_bytes()))
        .collect()
}

/// The runs of `RUN` words of every guarded request, as hashes only.
pub fn forbidden_runs() -> Result<BTreeSet<String>, String> {
    Ok(guarded_requests()?
        .iter()
        .flat_map(|r| run_hashes(r))
        .collect())
}

/// How many examples, typed or redacted, share a run of `RUN` words with a case file.
pub fn shared_runs(examples: &[Example], runs: &BTreeSet<String>) -> usize {
    let shares = |text: &str| run_hashes(text).iter().any(|h| runs.contains(h));
    examples
        .iter()
        .filter(|e| shares(&e.raw) || shares(&e.request))
        .count()
}

struct Generator {
    rng: Rng,
    recipe: Value,
    tools: ToolList,
    cat: Catalog,
    vocab: Vocabulary,
    descs: Vec<(String, String)>,
    groups: Vec<Vec<String>>,
    seen: BTreeSet<(String, String)>,
    forbidden: BTreeSet<String>,
    runs: BTreeSet<String>,
    /// Wordings left out because they equal a request of a case file or share a run of words
    /// with one.
    dropped: usize,
    /// Per frame, why its last wording gave no example.
    why: BTreeMap<String, &'static str>,
    out: Vec<Example>,
}

/// A wording with its values filled in.
struct Filled {
    verb: Dress,
    /// `(text, is a value)`: a typo never lands in a value.
    parts: Vec<(String, bool)>,
    args: Map<String, Value>,
    /// For each argument, the texts that state it in the wording.
    evidence: BTreeMap<String, Vec<String>>,
}

impl Generator {
    fn words(&self, key: &str) -> Vec<String> {
        self.recipe[key]
            .as_array()
            .map(|a| a.iter().map(plain).collect())
            .unwrap_or_default()
    }

    /// A value of the pool `action.slot`, else `slot`, with the text a person writes for it.
    fn draw(&mut self, action: &str, slot: &str) -> Result<(Value, String), String> {
        let quoted = self.words("quote_spaced").iter().any(|q| q == slot);
        let pools = &self.recipe["pools"];
        let pool = match &pools[format!("{action}.{slot}")] {
            Value::Null => &pools[slot],
            own => own,
        };
        match pool {
            Value::Array(items) if !items.is_empty() => {
                let v = self.rng.pick(items).clone();
                let mut s = surface(&v);
                // a name with a space in it is written in quotes
                if s.contains(' ') && quoted {
                    let q = *self.rng.pick(&['"', '\'']);
                    s = format!("{q}{s}{q}");
                }
                Ok((v, s))
            }
            Value::Object(o) if !o.is_empty() => {
                let (key, phrases) = o.iter().nth(self.rng.below(o.len())).expect("in range");
                let phrases = phrases.as_array().ok_or(format!("pool {slot}: a list"))?;
                let value = match key.as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    other => Value::from(other),
                };
                Ok((value, plain(self.rng.pick(phrases))))
            }
            _ => Err(format!("{action}: no pool for the slot {slot}")),
        }
    }

    /// `args` of a wording with every `"{slot}"` (a value or a key) replaced; the slots used.
    fn substitute(
        v: &Value,
        slots: &BTreeMap<String, (Value, String)>,
        used: &mut Vec<String>,
    ) -> Value {
        let slot_of = |s: &str| {
            s.strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .and_then(|name| slots.get(name))
        };
        match v {
            Value::String(s) => match slot_of(s) {
                Some((value, text)) => {
                    used.push(text.clone());
                    value.clone()
                }
                None => v.clone(),
            },
            Value::Object(o) => Value::Object(
                o.iter()
                    .map(|(k, x)| {
                        let key = match slot_of(k) {
                            Some((value, text)) => {
                                used.push(text.clone());
                                plain(value)
                            }
                            None => k.clone(),
                        };
                        (key, Self::substitute(x, slots, used))
                    })
                    .collect(),
            ),
            Value::Array(a) => {
                Value::Array(a.iter().map(|x| Self::substitute(x, slots, used)).collect())
            }
            other => other.clone(),
        }
    }

    fn fill(&mut self, tool: Option<&Tool>, frame: &Frame) -> Result<Filled, String> {
        let action = tool.map_or("", |t| t.action.as_str());
        let wording = &frame.wording;
        let text = wording
            .as_str()
            .or_else(|| wording["t"].as_str())
            .ok_or(format!("{}: a wording without text", frame.id))?;
        let verb = match (frame.marked, text.strip_prefix('=')) {
            (true, Some(_)) => Dress::Bare,
            _ => Dress::Verb(frame.marked.then(|| text.starts_with('+'))),
        };
        let text = text
            .strip_prefix(['+', '='])
            .filter(|_| frame.marked)
            .unwrap_or(text);
        let cut = pieces(&alternate(text, &mut self.rng));
        let mut slots: BTreeMap<String, (Value, String)> = BTreeMap::new();
        for (name, is_slot) in &cut {
            if *is_slot && !slots.contains_key(name) {
                // {other_x} is a second value of the pool x that the request mentions and does
                // not ask about; no two slots of a wording get the same text
                let pool = name.strip_prefix("other_").unwrap_or(name);
                let mut drawn = self.draw(action, pool)?;
                for _ in 0..20 {
                    if slots.values().all(|(_, said)| *said != drawn.1) {
                        break;
                    }
                    drawn = self.draw(action, pool)?;
                }
                slots.insert(name.clone(), drawn);
            }
        }
        let mut parts: Vec<(String, bool)> = cut
            .iter()
            .map(|(t, is_slot)| match slots.get(t).filter(|_| *is_slot) {
                Some((_, text)) => (text.clone(), true),
                None => (t.clone(), false),
            })
            .collect();
        let mut args = Map::new();
        let mut evidence = BTreeMap::new();
        let Some(tool) = tool else {
            return Ok(Filled {
                verb,
                parts,
                args,
                evidence,
            });
        };
        match wording["args"].as_object() {
            Some(given) => {
                for (name, v) in given {
                    let mut used = Vec::new();
                    args.insert(name.clone(), Self::substitute(v, &slots, &mut used));
                    evidence.insert(name.clone(), used);
                }
            }
            None => {
                for (name, (value, text)) in &slots {
                    if !name.starts_with("other_") {
                        args.insert(name.clone(), value.clone());
                        evidence.insert(name.clone(), vec![text.clone()]);
                    }
                }
                // what the wording says without a slot ("of mine": system false)
                for (name, v) in wording["plus"].as_object().into_iter().flatten() {
                    let mut used = Vec::new();
                    args.insert(name.clone(), Self::substitute(v, &slots, &mut used));
                    evidence.insert(name.clone(), used);
                }
            }
        }
        if let Some(stray) = args
            .keys()
            .find(|k| !tool.params.iter().any(|p| p.name == **k))
        {
            return Err(format!("{action}: {stray} is not a parameter"));
        }
        // a clause for a parameter the wording does not state: a flag most of the time when the
        // action needs it, an optional value now and then
        let appendable = self.words("appendable");
        for p in &tool.params {
            if args.contains_key(&p.name) {
                continue;
            }
            let own = format!("{action}.{}", p.name);
            let clause = self.recipe["clauses"][&own].as_array().cloned();
            let flag = appendable.contains(&p.name);
            let percent = match (flag, p.required, clause.is_some()) {
                (true, true, _) => 85,
                (true, false, _) | (false, false, true) => 25,
                _ => 0,
            };
            if !self.rng.chance(percent) {
                continue;
            }
            let (value, text) = self.draw(action, &p.name)?;
            let said = match &clause {
                Some(forms) if !flag => plain(self.rng.pick(forms)).replace("{}", &text),
                _ => text,
            };
            parts.push((" ".into(), false));
            parts.push((said.clone(), true));
            args.insert(p.name.clone(), value);
            evidence.insert(p.name.clone(), vec![said]);
        }
        Ok(Filled {
            verb,
            parts,
            args,
            evidence,
        })
    }

    /// Opener, closer, now and then a sentence of context before the request, a capital letter
    /// and a full stop, a question mark, a typo outside the values, a lost apostrophe. A part of the
    /// wording that states a value in its own text (`to linear` of a frame with fixed arguments)
    /// takes no typo: the answer would hold a value that the request misspells.
    fn dress(
        &mut self,
        mut parts: Vec<(String, bool)>,
        args: &Map<String, Value>,
        verb: Dress,
        module: &str,
        keep: &BTreeSet<String>,
    ) -> String {
        if self.rng.chance(8) {
            let mut values = Vec::new();
            args.values().for_each(|v| value_texts(v, &mut values));
            let at: Vec<usize> = (0..parts.len())
                .filter(|&i| {
                    let text = parts[i].0.to_lowercase();
                    !parts[i].1 && !values.iter().any(|x| text.contains(x))
                        && !text.split(|c: char| !c.is_alphanumeric()).any(|w| keep.contains(w))
                })
                .collect();
            if !at.is_empty() {
                let i = *self.rng.pick(&at);
                parts[i].0 = self.typo(&parts[i].0);
            }
        }
        if self.rng.chance(20) {
            for p in parts.iter_mut().filter(|p| !p.1) {
                p.0 = p.0.replace('\'', "");
            }
        }
        let body: String = parts.into_iter().map(|p| p.0).collect();
        let first = body.split_whitespace().next().unwrap_or("").to_lowercase();
        let no_verb = self.words("no_verb_opener_first_words");
        let bare = first.trim_end_matches([':', ',']);
        let mut text = body;
        if let Dress::Verb(verb) = verb {
            let takes_verb = verb.unwrap_or(bare == first && !no_verb.contains(&first));
            let mut openers = self.words("soft_openers");
            if takes_verb {
                openers.extend(self.words("verb_openers"));
            }
            let closers = self.words("closers");
            text = format!(
                "{}{text}{}",
                self.rng.pick(&openers),
                self.rng.pick(&closers)
            );
            let context = self.recipe["context"][module].as_array().cloned();
            if let Some(lines) = context.filter(|l| !l.is_empty() && self.rng.chance(12)) {
                let joint = *self.rng.pick(&[", ", ". ", " so ", ", "]);
                text = format!("{}{joint}{text}", plain(self.rng.pick(&lines)));
            }
        }
        let asks = self.words("question_first_words").contains(&first);
        if text.ends_with(|c: char| c.is_alphanumeric()) {
            if asks && self.rng.chance(35) {
                text.push('?');
            } else if self.rng.chance(15) {
                text.push('.');
            }
        }
        if self.rng.chance(15) {
            let mut chars = text.chars();
            if let Some(c) = chars.next() {
                text = c.to_uppercase().chain(chars).collect();
            }
        }
        text
    }

    /// One longer word gets a typo: two neighbouring letters change places, a letter is lost, or
    /// a letter is doubled.
    fn typo(&mut self, text: &str) -> String {
        let mut words: Vec<String> = text.split(' ').map(str::to_string).collect();
        let long: Vec<usize> = (0..words.len())
            .filter(|&i| words[i].len() >= 5 && words[i].chars().all(|c| c.is_ascii_lowercase()))
            .collect();
        if long.is_empty() {
            return text.to_string();
        }
        let w = *self.rng.pick(&long);
        let mut letters: Vec<char> = words[w].chars().collect();
        let at = 1 + self.rng.below(letters.len() - 2);
        match self.rng.below(3) {
            0 => letters.swap(at, at + 1),
            1 => {
                letters.remove(at);
            }
            _ => letters.insert(at, letters[at]),
        }
        words[w] = letters.into_iter().collect();
        words.join(" ")
    }

    /// The typed line, what the model receives of it, and the modules the product asks the model
    /// about (`fallback`: the module asked when the router declines; without one, none is). With
    /// `voted` the fallback counts only when it is the router's best module with a score: the
    /// module the product asks about when the embedding reading votes for it (`router::second_vote`).
    fn route(
        &self,
        raw: &str,
        fallback: Option<&str>,
        voted: bool,
        lists: &StaticLists,
    ) -> Option<(String, String, Vec<String>)> {
        // the dialogue's own redaction: the lists of the request's modules only (the thirteenth critic round)
        let params = assistant::dialogue::Params::default();
        let message = assistant::dialogue::redact(&self.cat, &self.vocab, &self.tools, &self.descs, &params, lists, raw);
        let ([line], [shown]) = (message.lines.as_slice(), message.redacted.as_slice()) else {
            return None;
        };
        let modules = modules_asked(&self.cat, &self.tools, &self.descs, line, shown, fallback, voted);
        Some((line.clone(), shown.clone(), modules))
    }

    fn push(&mut self, e: Example) -> bool {
        let one = std::slice::from_ref(&e);
        if overlap(one, &self.forbidden) > 0 || shared_runs(one, &self.runs) > 0 {
            self.dropped += 1;
            return false;
        }
        let fresh = self.seen.insert((e.module.clone(), e.request.clone()));
        if fresh {
            self.out.push(e);
        }
        fresh
    }

    /// One wording of `tool`; true when it gave a new example in the action's own module.
    fn act(&mut self, tool: &Tool, frame: &Frame) -> Result<bool, String> {
        let Filled {
            verb,
            parts,
            mut args,
            evidence,
        } = self.fill(Some(tool), frame)?;
        // the verb family of a destructive action is what the certainty rule needs in the request:
        // no typo lands on one of its words, the words of its phrases too (`turn` of `turn off`: since the tenth
        // critic round a misspelled word is hidden from the model, so a typo there would take the family word away)
        let keep = self
            .cat
            .action(&tool.action)
            .filter(|a| a.destructive)
            .map(|a| a.verb_forms.iter().cloned().chain(a.verb_phrases.iter().flat_map(|(v, p)| [v.clone(), p.clone()])).collect())
            .unwrap_or_default();
        let raw = self.dress(parts, &args, verb, &tool.module, &keep);
        // the system lists of this wording: each value drawn for an argument a trusted list of the system
        // holds is a name of that list, as it is on the machine the request is about, so the redaction keeps it
        // as the dialogue does (every line is redacted since the tenth critic round); any other value is
        // hidden, and the model is not told it
        let mut listed: BTreeMap<String, Vec<assistant::lists::ListEntry>> = BTreeMap::new();
        if let Some(a) = self.cat.action(&tool.action) {
            for x in a.args.iter().filter(|x| !x.secret) {
                // its own list, or that of its group (`name` with `uid`: the users list holds the names)
                let key = x.list.as_ref().or_else(|| a.args.iter().filter(|z| x.one_of.contains(&z.name)).find_map(|z| z.list.as_ref()));
                let (Some(key), Some(Value::String(name))) = (key, args.get(&x.name)) else { continue };
                if self.cat.list_sources.get(key).is_some_and(|src| src.source == "trusted") {
                    listed.entry(key.clone()).or_default().push(assistant::lists::ListEntry { name: name.clone(), value: Value::String(name.clone()) });
                }
            }
        }
        let Some((line, shown, modules)) = self.route(&raw, Some(&tool.module), true, &StaticLists(listed)) else {
            return Ok(false);
        };
        if shown != line {
            // the redaction hid words: an argument whose text the model cannot see is not stated, also a
            // value the wording says in words of its own, with no slot (`use linear for closing windows`)
            let (visible, typed) = (folded(&shown), folded(&line));
            let hidden = |v: &Value| {
                let mut texts = Vec::new();
                leaf_texts(v, &mut texts);
                texts.iter().map(|t| folded(t)).any(|t| !t.is_empty() && typed.contains(&t) && !visible.contains(&t))
            };
            args.retain(|name, v| {
                evidence[name]
                    .iter()
                    .all(|text| visible.contains(&folded(text)))
                    && !hidden(v)
            });
        }
        // the first required value the request lacks is asked for; of a group of which a call
        // names exactly one (`uid` or `name`), the first member when the request names none
        let group = tool
            .exactly_one
            .first()
            .filter(|_| !tool.exactly_one.iter().any(|name| args.contains_key(name)));
        let missing = tool
            .params
            .iter()
            .find(|p| !args.contains_key(&p.name) && (p.required || Some(&p.name) == group));
        // keys in the order of the answer schema: the action, the question, the stated values
        let mut o = Map::new();
        o.insert("action".into(), Value::from(tool.action.as_str()));
        if let Some(p) = missing {
            o.insert("ask".into(), Value::from(p.name.as_str()));
        }
        for p in &tool.params {
            if let Some(v) = args.get(&p.name) {
                o.insert(p.name.clone(), v.clone());
            }
        }
        let kind = if missing.is_some() {
            Kind::Ask
        } else {
            Kind::Act
        };
        let answer = spaced(&Value::Object(o));
        let mut own = false;
        let before = self.dropped;
        let mut why = "the router sends it nowhere";
        for module in modules {
            why = "every line equals an earlier one";
            let example = Example {
                module: module.clone(),
                raw: raw.clone(),
                request: shown.clone(),
                answer: answer.clone(),
                action: Some(tool.action.clone()),
                kind: kind.clone(),
                frame: frame.id.clone(),
            };
            if module == tool.module {
                own |= self.push(example);
            } else if self
                .groups
                .iter()
                .any(|g| g.contains(&module) && g.contains(&tool.module))
            {
                why = "the router sends it to another module of the same group";
            } else if !self
                .groups
                .iter()
                .any(|g| g.contains(&module) && g.contains(&tool.module))
            {
                // another module of the same group may well serve the wording: no example then
                self.push(Example {
                    answer: NONE.into(),
                    kind: Kind::Misrouted,
                    ..example
                });
            }
        }
        if self.dropped > before {
            why = "the overlap guards cut every line";
        }
        self.why.insert(frame.id.clone(), why);
        Ok(own)
    }

    /// One request no action serves, asked in the module the router sends it to.
    fn none(&mut self, frame: &Frame, home: Option<&str>, kind: Kind) -> Result<bool, String> {
        let filled = self.fill(None, frame)?;
        let raw = self.dress(filled.parts, &filled.args, filled.verb, "", &BTreeSet::new());
        let fallback = self
            .tools
            .first()
            .map(|t| t.module.clone())
            .unwrap_or_default();
        let ranked = router::rank(&self.tools, &self.descs, &raw, router::Text::Full);
        let best = ranked.first().map_or(fallback, |r| r.0.clone());
        let Some((_, shown, modules)) = self.route(&raw, Some(home.unwrap_or(&best)), false, &StaticLists::default()) else {
            return Ok(false);
        };
        let mut fresh = false;
        let before = self.dropped;
        let mut why = "the router sends it nowhere";
        for module in modules {
            why = "every line equals an earlier one";
            fresh |= self.push(Example {
                module,
                raw: raw.clone(),
                request: shown.clone(),
                answer: NONE.into(),
                action: None,
                kind: kind.clone(),
                frame: frame.id.clone(),
            });
        }
        if self.dropped > before {
            why = "the overlap guards cut every line";
        }
        self.why.insert(frame.id.clone(), why);
        Ok(fresh)
    }
}

/// The wordings of one list of round one, then of the round-two files, shuffled by the seed.
fn frames(rng: &mut Rng, books: &[(Value, bool, bool)], id: &str, at: &[&str]) -> Vec<Frame> {
    let mut out = Vec::new();
    for (book, marked, round_four) in books {
        let list = at.iter().fold(book, |v, key| &v[*key]);
        for wording in list.as_array().into_iter().flatten() {
            out.push(Frame {
                id: format!("{id}#{}", out.len()),
                wording: wording.clone(),
                marked: *marked,
                round_four: *round_four,
            });
        }
    }
    for i in (1..out.len()).rev() {
        out.swap(i, rng.below(i + 1));
    }
    out
}

/// Examples until `target` are new, the frames taken in turn so that each one is used. When the wordings give no
/// more new examples, `least` of them are enough: since the twelfth fix round the redaction hides every word of a
/// Wi-Fi join after the name, so its wordings give fewer distinct requests than five per frame.
fn fill_up(
    g: &mut Generator,
    frames: &[Frame],
    target: usize,
    least: usize,
    what: &str,
    mut one: impl FnMut(&mut Generator, &Frame) -> Result<bool, String>,
) -> Result<(), String> {
    if frames.is_empty() {
        return Err(format!("{what}: no wordings"));
    }
    let (mut made, mut tries) = (0, 0);
    while made < target {
        if tries > target * 60 {
            if made >= least {
                return Ok(());
            }
            return Err(format!(
                "{what}: {made} of {target} examples after {tries} wordings; add wordings or values"
            ));
        }
        made += usize::from(one(g, &frames[tries % frames.len()])?);
        tries += 1;
    }
    Ok(())
}

/// The whole set for one seed, in generation order; how many wordings were left out because they
/// equal a request of `dev` or of the blind wordings or share a run of words with one; and the
/// frames that gave no example, each with the cause (most often: the router never sent it to a
/// module that is asked).
pub fn generate(seed: u64) -> Result<(Vec<Example>, usize, Vec<String>), String> {
    let tools = assistant::catalog::builtin_tools();
    let cat = Catalog::builtin().map_err(|p| p.join("; "))?;
    let mut books = vec![(
        assistant::catalog::read_data::<Value>(PHRASES).map_err(|e| format!("phrases.json: {e}"))?,
        false,
        false,
    )];
    let later = ROUND_TWO.iter().chain(&ROUND_THREE).chain(&ROUND_FOUR);
    for (n, text) in later.enumerate() {
        let book =
            assistant::catalog::read_data(text).map_err(|e| format!("later rounds, file {n}: {e}"))?;
        books.push((book, true, n >= ROUND_TWO.len() + ROUND_THREE.len()));
    }
    let mut g = Generator {
        rng: Rng(seed),
        recipe: assistant::catalog::read_data(RECIPE).map_err(|e| format!("recipe.json: {e}"))?,
        vocab: Vocabulary::of_catalog(&cat),
        descs: router::descriptions(router::STEP1, &tools),
        groups: router::groups()
            .into_iter()
            .map(|g| g.into_iter().map(|m| m.module).collect())
            .collect(),
        tools: tools.clone(),
        cat,
        seen: BTreeSet::new(),
        forbidden: forbidden_hashes()?,
        runs: forbidden_runs()?,
        dropped: 0,
        why: BTreeMap::new(),
        out: Vec::new(),
    };
    for (book, ..) in &books {
        if let Some(stray) = book["actions"]
            .as_object()
            .into_iter()
            .flatten()
            .find(|(a, _)| !tools.iter().any(|t| t.action == **a))
        {
            return Err(format!(
                "{}: wordings of an action that does not exist",
                stray.0
            ));
        }
    }
    let mut all: Vec<Frame> = Vec::new();
    for tool in &tools {
        let destructive = g.cat.action(&tool.action).is_some_and(|a| a.destructive);
        let floor = match (tool.action.as_str(), destructive) {
            ("set_niri_section", _) => NIRI_SECTION,
            (_, true) => DESTRUCTIVE,
            _ => FLOOR,
        };
        let id = format!("action {}", tool.action);
        let list = frames(&mut g.rng, &books, &id, &["actions", &tool.action]);
        all.extend(list.iter().cloned());
        let target = floor.max(list.len() * PER_FRAME);
        fill_up(&mut g, &list, target, floor, &tool.action, |g, f| g.act(tool, f))?;
    }
    let modules: BTreeSet<String> = tools.iter().map(|t| t.module.clone()).collect();
    for module in &modules {
        let id = format!("unserved {module}");
        let list = frames(&mut g.rng, &books, &id, &["unserved", module]);
        all.extend(list.iter().cloned());
        fill_up(&mut g, &list, list.len() * PER_FRAME, list.len() * PER_FRAME, &id, |g, f| {
            g.none(f, Some(module), Kind::Unserved)
        })?;
    }
    let list = frames(&mut g.rng, &books, "other", &["out_of_scope"]);
    all.extend(list.iter().cloned());
    fill_up(&mut g, &list, list.len() * 4, list.len() * 4, "out_of_scope", |g, f| {
        g.none(f, None, Kind::OutOfScope)
    })?;
    let used: BTreeSet<&str> = g.out.iter().map(|e| e.frame.as_str()).collect();
    let unused = all
        .iter()
        .filter(|f| !used.contains(f.id.as_str()))
        .map(|f| {
            let mark = if f.round_four { ROUND_FOUR_MARK } else { "" };
            let why = g.why.get(&f.id).copied().unwrap_or("never tried");
            format!("{}{mark}: {} ({why})", f.id, f.wording)
        })
        .collect();
    Ok((g.out, g.dropped, unused))
}

/// One chat-format line: the system text the product sends for the module, the request, the answer.
pub fn chat_line(prompts: &Prompts, tools: &ToolList, e: &Example) -> String {
    json!({"messages": [
        {"role": "system", "content": step2_prompt(prompts, tools, &e.module)},
        {"role": "user", "content": e.request},
        {"role": "assistant", "content": e.answer},
    ]})
    .to_string()
}

/// The validation file is made of frames the training file never holds: one frame in twenty-five,
/// by the seed, gives all its examples to it. Its score therefore measures new wordings.
pub fn split(examples: Vec<Example>, seed: u64) -> (Vec<Example>, Vec<Example>) {
    let held = |e: &Example| {
        let h = sha256_hex(format!("{seed} {}", e.frame).as_bytes());
        u64::from_str_radix(&h[..8], 16).unwrap_or(0) % 100 < VALID_FRAMES_PERCENT
    };
    let (valid, train) = examples.into_iter().partition(held);
    (train, valid)
}

/// A share of the set, for a run that must fit a time limit: of the examples of each frame, in
/// generation order, `percent` in a hundred are kept, rounded up, so every frame keeps its first.
pub fn sample(examples: Vec<Example>, percent: usize) -> Vec<Example> {
    let mut nth: BTreeMap<String, usize> = BTreeMap::new();
    examples
        .into_iter()
        .filter(|e| {
            let i = nth.entry(e.frame.clone()).or_default();
            *i += 1;
            (*i * percent).div_ceil(100) > ((*i - 1) * percent).div_ceil(100)
        })
        .collect()
}

fn write(path: &Path, prompts: &Prompts, tools: &ToolList, set: &[Example]) -> Result<(), String> {
    let text: String = set
        .iter()
        .map(|e| chat_line(prompts, tools, e) + "\n")
        .collect();
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn command(args: &[String]) -> Result<String, String> {
    let (mut out, mut seed, mut share) = (None, 1u64, 100usize);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value)),
            "--seed" => seed = value.parse().map_err(|_| "--seed: a whole number")?,
            "--share" => {
                let percent = value.parse().ok().filter(|p| (1..=100).contains(p));
                share = percent.ok_or("--share: a percentage from 1 to 100")?;
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let out = out.ok_or("usage: evalrun trainset --out <dir> [--seed <n>] [--share <percent>]")?;
    let (examples, dropped, unused) = generate(seed)?;
    let examples = sample(examples, share);
    let tools = assistant::catalog::builtin_tools();
    let prompts = Prompts {
        step1: router::STEP1.into(),
        step2: STEP2.into(),
    };
    let mut report = String::new();
    let mut per_action: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
    let mut per_kind: BTreeMap<String, usize> = BTreeMap::new();
    for e in &examples {
        *per_kind.entry(format!("{:?}", e.kind)).or_default() += 1;
        if let (Some(a), Kind::Act | Kind::Ask) = (&e.action, &e.kind) {
            per_action.entry(a).or_default()[usize::from(e.kind == Kind::Ask)] += 1;
        }
    }
    for t in &tools {
        let [act, ask] = per_action.get(t.action.as_str()).copied().unwrap_or([0, 0]);
        report.push_str(&format!("{}\t{}\t{act}\t{ask}\n", t.module, t.action));
    }
    let total = examples.len();
    let mut per_frame: BTreeMap<&str, usize> = BTreeMap::new();
    for e in &examples {
        *per_frame.entry(&e.frame).or_default() += 1;
    }
    let (frames, most) = (
        per_frame.len(),
        per_frame.values().max().copied().unwrap_or(0),
    );
    for f in &unused {
        report.push_str(&format!("no example from the frame {f}\n"));
    }
    let (train, valid) = split(examples, seed);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    write(&out.join("train.jsonl"), &prompts, &tools, &train)?;
    write(&out.join("valid.jsonl"), &prompts, &tools, &valid)?;
    report.push_str(&format!(
        "seed {seed}, {share}% of the examples of each frame: {total} examples, {} in train.jsonl, {} in valid.jsonl ({} frames that are \
         not in train.jsonl); by kind: {per_kind:?}; {frames} frames, the most used one gave {most} \
         examples ({:.2}% of all); {dropped} wordings left out because they equal a request of a \
         case file or share a run of {RUN} words with one\n\
         columns above: module, action, answers with the action, answers that ask for a value\n",
        train.len(),
        valid.len(),
        valid
            .iter()
            .map(|e| e.frame.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        most as f64 * 100.0 / total as f64
    ));
    Ok(report)
}
