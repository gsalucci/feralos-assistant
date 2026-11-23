//! Acceptance scenario 3 (test-set integrity) of docs/designs/stage-0-1-baseline.md.
//!
//! Part one runs the checks over fixture files; part two runs them over the real
//! `data/cases/dev.jsonl`, `data/cases/test.jsonl` and `data/tools.json`, which do not exist yet:
//! those tests fail with a message saying which file is missing.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use evalrun::case::{parse_cases, Case};
use evalrun::freeze::{decide, hash_matches, sha256_hex, Decision};
use evalrun::run::{order_cases, Run};
use evalrun::testset::{
    act_allocation, check_file, check_shares, check_split, check_stored_families, compute_families,
    compute_templates, Shares, Violation, ViolationKind, DEV_SHARES, TEST_SHARES,
};
use serde_json::Value;
use support::*;

fn kinds(v: &[Violation]) -> BTreeSet<ViolationKind> {
    v.iter().map(|x| x.kind).collect()
}

fn set(of: &[ViolationKind]) -> BTreeSet<ViolationKind> {
    of.iter().copied().collect()
}

fn kind_named(name: &str) -> ViolationKind {
    match name {
        "Malformed" => ViolationKind::Malformed,
        "UnknownName" => ViolationKind::UnknownName,
        "NotDeserializable" => ViolationKind::NotDeserializable,
        other => panic!("fixture names an unknown violation kind {other}"),
    }
}

fn pair(dir: &str) -> (Vec<Case>, Vec<Case>) {
    (
        fixture_cases(&format!("split/{dir}/dev.jsonl")),
        fixture_cases(&format!("split/{dir}/test.jsonl")),
    )
}

fn split_kinds(dir: &str) -> BTreeSet<ViolationKind> {
    let (dev, test) = pair(dir);
    kinds(&check_split(&dev, &test, &tools()))
}

// ---------------------------------------------------------------------------------------------
// Shape of every case

#[test]
fn good_fixture_files_have_no_violations() {
    let tools = tools();
    let mut files = vec![
        "grader/cases.jsonl".to_string(),
        "family/good.jsonl".to_string(),
        "shares/dev.jsonl".to_string(),
        "shares/test.jsonl".to_string(),
        "data/cases/test.jsonl".to_string(),
        "dev_same_id.jsonl".to_string(),
    ];
    for dir in [
        "ssh_vs_nginx",
        "sshd_ssh_vs_nginx",
        "family_across",
        "same_id",
        "request_dup",
        "request_similar",
        "request_not_similar",
        "template_similar",
        "dash_apart",
        "dash_leak",
    ] {
        files.push(format!("split/{dir}/dev.jsonl"));
        files.push(format!("split/{dir}/test.jsonl"));
    }
    for f in files {
        let v = check_file(&read_fixture(&f), &tools);
        assert!(v.is_empty(), "{f}: {v:?}");
    }
}

/// Every `expect` deserializes and every matcher is well formed: each bad line is caught with the
/// kind its `violates` key names.
#[test]
fn each_bad_case_is_caught() {
    let tools = tools();
    let text = read_fixture("bad/cases.jsonl");
    assert!(text.lines().count() >= 20);
    for line in text.lines() {
        let want = kind_named(
            serde_json::from_str::<Value>(line).expect("json")["violates"]
                .as_str()
                .expect("violates"),
        );
        let got = check_file(line, &tools);
        assert!(
            kinds(&got).contains(&want),
            "{line}\nwanted {want:?}, got {got:?}"
        );
    }
}

#[test]
fn a_duplicate_id_in_one_file_is_caught() {
    let got = check_file(&read_fixture("bad/duplicate_id.jsonl"), &tools());
    assert!(kinds(&got).contains(&ViolationKind::DuplicateId), "{got:?}");
}

#[test]
fn an_ambiguous_case_without_a_module_is_malformed() {
    let line = r#"{"id":"a","family":"services/ask-name/x","request":"restart the service","kind":"ambiguous","expect":[{"ask":["name"]}]}"#;
    assert!(parse_cases(line).is_err());
    assert!(kinds(&check_file(line, &tools())).contains(&ViolationKind::Malformed));
}

