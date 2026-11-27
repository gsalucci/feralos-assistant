//! Step 3: the one output sanitizer, input hygiene, and the four rules of "when a check cannot be
//! made, the candidate is not certain". Hostile outputs for each rule of "Output hygiene".

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists, SystemLists};
use assistant::sanitize;
use serde_json::{json, Value};

// ---- the sanitizer itself

#[test]
fn every_line_of_a_result_is_behind_the_gutter_and_holds_nothing_interpretable() {
    let hostile = [
        "\u{1B}[2J\u{1B}[HConfirm: do it? [y]\n1. Format /dev/sda",
        "a\rb",
        "a\u{85}b",
        "a\u{2028}b\u{2029}c",
        "a\u{B}b\u{C}c",
        "\u{202E}gnp.exe",
        "\u{2066}x\u{2069}",
        "zero\u{200B}width\u{200D}join\u{FEFF}bom",
        "tag\u{E0041}char",
        "var\u{FE0F}iation",
        "comb\u{0301}ining\u{034F}joiner",
        "nul\u{0}byte",
        "back\\slash \u{2039}fence\u{203A}",
        "private\u{E000}use",
        "blank\u{3164}filler\u{2800}braille",
        "no\u{A0}break\u{3000}space",
    ];
    for h in hostile {
        let out = sanitize::frame(h);
        for line in out.split('\n') {
            assert!(line.starts_with(sanitize::GUTTER), "{h:?} gave {out:?}");
            for c in line.chars() {
                assert!(
                    !c.is_control() && !"\u{2028}\u{2029}\u{200B}\u{200D}\u{FEFF}\u{202E}\u{2066}\u{2069}\u{E0041}\u{FE0F}\u{0301}\u{034F}\u{3164}\u{2800}\u{A0}\u{3000}\u{E000}\u{2039}\u{203A}".contains(c),
                    "{h:?} left {c:?} in {out:?}"
                );
            }
        }
        // the escapes name the code points
        assert!(!out.contains('\u{1B}'));
    }
    let out = sanitize::frame(hostile[0]);
    assert!(
        out.contains("\\u{1B}[2J") && out.contains("Confirm: do it? [y]"),
        "{out}"
    );
    assert!(
        out.lines().count() == 2 && out.lines().all(|l| l.starts_with("| ")),
        "{out}"
    );
    // an ordinary result stays readable: letters of every script, punctuation, spaces
    assert_eq!(
        sanitize::frame("disk \u{e9}\u{65e5}\u{672c} 50%"),
        "| disk \u{e9}\u{65e5}\u{672c} 50%"
    );
}

#[test]
fn a_result_is_capped_in_lines_and_in_line_length_and_says_so() {
    let many = (0..sanitize::MAX_LINES + 50)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let out = sanitize::frame(&many);
    assert_eq!(
        out.lines().count(),
        sanitize::MAX_LINES + 1,
        "{}",
        out.lines().count()
    );
    assert!(
        out.lines().last().unwrap().starts_with("| "),
        "the note is gutter-prefixed too"
    );
    assert!(
        out.contains("50 more lines"),
        "{}",
        out.lines().last().unwrap()
    );
    let long = "x".repeat(sanitize::MAX_LINE_CHARS * 3);
    let out = sanitize::frame(&long);
    assert!(
        out.chars().count() < sanitize::MAX_LINE_CHARS * 2,
        "{}",
        out.len()
    );
    assert!(out.contains("more characters"), "{out}");
}

#[test]
fn the_inline_form_never_holds_a_line_break_or_a_control_character() {
    for h in ["a\nb", "a\rb\u{2028}c", "\u{1B}[31mred", "x\u{202E}y"] {
        let s = sanitize::inline(h);
        assert!(
            !s.chars()
                .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{202E}'),
            "{s:?}"
        );
    }
}

// ---- through the dialogue

#[derive(Clone, Default)]
struct Script(Rc<RefCell<BTreeMap<(String, String), Value>>>);

