//! A keyword router: ranks the modules for a request by BM25 over each module's text, with no
//! model call. The text of a module is its description line (step one's prompt), its action names
//! and its parameter names; `Text::Full` adds the first sentence of every action description.

use std::collections::HashMap;

use rust_stemmers::{Algorithm, Stemmer};
use toolgen::ToolList;

/// The module names of the tool list, in the order it stores them.
pub fn module_names(tools: &ToolList) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for t in tools {
        if !names.contains(&t.module) {
            names.push(t.module.clone());
        }
    }
    names
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    /// Description line, action names, parameter names.
    Names,
    /// `Names` plus the first sentence of each action description.
    Full,
}

/// Words that carry no module information: the standard English stop words (the Snowball list, less
/// its contractions) and the request fillers `show` and `please`. Measured against the 24-word list
/// this replaced, on the development cases: docs/designs/routed-strategy.md.
const STOP: [&str; 126] = [
    "the",
    "a",
    "an",
    "to",
    "of",
    "my",
    "me",
    "i",
    "is",
    "for",
    "and",
    "in",
    "on",
    "it",
    "what",
    "how",
    "please",
    "show",
    "can",
    "you",
    "this",
    "that",
    "with",
    "all",
    "myself",
    "we",
    "our",
    "ours",
    "ourselves",
    "your",
    "yours",
    "yourself",
    "yourselves",
    "he",
    "him",
    "his",
    "himself",
    "she",
    "her",
    "hers",
    "herself",
    "its",
    "itself",
    "they",
    "them",
    "their",
    "theirs",
    "themselves",
    "whom",
    "these",
    "those",
    "am",
    "are",
    "was",
    "were",
    "be",
    "been",
    "being",
    "have",
    "has",
    "had",
    "having",
    "do",
    "does",
    "did",
    "doing",
    "but",
    "if",
    "or",
    "because",
    "as",
    "until",
    "while",
    "about",
    "against",
    "between",
    "into",
    "through",
    "during",
    "before",
    "after",
    "above",
    "below",
    "from",
    "up",
    "down",
    "out",
    "off",
    "over",
    "under",
    "again",
    "further",
    "then",
    "once",
    "here",
    "there",
    "when",
    "where",
    "why",
    "both",
    "each",
    "few",
    "more",
    "most",
    "other",
    "some",
    "such",
    "no",
    "nor",
    "not",
    "only",
    "own",
    "same",
    "so",
    "than",
    "too",
    "very",
    "s",
    "t",
    "will",
    "just",
    "don",
    "should",
    "now",
    "by",
    "at",
];

/// Lowercase words of a text; underscores and punctuation split, words are stemmed with the Snowball
/// English stemmer, so a plural, a singular and an `ing` or `ed` form meet.
pub fn terms(text: &str) -> Vec<String> {
    let stemmer = Stemmer::create(Algorithm::English);
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(|w| {
            let stem = stemmer.stem(w);
            // Snowball drops the plural `s` of `alias` and `lens` (`alia`, `len`) but not of
            // `aliases` and `lenses` (`alias`, `lens`), so a stem that still ends in `s` loses it too.
            match stem.strip_suffix('s') {
                Some(rest) if rest.len() > 2 => rest.to_string(),
                _ => stem.into_owned(),
            }
        })
        .collect()
}

/// Words people use for a module that its description and action texts lack: lines
/// `module: word word`, one data file (`data/router-synonyms.txt`), compiled in.
const SYNONYMS: &str = include_str!("../../../data/router-synonyms.txt");

/// `(module, description line)` of step one's prompt: the lines `name: description` whose name is a
/// module (or `none`). A module's synonyms follow its description line.
pub fn descriptions(step1: &str, tools: &ToolList) -> Vec<(String, String)> {
    let mut names = module_names(tools);
    names.push("none".into());
    step1
        .lines()
        .filter_map(|l| l.split_once(": "))
        .filter(|(n, _)| names.iter().any(|m| m == n))
        .map(|(n, d)| (n.to_string(), format!("{d} {}", synonyms(n))))
        .collect()
}

/// The lines of a router data file (`data/router-synonyms.txt`, `data/router-groups.txt`) that say
/// again what an earlier line said: the same `name:` (a module, `module -word`, `~shape`) or the same
/// group `[name]`. A reader keeps the first one and drops the rest without a word, so the data rule
/// `router_files` refuses them.
pub fn repeated_lines(text: &str) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| if l.starts_with('[') { Some(l) } else { l.split_once(':').map(|(k, _)| k) })
        .filter(|k| !seen.insert(k.trim().to_string()))
        .map(|k| format!("{k:?} is written twice"))
        .collect()
}

/// The two router data files, compiled in, by name.
pub const DATA_FILES: &[(&str, &str)] = &[("router-synonyms.txt", SYNONYMS), ("router-groups.txt", GROUPS)];

/// The synonym words of `module`; empty when the file has no line for it.
fn synonyms(module: &str) -> &'static str {
    SYNONYMS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| {
            l.split_once(": ")
                .filter(|(m, _)| *m == module)
                .map(|(_, w)| w)
        })
        .unwrap_or("")
}

/// A word of a module that the request uses in another sense: a line `module -word: phrase, phrase`
/// of the synonyms file (the word is not counted for the module when the request holds one of the
/// phrases, `zone` of the firewall inside `time zone`), or `module +word: word word` (the word is
/// counted for the module only when the request holds one of these words too, `service` of the
/// firewall next to `port` or `allow`), or `module =word: word word` (the word is counted for the
/// module only when each of the two words typed before it and the one after it is a word of the module's own text or
/// one of these words: `password` of the users module in `change my password`, not in `change my
/// steam password`, where the word before it makes it the password of something else).
struct Sense {
    module: &'static str,
    /// The stemmed word.
    word: String,
    kind: Kind,
    /// Each phrase as stemmed terms.
    phrases: Vec<Vec<String>>,
}

#[derive(PartialEq)]
enum Kind {
    /// `-`: the phrases block the word.
    Blocks,
    /// `+`: the word needs one of them.
    Needs,
    /// `=`: the words next to the word must be known to the module.
    Beside,
    /// `^`: the word is not counted when it is a thing of an owner the system does not list as a
    /// person and the module does not know (`the router's admin password`).
    Owned,
}

fn senses() -> Vec<Sense> {
    SYNONYMS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(": "))
        .filter_map(|(head, rest)| {
            let (module, word) = head.split_once(' ')?;
            let kind = match word.chars().next()? {
                '-' => Kind::Blocks,
                '+' => Kind::Needs,
                '=' => Kind::Beside,
                '^' => Kind::Owned,
                _ => return None,
            };
            let word = terms(word.strip_prefix(['-', '+', '=', '^'])?).pop()?;
            let phrases = if kind == Kind::Blocks {
                rest.split(',').map(terms).collect()
            } else {
                terms(rest).into_iter().map(|t| vec![t]).collect()
            };
            Some(Sense {
                module,
                word,
                kind,
                phrases,
            })
        })
        .collect()
}

/// Is `word` of the request (its terms in `query`, the words as typed in `raw`) left out of the
/// score of `module`, whose own words are `own`?
fn other_sense(
    senses: &[Sense],
    module: &str,
    word: &str,
    query: &[String],
    raw: &[String],
    own: &[String],
    person: &dyn Fn(&str) -> bool,
) -> bool {
    senses
        .iter()
        .filter(|s| s.module == module && s.word == word)
        .any(|s| {
            let held = |s: &Sense| {
                s.phrases
                    .iter()
                    .any(|p| !p.is_empty() && query.windows(p.len()).any(|w| w == p.as_slice()))
            };
            // a word as typed is known to the module: a stop word, or a word of its text or its line
            let known = |w: &String| {
                STOP.contains(&w.as_str())
                    || terms(w).iter().all(|t| {
                        own.contains(t) || s.phrases.iter().any(|p| p.contains(t))
                    })
            };
            match s.kind {
                Kind::Blocks => held(s),
                Kind::Needs => !held(s),
                Kind::Owned => raw.iter().enumerate().any(|(i, r)| {
                    // `<owner> s <word>` or `<owner> s <another word> <word>`
                    terms(r) == [s.word.clone()]
                        && [1, 2].iter().any(|back| {
                            i >= back + 1
                                && raw[i - back] == "s"
                                && !known(&raw[i - back - 1])
                                && !person(&raw[i - back - 1])
                        })
                }),
                Kind::Beside => raw.iter().enumerate().any(|(i, r)| {
                    terms(r) == [s.word.clone()]
                        && raw[i.saturating_sub(2)..(i + 2).min(raw.len())]
                            .iter()
                            .enumerate()
                            // `alice's password`: the owner of a possessive is a person to ask for when the
                            // system lists that name; `github's password` is the password of another thing
                            .any(|(j, n)| {
                                let at = i.saturating_sub(2) + j;
                                let owner = raw.get(at + 1).is_some_and(|x| x == "s");
                                // the owner of `mysql's root password` stands before the window
                                let owner_of_s = n == "s" && at > 0 && !known(&raw[at - 1]) && !person(&raw[at - 1]);
                                at != i && (owner_of_s || !(known(n) || (owner && person(n))))
                            })
                }),
            }
        })
}

/// The verbs that say what to do but not to what (`~alone:` lines of the groups file), each list
/// with the modules of its group: when no other word of a request is a word of any module, such a
/// verb counts for these modules only (`remove firefox` is about a package, although nine modules
/// remove something).
fn alone_verbs() -> Vec<(Vec<&'static str>, Vec<String>)> {
    let mut out: Vec<(Vec<&'static str>, Vec<String>)> = Vec::new();
    let mut members: Vec<&'static str> = Vec::new();
    for line in GROUPS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if line.starts_with('[') {
            members.clear();
        } else if let Some(words) = line.strip_prefix("~alone: ") {
            out.push((members.clone(), terms(words)));
        } else if line.starts_with("~filler: ") || line.starts_with("~state:") {
        } else if let Some((module, _)) = line.split_once(": ") {
            members.push(module);
        }
    }
    out
}

/// The nouns that say where, not what (`~filler:` line of the groups file): next to a verb that
/// stands alone they do not name a module, so `add to this system` stays a request about a package.
fn filler_words() -> Vec<String> {
    GROUPS
        .lines()
        .filter_map(|l| l.trim().strip_prefix("~filler: "))
        .flat_map(terms)
        .collect()
}