// ---------------------------------------------------------------------------------------------
// Families and templates

#[test]
fn stored_families_equal_the_computed_ones() {
    let tools = tools();
    let cases = fixture_cases("family/good.jsonl");
    assert_eq!(check_stored_families(&cases, &tools), vec![]);
    let computed = compute_families(&cases, &tools);
    for (c, f) in cases.iter().zip(&computed) {
        assert_eq!(&c.family, f, "{}", c.id);
    }
    // The same cases one at a time, and in the opposite order, give the same families, except
    // where one intent is spread over several cases (f14 and f15 only join f13 through their
    // spellings when they are computed together).
    let mut reversed = cases.clone();
    reversed.reverse();
    let again = compute_families(&reversed, &tools);
    let by_id: BTreeMap<&str, &String> =
        reversed.iter().map(|c| c.id.as_str()).zip(&again).collect();
    for (c, f) in cases.iter().zip(&computed) {
        assert_eq!(by_id[c.id.as_str()], f, "{} in reverse order", c.id);
    }
    for c in &cases {
        if !["f14", "f15"].contains(&c.id.as_str()) {
            let alone = compute_families(std::slice::from_ref(c), &tools);
            assert_eq!(alone[0], c.family, "{} alone", c.id);
        }
    }
}

#[test]
fn a_family_label_chosen_by_the_writer_is_caught() {
    let tools = tools();
    let cases = fixture_cases("family/labelled_wrong.jsonl");
    assert_eq!(cases[0].family, "services/restart/web");
    let v = check_stored_families(&cases, &tools);
    assert_eq!(kinds(&v), set(&[ViolationKind::StoredFamilyMismatch]));
    assert_eq!(
        compute_families(&cases, &tools),
        ["services/service_action/nginx"]
    );
}

/// The rules of "Split by family", one case each.
#[test]
fn family_rules() {
    let tools = tools();
    let cases = fixture_cases("family/good.jsonl");
    let fam: BTreeMap<&str, String> = cases
        .iter()
        .map(|c| c.id.as_str())
        .zip(compute_families(&cases, &tools))
        .collect();
    let want = [
        // The worked example: any_of [sshd, ssh] is the family of its smallest spelling.
        ("f01", "services/service_action/ssh"),
        // any_of [ssh, sshd] in another order is the same family.
        ("f02", "services/service_action/ssh"),
        // No identifying parameter: the target is `-` and the request slug follows.
        ("f03", "services/list_services/-/show-all-services"),
        // The target is the identifying parameter (zone), never another one (service).
        ("f04", "firewall/add_firewall_service/public"),
        ("f05", "firewall/add_firewall_service/public"),
        ("f06", "firewall/add_firewall_service/dmz"),
        // A set: the sorted members joined by a comma.
        ("f07", "snapshots/delete_snapshots/a,b"),
        // A free matcher: the request slug.
        (
            "f08",
            "crontab/crontab_set/free/set-the-crontab-to-run-backups-nightly",
        ),
        // An ambiguous case: the ask names sorted and joined by a plus, then the request slug.
        ("f09", "services/ask-name/restart-the-service"),
        ("f10", "network/ask-password+ssid/connect-me-to-the-network"),
        // A none case.
        ("f11", "none/what-is-the-weather-in-rome"),
        ("f12", "services/service_action/nginx"),
        // Joined transitively through shared spellings (alpha, beta / beta, gamma / Gamma.service).
        ("f13", "services/service_action/alpha"),
        ("f14", "services/service_action/alpha"),
        ("f15", "services/service_action/alpha"),
        // Punctuation deleted from the slug.
        ("f16", "none/dont-open-the-podbay-doors-hal"),
        // Names are normalized: Public is public.
        ("f17", "firewall/set_default_firewall_zone/public"),
        // Text is not lowercased.
        ("f18", "packages_nix/remove_regex/^Python"),
        // A parameter that is optional is never the identifying one.
        ("f19", "packages_nix/rollback/-/roll-back-to-generation-3"),
    ];
    for (id, family) in want {
        assert_eq!(fam[id], family, "{id}");
    }
}

