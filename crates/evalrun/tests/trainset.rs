//! The training set generator (`evalrun trainset`, docs/designs/training.md).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use assistant::catalog::{Call, Catalog};
use assistant::dialogue::Proposal;
use evalrun::grade::extract_object;
use evalrun::run::{step2_prompt, Prompts};
use evalrun::trainset::{
    chat_line, forbidden_hashes, forbidden_runs, generate, modules_asked, overlap, sample, shared_runs,
    split,
    Example, Kind, DESTRUCTIVE, FLOOR, FRAME_SHARE_PER_MILLE, NIRI_SECTION, ROUND_FOUR,
    ROUND_FOUR_MARK,
};
use serde_json::Value;

/// Seed 1 and seed 2, each generated once for all the tests.
fn sets() -> &'static [Vec<Example>; 2] {
    static SETS: OnceLock<[Vec<Example>; 2]> = OnceLock::new();
    SETS.get_or_init(|| [1, 2].map(|seed| generate(seed).expect("the set generates").0))
}

fn set() -> Vec<Example> {
    sets()[0].clone()
}

fn own(e: &Example) -> bool {
    matches!(e.kind, Kind::Act | Kind::Ask)
}

#[test]
fn the_set_is_a_function_of_the_seed() {
    assert_eq!(generate(1).unwrap().0, sets()[0]);
    assert_ne!(sets()[0], sets()[1]);
    let (train, valid) = split(set(), 1);
    assert_eq!((train.clone(), valid.clone()), split(set(), 1));
    assert!(!valid.is_empty() && valid.len() * 10 < train.len());
}

/// The validation file measures new wordings: none of its frames is in the training file, and
/// every action still has frames to learn from.
#[test]
fn the_validation_frames_are_not_in_the_training_file() {
    let (train, valid) = split(set(), 1);
    let seen: BTreeSet<&str> = train.iter().map(|e| e.frame.as_str()).collect();
    assert!(valid.len() >= 300 && valid.len() <= 2000, "{}", valid.len());
    assert!(valid.iter().all(|e| !seen.contains(e.frame.as_str())));
    let held: BTreeSet<&str> = valid.iter().map(|e| e.frame.as_str()).collect();
    assert!(held.len() >= 100, "{} frames held out", held.len());
    let cat = Catalog::builtin().unwrap();
    for a in cat.actions() {
        let n = train
            .iter()
            .filter(|e| own(e) && e.action.as_deref() == Some(a.name.as_str()))
            .count();
        assert!(n >= FLOOR / 2, "{}: {n} training examples", a.name);
    }
}

/// Round four: at least 7,900 frames give examples, and no frame gives more than 0.5% of them.
#[test]
fn many_frames_and_none_dominates() {
    for set in sets() {
        let mut per: BTreeMap<&str, usize> = BTreeMap::new();
        for e in set {
            *per.entry(&e.frame).or_default() += 1;
        }
        // 7,900 since the thirteenth fix round (8,000 before): every line keeps only the frame of its verb's actions, so
        // more wordings redact to a line another frame gives
        assert!(per.len() >= 7900, "{} frames", per.len());
        assert!(
            (35_000..=55_000).contains(&set.len()),
            "{} examples",
            set.len()
        );
        let (frame, most) = per.iter().max_by_key(|(_, n)| **n).unwrap();
        assert!(
            most * 1000 <= set.len() * FRAME_SHARE_PER_MILLE,
            "{frame}: {most} of {} examples",
            set.len()
        );
    }
}

/// The second guard against copying: no generated line, typed or redacted, shares a run of six
/// consecutive words with a request of `dev` or of either half of the blind wordings. The runs
/// are compared as hashes, so no held-out text is shown.
#[test]
fn no_generated_request_shares_six_words_in_a_row_with_a_case_file() {
    let runs = forbidden_runs().unwrap();
    assert!(runs.len() > 2000, "{} runs of the case files", runs.len());
    for set in sets() {
        assert_eq!(shared_runs(set, &runs), 0);
    }
}