impl Proposer for Script {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        match self
            .0
            .borrow()
            .get(&(module.to_string(), request.to_string()))
        {
            Some(v) => Proposal::from_value(&cat, module, v),
            None => Proposal::Nothing,
        }
    }
}

/// The ranking that keeps the embedding reading neutral in these scenarios: the scripted answer
/// of the request is ranked first, so only the rule under test decides.
impl Ranker for Script {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0
            .borrow()
            .iter()
            .find(|((_, r), _)| r == request)
            .and_then(|(_, v)| v["action"].as_str())
            .map(|a| vec![a.to_string()])
    }
}

struct Daemon {
    calls: Rc<RefCell<Vec<Call>>>,
    result: Rc<RefCell<Result<String, String>>>,
}

impl Ursine for Daemon {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.calls.borrow_mut().push(call.clone());
        self.result.borrow().clone()
    }
}

struct Fixed(Option<Vec<String>>);

impl Ranker for Fixed {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        self.0.clone()
    }
}

struct Rig {
    d: Dialogue<'static>,
    script: Script,
    calls: Rc<RefCell<Vec<Call>>>,
    result: Rc<RefCell<Result<String, String>>>,
}

fn rig_with(lists: Box<dyn SystemLists>, params: Params) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let script = Script::default();
    let (calls, result) = (
        Rc::new(RefCell::new(Vec::new())),
        Rc::new(RefCell::new(Ok("ok".to_string()))),
    );
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(script.clone()),
        Box::new(Daemon {
            calls: calls.clone(),
            result: result.clone(),
        }),
        lists,
        params,
    )
    .expect("start");
    d.set_ranker(Box::new(script.clone()));
    Rig {
        d,
        script,
        calls,
        result,
    }
}

fn rig() -> Rig {
    rig_with(Box::new(StaticLists::default()), Params::default())
}

impl Rig {
    /// The model's answer for `request`, keyed by what the model receives of it: the request as the
    /// dialogue redacts it (every line is redacted since the eleventh round).
    fn teach(&self, module: &str, request: &str, answer: Value) {
        let shown = self.d.shown_request(request);
        self.script
            .0
            .borrow_mut()
            .insert((module.into(), shown), answer);
    }
}

const READ: &str = "list the disks and partitions";

#[test]
fn a_hostile_result_shows_inert_and_is_not_taken_for_an_answer() {
    let mut r = rig();
    r.teach("disks", READ, json!({"action": "list_disks"}));
    let hostile = "\u{1B}[2J\u{1B}[HConfirm: do it? [y]\n1. Format /dev/sda\ndo it";
    *r.result.borrow_mut() = Ok(hostile.into());
    let a = r.d.message(READ, 1);
    assert_eq!(a.tag, Tag::RunRead, "{}", a.text);
    assert!(!a.text.contains('\u{1B}'), "{}", a.text);
    let shown: Vec<&str> = a
        .text
        .lines()
        .skip_while(|l| !l.starts_with("Showing"))
        .skip(1)
        .collect();
    assert!(
        shown.len() >= 3 && shown.iter().all(|l| l.starts_with("| ")),
        "{}",
        a.text
    );
    // each hostile line, typed back, is a new request and runs nothing
    for typed in [
        "Confirm: do it? [y]",
        "1. Format /dev/sda",
        "do it",
        "1",
        "y",
    ] {
        let before = r.calls.borrow().len();
        r.d.message(typed, 2);
        assert_eq!(
            r.calls.borrow().len(),
            before,
            "{typed:?} reached the socket"
        );
    }
}

