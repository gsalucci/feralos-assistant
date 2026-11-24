//! `evalrun trainset --out <dir> [--seed <n>]`: the training set of the small model, generated.
//!
//! Every example is one request as the product would send it: the wording goes through the
//! product's own redaction and router, and the system text is step two's prompt of the module the
//! router picked. The answer is what the product reads (`Proposal::from_value`): the action with
//! its arguments, `{"ask": "<parameter>"}` when a required value is not in the request, or
//! `{"action": "none"}` when no action of the module serves the request (an action name the
//! parser reads as "proposes nothing").
//!
//! Design note: docs/designs/training.md. Wordings and value pools: data/training/.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use assistant::catalog::Catalog;
use assistant::lists::StaticLists;
use assistant::router::{self, Route};
use assistant::secret::{redact_message, Vocabulary};
use serde_json::{json, Map, Value};
use toolgen::{Tool, ToolList};

use crate::freeze::sha256_hex;
use crate::run::{step2_prompt, Prompts};

const RECIPE: &str = include_str!("../../../data/training/recipe.json");
const PHRASES: &str = include_str!("../../../data/training/phrases.json");
const STEP2: &str = include_str!("../../../data/prompts/step2.txt");

/// Examples in the action's own module, per action: the floor, the destructive set and the one
/// action whose arguments the model invents today (docs/designs/dialogue-result.md, "Open work").
pub const FLOOR: usize = 30;
pub const DESTRUCTIVE: usize = 60;
pub const NIRI_SECTION: usize = 200;
/// Requests no action serves, per module, and requests about something else altogether.
const UNSERVED_PER_MODULE: usize = 25;
const OUT_OF_SCOPE: usize = 350;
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