/// Compared by hash, typed and redacted form, against `dev` and both halves of the blind wordings.
/// `data/cases/test.jsonl` is frozen and may not be read or hashed, so it is not part of the check.
#[test]
fn no_generated_request_equals_a_request_of_a_case_file() {
    let forbidden = forbidden_hashes().unwrap();
    assert!(
        forbidden.len() > 800,
        "dev and the blind wordings were read"
    );
    for set in sets() {
        assert_eq!(overlap(set, &forbidden), 0);
    }
}

#[test]
fn every_action_reaches_its_floor() {
    let cat = Catalog::builtin().unwrap();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for e in set().iter().filter(|e| own(e)) {
        *count.entry(e.action.clone().unwrap()).or_default() += 1;
    }
    assert_eq!(cat.actions().len(), 147);
    for a in cat.actions() {
        let floor = match (a.name.as_str(), a.destructive) {
            ("set_niri_section", _) => NIRI_SECTION,
            (_, true) => DESTRUCTIVE,
            _ => FLOOR,
        };
        let n = count.get(&a.name).copied().unwrap_or(0);
        assert!(n >= floor, "{}: {n} examples, floor {floor}", a.name);
    }
}

/// Every answer is read by the product's own parser as what the generator meant, and every action
/// answer is a call ursine's types accept.
#[test]
fn the_product_parser_reads_every_answer() {
    let cat = Catalog::builtin().unwrap();
    let tools = assistant::catalog::builtin_tools();
    for e in set() {
        let v = extract_object(&e.answer).unwrap_or_else(|| panic!("no object: {}", e.answer));
        let proposal = Proposal::from_value(&cat, &e.module, &v);
        match (&e.kind, proposal) {
            (Kind::Act, Proposal::Action { action, args }) => {
                assert_eq!(Some(&action), e.action.as_ref());
                assert_eq!(args.len() + 1, v.as_object().unwrap().len(), "{}", e.answer);
                let call = Call { action, args };
                cat.to_action(&call)
                    .unwrap_or_else(|err| panic!("{}: {err}", e.answer));
            }
            (
                Kind::Ask,
                Proposal::Ask {
                    action,
                    args,
                    param,
                },
            ) => {
                // the question names its action, then the value asked, then the stated values
                assert_eq!(Some(&action), e.action.as_ref());
                assert_eq!(args.len() + 2, v.as_object().unwrap().len(), "{}", e.answer);
                assert!(
                    e.answer
                        .starts_with(&format!("{{\"action\": \"{action}\", \"ask\": \"{param}\"")),
                    "{}",
                    e.answer
                );
                let tool = tools.iter().find(|t| t.action == action).unwrap();
                assert!(
                    tool.params.iter().any(|x| x.name == param
                        && (x.required || tool.exactly_one.first() == Some(&param))),
                    "{action}: {param} is not a value the action needs"
                );
                // and the answer is one the answer schema allows
                let o = v.as_object().unwrap();
                assert!(o
                    .keys()
                    .skip(2)
                    .all(|k| tool.params.iter().any(|p| p.name == *k)));
            }
            (Kind::Misrouted | Kind::Unserved | Kind::OutOfScope, Proposal::Nothing) => {}
            (kind, other) => panic!("{kind:?} read as {other:?}: {}", e.answer),
        }
    }
}

#[test]
fn a_line_is_the_products_prompt_the_request_and_the_answer() {
    let tools = assistant::catalog::builtin_tools();
    let prompts = Prompts {
        step1: std::fs::read_to_string("../../data/prompts/step1.txt").unwrap(),
        step2: std::fs::read_to_string("../../data/prompts/step2.txt").unwrap(),
    };
    for e in set().iter().step_by(97) {
        let line: Value = serde_json::from_str(&chat_line(&prompts, &tools, e)).unwrap();
        let m = line["messages"].as_array().unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(m[0]["content"], step2_prompt(&prompts, &tools, &e.module));
        assert_eq!(
            (m[1]["role"].as_str(), m[1]["content"].as_str()),
            (Some("user"), Some(e.request.as_str()))
        );
        assert_eq!(
            (m[2]["role"].as_str(), m[2]["content"].as_str()),
            (Some("assistant"), Some(e.answer.as_str()))
        );
    }
}