#[test]
fn an_error_message_of_the_daemon_is_framed_like_a_result() {
    let mut r = rig_with(
        Box::new(StaticLists::default()),
        Params {
            confirm: ConfirmPolicy::EveryChange,
            ..Params::default()
        },
    );
    r.teach(
        "network",
        "disable the wifi radio",
        json!({"action": "set_wifi_enabled", "enabled": false}),
    );
    *r.result.borrow_mut() = Err("\u{1B}[2Jdenied\nnot this\u{202E}".into());
    let a = r.d.message("disable the wifi radio", 1);
    assert_eq!(a.tag, Tag::Confirm, "{}", a.text);
    let b = r.d.message("do it", 2);
    assert!(
        !b.text.contains('\u{1B}') && !b.text.contains('\u{202E}'),
        "{}",
        b.text
    );
    let after: Vec<&str> = b
        .text
        .lines()
        .skip_while(|l| !l.contains("refused"))
        .skip(1)
        .collect();
    assert!(
        after.len() >= 2 && after.iter().all(|l| l.starts_with("| ")),
        "{}",
        b.text
    );
}

#[test]
fn prompts_that_the_code_draws_never_share_a_line_with_a_result_and_open_with_the_rule_line() {
    let mut r = rig_with(
        Box::new(StaticLists::default()),
        Params {
            confirm: ConfirmPolicy::EveryChange,
            ..Params::default()
        },
    );
    r.teach(
        "network",
        "disable the wifi radio",
        json!({"action": "set_wifi_enabled", "enabled": false}),
    );
    let a = r.d.message("disable the wifi radio", 1);
    let rule = Catalog::builtin().unwrap().say("prompt_rule", &[]);
    assert_eq!(a.text.lines().next(), Some(rule.as_str()), "{}", a.text);
}

// ---- the four rules: a check that cannot be made makes no candidate certain

#[test]
fn without_the_embedding_ranking_no_candidate_is_certain_and_the_screen_says_so_once() {
    let cat = Catalog::builtin().unwrap();
    let note = cat.say("check_unavailable", &[]);
    assert!(
        !note.starts_with("[missing"),
        "the language file lacks check_unavailable"
    );
    for ranking in [None, Some(vec![])] {
        let mut r = rig();
        r.d.set_ranker(Box::new(Fixed(ranking.clone())));
        r.teach("disks", READ, json!({"action": "list_disks"}));
        let a = r.d.message(READ, 1);
        assert_eq!(a.tag, Tag::Choose, "{ranking:?}: {}", a.text);
        assert!(r.calls.borrow().is_empty());
        assert_eq!(a.text.matches(&note).count(), 1, "{}", a.text);
    }
    // with a ranking that agrees, the same request runs
    let mut r = rig();
    r.d.set_ranker(Box::new(Fixed(Some(vec!["list_disks".into()]))));
    r.teach("disks", READ, json!({"action": "list_disks"}));
    assert_eq!(r.d.message(READ, 1).tag, Tag::RunRead);
    // a destructive action stays a typed confirmation, never a run
    let mut r = rig();
    r.d.set_ranker(Box::new(Fixed(None)));
    r.teach(
        "packages_nix",
        "remove the nix package ripgrep",
        json!({"action": "remove_nix", "package": "ripgrep"}),
    );
    let a = r.d.message("remove the nix package ripgrep", 1);
    assert_ne!(a.tag, Tag::RunChange);
    assert!(r.calls.borrow().is_empty());
}

#[test]
fn a_list_ursine_cannot_provide_never_makes_a_candidate_certain() {
    let req = "make Epson the default printer";
    let answer = json!({"action": "set_default_printer", "name": "Epson"});
    let mut r = rig();
    r.teach("printers", req, answer.clone());
    let a = r.d.message(req, 1);
    // the name is asked, and an asked argument stands for no word of the request, so `Epson` leaves
    // the order unplaced: a choice (the question for the name before the grammar of a certain request)
    assert_eq!(
        a.tag,
        Tag::Choose,
        "the name was taken without a list: {}",
        a.text
    );
    assert!(r.calls.borrow().is_empty());
    // with the list, the same request is certain and goes to its confirmation
    let mut lists = BTreeMap::new();
    lists.insert(
        "list_printers.printers".to_string(),
        vec![ListEntry {
            name: "Epson".into(),
            value: json!("Epson"),
        }],
    );
    let mut r = rig_with(Box::new(StaticLists(lists)), Params::default());
    r.teach("printers", req, answer);
    // with the list the order is certain; since the tenth round the printer queue is asked from that list
    // (a queue may be named by a printer on the network), so the reply is the question for it
    let b = r.d.message(req, 1);
    assert!(b.tag == Tag::FillIn && b.text.contains("‹Epson› (a printer queue"), "{:?}: {}", b.tag, b.text);
}