fn module_text(tools: &ToolList, descs: &[(String, String)], module: &str, text: Text) -> String {
    let mut out = descs
        .iter()
        .find(|(m, _)| m == module)
        .map(|(_, d)| d.clone())
        .unwrap_or_default();
    for t in tools.iter().filter(|t| t.module == module) {
        out.push(' ');
        out.push_str(&t.action);
        for p in &t.params {
            out.push(' ');
            out.push_str(&p.name);
        }
        if text == Text::Full {
            out.push(' ');
            out.push_str(
                t.description
                    .split_once(". ")
                    .map_or(&t.description, |h| h.0),
            );
        }
    }
    out
}

/// The stemmed words of every module text, in the module order of the tool list.
fn docs(tools: &ToolList, descs: &[(String, String)], text: Text) -> Vec<(String, Vec<String>)> {
    module_names(tools)
        .into_iter()
        .map(|m| {
            let t = terms(&module_text(tools, descs, &m, text));
            (m, t)
        })
        .collect()
}

/// The words of a request that the router scores. The pairs of a hardware address are not words:
/// `AA` would count for the `aa` of AppArmor. A word of a known shape (an application identifier,
/// an interface name, a device path, a snapshot name, a log file) adds the word of its module that
/// the data file names (`~shape` lines of `data/router-synonyms.txt`).
fn query(request: &str) -> Vec<String> {
    query_by(request, true, &|_, _, _| false)
}