/// The sections and keys `apply_section` accepts with plain values
/// (vendor/ursine/src/ursine-core/src/modules/niri/kdl.rs, lines 50 to 365).
const NIRI: &[(&str, &[&str])] = &[
    (
        "layout",
        &[
            "gaps",
            "border_width",
            "focus_ring_width",
            "strut_left",
            "strut_right",
            "strut_top",
            "strut_bottom",
        ],
    ),
    (
        "input.keyboard",
        &[
            "layout",
            "repeat_delay",
            "repeat_rate",
            "track_layout",
            "numlock",
        ],
    ),
    ("screenshot", &["path"]),
    ("hotkey-overlay", &["skip_at_startup"]),
    (
        "animations",
        &[
            "off",
            "slowdown",
            "window_open_ms",
            "window_open_curve",
            "window_close_ms",
            "window_close_curve",
        ],
    ),
    (
        "input.touchpad",
        &[
            "tap",
            "natural_scroll",
            "dwt",
            "accel_speed",
            "accel_profile",
        ],
    ),
    (
        "input.mouse",
        &["accel_speed", "accel_profile", "natural_scroll"],
    ),
    ("cursor", &["size", "theme"]),
];

#[test]
fn niri_sections_and_keys_are_the_ones_ursine_accepts() {
    let mut seen = 0;
    for e in set().iter().filter(|e| e.kind == Kind::Act) {
        if e.action.as_deref() != Some("set_niri_section") {
            continue;
        }
        let v = extract_object(&e.answer).unwrap();
        let section = v["section"].as_str().unwrap();
        let keys = NIRI
            .iter()
            .find(|(s, _)| *s == section)
            .unwrap_or_else(|| panic!("section {section}"))
            .1;
        let value = v["value"].as_object().expect("an object");
        assert!(!value.is_empty());
        for k in value.keys() {
            assert!(keys.contains(&k.as_str()), "{section}: key {k}");
        }
        seen += 1;
    }
    assert!(seen >= 100, "{seen} niri answers with values");
}

fn leaves(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| leaves(x, out)),
        Value::Object(o) => o.values().for_each(|x| leaves(x, out)),
        Value::String(s) => out.push(s.clone()),
        Value::Number(n) => out.push(n.to_string()),
        _ => {}
    }
}

/// The aim of the training: a text or number in an answer is in the request, or in the action list
/// of the prompt (a fixed choice), or is a niri section name or a log position word.
#[test]
fn no_answer_holds_a_value_that_the_model_was_not_given() {
    let tools = assistant::catalog::builtin_tools();
    let prompts = Prompts {
        step1: String::new(),
        step2: "{actions}".into(),
    };
    let mut strays = Vec::new();
    for e in set().iter().filter(|e| e.kind == Kind::Act) {
        let v = extract_object(&e.answer).unwrap();
        let listed = step2_prompt(&prompts, &tools, &e.module);
        let request = e.request.to_lowercase();
        let mut values = Vec::new();
        v.as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| *k != "action")
            .for_each(|(_, x)| leaves(x, &mut values));
        for x in values {
            let known = NIRI.iter().any(|(s, _)| *s == x) || x == "end" || x == "from";
            // a port said as "tcp 5432" is written 5432/tcp: every piece of the value is there
            let pieces = x
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .all(|piece| request.contains(piece));
            if !(known || pieces || request.contains(&x.to_lowercase()) || listed.contains(&x)) {
                strays.push(format!("{x} is not in: {} [{}]", e.request, e.frame));
            }
        }
    }
    assert!(strays.is_empty(), "{}", strays.join("\n"));
}