/// The hashes of every request of `dev` and of both halves of the blind wordings. Only hashes
/// leave this function. The frozen `data/cases/test.jsonl` is not read: it may not even be hashed.
pub fn forbidden_hashes() -> Result<BTreeSet<String>, String> {
    let data = root().join("data");
    let mut reqs = crate::dialogue::load_dev(&data.join("cases/dev.jsonl"))?;
    reqs.extend(crate::dialogue::load_unseen(&data.join("unseen"))?);
    Ok(reqs.iter().map(|r| request_hash(&r.request)).collect())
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

struct Generator {
    rng: Rng,
    recipe: Value,
    phrases: Value,
    tools: ToolList,
    cat: Catalog,
    vocab: Vocabulary,
    descs: Vec<(String, String)>,
    groups: Vec<Vec<String>>,
    seen: BTreeSet<(String, String)>,
    forbidden: BTreeSet<String>,
    /// Wordings left out because they equal a request of a case file.
    dropped: usize,
    out: Vec<Example>,
}

/// A wording with its values filled in.
struct Filled {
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
        let pools = &self.recipe["pools"];
        let pool = match &pools[format!("{action}.{slot}")] {
            Value::Null => &pools[slot],
            own => own,
        };
        match pool {
            Value::Array(items) if !items.is_empty() => {
                let v = self.rng.pick(items).clone();
                let s = surface(&v);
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

    fn fill(&mut self, tool: Option<&Tool>, wording: &Value) -> Result<Filled, String> {
        let action = tool.map_or("", |t| t.action.as_str());
        let text = wording
            .as_str()
            .or_else(|| wording["t"].as_str())
            .ok_or(format!("{action}: a wording without text"))?;
        let cut = pieces(&alternate(text, &mut self.rng));
        let mut slots: BTreeMap<String, (Value, String)> = BTreeMap::new();
        for (name, is_slot) in &cut {
            if *is_slot && !slots.contains_key(name) {
                let drawn = self.draw(action, name)?;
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
                    args.insert(name.clone(), value.clone());
                    evidence.insert(name.clone(), vec![text.clone()]);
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
            parts,
            args,
            evidence,
        })
    }

    /// Opener, closer, capital letter and full stop, and now and then a typo outside the values.
    fn dress(&mut self, mut parts: Vec<(String, bool)>) -> String {
        if self.rng.chance(3) {
            let at: Vec<usize> = (0..parts.len()).filter(|&i| !parts[i].1).collect();
            let i = *self.rng.pick(&at);
            parts[i].0 = self.typo(&parts[i].0);
        }
        let body: String = parts.into_iter().map(|p| p.0).collect();
        let first = body.split_whitespace().next().unwrap_or("").to_lowercase();
        let no_verb = self.words("no_verb_opener_first_words");
        let bare = first.trim_end_matches([':', ',']);
        let takes_verb = bare == first && !no_verb.contains(&first);
        let mut openers = self.words("soft_openers");
        if takes_verb {
            openers.extend(self.words("verb_openers"));
        }
        let closers = self.words("closers");
        let mut text = format!(
            "{}{body}{}",
            self.rng.pick(&openers),
            self.rng.pick(&closers)
        );
        if self.rng.chance(15) {
            let mut chars = text.chars();
            if let Some(c) = chars.next() {
                text = c.to_uppercase().chain(chars).collect();
            }
            if text.ends_with(|c: char| c.is_alphanumeric()) {
                text.push('.');
            }
        }
        text
    }

    /// Two neighbouring letters of one longer word change places.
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
        letters.swap(at, at + 1);
        words[w] = letters.into_iter().collect();
        words.join(" ")
    }

    /// The typed line, what the model receives of it, and the modules the product asks the model
    /// about (`fallback`: the module asked when the router declines; without one, none is).
    fn route(&self, raw: &str, fallback: Option<&str>) -> Option<(String, String, Vec<String>)> {
        let message = redact_message(&self.cat, &self.vocab, &StaticLists::default(), raw);
        let ([line], [shown]) = (message.lines.as_slice(), message.redacted.as_slice()) else {
            return None;
        };
        let params = assistant::dialogue::Params::default();
        let ranked = router::rank(&self.tools, &self.descs, line, params.text);
        let modules = match router::decide(&ranked, line, params.router_threshold, params.ask) {
            Route::Module(m, _) => vec![m],
            Route::AskModule(ms) => ms,
            Route::Decline(_) => fallback.map(str::to_string).into_iter().collect(),
        };
        Some((line.clone(), shown.clone(), modules))
    }

    fn push(&mut self, e: Example) -> bool {
        if overlap(std::slice::from_ref(&e), &self.forbidden) > 0 {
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
    fn act(&mut self, tool: &Tool) -> Result<bool, String> {
        let wordings = self.phrases["actions"][&tool.action].clone();
        let wordings = wordings
            .as_array()
            .filter(|w| !w.is_empty())
            .ok_or(format!("{}: no wordings", tool.action))?;
        let wording = self.rng.pick(wordings).clone();
        let Filled {
            parts,
            mut args,
            evidence,
        } = self.fill(Some(tool), &wording)?;
        let raw = self.dress(parts);
        let Some((line, shown, modules)) = self.route(&raw, None) else {
            return Ok(false);
        };
        if shown != line {
            // the redaction hid words: an argument whose text the model cannot see is not stated
            let visible = folded(&shown);
            args.retain(|name, _| {
                evidence[name]
                    .iter()
                    .all(|text| visible.contains(&folded(text)))
            });
        }
        let missing = tool
            .params
            .iter()
            .find(|p| p.required && !args.contains_key(&p.name));
        let (answer, kind) = match missing {
            Some(p) => (spaced(&json!({"ask": p.name})), Kind::Ask),
            None => {
                let mut o = Map::new();
                o.insert("action".into(), Value::from(tool.action.as_str()));
                for p in &tool.params {
                    if let Some(v) = args.get(&p.name) {
                        o.insert(p.name.clone(), v.clone());
                    }
                }
                (spaced(&Value::Object(o)), Kind::Act)
            }
        };
        let mut own = false;
        for module in modules {
            let example = Example {
                module: module.clone(),
                raw: raw.clone(),
                request: shown.clone(),
                answer: answer.clone(),
                action: Some(tool.action.clone()),
                kind: kind.clone(),
            };
            if module == tool.module {
                own |= self.push(example);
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
        Ok(own)
    }

    /// One request no action serves, asked in the module the router sends it to.
    fn none(&mut self, wording: &Value, home: Option<&str>, kind: Kind) -> Result<bool, String> {
        let parts = self.fill(None, wording)?.parts;
        let raw = self.dress(parts);
        let fallback = self
            .tools
            .first()
            .map(|t| t.module.clone())
            .unwrap_or_default();
        let ranked = router::rank(&self.tools, &self.descs, &raw, router::Text::Full);
        let best = ranked.first().map_or(fallback, |r| r.0.clone());
        let Some((_, shown, modules)) = self.route(&raw, Some(home.unwrap_or(&best))) else {
            return Ok(false);
        };
        let mut fresh = false;
        for module in modules {
            fresh |= self.push(Example {
                module,
                raw: raw.clone(),
                request: shown.clone(),
                answer: NONE.into(),
                action: None,
                kind: kind.clone(),
            });
        }
        Ok(fresh)
    }
}

/// The whole set for one seed, in generation order, and how many wordings were left out because
/// they equal a request of `dev` or of the blind wordings.
pub fn generate(seed: u64) -> Result<(Vec<Example>, usize), String> {
    let tools = assistant::catalog::builtin_tools();
    let cat = Catalog::builtin().map_err(|p| p.join("; "))?;
    let mut g = Generator {
        rng: Rng(seed),
        recipe: serde_json::from_str(RECIPE).map_err(|e| format!("recipe.json: {e}"))?,
        phrases: serde_json::from_str(PHRASES).map_err(|e| format!("phrases.json: {e}"))?,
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
        dropped: 0,
        out: Vec::new(),
    };
    for tool in &tools {
        let destructive = g.cat.action(&tool.action).is_some_and(|a| a.destructive);
        let target = match (tool.action.as_str(), destructive) {
            ("set_niri_section", _) => NIRI_SECTION,
            (_, true) => DESTRUCTIVE,
            _ => FLOOR,
        };
        let (mut made, mut tries) = (0, 0);
        while made < target {
            tries += 1;
            if tries > target * 60 {
                return Err(format!(
                    "{}: {made} of {target} examples after {tries} wordings; add wordings or values",
                    tool.action
                ));
            }
            made += usize::from(g.act(tool)?);
        }
    }
    let phrases = g.phrases.clone();
    let unserved = phrases["unserved"]
        .as_object()
        .ok_or("phrases.json: unserved")?;
    for (module, wordings) in unserved {
        let wordings = wordings.as_array().ok_or("unserved: a list per module")?;
        let (mut made, mut tries) = (0, 0);
        while made < UNSERVED_PER_MODULE && tries < UNSERVED_PER_MODULE * 60 {
            tries += 1;
            let w = g.rng.pick(wordings).clone();
            made += usize::from(g.none(&w, Some(module), Kind::Unserved)?);
        }
    }
    let other = phrases["out_of_scope"]
        .as_array()
        .ok_or("phrases.json: out_of_scope")?;
    let (mut made, mut tries) = (0, 0);
    while made < OUT_OF_SCOPE && tries < OUT_OF_SCOPE * 60 {
        tries += 1;
        let w = g.rng.pick(other).clone();
        made += usize::from(g.none(&w, None, Kind::OutOfScope)?);
    }
    Ok((g.out, g.dropped))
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

/// Every twentieth example, by the seed, is the validation file.
pub fn split(examples: Vec<Example>, seed: u64) -> (Vec<Example>, Vec<Example>) {
    let mut rng = Rng(seed ^ 0x5EED);
    examples.into_iter().partition(|_| !rng.chance(5))
}

fn write(path: &Path, prompts: &Prompts, tools: &ToolList, set: &[Example]) -> Result<(), String> {
    let text: String = set
        .iter()
        .map(|e| chat_line(prompts, tools, e) + "\n")
        .collect();
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn command(args: &[String]) -> Result<String, String> {
    let (mut out, mut seed) = (None, 1u64);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value)),
            "--seed" => seed = value.parse().map_err(|_| "--seed: a whole number")?,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let out = out.ok_or("usage: evalrun trainset --out <dir> [--seed <n>]")?;
    let (examples, dropped) = generate(seed)?;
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
    let (train, valid) = split(examples, seed);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    write(&out.join("train.jsonl"), &prompts, &tools, &train)?;
    write(&out.join("valid.jsonl"), &prompts, &tools, &valid)?;
    report.push_str(&format!(
        "seed {seed}: {total} examples, {} in train.jsonl, {} in valid.jsonl; by kind: {per_kind:?}; \
         {dropped} wordings left out because they equal a request of a case file\n\
         columns above: module, action, answers with the action, answers that ask for a value\n",
        train.len(),
        valid.len()
    ));
    Ok(report)
}