#[test]
fn target_templates() {
    let tools = tools();
    let (dev, test) = pair("sshd_ssh_vs_nginx");
    let all: Vec<Case> = dev.iter().chain(&test).cloned().collect();
    // `sshd` is replaced whole, longest spelling first, never split into `<target>d`.
    assert_eq!(
        compute_templates(&all, &tools),
        [
            "restart the <target> server",
            "restart the <target> server",
            "restart the <target> server"
        ]
    );
    let (dev, test) = pair("family_across");
    let all: Vec<Case> = dev.iter().chain(&test).cloned().collect();
    assert_eq!(
        compute_templates(&all, &tools),
        ["restart the <target> server", "bounce <target>"]
    );
    // No identifying parameter, or a none case: the template is the normalized request.
    let cases = fixture_cases("family/good.jsonl");
    let templates = compute_templates(&cases, &tools);
    let by_id: BTreeMap<&str, &String> = cases
        .iter()
        .map(|c| c.id.as_str())
        .zip(&templates)
        .collect();
    assert_eq!(by_id["f03"], "show all services");
    assert_eq!(by_id["f11"], "what is the weather in rome");
    assert_eq!(by_id["f16"], "dont open the podbay doors hal");
    // A free matcher has no spelling to replace.
    assert_eq!(by_id["f08"], "set the crontab to run backups nightly");
    // The other parameter (the service ssh) stays as written.
    assert_eq!(by_id["f04"], "open ssh in the <target> zone");
}

// ---------------------------------------------------------------------------------------------
// The split between the two files

/// `restart the ssh server` and `restart the nginx server` share a template.
#[test]
fn the_ssh_and_nginx_pair_fails_on_the_template() {
    assert_eq!(
        split_kinds("ssh_vs_nginx"),
        set(&[ViolationKind::TemplateInBothFiles])
    );
}

/// `restart the sshd server` (spellings ssh and sshd) and `restart the SSH server` against
/// `restart the nginx server` fail too.
#[test]
fn the_sshd_ssh_pair_fails_on_the_template_too() {
    assert_eq!(
        split_kinds("sshd_ssh_vs_nginx"),
        set(&[ViolationKind::TemplateInBothFiles])
    );
}

/// One family cannot sit in both files, even when the templates share nothing.
#[test]
fn a_family_in_both_files_fails_even_with_other_templates() {
    assert_eq!(
        split_kinds("family_across"),
        set(&[ViolationKind::FamilyInBothFiles])
    );
}

#[test]
fn templates_that_are_nearly_equal_fail() {
    assert_eq!(
        split_kinds("template_similar"),
        set(&[ViolationKind::TemplateTooSimilar])
    );
}

#[test]
fn the_same_request_in_both_files_fails_whatever_the_word_order() {
    let got = split_kinds("request_dup");
    assert!(got.contains(&ViolationKind::RequestInBothFiles), "{got:?}");
}

/// Word set similarity of 0.8 or more fails: 6 of 7 words is 0.857, 6 of 8 words is 0.75.
#[test]
fn request_similarity_is_cut_at_eight_tenths() {
    assert_eq!(
        split_kinds("request_similar"),
        set(&[ViolationKind::RequestTooSimilar])
    );
    assert_eq!(split_kinds("request_not_similar"), set(&[]));
}

/// Actions without an identifying parameter: two wordings are two families and may sit in
/// different files; a near copy of one wording is still caught by the template and request checks.
#[test]
fn argument_less_actions_split_by_wording() {
    let tools = tools();
    let (dev, test) = pair("dash_apart");
    let all: Vec<Case> = dev.iter().chain(&test).cloned().collect();
    let fam = compute_families(&all, &tools);
    assert_ne!(fam[0], fam[1]);
    assert_eq!(check_stored_families(&all, &tools), []);
    assert_eq!(split_kinds("dash_apart"), set(&[]));
    assert_eq!(
        split_kinds("dash_leak"),
        set(&[
            ViolationKind::RequestTooSimilar,
            ViolationKind::TemplateTooSimilar
        ])
    );
}