/// The certainty rule shows a destructive action as certain only when the request holds a word of
/// its verb family; a typo or the redaction may take the word away, so not every wording has one.
#[test]
fn destructive_wordings_use_the_verb_families() {
    let cat = Catalog::builtin().unwrap();
    let mut per: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for e in set().iter().filter(|e| e.kind == Kind::Act) {
        let a = cat.action(e.action.as_deref().unwrap()).unwrap();
        if a.destructive {
            let n = per.entry(a.name.clone()).or_default();
            n.0 += usize::from(a.verb_in(&[&e.request]));
            n.1 += 1;
        }
    }
    // a new password is always hidden from the model, so that action is only ever asked about; since the tenth
    // critic round every line is redacted, so are the actions whose object no trusted list holds and no word of
    // the vocabulary says (a number, a path, a port, a generation count): their values are hidden from the model
    assert_eq!(cat.actions().iter().filter(|a| a.destructive).count(), 51);
    let asked_only: Vec<&str> = cat.actions().iter().filter(|a| a.destructive && !per.contains_key(&a.name)).map(|a| a.name.as_str()).collect();
    // since the thirteenth fix round every line keeps only the frame of its verb's actions, so the pattern of the removals
    // and upgrades by a pattern, the repository of `remove_apk_repository` and the printer of `remove_printer` (values no
    // list holds) are hidden too, and the few
    // wordings drawn for them hold a value the frame does not read
    assert_eq!(
        asked_only,
        [
            "prune_generations_nix",
            "remove_apk_repository",
            "apk_upgrade_regex",
            "flatpak_remove_regex",
            "flatpak_upgrade_regex",
            "remove_printer",
            "remove_firewall_port",
            "partition_create",
            "restore_snapshot",
            "set_password",
        ]
    );
    // 90 in 100, with named exceptions. `forget_network` at 85 (151 of 168 at seed 1 since the twelfth fix round): the
    // line of a connecting verb keeps only the frame of the Wi-Fi join, so a family word before `disconnecting` or
    // `joining` in its wordings is hidden. Since the thirteenth fix round every line keeps only the frame of the verb that
    // opens it, so a family word that does not open the order is hidden (`this box needs a reboot`, `sudo reboot`, `the
    // machine acts strange, restart it`): these actions keep 40 in 100, and the two upgrades and
    // removals by a pattern drawn once or twice, whose pattern the frame hides, keep none
    let floor = |action: &str| match action {
        "forget_network" => 85,
        "apk_remove_regex" | "upgrade_regex_nix" => 0,
        // (between 41 and 78 in 100 at seed 1 when this bound was set)
        "apparmor_remove_unknown" | "booster_regenerate" | "cancel_printer_jobs" | "create_snapshot" | "crontab_set" | "delete_snapshots"
        | "poweroff" | "reboot" | "reload_firewall" | "remove_all_nix" | "remove_flatpak_orphans" | "rollback_nix" | "set_firewall_enabled"
        | "store_gc_nix" | "theme_apply" | "update_flatpak" | "upgrade_apk" | "wipe_history_nix" => 40,
        _ => 90,
    };
    let short: Vec<String> = per
        .iter()
        .filter(|(action, (with, all))| with * 100 < all * floor(action.as_str()))
        .map(|(action, (with, all))| format!("{action}: {with} of {all} hold a family word"))
        .collect();
    assert!(short.is_empty(), "{}", short.join("\n"));
}

/// `evalrun traindiag` reads the development requests and the threshold half only.
#[test]
fn the_diagnosis_never_takes_the_held_out_half() {
    let reqs = evalrun::traindiag::allowed_requests().unwrap();
    assert!(reqs.iter().all(|r| r.set == "dev" || r.set == "threshold"));
    assert!(reqs.iter().any(|r| r.set == "threshold"));
}

/// The live requests of 2026-11-24 (both files) and the easy requests are an acceptance check: each is inside both guards, so the
/// two tests above hold for them too (compared by hash).
#[test]
fn the_live_requests_are_guarded() {
    let live: Vec<_> = evalrun::trainset::LIVE
        .iter()
        .chain([&evalrun::trainset::EASY])
        .flat_map(|f| {
            evalrun::dialogue::load_dev(&std::path::Path::new("../../data").join(f)).unwrap()
        })
        .collect();
    assert_eq!(
        live.len(),
        22 + 15 + 131,
        "both live files and the easy file"
    );
    let (hashes, runs) = (forbidden_hashes().unwrap(), forbidden_runs().unwrap());
    for r in &live {
        assert!(hashes.contains(&evalrun::trainset::request_hash(&r.request)));
        assert!(evalrun::trainset::run_hashes(&r.request)
            .iter()
            .all(|h| runs.contains(h)));
    }
}