/// [`query`], where a block device path stands for its two nouns (`disk partition`) only when `devices` is true (the router asks for it only when no other module has a real claim on the request, see [`rank`]), and `elsewhere(rest, words, modules)` says that the words `rest` of the request (the
/// identifiers left out) hold a word of a module outside `modules` and no synonym of those inside (the ranking
/// knows the words of every module): a shape of a group then does not score.
fn query_by(request: &str, devices: bool, elsewhere: &dyn Fn(&[String], &[String], &[String]) -> bool) -> Vec<String> {
    // the phrases are matched on the words as typed, stop words included: `up to date`, not `up the date`
    let mut tokens = tokens(
        &raw_words(request)
            .filter(|w| !is_device_address(w))
            .map(|w| {
                if devices && is_block_device(w) {
                    "disk partition".to_string()
                } else if w.contains('/') && !is_block_device(w) {
                    path_words(w)
                } else {
                    w.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    );
    rewrite_phrases(&mut tokens);
    let mut words = terms(&tokens.join(" "));
    let extra = shape_terms(request, &words, elsewhere);
    words.extend(extra);
    words
}

/// The extensions of a configuration file: the kind of a file, not what it is about.
const FILE_EXTENSIONS: [&str; 8] = ["conf", "cfg", "ini", "yaml", "yml", "json", "toml", "txt"];

/// A path as the words it is about: `/etc/nginx/nginx.conf` is `etc nginx nginx`, not also `conf`
/// (a word of the btrbk configuration file of the snapshots module, which with `config` and `etc`
/// outscored `restart` of the services). The path stays one value for the request; only the router
/// reads its pieces. The directories stay: `/etc/apparmor.d` is apparmor by `etc` and `apparmor`
/// together (dropping them cost direct answers).
fn path_words(path: &str) -> String {
    let pieces: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let last = pieces.len().saturating_sub(1);
    pieces
        .iter()
        .enumerate()
        .map(|(i, p)| match p.rsplit_once('.') {
            Some((stem, ext)) if i == last && FILE_EXTENSIONS.contains(&ext.to_lowercase().as_str()) => stem,
            _ => p,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The lowercase words of a text as typed: not stemmed, no stop word left out.
fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// `~phrase up to date: update` lines of the data file: a phrase of the request that means one
/// word (`is it up to date` asks about updates) is replaced by that word. The phrase must stand in
/// the request word for word: a stop word between its words (`up the date`) makes it another phrase.
fn rewrite_phrases(words: &mut Vec<String>) {
    for (phrase, with) in SYNONYMS
        .lines()
        .filter_map(|l| l.strip_prefix("~phrase "))
        .filter_map(|l| l.split_once(": "))
    {
        let (phrase, with) = (tokens(phrase), tokens(with));
        if phrase.is_empty() {
            continue;
        }
        let mut i = 0;
        while i + phrase.len() <= words.len() {
            if words[i..i + phrase.len()] == phrase[..] {
                words.splice(i..i + phrase.len(), with.iter().cloned());
                i += with.len();
            } else {
                i += 1;
            }
        }
    }
}

/// Does `word` (as `raw_words` gives it, leading slashes cut) have the shape called `shape`?
fn has_shape(shape: &str, word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    match shape {
        "flatpak-id" => is_flatpak_id(word),
        "device-address" => is_device_address(word),
        "interface" => {
            ["wlan", "wlp", "wlo", "eth", "enp", "eno", "ens", "wwan"]
                .iter()
                .any(|p| {
                    lower
                        .strip_prefix(p)
                        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
                })
                && lower.chars().all(|c| c.is_ascii_alphanumeric())
        }
        "block-device" => lower.strip_prefix("dev/").is_some_and(|r| {
            ["sd", "nvme", "vd", "mmcblk"]
                .iter()
                .any(|p| r.starts_with(p))
        }),
        // `name.20270105T1200`: a name, a dot, the date and the time (a btrbk snapshot)
        "snapshot-name" => lower.rsplit_once('.').is_some_and(|(name, stamp)| {
            stamp.len() == 13
                && stamp.is_ascii()
                && !name.is_empty()
                && digits(&stamp[..8.min(stamp.len())])
                && stamp.as_bytes()[8] == b't'
                && digits(&stamp[9..])
        }),
        "log-file" => {
            (lower.len() > 4 && lower.ends_with(".log")) || lower.starts_with("var/log/")
        }
        // the name of an AppArmor profile is the path of its program, by dots or by slashes:
        // `usr.bin.foo`, `/usr/bin/foo`, `bin.ping`
        "apparmor-profile" => {
            let parts: Vec<&str> = lower.split(['.', '/']).collect();
            parts.len() >= 2
                && ["usr", "bin", "sbin", "opt", "etc", "snap"].contains(&parts[0])
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_+".contains(c)))
        }
        _ => false,
    }
}

/// The extra words that the shapes in a request score (`~shape name: word` lines). A shape that
/// belongs to a member of a group of alternatives scores only when the request names no other
/// member of that group by a word, and not when the request says nothing of the group but the
/// identifier and speaks of another module: a hardware address is Bluetooth unless `wifi` is in the
/// request, and an identifier with a capital letter is a Flatpak application unless it is asked
/// about as a service or an AppArmor profile.
fn shape_terms(
    request: &str,
    words: &[String],
    elsewhere: &dyn Fn(&[String], &[String], &[String]) -> bool,
) -> Vec<String> {
    let mut out = Vec::new();
    for (shape, term) in SYNONYMS
        .lines()
        .filter_map(|l| l.strip_prefix("~shape "))
        .filter_map(|l| l.split_once(": "))
    {
        if !raw_words(request).any(|w| has_shape(shape, w)) {
            continue;
        }
        let owner = |m: &Member| match shape {
            "flatpak-id" => m.reverse_domain,
            "device-address" => m.device_address,
            _ => false,
        };
        // the words of the identifiers themselves say nothing about the request
        let own: Vec<String> = raw_words(request)
            .filter(|w| has_shape(shape, w))
            .flat_map(terms)
            .collect();
        let rest: Vec<String> = words.iter().filter(|w| !own.contains(w)).cloned().collect();
        let other_named = groups().iter().any(|g| {
            let modules: Vec<String> = g.iter().map(|m| m.module.clone()).collect();
            g.iter().any(owner)
                && (g
                    .iter()
                    .any(|m| !owner(m) && m.words.iter().any(|w| words.contains(w)))
                    // a request that says the manager's own word needs no other reading of its identifier
                    || (!g.iter().any(|m| owner(m) && m.words.iter().any(|w| words.contains(w)))
                        && elsewhere(&rest, words, &modules)))
        }) || (shape == "device-address"
            // the name of a network interface, or the word `mac`, says the address is not Bluetooth, as a word does
            && raw_words(request).any(|w| has_shape("interface", w) || w.eq_ignore_ascii_case("mac")));
        if !other_named {
            out.extend(terms(term));
        }
    }
    out
}

/// The modules (not `none`), best first, with their BM25 scores (k1 1.2, b 0.75). Equal scores
/// keep the module order of the tool list.
///
/// A block device path counts as the words `disk partition` unless another module than disks
/// scores at least [`DEVICE_YIELDS`] on the request without them: `search the logs for /dev/sdb1`
/// is about the logs, the device only names what they are about.
pub fn rank(
    tools: &ToolList,
    descs: &[(String, String)],
    request: &str,
    text: Text,
) -> Vec<(String, f64)> {
    rank_for(tools, descs, request, text, &|_| false)
}

/// [`rank`] with the people of the system: `person` says whether a word is the name of one, so that
/// `alice's password` is the password of a person (the users module) and `github's password` is
/// not. [`rank`] knows no person.
pub fn rank_for(
    tools: &ToolList,
    descs: &[(String, String)],
    request: &str,
    text: Text,
    person: &dyn Fn(&str) -> bool,
) -> Vec<(String, f64)> {
    plain_wins(tools, descs, request, text, person)
        .unwrap_or_else(|| rank_words(tools, descs, request, true, text, person))
}

/// The ranking of the request without the device words, when the request names a block device and
/// another module than disks scores at least [`DEVICE_YIELDS`] on it; `None` when the device words
/// count.
fn plain_wins(
    tools: &ToolList,
    descs: &[(String, String)],
    request: &str,
    text: Text,
    person: &dyn Fn(&str) -> bool,
) -> Option<Vec<(String, f64)>> {
    let plain = query_by(request, false, &|_, _, _| false);
    if plain == query(request) {
        return None;
    }
    let first = rank_words(tools, descs, request, false, text, person);
    let wins = first
        .first()
        .is_some_and(|(m, s)| m != "disks" && *s >= DEVICE_YIELDS);
    wins.then_some(first)
}

/// The score from which another module than disks keeps a request that names a block device.
const DEVICE_YIELDS: f64 = 3.0;

fn rank_words(
    tools: &ToolList,
    descs: &[(String, String)],
    request: &str,
    devices: bool,
    text: Text,
    person: &dyn Fn(&str) -> bool,
) -> Vec<(String, f64)> {
    // the words as typed, stop words too: what stands right next to a word
    let raw: Vec<String> = request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let docs = docs(tools, descs, text);
    let n = docs.len() as f64;
    let avg = docs.iter().map(|d| d.1.len()).sum::<usize>() as f64 / n;
    let senses = senses();
    let query = query_by(request, devices, &|rest, words, group| {
        // a word of the group is one of its synonyms (`install`, `remove`, `newer`); a word of
        // another module is one of its words in the sense the request uses it in
        let of_group = |w: &String| group.iter().any(|m| terms(synonyms(m)).contains(w));
        let of_other = |w: &String| {
            docs.iter().any(|(m, d)| {
                !group.contains(m) && d.contains(w) && !other_sense(&senses, m, w, words, &raw, d, person)
            })
        };
        rest.iter().any(of_other) && !rest.iter().any(of_group)
    });
    // In how many modules a word of the request is a word of the module. A module that holds the
    // word in another sense than this request uses it in is not counted, as it is not scored:
    // `zone` of the time zone does not make the `zone` of a firewall request a commoner word.
    let mut df: HashMap<&str, f64> = HashMap::new();
    for (m, d) in &docs {
        let mut seen: Vec<&str> = d.iter().map(String::as_str).collect();
        seen.sort_unstable();
        seen.dedup();
        for t in seen {
            if !other_sense(&senses, m, t, &query, &raw, d, person) {
                *df.entry(t).or_default() += 1.0;
            }
        }
    }
    // the modules a verb that stands alone counts for: the request has such a verb, and none of
    // its other words is a word of any module (in the sense that module has it)
    let filler = filler_words();
    let only: Option<Vec<&str>> = alone_verbs().into_iter().find_map(|(members, verbs)| {
        let (alone, rest): (Vec<&String>, Vec<&String>) =
            query.iter().partition(|q| verbs.contains(q));
        let rest = rest.into_iter().filter(|q| !filler.contains(q));
        let named = |q: &&String| {
            docs.iter()
                .any(|(m, d)| d.contains(*q) && !other_sense(&senses, m, q, &query, &raw, d, person))
        };
        (!alone.is_empty() && !rest.into_iter().any(|q| named(&q))).then_some(members)
    });
    let mut scored: Vec<(String, f64)> = docs
        .iter()
        .map(|(m, d)| {
            let score = query
                .iter()
                .filter(|q| !other_sense(&senses, m, q, &query, &raw, d, person))
                .filter(|q| only.is_none() || !filler.contains(q))
                .filter(|_| only.as_ref().is_none_or(|ms| ms.contains(&m.as_str())))
                .map(|q| {
                    let tf = d.iter().filter(|t| *t == q).count() as f64;
                    let df = df.get(q.as_str()).copied().unwrap_or(0.0);
                    let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                    idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * d.len() as f64 / avg))
                })
                .sum();
            (m.clone(), score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored
}

/// Step one's prompt: its lines `module: description` are what the router reads for each module.
pub const STEP1: &str = include_str!("../../../data/prompts/step1.txt");

/// Modules that are alternatives of one another (`data/router-groups.txt`), compiled in.
const GROUPS: &str = include_str!("../../../data/router-groups.txt");

/// One alternative of a group: the words and shapes that tell it apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub module: String,
    /// Stemmed cue words.
    pub words: Vec<String>,
    /// The cue words that are the manager's own name (`=apk`), a subset of `words`.
    pub names: Vec<String>,
    pub reverse_domain: bool,
    pub flake_reference: bool,
    pub device_address: bool,
}

/// The groups of the data file, each a list of members.
pub fn groups() -> Vec<Vec<Member>> {
    let mut out: Vec<Vec<Member>> = Vec::new();
    for line in GROUPS.lines().map(str::trim).filter(|l| {
        !l.is_empty()
            && !l.starts_with('#')
            && !l.starts_with("~alone:")
            && !l.starts_with("~filler:")
            && !l.starts_with("~state:")
    }) {
        if line.starts_with('[') {
            out.push(Vec::new());
        } else if let (Some((module, cues)), Some(group)) = (line.split_once(": "), out.last_mut())
        {
            let mut member = Member {
                module: module.to_string(),
                words: Vec::new(),
                names: Vec::new(),
                reverse_domain: false,
                flake_reference: false,
                device_address: false,
            };
            for cue in cues.split_whitespace() {
                match cue {
                    "~reverse-domain" => member.reverse_domain = true,
                    "~flake-reference" => member.flake_reference = true,
                    "~device-address" => member.device_address = true,
                    name if name.starts_with('=') => {
                        let stems = terms(&name[1..]);
                        member.names.extend(stems.iter().cloned());
                        member.words.extend(stems);
                    }
                    word => member.words.extend(terms(word)),
                }
            }
            group.push(member);
        }
    }
    out
}

/// Words of a request as typed, with the punctuation around them cut off but the dots, hashes and
/// colons inside them kept (identifiers and references are not split the way router words are).
fn raw_words(request: &str) -> impl Iterator<Item = &str> {
    request
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '#'))
        .filter(|w| !w.is_empty())
}

/// `org.gnome.Gimp`: three or more dot separated parts, the first lowercase letters, every other
/// part starting with a letter and made of letters, digits, `_` and `-`.
fn is_reverse_domain(word: &str) -> bool {
    let parts: Vec<&str> = word.split('.').collect();
    parts.len() >= 3
        && parts[0].chars().all(|c| c.is_ascii_lowercase())
        && parts.iter().all(|p| {
            p.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// A reverse-domain identifier that names an application and not a host: the first label is a
/// usual top-level label (`org`, `com`, `io`, `net`, `dev`, `app`) or the last label has a capital
/// letter, and the last label is not itself a top-level label (`app.example.com` is a host).
fn is_flatpak_id(word: &str) -> bool {
    let last = word.rsplit('.').next().unwrap_or("");
    is_reverse_domain(word)
        && !["com", "org", "net", "io", "dev", "app", "edu", "gov"].contains(&last)
        && (["org", "com", "io", "net", "dev", "app"].contains(&word.split('.').next().unwrap_or(""))
            || last.chars().any(|c| c.is_ascii_uppercase()))
}

/// `AA:BB:CC:00:11:22`: the hardware address of a Bluetooth device, six pairs of hexadecimal digits separated by colons.
fn is_device_address(word: &str) -> bool {
    let parts: Vec<&str> = word.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// `/dev/sdb1`, `/dev/nvme0n1p2`, `/dev/vda`, `/dev/mmcblk0p1`, `/dev/loop3`: a disk or a partition. The
/// router reads it as the words `disk partition`, the argument nouns of mount, unmount and format.
fn is_block_device(word: &str) -> bool {
    let Some(name) = word.trim_start_matches('/').strip_prefix("dev/") else {
        return false;
    };
    // every run of digits becomes one `0`: `nvme0n1p2` is `nvme0n0p0`
    let mut shape = String::new();
    for c in name.chars() {
        if !(c.is_ascii_digit() && shape.ends_with('0')) {
            shape.push(if c.is_ascii_digit() { '0' } else { c });
        }
    }
    let lettered = |p: &str| {
        shape
            .strip_prefix(p)
            .map(|r| r.strip_suffix('0').unwrap_or(r))
            .is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_lowercase()))
    };
    lettered("sd")
        || lettered("vd")
        || ["nvme0n0", "nvme0n0p0", "mmcblk0", "mmcblk0p0", "loop0"].contains(&shape.as_str())
}

/// `nixpkgs#hello`, `.#app`, `github:owner/repo`, `path:./x`, `git+https://...`.
fn is_flake_reference(word: &str) -> bool {
    word.contains('#')
        || [
            "github:",
            "gitlab:",
            "flake:",
            "path:",
            "git+",
            "sourcehut:",
        ]
        .iter()
        .any(|p| word.starts_with(p))
}

/// Does the request tell this member apart from the others of its group?
fn has_cue(member: &Member, request: &str, request_terms: &[String]) -> bool {
    member.words.iter().any(|w| request_terms.contains(w))
        || (member.reverse_domain && raw_words(request).any(is_reverse_domain))
        || (member.flake_reference && raw_words(request).any(is_flake_reference))
        || (member.device_address && raw_words(request).any(is_device_address))
}

/// When a request that fits several modules is answered with a question instead of a pick.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AskRule {
    /// Never ask (the router before this rule).
    #[default]
    Off,
    /// The modules scoring at least `ratio` times the best score all belong to one group of
    /// `data/router-groups.txt`, there are two or more of them, the best score is at least `floor`
    /// and the request has no cue of any member: ask among the whole group.
    Group {
        ratio: f64,
        floor: f64,
        members: f64,
    },
    /// Whatever the modules: two or three modules scoring at least `ratio` times the best score
    /// (best score at least `floor`): ask among them.
    Numeric { ratio: f64, floor: f64 },
}

impl AskRule {
    /// `off`, `group:<ratio>:<floor>[:<member ratio>]` or `numeric:<ratio>:<floor>`.
    pub fn parse(spec: &str) -> Result<AskRule, String> {
        let mut it = spec.split(':');
        let kind = it.next().unwrap_or("");
        if kind == "off" && it.next().is_none() {
            return Ok(AskRule::Off);
        }
        let mut number = |what: &str| {
            it.next()
                .and_then(|v| v.parse::<f64>().ok())
                .ok_or_else(|| format!("--router-ask {kind}:<ratio>:<floor> needs a {what}"))
        };
        let (ratio, floor) = (number("ratio")?, number("floor")?);
        let members = match it.next() {
            Some(v) => v.parse::<f64>().map_err(|_| format!("--router-ask group member ratio is a number, not {v}"))?,
            None => ratio,
        };
        match kind {
            "group" => Ok(AskRule::Group { ratio, floor, members }),
            "numeric" => Ok(AskRule::Numeric { ratio, floor }),
            other => Err(format!(
                "--router-ask takes off, group or numeric, not {other}"
            )),
        }
    }

    /// `off`, `group(0.8,1)`, `numeric(0.8,1)`: how the run header names the rule.
    pub fn name(&self) -> String {
        match self {
            AskRule::Off => "off".into(),
            AskRule::Group { ratio, floor, members } => format!("group({ratio},{floor},{members})"),
            AskRule::Numeric { ratio, floor } => format!("numeric({ratio},{floor})"),
        }
    }
}

/// What the router says about one request.
#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    Module(String, f64),
    /// The best score is under the threshold.
    Decline(f64),
    /// The request does not say which of these modules it means (sorted).
    AskModule(Vec<String>),
}

/// The modules to ask about, when `rule` says to ask for this request.
pub fn ask_set(rule: AskRule, ranked: &[(String, f64)], request: &str) -> Option<Vec<String>> {
    let best = ranked.first()?.1;
    let near = |ratio: f64| -> Vec<&str> {
        ranked
            .iter()
            .filter(|r| r.1 >= ratio * best)
            .map(|r| r.0.as_str())
            .collect()
    };
    match rule {
        AskRule::Off => None,
        AskRule::Numeric { ratio, floor } => {
            let close = near(ratio);
            (best >= floor && (2..=3).contains(&close.len())).then(|| {
                let mut close: Vec<String> = close.into_iter().map(String::from).collect();
                close.sort();
                close
            })
        }
        AskRule::Group { floor, members, .. } => {
            let request_terms = terms(request);
            groups().into_iter().find_map(|group| {
                let score = |m: &str| ranked.iter().find(|r| r.0 == m).map_or(0.0, |r| r.1);
                let g = group.iter().map(|m| score(&m.module)).fold(0.0, f64::max);
                // a module outside the group above its best member keeps the request
                if g < floor || best > g {
                    return None;
                }
                let near = group
                    .iter()
                    .filter(|m| score(&m.module) >= members * g)
                    .count();
                if near < 2 || group.iter().any(|m| has_cue(m, request, &request_terms)) {
                    return None;
                }
                let mut all: Vec<String> = group.into_iter().map(|m| m.module).collect();
                all.sort();
                Some(all)
            })
        }
    }
}

/// The one member of a group the request has a cue of, when the modules scoring at least `ratio`
/// times the best score (two or more, best score at least `floor`) all belong to that group: the
/// cue tells the alternatives apart, so the scores do not have to. `None` when no member or more
/// than one has a cue, and under any rule but [`AskRule::Group`].
pub fn cued_member(rule: AskRule, ranked: &[(String, f64)], request: &str) -> Option<String> {
    let AskRule::Group { ratio, floor, .. } = rule else {
        return None;
    };
    let best = ranked.first()?.1;
    let close: Vec<&str> = ranked
        .iter()
        .filter(|r| r.1 >= ratio * best)
        .map(|r| r.0.as_str())
        .collect();
    let request_terms = terms(request);
    if let Some(module) = named_member(ranked, best, ratio, &request_terms) {
        return Some(module);
    }
    if best < floor || close.len() < 2 {
        return None;
    }
    let group = groups()
        .into_iter()
        .find(|g| close.iter().all(|m| g.iter().any(|x| x.module == *m)))?;
    let mut cued = group
        .into_iter()
        .filter(|m| has_cue(m, request, &request_terms));
    let only = cued.next()?;
    cued.next().is_none().then_some(only.module)
}

/// The score under which a request is out of scope when the router declines it (the default of
/// `Params::oos_floor` of the dialogue, 3.0): a manager's name alone does not place a request that
/// scores less, as it cannot place a request the scores decline.
pub const OUT_OF_SCOPE_FLOOR: f64 = 3.0;

/// The share of the best score a package manager's name needs when the best module is outside the
/// package group: the name then has to be nearly as good, not just about as good.
const OUTSIDE_RATIO: f64 = 0.95;

/// The one member of any group whose own name the request says (`alpine`, `nixpkgs`), when it scores
/// at least [`OUT_OF_SCOPE_FLOOR`] and at least `ratio` times the best score: the name decides
/// whatever other modules are close, unless the best module is outside the member's group and the
/// request says its name or one of its synonyms (`show the firewall rules for flatpak` is the
/// firewall's, `format the disk that has the nix store` is the disks'). `None` when no member or more
/// than one is named.
fn named_member(
    ranked: &[(String, f64)],
    best: f64,
    ratio: f64,
    request_terms: &[String],
) -> Option<String> {
    let groups = groups();
    let mut named = groups
        .iter()
        .flatten()
        .filter(|m| m.names.iter().any(|w| request_terms.contains(w)));
    let only = named.next()?;
    if named.next().is_some() {
        return None;
    }
    let score = ranked.iter().find(|r| r.0 == only.module)?.1;
    let better = ranked.first().map(|b| b.0.as_str()).filter(|b| {
        !groups
            .iter()
            .any(|g| g.iter().any(|m| m.module == only.module) && g.iter().any(|m| m.module == *b))
    });
    let claimed = better.is_some_and(|b| {
        // the best module holds the manager's name in a word sense of its own (`config +apk`)
        senses().iter().any(|s| s.module == b && s.kind != Kind::Blocks && only.names.contains(&s.word))
            ||
        terms(b)
            .into_iter()
            .chain(terms(synonyms(b)))
            .any(|w| request_terms.contains(&w))
    });
    // a best module outside the group needs a much closer score to lose the request to the name
    let needed = if better.is_some() { ratio.max(OUTSIDE_RATIO) } else { ratio };
    (score >= OUT_OF_SCOPE_FLOOR && score >= needed * best && !claimed).then(|| only.module.clone())
}

/// Did the name of a package manager place this request (see [`named_member`])? The name skips the
/// threshold, so a request it places under the threshold has no score behind it but the name.
pub fn name_placed(rule: AskRule, ranked: &[(String, f64)], request: &str) -> bool {
    let AskRule::Group { ratio, .. } = rule else {
        return false;
    };
    let best = ranked.first().map_or(0.0, |r| r.1);
    named_member(ranked, best, ratio, &terms(request)).is_some()
}

/// The router's decision for one request: the ask when `rule` says so; the member of a group the
/// request has a cue of ([`cued_member`]); else the best module, or a decline when its score is
/// under `threshold`. `ranked` comes from [`rank`].
pub fn decide(ranked: &[(String, f64)], request: &str, threshold: f64, rule: AskRule) -> Route {
    if let Some(modules) = ask_set(rule, ranked, request) {
        return Route::AskModule(modules);
    }
    if let Some(module) = cued_member(rule, ranked, request) {
        let score = ranked.iter().find(|r| r.0 == module).map_or(0.0, |r| r.1);
        return Route::Module(module, score);
    }
    let (module, score) = ranked[0].clone();
    if score < threshold {
        Route::Decline(score)
    } else {
        Route::Module(module, score)
    }
}

/// The second reading as a module vote for a request the router declined: when the router's best
/// module has a score at all and the first two actions of the embedding ranking both belong to it
/// (`embedding`: the modules of the ranked actions, best first), the request goes to that module.
/// Any other route is returned as it is. Measured in docs/designs/routed-strategy.md ("Router,
/// 2026-11-24"): with one agreeing action instead of two, a wrong module came through.
pub fn second_vote(route: Route, ranked: &[(String, f64)], embedding: &[&str]) -> Route {
    match (&route, ranked.first(), embedding) {
        (Route::Decline(score), Some((module, _)), [first, second, ..])
            if *score > 0.0 && first == module && second == module =>
        {
            Route::Module(module.clone(), *score)
        }
        _ => route,
    }
}

/// The family rescue for a request the router declined and the second vote left alone: when the
/// modules of the first three embedding actions all belong to one group, one member scores at least
/// the ask floor (a lexical hit agrees with the embedding) and the request has no cue of any
/// member, the whole group is the question. `None` under any rule but [`AskRule::Group`], with
/// fewer than three embedding actions, or when the reading points outside one family.
pub fn family_vote(
    rule: AskRule,
    ranked: &[(String, f64)],
    embedding: &[&str],
    request: &str,
) -> Option<Vec<String>> {
    let AskRule::Group { floor, .. } = rule else {
        return None;
    };
    let first3 = embedding.get(..3)?;
    let group = groups()
        .into_iter()
        .find(|g| first3.iter().all(|m| g.iter().any(|x| x.module == *m)))?;
    let score_of = |m: &str| ranked.iter().find(|r| r.0 == m).map_or(0.0, |r| r.1);
    if !group.iter().any(|m| score_of(&m.module) >= floor) {
        return None;
    }
    let request_terms = terms(request);
    if group.iter().any(|m| has_cue(m, request, &request_terms)) {
        return None;
    }
    let mut all: Vec<String> = group.into_iter().map(|m| m.module).collect();
    all.sort();
    Some(all)
}

/// The words that ask to see something and name nothing (`~asking:` line of the synonyms file),
/// stemmed. `show`, `what`, `is`, `are`, `do` and `have` are stop words already.
fn asking() -> Vec<String> {
    SYNONYMS
        .lines()
        .find_map(|l| l.strip_prefix("~asking: "))
        .map(terms)
        .unwrap_or_default()
}

/// The words of a request that say what it is about: its scored words less the asking words. A
/// block device path stands for its two nouns only when the router counts them too ([`rank`]): a
/// short request about the logs or the snapshots of a device is about those, not about the disks.
fn content(tools: &ToolList, request: &str) -> Vec<String> {
    let descs = descriptions(STEP1, tools);
    content_of(request, plain_wins(tools, &descs, request, Text::Full, &|_| false).is_none())
}

fn content_of(request: &str, devices: bool) -> Vec<String> {
    let asking = asking();
    let mut words = query_by(request, devices, &|_, _, _| false);
    words.retain(|w| !asking.contains(w));
    words
}

/// The read that takes no required value and whose own name the request is: every word of the
/// action's name is in the request, and the request has no word beyond that name and the name of
/// its module (asking words and stop words aside, words stemmed). `list users` and `users` are
/// `list_users`, `nix generations` and `generations` are `generations_nix` of `packages_nix`,
/// `capabilities` is `list` of `capabilities` (an action whose name is only an asking word is named by its module). `None`
/// when no such read or more than one fits.
pub fn named_read<'a>(tools: &'a ToolList, request: &str) -> Option<&'a toolgen::Tool> {
    let asking = asking();
    let words = content(tools, request);
    if words.is_empty() {
        return None;
    }
    let mut fits = tools.iter().filter(|t| {
        if !t.read_only || t.params.iter().any(|p| p.required) {
            return false;
        }
        let module = name_words(&t.module);
        // the everyday name of the module is its own name: `configuration` is `config`
        let mut have = words.clone();
        if module.iter().any(|m| words.contains(m)) {
            have.extend(terms(&t.module));
        }
        // an older name of the action names it too: `generations` is still `generations_nix`
        std::iter::once(&t.action).chain(&t.aliases).any(|n| {
            let mut name = terms(n);
            name.retain(|w| !asking.contains(w));
            if name.is_empty() {
                name.clone_from(&module);
            }
            name.iter().all(|w| have.contains(w))
                && words.iter().all(|w| name.contains(w) || module.contains(w))
        })
    });
    let only = fits.next()?;
    fits.next().is_none().then_some(only)
}

/// The words a yes or no question about a state may hold besides the module and the read's own
/// sentence (`~state:` line of the groups file), stemmed.
fn state_words() -> Vec<String> {
    GROUPS
        .lines()
        .find_map(|l| l.trim().strip_prefix("~state: "))
        .map(terms)
        .unwrap_or_default()
}

/// The status read a state question asks for: the request opens with a question word (`is`,
/// `are`, `does`, `do`, `which`, `what`), names one module, and every other content word is a word
/// of that module's name, of the sentence of its read, or a state word (`on`, `enabled`,
/// `running`). The module has exactly one read whose name is or ends in `status`, taking no
/// required value. Imperatives never open with a question word. `None` otherwise.
pub fn status_question<'a>(tools: &'a ToolList, request: &str) -> Option<&'a toolgen::Tool> {
    let first = raw_words(request).next()?.to_lowercase();
    if !["is", "are", "does", "do", "which", "what"].contains(&first.as_str()) {
        return None;
    }
    let words = content(tools, request);
    let state = state_words();
    let mut fits = tools.iter().filter(|t| {
        let reads = |m: &&toolgen::Tool| {
            m.module == t.module
                && m.read_only
                && m.params.iter().all(|p| !p.required)
                && (m.action == "status" || m.action.ends_with("_status"))
        };
        if !reads(&t) || tools.iter().filter(reads).count() != 1 {
            return false;
        }
        let module = name_words(&t.module);
        let own = terms(&format!("{} {}", t.action, t.description));
        words.iter().any(|w| module.contains(w))
            && words
                .iter()
                .all(|w| module.contains(w) || own.contains(w) || state.contains(w))
    });
    let only = fits.next()?;
    fits.next().is_none().then_some(only)
}