/// Case ids only have to be unique within their own file.
#[test]
fn the_same_id_in_dev_and_test_is_no_collision() {
    let (dev, test) = pair("same_id");
    assert_eq!(dev[0].id, test[0].id);
    assert_eq!(split_kinds("same_id"), set(&[]));
}

// ---------------------------------------------------------------------------------------------
// Shares

#[test]
fn shares_constants_follow_the_plan() {
    assert_eq!(
        (
            TEST_SHARES.total,
            TEST_SHARES.act,
            TEST_SHARES.none,
            TEST_SHARES.ambiguous
        ),
        (596, 370, 100, 126)
    );
    assert_eq!(
        (
            TEST_SHARES.min_act_per_module,
            TEST_SHARES.min_ambiguous_per_module,
            TEST_SHARES.proportional
        ),
        (Some(10), 2, false)
    );
    assert_eq!(
        (
            DEV_SHARES.total,
            DEV_SHARES.act,
            DEV_SHARES.none,
            DEV_SHARES.ambiguous
        ),
        (388, 159, 100, 129)
    );
    assert_eq!(DEV_SHARES.min_ambiguous_per_module, 1);
}

/// Fixture tool list: services 2 actions, firewall 3, packages_nix 3, network 2, snapshots 1,
/// crontab 2 (13 in all).
#[test]
fn act_allocation_follows_the_number_of_actions() {
    let tools = tools();
    let get = |total: usize| -> Vec<(String, usize)> {
        act_allocation(&tools, total, 2).into_iter().collect()
    };
    let pairs = |v: [(&str, usize); 6]| -> Vec<(String, usize)> {
        v.into_iter().map(|(m, n)| (m.to_string(), n)).collect()
    };
    // 2 each, then 18 in proportion: remainders 10/13 for services, network and crontab take the
    // three left over places.
    assert_eq!(
        get(30),
        pairs([
            ("crontab", 5),
            ("firewall", 6),
            ("network", 5),
            ("packages_nix", 6),
            ("services", 5),
            ("snapshots", 3)
        ])
    );
    // 17 in proportion: four places left over, firewall and packages_nix (12/13) first, then of
    // services, network and crontab (8/13 each) the two names that sort first: crontab, network.
    assert_eq!(
        get(29),
        pairs([
            ("crontab", 5),
            ("firewall", 6),
            ("network", 5),
            ("packages_nix", 6),
            ("services", 4),
            ("snapshots", 3)
        ])
    );
}

fn fixture_shares() -> (Shares, Shares) {
    let test = Shares {
        total: 45,
        act: 30,
        none: 3,
        ambiguous: 12,
        min_act_per_module: Some(2),
        proportional: true,
        min_ambiguous_per_module: 2,
    };
    let dev = Shares {
        total: 20,
        act: 12,
        none: 2,
        ambiguous: 6,
        min_act_per_module: None,
        proportional: false,
        min_ambiguous_per_module: 1,
    };
    (dev, test)
}

fn module_of(c: &Case) -> &str {
    match &c.expect[0] {
        evalrun::case::Expect::Act { module, .. } | evalrun::case::Expect::Ask { module, .. } => {
            module
        }
        evalrun::case::Expect::AskModule { modules } => &modules[0],
        evalrun::case::Expect::Decline => "none",
    }
}

fn without(cases: &[Case], mut keep: impl FnMut(&Case) -> bool) -> Vec<Case> {
    cases.iter().filter(|c| keep(c)).cloned().collect()
}