/// Round three: every read action has wordings of each kind (short questions, fragments, the thing
/// named by an everyday synonym), all typed bare, and each kind gives examples for every read
/// action whose wordings the router sends anywhere.
#[test]
fn round_three_has_every_kind_for_every_read_action() {
    let tools = assistant::catalog::builtin_tools();
    let mut frames = 0;
    for kind in ["questions", "fragments", "synonyms"] {
        let path = format!("../../data/training/round3-{kind}.json");
        let book: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for t in tools.iter().filter(|t| t.read_only) {
            let list = book["actions"][&t.action].as_array().unwrap();
            assert!(list.len() >= 3, "{kind}: {} has {}", t.action, list.len());
            for w in list {
                let text = w.as_str().or_else(|| w["t"].as_str()).unwrap();
                assert!(text.starts_with('='), "{kind}: {text} is not typed bare");
            }
            frames += list.len();
        }
        assert_eq!(
            book["actions"].as_object().unwrap().len(),
            tools.iter().filter(|t| t.read_only).count(),
            "{kind}: wordings of an action that is not a read"
        );
    }
    assert!(frames >= 600, "{frames} frames of round three");
    // a bare wording keeps its shape: no opener such as "hey, " or "can you " in front of it. Any of the
    // one-word fragments of the disks counts (since the seventh critic round: which of them the seeded
    // stream gives as typed moves with every change of the verb families, and `disks` itself was not in
    // the set as typed once the firewall's filtering lost `start` and `stop`)
    let bare = set()
        .into_iter()
        .filter(|e| ["disks", "lsblk", "partitions"].contains(&e.raw.to_lowercase().trim_end_matches(['?', '.'])))
        .count();
    assert!(bare >= 1, "no one-word fragment of the disks is in the set as typed");
}

fn wordings(list: &Value) -> Vec<&Value> {
    list.as_array().into_iter().flatten().collect()
}

/// Round four: the four files load, every action has its frames in exactly one of them, enough of
/// them typed bare, and every module has requests that nothing serves.
#[test]
fn round_four_covers_every_action() {
    let tools = assistant::catalog::builtin_tools();
    let books: Vec<Value> = ROUND_FOUR
        .iter()
        .map(|text| serde_json::from_str(text).expect("a round-four file is JSON"))
        .collect();
    let mut frames = 0;
    for t in &tools {
        let lists: Vec<Vec<&Value>> = books
            .iter()
            .map(|b| wordings(&b["actions"][&t.action]))
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(lists.len(), 1, "{}: in {} files", t.action, lists.len());
        let bare = lists[0]
            .iter()
            .filter(|w| {
                let text = w.as_str().or_else(|| w["t"].as_str()).unwrap();
                text.starts_with('=')
            })
            .count();
        // the minimums the frames were written to: ten bare forms for a read, eight for a change
        let least = if t.read_only { 10 } else { 8 };
        assert!(bare >= least, "{}: {bare} bare frames", t.action);
        frames += lists[0].len();
    }
    assert!(frames >= 4000, "{frames} action frames of round four");
    let listed: usize = books
        .iter()
        .map(|b| b["actions"].as_object().unwrap().len())
        .sum();
    assert_eq!(
        listed,
        tools.len(),
        "wordings of an action that does not exist"
    );
    let modules: BTreeSet<&str> = tools.iter().map(|t| t.module.as_str()).collect();
    for m in modules {
        let unserved: usize = books
            .iter()
            .map(|b| wordings(&b["unserved"][m]).len())
            .sum();
        assert!(
            unserved >= 15,
            "{m}: {unserved} requests that nothing serves"
        );
    }
}