/// The most content words a request may have to be routed by the name of its module.
const NAMED_MODULE_WORDS: usize = 3;

/// The words of a module that are its everyday name: its own name, and the words its `~name
/// module: word word` line of the synonyms file gives (`configuration` is the name of `config`, as
/// `users` is of `users`). A word written twice on the module's line only weighs more in the score:
/// `computer` and `shutdown` count double for the system module and are no names of it.
fn name_words(module: &str) -> Vec<String> {
    let mut out = terms(module);
    let line = SYNONYMS.lines().find_map(|l| {
        l.strip_prefix("~name ")
            .and_then(|r| r.strip_prefix(module))
            .and_then(|r| r.strip_prefix(": "))
    });
    for w in line.map(terms).unwrap_or_default() {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

/// The one module a short request names: one of its content words (at most three) is a word of
/// the name of exactly one module (`users`, `nix` of `packages_nix`; `packages` names three
/// modules and so none). `None` when no module or more than one is named.
fn named_module(tools: &ToolList, request: &str) -> Option<String> {
    let words = content(tools, request);
    if words.is_empty() || words.len() > NAMED_MODULE_WORDS {
        return None;
    }
    let names: Vec<(String, Vec<String>)> = module_names(tools)
        .into_iter()
        .map(|m| {
            let t = name_words(&m);
            (m, t)
        })
        .collect();
    let own = |w: &String| names.iter().filter(|(_, t)| t.contains(w)).count() == 1;
    let mut named = names
        .iter()
        .filter(|(_, t)| t.iter().any(|w| own(w) && words.contains(w)))
        .map(|(m, _)| m);
    let only = named.next()?;
    named.next().is_none().then(|| only.clone())
}

/// The lowercase words of a request as it was typed, trimmed of punctuation.
pub fn request_words(request: &str) -> Vec<String> {
    request
        .to_lowercase()
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether a cue word of the choice value `v` of `arg` is among these words.
pub fn cued_choice(arg: &crate::catalog::ArgInfo, v: &serde_json::Value, words: &[String]) -> bool {
    match &arg.kind {
        crate::catalog::Kind::Choice(cs) => cs
            .iter()
            .filter(|c| &c.value == v)
            .any(|c| c.cues.iter().any(|w| words.contains(w))),
        _ => false,
    }
}

/// Whether a short request names the module `module` by a value the system lists: a word is a
/// listed value of a list-backed argument of a non-destructive action of that module, and another
/// word is a cue of a choice value of the same action (`restart sshd` names `services` when the
/// machine lists `sshd`). The cue is looked for first, so no list is read for a request without
/// one. False for a list that cannot be read.
pub fn named_by_list(
    cat: &crate::catalog::Catalog,
    lists: &dyn crate::lists::SystemLists,
    module: &str,
    request: &str,
) -> bool {
    let n = content_of(request, true).len();
    if n == 0 || n > NAMED_MODULE_WORDS {
        return false;
    }
    let words = request_words(request);
    // a request that says more than the change (`restart sshd tomorrow`) is still named here; the
    // grammar of a certain request keeps it from being certain (`order::order`)
    cat.actions()
        .iter()
        .filter(|a| a.module == module && !a.destructive)
        .filter(|a| {
            a.args.iter().any(|x| match &x.kind {
                crate::catalog::Kind::Choice(cs) => {
                    cs.iter().any(|c| c.cues.iter().any(|w| words.contains(w)))
                }
                _ => false,
            })
        })
        .any(|a| {
            a.args.iter().filter_map(|x| x.list.as_ref()).any(|key| {
                let entries = lists.entries(key).unwrap_or_default();
                words
                    .iter()
                    .any(|w| entries.iter().any(|e| e.name.to_lowercase() == *w))
            })
        })
}

/// The easy case, for a request the scores decline: it goes to the router's best module when it is
/// the name of a read of that module ([`named_read`]), or is short and names that module and no
/// other ([`named_module`]), or names a value the system lists next to a cue of a choice of that
/// module ([`named_by_list`], `by_list` is asked, with that module, only for a declined request). Any
/// other route is returned as it is, and so is a request whose best module is not the one named.
/// Measured in docs/designs/routed-strategy.md ("Easy requests").
pub fn easy(
    route: Route,
    ranked: &[(String, f64)],
    tools: &ToolList,
    request: &str,
    by_list: impl FnOnce(&str) -> bool,
) -> Route {
    let (Route::Decline(score), Some((best, _))) = (&route, ranked.first()) else {
        return route;
    };
    let named = named_read(tools, request).is_some_and(|t| t.module == *best)
        || named_module(tools, request).as_ref() == Some(best)
        || by_list(best);
    if *score > 0.0 && named {
        Route::Module(best.clone(), *score)
    } else {
        route
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cued_member, decide, family_vote, is_device_address, is_flake_reference, is_reverse_domain,
        rank, second_vote, terms, AskRule, Route, Text, STEP1,
    };

    const RULE: AskRule = AskRule::Group {
        ratio: 0.7,
        floor: 1.0,
        members: 0.65,
    };

    fn ranked(scores: &[(&str, f64)]) -> Vec<(String, f64)> {
        scores.iter().map(|(m, s)| (m.to_string(), *s)).collect()
    }

    /// The three package modules score alike and the request names a Flatpak application: the
    /// identifier decides, where the scores alone gave the first module or a decline.
    #[test]
    fn a_name_picks_its_member_among_outside_modules() {
        let close = ranked(&[
            ("disks", 4.3),
            ("packages_apk", 4.2),
            ("snapshots", 4.0),
            ("packages_nix", 1.0),
        ]);
        let request = "drop blorptool from alpine";
        assert_eq!(
            cued_member(RULE, &close, request).as_deref(),
            Some("packages_apk")
        );
        assert_eq!(
            decide(&close, request, 4.5, RULE),
            Route::Module("packages_apk".into(), 4.2)
        );
        // an outside module far above the member keeps the request
        let far = ranked(&[("disks", 7.0), ("packages_nix", 4.0)]);
        assert_eq!(cued_member(RULE, &far, "nix disks"), None);
        // an ordinary-word cue is not a name
        let profile = ranked(&[("disks", 4.3), ("packages_nix", 4.2), ("snapshots", 4.0)]);
        assert_eq!(cued_member(RULE, &profile, "drop the profile"), None);
        // two names: no pick
        let two = ranked(&[("disks", 4.3), ("packages_nix", 4.2), ("packages_apk", 4.2)]);
        assert_eq!(cued_member(RULE, &two, "apk and nix"), None);
    }

    #[test]
    fn a_cue_picks_its_member_of_a_group() {
        let close = ranked(&[
            ("packages_apk", 1.4),
            ("packages_flatpak", 1.2),
            ("packages_nix", 1.1),
            ("users", 0.0),
        ]);
        let request = "uninstall org.videolan.VLC";
        assert_eq!(
            cued_member(RULE, &close, request).as_deref(),
            Some("packages_flatpak")
        );
        assert_eq!(
            decide(&close, request, 4.5, RULE),
            Route::Module("packages_flatpak".into(), 1.2)
        );
        // no cue: the question; cues of two members, or a module outside the group as close: the scores
        assert!(matches!(
            decide(&close, "uninstall vlc", 4.5, RULE),
            Route::AskModule(_)
        ));
        assert_eq!(cued_member(RULE, &close, "apk or flatpak"), None);
        let outside = ranked(&[("users", 1.4), ("packages_flatpak", 1.2)]);
        assert_eq!(cued_member(RULE, &outside, request), None);
        assert_eq!(decide(&outside, request, 4.5, RULE), Route::Decline(1.4));
        assert_eq!(cued_member(AskRule::Off, &close, request), None);
        // under the floor of the rule nothing is picked
        let low = ranked(&[("packages_apk", 0.9), ("packages_flatpak", 0.8)]);
        assert_eq!(cued_member(RULE, &low, request), None);
    }

    /// Package managers score 7.4, 5.0 and 3.9 and the request names none: the question goes to
    /// the whole group, where the 0.7 ratio of the best member alone left the first one routed.
    /// A module outside the group above the best member keeps the request; a manager's cue never asks.
    #[test]
    fn the_group_is_asked_by_its_own_scores() {
        let spread = ranked(&[
            ("packages_apk", 7.4),
            ("packages_flatpak", 5.0),
            ("packages_nix", 3.9),
            ("disks", 6.0),
        ]);
        assert_eq!(
            decide(&spread, "list the packages that lag behind", 4.5, RULE),
            Route::AskModule(vec![
                "packages_apk".into(),
                "packages_flatpak".into(),
                "packages_nix".into()
            ])
        );
        let above = ranked(&[
            ("disks", 8.0),
            ("packages_apk", 7.4),
            ("packages_flatpak", 5.0),
        ]);
        assert_eq!(
            decide(&above, "list the packages that lag behind", 4.5, RULE),
            Route::Module("disks".into(), 8.0)
        );
        assert_eq!(
            decide(&spread, "list the apk packages that lag behind", 4.5, RULE),
            Route::Module("packages_apk".into(), 7.4)
        );
    }

    fn route(request: &str) -> Route {
        let tools = crate::catalog::builtin_tools();
        let descs = super::descriptions(STEP1, &tools);
        decide(
            &rank(&tools, &descs, request, Text::Full),
            request,
            4.5,
            RULE,
        )
    }

    fn score(request: &str, module: &str) -> f64 {
        let tools = crate::catalog::builtin_tools();
        let descs = super::descriptions(STEP1, &tools);
        let ranked = rank(&tools, &descs, request, Text::Full);
        ranked.iter().find(|r| r.0 == module).unwrap().1
    }

    fn packages() -> Route {
        Route::AskModule(vec![
            "packages_apk".into(),
            "packages_flatpak".into(),
            "packages_nix".into(),
        ])
    }

    fn packages_list() -> Vec<String> {
        vec![
            "packages_apk".into(),
            "packages_flatpak".into(),
            "packages_nix".into(),
        ]
    }

    /// A noun that says where (`system`, `computer`) is not the thing: next to an alone verb and a
    /// name no module holds the request is still about a package; next to a verb that is not alone
    /// the noun reaches its module as before.
    #[test]
    fn a_place_noun_does_not_block_the_alone_verb() {
        for request in [
            "add zorblax to this system",
            "add ncdu to this system",
            "install zorblax on this computer",
        ] {
            assert_eq!(route(request), packages(), "{request}");
            assert_eq!(score(request, "printers"), 0.0, "{request}");
        }
        assert!(matches!(route("restart the computer"), Route::Module(m, _) if m == "system"));
    }

    /// `device` and `machine` say what, not where: bluetooth devices, scanners, disks. Next to a verb
    /// that stands alone they are still words of those modules, so the request is not a package
    /// request and not under the out-of-scope floor.
    #[test]
    fn device_and_machine_are_not_place_nouns() {
        for request in [
            "remove this device",
            "delete the device",
            "check the device",
            "check the machine",
        ] {
            assert!(
                !matches!(route(request), Route::AskModule(m) if m == packages_list()),
                "{request}"
            );
            let best = rank(
                &crate::catalog::builtin_tools(),
                &super::descriptions(STEP1, &crate::catalog::builtin_tools()),
                request,
                Text::Full,
            )[0]
            .1;
            assert!(best >= 3.0, "{request}: {best}");
        }
    }

    /// `zone` is a word of the firewall, `time zone` is not a firewall matter; `mode` is a word of
    /// AppArmor, `dark mode` is the theme. A tester asked for the time zone and was offered five
    /// firewall actions.
    /// A device path names what a request is about; it does not outweigh the real subject of the
    /// request (the logs, the snapshots) with the two nouns it stands for.
    #[test]
    fn a_device_path_does_not_outweigh_the_subject_of_the_request() {
        for r in [
            "search the logs for /dev/sdb1",
            "show kernel errors about /dev/sda",
            "show dmesg messages for /dev/nvme0n1",
        ] {
            assert!(matches!(route(r), Route::Module(m, _) if m == "logs"), "{r}");
        }
        for r in ["back up /dev/sda to a snapshot", "snapshot the volume on /dev/sdb1"] {
            assert!(!matches!(route(r), Route::Module(m, _) if m == "disks"), "{r}");
        }
        for r in ["unmount /dev/sdb1", "format /dev/sdb1"] {
            assert!(matches!(route(r), Route::Module(m, _) if m == "disks"), "{r}");
        }
    }

    /// `remove` and `delete` count for the users module next to a group too.
    #[test]
    fn removing_a_group_is_a_matter_of_the_users_module() {
        for r in [
            "remove bob from the docker group",
            "remove group docker",
            "delete group docker",
            "remove the group developers",
            "delete group staff",
        ] {
            assert!(matches!(route(r), Route::Module(m, _) if m == "users"), "{r}");
        }
    }

    #[test]
    fn a_word_inside_a_phrase_of_another_sense_scores_nothing() {
        assert_eq!(score("what time zone am I in", "firewall"), 0.0);
        // since ursine can set the time zone it is a matter of the system module, never of the firewall
        assert!(matches!(route("what time zone am I in"), Route::Module(m, _) if m == "system"));
        assert!(score("which zone is the default one", "firewall") > 3.0);
        assert!(
            matches!(route("make public the default firewall zone"), Route::Module(m, _) if m == "firewall")
        );
        assert!(matches!(route("switch to dark mode"), Route::Module(m, _) if m == "theming"));
        assert!(
            score("set the profile to complain mode", "apparmor") > score("dark mode", "apparmor")
        );
        // the phrase is matched on the stemmed words, in their order
        assert_eq!(score("time zones", "firewall"), 0.0);
        assert!(score("zone time", "firewall") > 0.0);
    }

    /// `service` belongs to the firewall only next to a firewall word: alone it is a system
    /// service. `what services failed?` was declined, the two modules 0.11 apart.
    #[test]
    fn a_word_counts_for_a_module_only_in_company() {
        assert!(matches!(route("what services failed?"), Route::Module(m, _) if m == "services"));
        assert_eq!(score("the sshd service", "firewall"), 0.0);
        assert!(score("the sshd service", "services") > 0.0);
        assert!(matches!(route("allow the http service"), Route::Module(m, _) if m == "firewall"));
        assert!(score("allow the http service", "firewall") > score("allow http", "firewall"));
        // a generic verb of the wireless modules needs their thing: nothing serves the volume
        assert!(matches!(route("turn up the volume"), Route::Decline(_)));
        assert!(matches!(
            route("turn the wireless off"),
            Route::AskModule(_)
        ));
    }

    /// A verb that many modules share and a name no word list holds: the request is about a
    /// package, and which package manager is the question. `remove firefox` and `update
    /// everything` were declined with "ursine has no action for that".
    #[test]
    fn a_verb_alone_counts_for_its_family_only() {
        for request in [
            "remove firefox",
            "delete firefox",
            "get rid of firefox",
            "update everything",
            "update firefox",
            "check for updates",
            "are there any updates",
            "uninstall firefox",
            "upgrade all packages",
        ] {
            assert_eq!(route(request), packages(), "{request}");
        }
        assert_eq!(score("remove firefox", "scanners"), 0.0);
        // another word of the request names a module: the verb counts everywhere, as before
        assert!(score("remove the scanner", "scanners") > 5.0);
        assert!(matches!(route("delete old snapshots"), Route::Module(m, _) if m == "snapshots"));
        assert!(
            matches!(route("remove the printer office"), Route::Module(m, _) if m == "printers")
        );
        // a cue of one member still decides inside the family
        assert!(
            matches!(route("remove org.mozilla.firefox"), Route::Module(m, _) if m == "packages_flatpak")
        );
        // no verb of the list: nothing is asked
        assert!(matches!(route("firefox"), Route::Decline(_)));
    }

    /// A near tie between package managers, the best one winning only through a description word, is
    /// asked, not shown as certain (ratio 0.65 of the shipped parameters).
    #[test]
    fn a_near_tie_in_the_packages_family_is_asked() {
        let ranked = vec![
            ("packages_nix".to_string(), 7.43),
            ("packages_apk".to_string(), 5.04),
            ("packages_flatpak".to_string(), 3.95),
        ];
        let rule = crate::dialogue::Params::default().ask;
        assert_eq!(
            decide(&ranked, "show the available updates", 4.5, rule),
            packages()
        );
    }

    /// A module of another group scoring just inside the band does not hide the packages question:
    /// the lower ratio asks everything the higher one asked.
    #[test]
    fn an_outside_module_in_the_band_does_not_hide_the_group() {
        let ranked = vec![
            ("packages_nix".to_string(), 5.13),
            ("packages_apk".to_string(), 4.9),
            ("packages_flatpak".to_string(), 4.0),
            ("system".to_string(), 3.4),
        ];
        let rule = crate::dialogue::Params::default().ask;
        assert_eq!(
            decide(&ranked, "bring every package up to date", 4.5, rule),
            packages()
        );
        // an outside module above the group's best member keeps the request (the rule of the group's own scores)
        let ranked = vec![
            ("system".to_string(), 5.3),
            ("packages_nix".to_string(), 5.13),
            ("packages_apk".to_string(), 4.9),
        ];
        assert!(!matches!(
            decide(&ranked, "bring every package up to date", 4.5, rule),
            Route::AskModule(_)
        ));
    }

    /// Everyday wordings a tester typed on a real machine and saw declined.
    #[test]
    fn everyday_wordings_reach_their_module() {
        for (request, module) in [
            ("whats my ip adress", "network"),
            ("show my ip address", "network"),
            ("what version of ursine is this", "system"),
            ("what services failed?", "services"),
            ("keyboard layout", "niri"),
            ("how full is my drive", "disks"),
            ("dark mode", "theming"),
        ] {
            assert!(
                matches!(route(request), Route::Module(ref m, _) if m == module),
                "{request}: {:?}",
                route(request)
            );
        }
    }

    /// The shape of an identifier scores as a word of the module that owns it (invented wordings).
    #[test]
    fn identifier_shapes_score_for_their_module() {
        let routes_to = |request: &str, module: &str| {
            assert!(
                matches!(route(request), Route::Module(ref m, s) if m == module && s >= 4.5),
                "{request}: {:?}",
                route(request)
            );
        };
        routes_to("update org.example.Notepad", "packages_flatpak");
        routes_to("disconnect wlan3", "network");
        assert!(super::query("block mail.example.com").iter().all(|w| w != "flatpak"));
        assert!(super::query("update org.example.Notepad").contains(&"flatpak".to_string()));
        let bt = |r: &str| super::query(r).contains(&"bluetooth".to_string());
        assert!(bt("remove AA:BB:CC:00:11:22"));
        assert!(!bt("set the mac address of eth0 to AA:BB:CC:00:11:22 on the wifi"));
        assert!(!bt("pair AA:BB:CC:00:11:22 over wifi"));
        // an address in a request about a network device is not Bluetooth: an interface name or the word ip tells
        assert!(!bt("set the mac address of eth0 to AA:BB:CC:00:11:22"));
        assert!(!bt("which ip has the device AA:BB:CC:DD:EE:FF"));
        let has = |r: &str, w: &str| super::query(r).contains(&w.to_string());
        assert!(has("unmount /dev/sdz9", "disk"));
        assert!(has("restore root.20270105T1200", "snapshot"));
        assert!(!has("install version 2.0.20261120", "snapshot"));
        assert!(has("search /var/log/example.log", "log"));
        assert!(has("search the example.log", "log"));
        assert!(!has("open example.logic", "log"));
        assert!(!has("check ethical", "interface"));
    }

    /// A word with multi-byte letters never panics the shape test: one typed word must not crash the assistant.
    #[test]
    fn a_word_with_multi_byte_letters_is_no_snapshot_name() {
        let tools = crate::catalog::builtin_tools();
        let descs = super::descriptions(STEP1, &tools);
        for request in ["restore x.1234567é1234", "restore x.12345678t123é", "restore é.1234567890123"] {
            let _ = rank(&tools, &descs, request, Text::Full);
        }
    }

    /// The pairs of a hardware address are not words of the request; the address as a whole is `bluetooth`.
    #[test]
    fn a_device_address_scores_nothing() {
        let tools = crate::catalog::builtin_tools();
        let descs = super::descriptions(STEP1, &tools);
        let with = rank(&tools, &descs, "pair with AA:BB:CC:DD:EE:FF", Text::Full);
        let without = rank(&tools, &descs, "pair with bluetooth", Text::Full);
        assert_eq!(with, without);
        assert_eq!(with[0].0, "bluetooth");
    }

    #[test]
    fn the_second_reading_routes_a_declined_request_only_when_two_actions_agree() {
        let r = ranked(&[("printers", 2.5), ("system", 0.0)]);
        let vote = |route, emb: &[&str]| second_vote(route, &r, emb);
        assert_eq!(
            vote(Route::Decline(2.5), &["printers", "printers", "disks"]),
            Route::Module("printers".into(), 2.5)
        );
        for emb in [
            &["printers", "disks"][..],
            &["disks", "printers"],
            &["disks", "disks"],
            &["printers"],
            &[],
        ] {
            assert_eq!(vote(Route::Decline(2.5), emb), Route::Decline(2.5));
        }
        // a router that scored nothing has no module to confirm
        let zero = ranked(&[("system", 0.0)]);
        assert_eq!(
            second_vote(Route::Decline(0.0), &zero, &["system", "system"]),
            Route::Decline(0.0)
        );
        // a route or a question is never changed
        let ask = Route::AskModule(vec!["a".into(), "b".into()]);
        assert_eq!(vote(ask.clone(), &["printers", "printers"]), ask);
        let other = Route::Module("system".into(), 5.0);
        assert_eq!(vote(other.clone(), &["printers", "printers"]), other);
    }

    #[test]
    fn the_family_rescue_asks_a_group_only_when_both_readings_point_at_it() {
        let r = ranked(&[
            ("logs", 3.62),
            ("apparmor", 3.18),
            ("packages_apk", 1.36),
            ("packages_flatpak", 1.23),
            ("packages_nix", 1.13),
        ]);
        let rule = AskRule::Group {
            ratio: 0.7,
            floor: 1.0,
            members: 0.65,
        };
        let vote = |emb: &[&str], req: &str| family_vote(rule, &r, emb, req);
        let fam = ["packages_flatpak"; 3];
        let all = Some(vec![
            "packages_apk".to_string(),
            "packages_flatpak".into(),
            "packages_nix".into(),
        ]);
        assert_eq!(vote(&fam, "make room for new things"), all);
        // the embedding points outside the family, or has too few actions
        assert_eq!(
            vote(&["system", "packages_flatpak", "packages_apk"], "make room"),
            None
        );
        assert_eq!(
            vote(&["packages_flatpak", "packages_apk"], "make room"),
            None
        );
        assert_eq!(vote(&[], "make room"), None);
        // a cue of one member is the cued member's business
        assert_eq!(vote(&fam, "make room with flatpak"), None);
        // no lexical hit in the family
        let zero = ranked(&[
            ("logs", 3.6),
            ("packages_apk", 0.0),
            ("packages_flatpak", 0.0),
            ("packages_nix", 0.0),
        ]);
        assert_eq!(family_vote(rule, &zero, &fam, "make room"), None);
        // another rule never asks
        assert_eq!(family_vote(AskRule::Off, &r, &fam, "make room"), None);
    }

    /// A plural and its singular must give the same terms, because the router matches terms by
    /// equality: the hand stemmer this replaced split these (`themes` gave `them`, `theme` stayed).
    #[test]
    fn plural_and_singular_stem_alike() {
        for (a, b) in [
            ("themes", "theme"),
            ("packages", "package"),
            ("services", "service"),
            ("boxes", "box"),
            ("processes", "process"),
            ("settings", "setting"),
            ("files", "file"),
            ("policies", "policy"),
            ("entries", "entry"),
            ("aliases", "alias"),
            ("cookies", "cookie"),
            ("lenses", "lens"),
            ("statuses", "status"),
            ("causes", "cause"),
            ("uses", "use"),
            ("viruses", "virus"),
            ("printers", "printer"),
            ("passwords", "password"),
            ("batteries", "battery"),
            ("addresses", "address"),
            ("networks", "network"),
        ] {
            assert_eq!(terms(a), terms(b), "{a} vs {b}");
        }
    }

    #[test]
    fn inflected_forms_meet() {
        for (a, b) in [
            ("installing", "install"),
            ("installed", "install"),
            ("mounted", "mount"),
        ] {
            assert_eq!(terms(a), terms(b), "{a} vs {b}");
        }
    }

    #[test]
    fn stop_words_and_punctuation_are_dropped() {
        assert_eq!(terms("Show me the Wi-Fi_status!"), terms("wi fi status"));
    }

    #[test]
    fn identifier_shapes() {
        for yes in [
            "org.gnome.Gimp",
            "io.github.celluloid_player.Celluloid",
            "com.valvesoftware.Steam",
        ] {
            assert!(is_reverse_domain(yes), "{yes}");
        }
        for no in [
            "example.com",
            "dl-cdn.alpinelinux.org",
            "python3.11.2",
            "v1.2.3",
            "ripgrep",
            "Org.Gnome.Gimp",
            ".a.b",
        ] {
            assert!(!is_reverse_domain(no), "{no}");
        }
        for yes in [
            "nixpkgs#hello",
            ".#app",
            "github:NixOS/nixpkgs",
            "git+https://example.org/x",
        ] {
            assert!(is_flake_reference(yes), "{yes}");
        }
        for no in ["hello", "nixpkgs", "https://example.org/x"] {
            assert!(!is_flake_reference(no), "{no}");
        }
        assert!(is_device_address("AA:BB:CC:00:11:22") && is_device_address("aa:bb:cc:00:11:22"));
        for no in ["AA:BB:CC:00:11", "AA:BB:CC:00:11:2G", "10.0.0.1", "12:30"] {
            assert!(!is_device_address(no), "{no}");
        }
    }

    /// The route with the easy case, as the dialogue takes it before the embedding vote.
    fn easy_route(request: &str) -> Route {
        let tools = crate::catalog::builtin_tools();
        let descs = super::descriptions(STEP1, &tools);
        let ranked = rank(&tools, &descs, request, Text::Full);
        super::easy(
            decide(&ranked, request, 4.5, RULE),
            &ranked,
            &tools,
            request,
            |_| false,
        )
    }

    fn named(request: &str) -> Option<String> {
        let tools = crate::catalog::builtin_tools();
        super::named_read(&tools, request).map(|t| t.action.clone())
    }

    /// The request is the name of a read that needs no value: its words are the words of the
    /// action's name, with at most the name of the module and an asking word around them.
    #[test]
    fn a_request_that_is_the_name_of_a_read_names_it() {
        for (request, action) in [
            ("list users", "list_users"),
            ("users", "list_users"),
            ("what users do i have", "list_users"),
            ("nix generations", "generations_nix"),
            ("generations", "generations_nix"),
            ("capabilities", "list"),
            ("show system status", "status"),
            ("list the logs", "log_list"),
            ("flatpak remotes", "list_flatpak_remotes"),
            ("show the configuration", "get_config"),
        ] {
            assert_eq!(named(request).as_deref(), Some(action), "{request}");
        }
        // a word beyond the name, a change, a read that needs a value, a verb that is not an
        // asking word (`check` is what `validate_niri_config` does)
        for request in [
            "delete users",
            "add user maria",
            "users of the wheel group",
            "search flatpak",
            "niri config check",
            "what is the weather",
        ] {
            assert_eq!(named(request), None, "{request}");
        }
    }

    /// `list users` scores 3.27 for the users module and `users` 2.41: one module word is under
    /// the threshold by construction. The name of a read of the best module routes all the same.
    #[test]
    fn the_name_of_a_read_routes_under_the_threshold() {
        for (request, module) in [
            ("list users", "users"),
            ("users", "users"),
            ("show system status", "system"),
            ("list capabilities", "capabilities"),
            ("generations", "packages_nix"),
        ] {
            assert!(matches!(route(request), Route::Decline(_)), "{request}");
            assert!(
                matches!(easy_route(request), Route::Module(m, _) if m == module),
                "{request}"
            );
        }
        // the name of a manager alone is its own cue: it routes without the easy-case rule
        assert!(matches!(route("nix"), Route::Module(m, _) if m == "packages_nix"));
        // `services` alone reaches its module by the scores since the firewall's sense of the
        // word no longer makes it a commoner one
        assert!(matches!(route("services"), Route::Module(m, _) if m == "services"));
        // the read named is not of the router's best module: the scores decide
        assert_eq!(named("config").as_deref(), Some("get_config"));
        assert!(matches!(easy_route("config"), Route::Decline(_)));
        // a request that fits three modules keeps its question
        assert!(matches!(
            easy_route("installed packages"),
            Route::AskModule(_)
        ));
    }

    /// A short request that names one module, and whose best module is that one, goes there:
    /// `add user maria` scores 3.45 for the users module.
    #[test]
    fn a_short_request_that_names_its_module_routes_under_the_threshold() {
        for (request, module) in [
            ("add user maria", "users"),
            ("delete user tom", "users"),
            ("what does the log say about sshd", "logs"),
        ] {
            assert!(matches!(route(request), Route::Decline(_)), "{request}");
            assert!(
                matches!(easy_route(request), Route::Module(m, _) if m == module),
                "{request}"
            );
        }
        for request in [
            // four content words
            "any snapshots from last week",
            // two modules named
            "show me when each user last logged in",
            // the module named is not the best one
            "print the users",
            // no module named: one module word and a name stay with the scores
            "stop cupsd",
            // nothing the machine does
            "what is the weather",
        ] {
            assert!(
                matches!(easy_route(request), Route::Decline(_)),
                "{request}"
            );
        }
        // no manager named: the question goes to the package managers
        assert!(matches!(
            easy_route("add ncdu to this system"),
            Route::AskModule(_)
        ));
    }

    /// A word that a short module holds only by a parameter name or an action sentence counts for
    /// it only in that sense: `build` is the initial ramdisk of Booster when `initramfs` is there,
    /// `start` and `number` are disk words when a partition is.
    #[test]
    fn incidental_words_count_only_in_their_own_sense() {
        let top = |request: &str| {
            let tools = crate::catalog::builtin_tools();
            let descs = super::descriptions(STEP1, &tools);
            rank(&tools, &descs, request, Text::Full)[0].0.clone()
        };
        assert_eq!(top("rebuild the initramfs"), "booster");
        assert_eq!(top("fix the initramfs image"), "booster");
        assert_eq!(top("create a partition starting at 1 MiB"), "disks");
        assert_eq!(top("restore point"), "snapshots");
        assert_eq!(top("ursine info"), "system");
        // `build` is no word of the system module: the description says version, protocol and method
        assert_eq!(score("ursine build info", "system"), score("ursine info", "system"));
        assert!(score("build the new package", "booster") < score("rebuild the initramfs", "booster"));
        assert!(score("preview the upgrade of the packages", "disks") < 4.5);
    }

    /// `up to date` asks about updates, whatever the spelling.
    #[test]
    fn up_to_date_is_an_update_question() {
        for r in ["is my system up to date", "is my system up-to-date"] {
            assert!(score(r, "packages_apk") > score("is my system", "packages_apk"), "{r}");
        }
        assert_eq!(
            score("is my system up to date", "packages_nix"),
            score("is my system update", "packages_nix")
        );
    }

    /// Words of the phrase with a stop word between them are not the phrase (`back up the date
    /// folder`), and a clock or the time that is up to date is no update of a package.
    #[test]
    fn a_phrase_needs_its_words_side_by_side() {
        for r in [
            "back up the date folder",
            "look up the date of the oldest one",
        ] {
            assert_eq!(
                score(r, "packages_apk"),
                score(&r.replace("up the date", "the date"), "packages_apk"),
                "{r}"
            );
            assert!(!matches!(route(r), Route::AskModule(_)), "{r}");
        }
        for r in ["is the time up to date", "is my clock up to date"] {
            assert!(!matches!(route(r), Route::AskModule(_)), "{r}");
        }
        assert!(score("is my system up to date", "packages_nix") > 0.0);
    }

    /// `profile` counts for AppArmor next to an AppArmor word or a profile name of a path's shape,
    /// and for none of its modules next to anything else (a fan, a camera, a person).
    #[test]
    fn a_profile_counts_for_its_module_only_beside_a_word_or_a_name_of_that_module() {
        for r in ["tidy the profile named usr.bin.foo", "tidy the profile of /usr/bin/foo"] {
            assert!(score(r, "apparmor") > 0.0, "{r}");
        }
        assert!(super::has_shape("apparmor-profile", "usr.bin.foo"));
        assert!(super::has_shape("apparmor-profile", "usr/bin/foo"));
        assert!(!super::has_shape("apparmor-profile", "dev/sda"));
        // the word adds nothing to the three modules
        for r in ["set the fan profile to quiet", "check alice's profile", "set the camera profile"] {
            for m in ["apparmor", "packages_nix", "network"] {
                assert_eq!(score(r, m), score(&r.replace(" profile", ""), m), "{r}: {m}");
            }
        }
    }

    /// A D-Bus name and an AppArmor profile name have the shape of an application identifier. The
    /// identifier is a Flatpak application unless the request says nothing of the packages but the
    /// identifier and holds a word of another module.
    #[test]
    fn an_identifier_asked_about_in_another_module_is_no_flatpak_application() {
        let top = |request: &str| {
            let tools = crate::catalog::builtin_tools();
            let descs = super::descriptions(STEP1, &tools);
            rank(&tools, &descs, request, Text::Full)[0].0.clone()
        };
        // the manager's own word is there: the identifier counts as before
        let flatpak = super::query("show flatpak info of org.example.Notepad")
            .iter()
            .filter(|w| *w == "flatpak")
            .count();
        assert_eq!(flatpak, 2);
        assert!(matches!(
            route("is org.freedesktop.NetworkManager running"),
            Route::Decline(_)
        ));
        assert_eq!(top("allow org.mozilla.firefox through apparmor"), "apparmor");
        // a word of the packages, or the identifier alone, keeps it an application
        for r in [
            "install org.mozilla.firefox",
            "uninstall org.videolan.VLC",
            "is org.mozilla.firefox installed",
            "remove org.mozilla.firefox for every user of this machine",
            "org.videolan.VLC",
        ] {
            assert_eq!(top(r), "packages_flatpak", "{r}");
        }
    }

    /// A manager's name decides among modules that are about as good, never over a clearly better
    /// one, and never for a request under the out-of-scope floor.
    #[test]
    fn a_name_does_not_take_a_request_from_a_clearly_better_module() {
        for (request, module) in [
            ("format the disk that has the nix store", "disks"),
            ("wipe the partition with the alpine install", "disks"),
            ("remove the printer nix", "printers"),
            ("show the firewall rules for flatpak", "firewall"),
            ("show the journal of the flatpak service", "services"),
        ] {
            assert!(
                matches!(route(request), Route::Module(m, _) if m == module),
                "{request}: {:?}",
                route(request)
            );
        }
        // the name is no better than the best module that holds it in a sense of its own, or that is nearly as good
        for request in [
            "turn on automatic apk updates",
            "let the daemon check apk for updates by itself",
            "should ursine look for flatpak updates on its own",
        ] {
            assert!(
                matches!(route(request), Route::Module(m, _) if m == "config"),
                "{request}: {:?}",
                route(request)
            );
        }
        // under the floor of out-of-scope requests the name places nothing
        for request in ["book an alpine hut for the weekend"] {
            assert!(score(request, "packages_apk") < super::OUT_OF_SCOPE_FLOOR);
            assert!(matches!(route(request), Route::Decline(_)), "{request}");
        }
    }

    /// The words a module only counts double on its synonym line are no names of it (`computer` of
    /// the system module), and `show the snapshots of /dev/sda` still names the snapshots.
    #[test]
    fn a_word_counted_double_is_no_name_and_a_device_does_not_name_two_modules() {
        let tools = crate::catalog::builtin_tools();
        for w in ["computer", "machine", "shutdown", "power", "shut", "timezone"] {
            assert!(!super::name_words("system").contains(&super::terms(w)[0]), "{w}");
        }
        for w in ["ip", "internet", "online", "wireless"] {
            assert!(super::name_words("network").contains(&super::terms(w)[0]), "{w}");
        }
        assert!(super::name_words("config").contains(&super::terms("configuration")[0]));
        for request in ["is the computer shutting down", "is the machine powered on"] {
            assert!(super::status_question(&tools, request).is_none(), "{request}");
        }
        // a short request about a module that also says a device or this computer stays easy
        for (request, module) in [
            ("show the snapshots of /dev/sda", "snapshots"),
            ("logs for /dev/sdb1", "logs"),
            ("which users are on this computer", "users"),
            ("users on this computer", "users"),
        ] {
            assert_eq!(
                super::named_module(&tools, request).as_deref(),
                Some(module),
                "{request}"
            );
        }
        // the device still names the disks when it is the subject
        for request in ["/dev/sda", "unmount /dev/sdb1"] {
            assert_eq!(super::named_module(&tools, request).as_deref(), Some("disks"), "{request}");
        }
    }

    /// The password of the users module is a system account's: a word next to `password` that the
    /// module does not know (`steam`, `strong`, `manager`) makes it the password of something else.
    /// No list of kinds of password: the words the users module knows are the ones that stay.
    #[test]
    fn a_password_of_something_else_is_no_matter_of_the_users_module() {
        for request in [
            "change my steam password",
            "reset my outlook password",
            "change my netflix password",
            "change my github password",
            "what is a strong password",
            "generate a random password",
            "my password manager is slow",
            "change the root password policy to require twelve characters",
            "where do i keep my passwords",
        ] {
            assert!(!goes_to(request, "users"), "{request}");
        }
        for request in [
            "change my password",
            "reset password",
            "change the root password",
            "set the password for bob",
            "change the password of user maria",
        ] {
            assert!(goes_to(request, "users"), "{request}");
        }
        assert!(goes_to("change the wifi password", "network"));
    }

    fn routed(request: &str) -> Route {
        let tools = crate::catalog::builtin_tools();
        let descs = super::descriptions(STEP1, &tools);
        decide(
            &rank(&tools, &descs, request, Text::Full),
            request,
            4.5,
            RULE,
        )
    }

    fn goes_to(request: &str, module: &str) -> bool {
        matches!(routed(request), Route::Module(m, _) if m == module)
    }

    #[test]
    fn block_devices_are_read_as_disks() {
        for yes in [
            "/dev/sdb1",
            "/dev/sda",
            "/dev/nvme0n1",
            "/dev/nvme0n1p2",
            "/dev/vdb2",
            "/dev/mmcblk0",
            "/dev/mmcblk0p1",
            "/dev/loop3",
            "dev/sdc1",
        ] {
            assert!(super::is_block_device(yes), "{yes}");
        }
        for no in [
            "/dev/usb/lp0",
            "/dev/null",
            "/dev/sd",
            "/dev/sd1",
            "/dev/nvme0",
            "/dev/loop",
            "sdb1",
            "/etc/sdb1",
        ] {
            assert!(!super::is_block_device(no), "{no}");
        }
        assert_eq!(
            super::query("unmount /dev/sdb1"),
            terms("unmount disk partition")
        );
        assert_eq!(
            super::query("print to /dev/usb/lp0"),
            terms("print to dev usb lp0")
        );
    }

    #[test]
    fn word_senses_keep_everyday_requests_with_their_module() {
        assert!(goes_to("change the password of a user named zed", "users"));
        assert!(goes_to("change my password", "users"));
        assert!(goes_to("what is the wifi password", "network"));
        // a password of something else than a system account is no matter of the users module
        for other in [
            "change the root password policy to require twelve characters",
            "change my gmail password",
            "forgot my bank password",
            "where do i keep my passwords",
        ] {
            assert!(!goes_to(other, "users"), "{other}");
        }
        assert!(goes_to("unmount /dev/nvme0n1p3", "disks"));
        assert!(goes_to("edit the niri configuration", "niri"));
        assert!(!goes_to("show the configuration", "niri"));
        // `change` is a word of the nix packages only beside generation or closure; the manager's name alone still places the request (the router's name rule), so the sense is checked on the score
        assert_eq!(score("change my nix settings", "packages_nix"), score("my nix settings", "packages_nix"));
        assert!(goes_to("change my nix generation", "packages_nix"));
    }

    #[test]
    fn a_word_written_twice_names_its_module() {
        assert!(super::name_words("config").contains(&terms("configuration")[0]));
        assert_eq!(super::name_words("users"), terms("users"));
    }
}