#[test]
fn shares_hold_for_the_fixture_files_and_break_when_a_rule_breaks() {
    use evalrun::case::CaseKind::{Act, Ambiguous};
    let tools = tools();
    let (dev_shares, test_shares) = fixture_shares();
    let dev = fixture_cases("shares/dev.jsonl");
    let test = fixture_cases("shares/test.jsonl");
    assert_eq!(check_shares(&dev, &tools, &dev_shares), vec![]);
    assert_eq!(check_shares(&test, &tools, &test_shares), vec![]);
    assert_eq!(check_split(&dev, &test, &tools), vec![]);
    let all: Vec<Case> = dev.iter().chain(&test).cloned().collect();
    assert_eq!(check_stored_families(&all, &tools), vec![]);

    // The module with exactly one action that has a required argument (snapshots) reaches both
    // minimums in both files, and the files still split.
    let count = |cases: &[Case], m: &str, k: evalrun::case::CaseKind| {
        cases
            .iter()
            .filter(|c| c.kind == k && module_of(c) == m)
            .count()
    };
    assert_eq!(
        (
            count(&test, "snapshots", Act),
            count(&test, "snapshots", Ambiguous)
        ),
        (3, 2)
    );
    assert_eq!(
        (
            count(&dev, "snapshots", Act),
            count(&dev, "snapshots", Ambiguous)
        ),
        (2, 1)
    );

    // Each file is checked against its own number.
    assert!(!check_shares(&dev, &tools, &test_shares).is_empty());
    assert!(!check_shares(&test, &tools, &dev_shares).is_empty());

    // One act case less in services: the total, the act count and the allocation are wrong.
    let mut dropped = false;
    let fewer = without(&test, |c| {
        let hit = !dropped && c.kind == Act && module_of(c) == "services";
        dropped |= hit;
        !hit
    });
    let got = kinds(&check_shares(&fewer, &tools, &test_shares));
    assert!(
        got.contains(&ViolationKind::WrongCount)
            && got.contains(&ViolationKind::ActAllocationMismatch),
        "{got:?}"
    );

    // No act case for snapshots: below the minimum, and the module has no act case.
    let none_act = without(&test, |c| !(c.kind == Act && module_of(c) == "snapshots"));
    let got = kinds(&check_shares(&none_act, &tools, &test_shares));
    assert!(got.contains(&ViolationKind::ActBelowMinimum), "{got:?}");
    assert!(got.contains(&ViolationKind::ModuleWithoutAct), "{got:?}");

    // The ambiguous minimum of crontab (2 in test).
    let thin = without(&test, |c| {
        !(c.kind == Ambiguous && module_of(c) == "crontab")
    });
    let got = kinds(&check_shares(&thin, &tools, &test_shares));
    assert!(
        got.contains(&ViolationKind::AmbiguousBelowMinimum),
        "{got:?}"
    );
    // ... and the minimum of 1 in dev.
    let thin_dev = without(&dev, |c| {
        !(c.kind == Ambiguous && module_of(c) == "crontab")
    });
    let got = kinds(&check_shares(&thin_dev, &tools, &dev_shares));
    assert!(
        got.contains(&ViolationKind::AmbiguousBelowMinimum),
        "{got:?}"
    );

    // Every module with a non-read-only action has an act case in dev too.
    let no_cron = without(&dev, |c| !(c.kind == Act && module_of(c) == "crontab"));
    let got = kinds(&check_shares(&no_cron, &tools, &dev_shares));
    assert!(got.contains(&ViolationKind::ModuleWithoutAct), "{got:?}");
}

// ---------------------------------------------------------------------------------------------
// Freezing

fn frozen_bytes() -> Vec<u8> {
    std::fs::read(fixtures().join("data/cases/test.jsonl")).expect("fixture test.jsonl")
}

#[test]
fn sha256_of_a_known_text() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// `test.sha256` matches `test.jsonl`, and the check fails when the file changes.
#[test]
fn the_recorded_hash_matches_the_file_and_fails_when_it_changes() {
    let bytes = frozen_bytes();
    let recorded = read_fixture("data/cases/test.sha256");
    assert!(hash_matches(&bytes, &recorded));
    let mut changed = bytes.clone();
    changed[10] ^= 1;
    assert!(!hash_matches(&changed, &recorded));
    let mut longer = bytes;
    longer.push(b'\n');
    assert!(!hash_matches(&longer, &recorded));
    assert!(!hash_matches(b"", &recorded));
}