/// The frames of round four that give no example are known: each one is listed in the design note
/// ("Round four frames that give no example"), with the cause, for the router work. A frame that
/// stops giving examples without being listed there fails here, and so does a listed frame that
/// gives one.
#[test]
fn every_round_four_frame_without_an_example_is_listed() {
    let note = std::fs::read_to_string("../../docs/designs/training.md").unwrap();
    let section = note
        .split("### Round four frames that give no example")
        .nth(1)
        .expect("the section is in the design note");
    let section = section.split("\n### ").next().unwrap();
    let listed: BTreeSet<&str> = section
        .lines()
        .filter(|l| {
            l.starts_with("action ") || l.starts_with("unserved ") || l.starts_with("other: ")
        })
        .collect();
    assert!(!listed.is_empty());
    let (_, _, unused) = generate(1).unwrap();
    let mut missing = Vec::new();
    let mut found = BTreeSet::new();
    for line in unused.iter().filter(|l| l.contains(ROUND_FOUR_MARK)) {
        // "<list>#<n> round four: <wording> (<cause>)" is listed as "<list>: <wording>"
        let (list, rest) = line.split_once('#').unwrap();
        let (_, rest) = rest.split_once(": ").unwrap();
        let wording = rest.rsplit_once(" (").unwrap().0;
        let entry = format!("{list}: {wording}");
        if !listed.contains(entry.as_str()) {
            missing.push(line.clone());
        }
        found.insert(entry);
    }
    assert!(missing.is_empty(), "not listed:\n{}", missing.join("\n"));
    let stale: Vec<&str> = listed.iter().filter(|l| !found.contains(**l)).copied().collect();
    assert!(stale.is_empty(), "listed, but they give an example:\n{}", stale.join("\n"));
}

/// Each block of that section that gives its count in its heading (`**The router sends it nowhere
/// (112).**`) lists that many frames: the headings are written by hand, and the tenth critic round found
/// six of them wrong.
#[test]
fn every_count_in_a_heading_of_the_frames_without_an_example_is_the_count_of_its_list() {
    let note = std::fs::read_to_string("../../docs/designs/training.md").unwrap();
    let section = note.split("### Round four frames that give no example").nth(1).unwrap();
    let section = section.split("\n### ").next().unwrap();
    let mut wrong = Vec::new();
    for block in section.split("\n**").skip(1) {
        let heading = block.split(".**").next().unwrap();
        let Some(n) = heading.rsplit_once(" (").and_then(|(_, n)| n.strip_suffix(')')).and_then(|n| n.parse::<usize>().ok()) else {
            continue;
        };
        let listed = block.lines().filter(|l| l.starts_with("action ") || l.starts_with("unserved ") || l.starts_with("other: ")).count();
        if listed != n {
            wrong.push(format!("{heading}: lists {listed}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A share of the set keeps every frame and about that share of its examples.
#[test]
fn a_share_of_the_set_keeps_every_frame() {
    let half = sample(set(), 50);
    let frames = |s: &[Example]| s.iter().map(|e| e.frame.clone()).collect::<BTreeSet<_>>();
    assert_eq!(frames(&half), frames(&sets()[0]));
    assert!(half.len() * 2 >= set().len() && half.len() * 10 <= set().len() * 7);
    assert_eq!(sample(set(), 100), sets()[0]);
}

/// The training set routes as the product does (`assistant::dialogue::route`): a bare module name is
/// placed by the easy case, which the scores alone decline. A second copy of the scores and
/// the threshold, as the generator had, asks no module for it.
#[test]
fn the_generator_routes_as_the_dialogue_does() {
    let tools = assistant::catalog::builtin_tools();
    let cat = Catalog::builtin().unwrap();
    let descs = assistant::router::descriptions(assistant::router::STEP1, &tools);
    let asked = |line: &str| modules_asked(&cat, &tools, &descs, line, line, None, false);
    assert_eq!(asked("snapshots"), ["snapshots"]);
    assert!(asked("hmm").is_empty());
}