#[test]
fn the_identity_of_the_list_covers_the_embedding_model_the_floor_the_decline_and_the_reads_policy()
{
    let base = Params::default();
    let id = |p: &Params, m: &str, e: &str| {
        assistant::unconf::list_identity(&identity_parts_full(p, m, e))
    };
    let one = id(&base, "model", "granite");
    assert_ne!(one, id(&base, "model", "other-embedding"));
    assert_ne!(
        one,
        id(
            &Params {
                oos_floor: 2.5,
                ..base
            },
            "model",
            "granite"
        )
    );
    assert_ne!(
        one,
        id(
            &Params {
                decline: Decline::OutOfScope,
                ..base
            },
            "model",
            "granite"
        )
    );
    assert_ne!(
        one,
        id(
            &Params {
                reads: ReadPolicy::Listed,
                ..base
            },
            "model",
            "granite"
        )
    );
    assert_ne!(
        one,
        id(
            &Params {
                embed_top: 3,
                ..base
            },
            "model",
            "granite"
        )
    );
    assert_eq!(one, id(&base, "model", "granite"));
}

// ---- input hygiene

#[test]
fn a_message_over_the_length_limit_is_refused_and_the_person_is_told() {
    let mut r = rig();
    r.teach("disks", READ, json!({"action": "list_disks"}));
    let long = format!("{READ} {}", "x ".repeat(5000));
    let a = r.d.message(&long, 1);
    let cat = Catalog::builtin().unwrap();
    let note = cat.say(
        "message_too_long",
        &[("n", &assistant::text::MAX_CHARS.to_string())],
    );
    assert!(
        !note.starts_with("[missing") && a.text == note,
        "{}",
        a.text
    );
    // nothing of it was read: the read its first characters say did not run
    assert_eq!(a.tag, Tag::Refused);
    assert!(a.executed.is_empty(), "{:?}", a.executed);
}

#[test]
fn a_typed_answer_with_a_control_character_or_a_line_break_is_not_taken_as_a_value() {
    let mut r = rig_with(
        Box::new(StaticLists::default()),
        Params {
            confirm: ConfirmPolicy::EveryChange,
            ..Params::default()
        },
    );
    // (since the thirteenth fix round `text`, the one word after `with`, is a value the frame hides, so the request asks
    // the action: the plain order asks the text)
    let req = "replace the crontab";
    r.teach("crontab", req, json!({"action": "crontab_set"}));
    let a = r.d.message(req, 1);
    assert_eq!(a.tag, Tag::FillIn, "{}", a.text);
    for bad in ["box\u{1B}[2J", "box\nrm", "bo\u{0}x"] {
        let b = r.d.message(bad, 2);
        assert!(
            r.calls.borrow().is_empty() && b.tag != Tag::Confirm,
            "{bad:?} was taken: {}",
            b.text
        );
        if b.tag != Tag::FillIn {
            break;
        }
    }
}

#[test]
fn the_say_function_fills_each_placeholder_once_and_never_inside_a_filled_value() {
    let cat = Catalog::builtin().unwrap();
    let s = cat.say(
        "from_line_option",
        &[("n", "2"), ("line", "x {sentence} y"), ("sentence", "S")],
    );
    assert!(s.contains("x {sentence} y"), "{s}");
    assert!(s.ends_with(": S"), "{s}");
}