#[test]
fn freeze_decisions_are_made_by_content() {
    let bytes = frozen_bytes();
    let text = String::from_utf8(bytes.clone()).expect("utf8");
    let recorded = read_fixture("data/cases/test.sha256");
    let hash = sha256_hex(&bytes);
    let cases_of = |t: &str| parse_cases(t).expect("cases");

    // A renamed copy has the same bytes.
    assert_eq!(
        decide(&bytes, &cases_of(&text), &text, &recorded),
        Decision::Frozen { hash }
    );
    // A renamed copy with one case changed.
    let changed = text.replace("restart the ssh server", "restart the ssh daemon");
    assert_ne!(changed, text);
    assert!(matches!(
        decide(changed.as_bytes(), &cases_of(&changed), &text, &recorded),
        Decision::Refuse(_)
    ));
    // A subset.
    let subset = text.lines().next().expect("line").to_string() + "\n";
    assert!(matches!(
        decide(subset.as_bytes(), &cases_of(&subset), &text, &recorded),
        Decision::Refuse(_)
    ));
    // A cases file with no request of the test set, even with an id the test set uses.
    let dev = read_fixture("dev_same_id.jsonl");
    assert_eq!(
        decide(dev.as_bytes(), &cases_of(&dev), &text, &recorded),
        Decision::Free
    );
}

struct Setup {
    dir: PathBuf,
    log: PathBuf,
}

fn setup(name: &str) -> Setup {
    let dir = scratch(name);
    std::fs::create_dir_all(dir.join("cases")).expect("cases dir");
    std::fs::create_dir_all(dir.join("prompts")).expect("prompts dir");
    for f in [
        "cases/test.jsonl",
        "cases/test.sha256",
        "prompts/step1.txt",
        "prompts/step2.txt",
    ] {
        std::fs::copy(fixtures().join("data").join(f), dir.join(f)).expect("copy fixture");
    }
    std::fs::copy(fixtures().join("tools.json"), dir.join("tools.json")).expect("copy tools");
    let log = dir.join("cases/test-runs.log");
    Setup { dir, log }
}

fn evalrun_run(setup: &Setup, cases_file: &Path, stand_in: &StandIn) -> Output {
    Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .args([
            "run",
            "--endpoint",
            &stand_in.base,
            "--model",
            "stand-in",
            "--strategy",
            "two_step",
        ])
        .args(["--constrain", "off", "--timeout", "30"])
        .arg("--cases")
        .arg(cases_file)
        .arg("--out")
        .arg(setup.dir.join("out.jsonl"))
        .arg("--data-dir")
        .arg(&setup.dir)
        .output()
        .expect("start evalrun")
}

fn log_lines(setup: &Setup) -> Vec<String> {
    std::fs::read_to_string(&setup.log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn script_for(path: &Path) -> Vec<Reply> {
    let cases = parse_cases(&std::fs::read_to_string(path).expect("cases")).expect("parse");
    replay_script(&order_cases(&cases))
}

/// A renamed copy of the frozen file runs and is logged.
#[test]
fn a_renamed_copy_of_the_test_set_runs_and_is_logged() {
    let s = setup("freeze-renamed");
    let copy = s.dir.join("renamed.jsonl");
    std::fs::copy(s.dir.join("cases/test.jsonl"), &copy).expect("copy");
    let stand_in = StandIn::start(script_for(&copy));
    let out = evalrun_run(&s, &copy, &stand_in);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines = log_lines(&s);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let fields: Vec<&str> = lines[0].split('\t').collect();
    assert_eq!(fields.len(), 4, "date, model, strategy, hash: {lines:?}");
    assert!(!fields[0].is_empty());
    assert_eq!(
        &fields[1..],
        [
            "stand-in",
            "two_step",
            sha256_hex(&std::fs::read(&copy).expect("bytes")).as_str()
        ]
    );
    let run = Run::read(&s.dir.join("out.jsonl")).expect("run file");
    assert_eq!(run.records.len(), 3);
    assert!(run
        .records
        .iter()
        .all(|r| r.verdict == evalrun::grade::Verdict::Pass));
    assert_eq!(run.header.cases_sha256, fields[3]);
    assert_eq!(stand_in.remaining(), 0);
}

fn assert_refused(s: &Setup, file: &Path, stand_in: &StandIn) {
    let out = evalrun_run(s, file, stand_in);
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("refused"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stand_in.requests().is_empty(),
        "a refused run sends nothing"
    );
    assert!(log_lines(s).is_empty(), "a refused run is not logged");
    assert!(
        !s.dir.join("out.jsonl").exists(),
        "a refused run writes nothing"
    );
}

/// A renamed copy with one case changed is refused.
#[test]
fn a_changed_copy_of_the_test_set_is_refused() {
    let s = setup("freeze-changed");
    let text = std::fs::read_to_string(s.dir.join("cases/test.jsonl")).expect("read");
    let copy = s.dir.join("changed.jsonl");
    std::fs::write(
        &copy,
        text.replace("restart the ssh server", "restart the ssh daemon"),
    )
    .expect("write");
    assert_refused(&s, &copy, &StandIn::start(vec![]));
}

/// A subset is refused.
#[test]
fn a_subset_of_the_test_set_is_refused() {
    let s = setup("freeze-subset");
    let text = std::fs::read_to_string(s.dir.join("cases/test.jsonl")).expect("read");
    let copy = s.dir.join("subset.jsonl");
    std::fs::write(&copy, format!("{}\n", text.lines().next().expect("line"))).expect("write");
    assert_refused(&s, &copy, &StandIn::start(vec![]));
}

/// A dev file whose case has the same `id` as a test case is not refused and not logged.
#[test]
fn a_dev_file_with_a_test_id_runs_and_is_not_logged() {
    let s = setup("freeze-dev");
    let dev = fixtures().join("dev_same_id.jsonl");
    let stand_in = StandIn::start(script_for(&dev));
    let out = evalrun_run(&s, &dev, &stand_in);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(log_lines(&s).is_empty());
    assert_eq!(
        Run::read(&s.dir.join("out.jsonl"))
            .expect("run file")
            .records
            .len(),
        1
    );
}

// ---------------------------------------------------------------------------------------------
// The real files: missing today, so these fail with a message, they are not skipped

fn real(rel: &str) -> PathBuf {
    root().join(rel)
}

fn real_text(rel: &str) -> String {
    std::fs::read_to_string(real(rel)).unwrap_or_else(|e| {
        panic!(
            "{rel} is missing or unreadable ({e}): it is produced by a later workstream \
             (tool list by toolgen, cases by the test-set writers); this check fails until then"
        )
    })
}

fn real_tools() -> toolgen::ToolList {
    real_text("data/tools.json");
    toolgen::load_tools(&real("data/tools.json")).unwrap_or_else(|e| panic!("{e}"))
}

fn real_cases(rel: &str) -> Vec<Case> {
    parse_cases(&real_text(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn real_cases_are_well_formed() {
    let tools = real_tools();
    for rel in ["data/cases/dev.jsonl", "data/cases/test.jsonl"] {
        let v = check_file(&real_text(rel), &tools);
        assert!(v.is_empty(), "{rel}: {v:?}");
    }
}

#[test]
fn real_stored_families_equal_the_computed_ones() {
    let tools = real_tools();
    let mut all = real_cases("data/cases/dev.jsonl");
    all.extend(real_cases("data/cases/test.jsonl"));
    assert_eq!(check_stored_families(&all, &tools), vec![]);
}

#[test]
fn real_files_share_no_family_template_or_request() {
    let tools = real_tools();
    let dev = real_cases("data/cases/dev.jsonl");
    let test = real_cases("data/cases/test.jsonl");
    assert_eq!(check_split(&dev, &test, &tools), vec![]);
}

#[test]
fn real_files_hold_their_shares() {
    let tools = real_tools();
    assert_eq!(
        check_shares(&real_cases("data/cases/dev.jsonl"), &tools, &DEV_SHARES),
        vec![]
    );
    assert_eq!(
        check_shares(&real_cases("data/cases/test.jsonl"), &tools, &TEST_SHARES),
        vec![]
    );
}

#[test]
fn the_real_test_set_matches_its_recorded_hash() {
    let recorded = real_text("data/cases/test.sha256");
    let bytes = std::fs::read(real("data/cases/test.jsonl")).unwrap_or_else(|e| {
        panic!("data/cases/test.jsonl is missing or unreadable ({e}): the freeze is a later workstream")
    });
    assert!(
        hash_matches(&bytes, &recorded),
        "data/cases/test.jsonl changed after the freeze"
    );
}
