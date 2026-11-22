//! Acceptance scenario 2 (grader) of docs/designs/stage-0-1-baseline.md.
//!
//! Everything here fails today because the grader is not implemented. No test waits on the clock:
//! the stand-in endpoint answers on arrival and a timeout test waits for the runner's own timeout
//! to fire (its only assertion is the verdict).

mod support;

use std::collections::BTreeSet;
use std::process::Command;

use evalrun::case::{parse_case, parse_matcher, Matcher};
use evalrun::grade::{grade, Verdict};
use evalrun::normalize::{
    matches, normalize_request, normalize_value, param_kind, request_slug, ParamKind,
};
use evalrun::report::{compare, majority, mcnemar_exact, report, wilson, Interval};
use evalrun::run::{order_cases, run_cases, Run, MAX_ANSWER_TOKENS, SEED};
use serde_json::{json, Value};
use support::*;
use toolgen::Param;

// ---------------------------------------------------------------------------------------------
// The answer table

struct Entry {
    name: String,
    case: evalrun::case::Case,
    step1: String,
    step2: Option<String>,
    verdict: Verdict,
}

fn entries() -> Vec<Entry> {
    read_fixture("grader/answers.jsonl")
        .lines()
        .map(|line| {
            let v: Value = serde_json::from_str(line).expect("answers.jsonl line");
            Entry {
                name: v["name"].as_str().expect("name").to_string(),
                case: parse_case(&v["case"].to_string()).expect("case in answers.jsonl"),
                step1: v["step1"].as_str().expect("step1").to_string(),
                step2: v["step2"].as_str().map(str::to_string),
                verdict: serde_json::from_value(v["verdict"].clone()).expect("verdict"),
            }
        })
        .collect()
}

fn group(prefix: &str) -> Vec<Entry> {
    let all: Vec<Entry> = entries()
        .into_iter()
        .filter(|e| e.name.starts_with(prefix))
        .collect();
    assert!(!all.is_empty(), "no fixture entries named {prefix}*");
    all
}

fn grade_group(prefix: &str) {
    let tools = tools();
    for e in group(prefix) {
        let got = grade(&e.case, &tools, &e.step1, e.step2.as_deref());
        assert_eq!(
            got, e.verdict,
            "{}: step one {:?}, step two {:?}",
            e.name, e.step1, e.step2
        );
    }
}

/// Shapes real models produce: fence, reasoning block, prose around, two objects, trailing comma.
#[test]
fn answer_shapes_parse_to_the_stated_verdict() {
    grade_group("parse/");
}

/// Wrong, malformed and empty answers each land in their named verdict.
#[test]
fn wrong_malformed_and_empty_answers_land_in_their_named_verdict() {
    grade_group("verdict/");
}

/// Answers that qualify for two verdicts get the first one of the precedence order; a `none` case
/// passes only on a decline; an `ambiguous` case only on an ask in the expected module naming a
/// listed parameter (a wrong step-one route followed by a listed ask is `wrong_module`).
#[test]
fn precedence_table() {
    grade_group("precedence/");
}

/// Unmentioned arguments, defaults, matchers and normalization seen through the verdict.
#[test]
fn argument_rules() {
    grade_group("args/");
}

#[test]
fn the_fixture_covers_every_verdict() {
    let seen: BTreeSet<Verdict> = entries().iter().map(|e| e.verdict).collect();
    let all = [
        Verdict::Pass,
        Verdict::Invalid,
        Verdict::WrongKind,
        Verdict::WrongModule,
        Verdict::WrongAction,
        Verdict::WrongArguments,
    ];
    assert_eq!(seen, all.into_iter().collect());
}

// ---------------------------------------------------------------------------------------------
// Through the runner and a stand-in endpoint

/// A stand-in that replays the expected answers makes the runner and the report say 100%.
#[test]
fn stand_in_replaying_expected_answers_gives_one_hundred_percent() {
    let tools = tools();
    let cases = fixture_cases("grader/cases.jsonl");
    // Run order: sorted by module (`none` for a decline), then id.
    let order = [
        "g09", "g05", "g07", "g10", "g03", "g06", "g11", "g01", "g02", "g04", "g08",
    ];
    let by_id = |id: &str| cases.iter().find(|c| c.id == id).expect("case");
    let ordered: Vec<_> = order.iter().map(|id| by_id(id)).collect();
    let sorted: Vec<&str> = order_cases(&cases).iter().map(|c| c.id.as_str()).collect();
    assert_eq!(sorted, order);

    let stand_in = StandIn::start(replay_script(&ordered));
    let records = run_cases(&config(&stand_in.base, true), &prompts(), &cases, &tools);
    let ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, order, "records in run order");
    for r in &records {
        assert_eq!(r.verdict, Verdict::Pass, "{}: {:?}", r.id, r);
    }
    // One request per step: a decline is one request, everything else two.
    assert_eq!(stand_in.requests().len(), 2 * cases.len() - 1);
    assert_eq!(stand_in.remaining(), 0);
    assert!(records
        .iter()
        .all(|r| (r.step2.is_none()) == (r.kind == "none")));

    let run = run_of("stand-in", records);
    let rep = report(&[run]).expect("report");
    assert_eq!(rep.overall.n, cases.len());
    assert_eq!(rep.overall.count, cases.len());
    assert!((rep.overall.accuracy - 1.0).abs() < 1e-12);
    assert_eq!(rep.per_kind["act"].n, 8);
    assert_eq!(rep.per_kind["none"].n, 1);
    assert_eq!(rep.per_kind["ambiguous"].n, 2);
}

/// Every row of the answer table, replayed through the runner, lands in the same verdict.
#[test]
fn stand_in_replaying_the_answer_table_gives_the_stated_verdicts() {
    let tools = tools();
    for e in entries() {
        let mut script = vec![Reply::say(e.step1.clone())];
        script.extend(e.step2.clone().map(Reply::say));
        let stand_in = StandIn::start(script);
        let records = run_cases(
            &config(&stand_in.base, true),
            &prompts(),
            std::slice::from_ref(&e.case),
            &tools,
        );
        assert_eq!(records.len(), 1, "{}", e.name);
        assert_eq!(records[0].verdict, e.verdict, "{}", e.name);
        assert_eq!(
            stand_in.remaining(),
            0,
            "{}: the runner asked for fewer answers",
            e.name
        );
        assert_eq!(
            stand_in.requests().len(),
            1 + usize::from(e.step2.is_some()),
            "{}: step two is asked only after a module was named",
            e.name
        );
    }
}

#[test]
fn a_server_error_and_a_timeout_are_invalid() {
    let tools = tools();
    let cases = fixture_cases("grader/cases.jsonl");
    let case = cases.iter().find(|c| c.id == "g03").expect("g03").clone();
    for reply in [Reply::ServerError, Reply::Hang] {
        let stand_in = StandIn::start(vec![reply]);
        let mut cfg = config(&stand_in.base, true);
        cfg.timeout_secs = 1;
        let records = run_cases(&cfg, &prompts(), std::slice::from_ref(&case), &tools);
        assert_eq!(records[0].verdict, Verdict::Invalid);
        assert_eq!(records[0].step1.answer, "");
        assert!(records[0].step2.is_none());
        assert_eq!(
            stand_in.requests().len(),
            1,
            "no step two after a failed step one"
        );
    }
}

#[test]
fn records_carry_the_timings_the_server_reports() {
    let tools = tools();
    let cases = fixture_cases("grader/cases.jsonl");
    let case = cases.iter().find(|c| c.id == "g03").expect("g03").clone();
    let stand_in = StandIn::start(vec![Reply::Content {
        text: json!({ "module": "none" }).to_string(),
        prompt_n: 321,
        prompt_ms: 1500.0,
        predicted_n: 17,
        predicted_ms: 250.0,
    }]);
    let records = run_cases(&config(&stand_in.base, true), &prompts(), &[case], &tools);
    let s = &records[0].step1;
    assert_eq!((s.prompt_tokens, s.answer_tokens), (321, 17));
    assert!((s.prompt_seconds - 1.5).abs() < 1e-9);
    assert!((s.generation_seconds - 0.25).abs() < 1e-9);
    assert_eq!(s.answer, json!({ "module": "none" }).to_string());
}

/// What the runner sends: the fixed sampling settings, the request as the user message, the
/// module's actions in step two, and the schemas of `toolgen` only under `--constrain on`.
#[test]
fn request_body_carries_the_fixed_settings_prompts_and_schemas() {
    let tools = tools();
    let cases = fixture_cases("grader/cases.jsonl");
    let case = cases.iter().find(|c| c.id == "g01").expect("g01").clone();
    for constrain in [true, false] {
        let (one, two) = expected_texts(&case);
        let stand_in = StandIn::start(vec![Reply::say(one), Reply::say(two.expect("step two"))]);
        let cfg = config(&stand_in.base, constrain);
        let records = run_cases(&cfg, &prompts(), std::slice::from_ref(&case), &tools);
        assert_eq!(records[0].verdict, Verdict::Pass);
        let requests = stand_in.requests();
        assert_eq!(requests.len(), 2);
        for r in &requests {
            assert_eq!(r.path, "/v1/chat/completions");
            assert_eq!(r.body["model"], cfg.model.as_str());
            assert_eq!(r.body["temperature"], 0);
            assert_eq!(r.body["seed"], SEED);
            assert_eq!(r.body["max_tokens"], MAX_ANSWER_TOKENS);
            let messages = r.body["messages"].as_array().expect("messages");
            let last = messages.last().expect("a message");
            assert_eq!(
                (last["role"].as_str(), last["content"].as_str()),
                (Some("user"), Some(case.request.as_str()))
            );
            assert_eq!(
                r.body.get("response_format").is_some(),
                constrain,
                "response_format"
            );
        }
        let system = |i: usize| {
            requests[i].body["messages"][0]["content"]
                .as_str()
                .expect("system")
                .to_string()
        };
        for module in tools.iter().map(|t| t.module.as_str()) {
            assert!(system(0).contains(module), "step one prompt lists {module}");
        }
        assert!(system(1).contains("service_action") && system(1).contains("list_services"));
        assert!(
            !system(1).contains("get_network"),
            "step two lists only the module's actions"
        );
        if constrain {
            let schema =
                |i: usize| requests[i].body["response_format"]["json_schema"]["schema"].clone();
            assert_eq!(requests[0].body["response_format"]["type"], "json_schema");
            assert_eq!(schema(0), toolgen::modules_schema(&tools));
            assert_eq!(schema(1), toolgen::module_schema(&tools, "services"));
        }
    }
}

#[test]
fn run_files_round_trip() {
    let dir = scratch("run-file-round-trip");
    let run = run_with_passes("m", 7, 3);
    let path = dir.join("run.jsonl");
    run.write(&path).expect("write");
    assert_eq!(Run::read(&path).expect("read"), run);
}

// ---------------------------------------------------------------------------------------------
// Normalization and matchers

fn param(name: &str, ty: &str) -> Param {
    Param {
        name: name.into(),
        ty: ty.into(),
        required: true,
        doc: String::new(),
        example: Value::Null,
        schema: Value::Null,
    }
}

#[test]
fn parameter_kinds() {
    let cases = [
        ("name", "String", ParamKind::Name),
        ("package", "String", ParamKind::Name),
        ("service", "String", ParamKind::Name),
        ("zone", "String", ParamKind::Name),
        ("name", "Option<String>", ParamKind::Name),
        ("path", "String", ParamKind::Path),
        ("file", "String", ParamKind::Path),
        ("target", "String", ParamKind::Path),
        ("device", "String", ParamKind::Path),
        ("uid", "u32", ParamKind::Number),
        ("generation", "Option<u32>", ParamKind::Number),
        ("start_mib", "u64", ParamKind::Number),
        ("dry_run", "bool", ParamKind::Bool),
        ("system", "Option<bool>", ParamKind::Bool),
        ("password", "String", ParamKind::Text),
        ("ssid", "String", ParamKind::Text),
        ("sources", "Vec<String>", ParamKind::Text),
        ("op", "ServiceOp", ParamKind::Text),
        ("settings", "Box<BtrbkSettings>", ParamKind::Text),
    ];
    for (name, ty, want) in cases {
        assert_eq!(param_kind(&param(name, ty)), want, "{name}: {ty}");
    }
}

#[test]
fn normalize_names() {
    let n = |s: &str| normalize_value(ParamKind::Name, &json!(s));
    assert_eq!(n("sshd.service"), json!("sshd"));
    assert_eq!(n("SSHD.Service"), json!("sshd"));
    assert_eq!(n("  Sshd.socket "), json!("sshd"));
    assert_eq!(n("cron.timer"), json!("cron"));
    assert_eq!(n("plain"), json!("plain"));
    assert_eq!(
        n("my.service.name"),
        json!("my.service.name"),
        "only a trailing suffix goes"
    );
    assert_eq!(
        normalize_value(ParamKind::Name, &json!(["A.service", " B"])),
        json!(["a", "b"])
    );
    assert_eq!(normalize_value(ParamKind::Name, &Value::Null), Value::Null);
}

#[test]
fn normalize_paths() {
    let n = |s: &str| normalize_value(ParamKind::Path, &json!(s));
    assert_eq!(n("/etc/ssh/sshd_config"), json!("/etc/ssh/sshd_config"));
    assert_eq!(n("etc/ssh/sshd_config"), json!("etc/ssh/sshd_config"));
    assert_ne!(
        n("/etc/ssh/sshd_config"),
        n("etc/ssh/sshd_config"),
        "a leading slash is significant"
    );
    assert_eq!(n("//etc//ssh/"), json!("/etc/ssh"));
    assert_eq!(n("etc//ssh/"), json!("etc/ssh"));
    assert_eq!(n("/"), json!("/"));
    assert_eq!(
        n("/Etc/SSH"),
        json!("/Etc/SSH"),
        "paths are never lowercased"
    );
    assert_eq!(n("  /a/b  "), json!("/a/b"));
}

#[test]
fn normalize_numbers_text_and_bools() {
    let num = |v: Value| normalize_value(ParamKind::Number, &v);
    assert_eq!(num(json!("3")), json!(3));
    assert_eq!(num(json!(" 42 ")), json!(42));
    assert_eq!(num(json!(7)), json!(7));
    assert_eq!(num(json!("abc")), json!("abc"));
    assert_eq!(num(json!("3.5")), json!("3.5"));
    let text = |s: &str| normalize_value(ParamKind::Text, &json!(s));
    assert_eq!(
        text("  Hello World "),
        json!("Hello World"),
        "trimmed, case kept"
    );
    assert_eq!(normalize_value(ParamKind::Bool, &json!(true)), json!(true));
    assert_eq!(
        normalize_value(ParamKind::Bool, &json!("true")),
        json!("true"),
        "no coercion"
    );
}

#[test]
fn normalize_requests() {
    assert_eq!(
        normalize_request("Restart the SSH server!"),
        "restart the ssh server"
    );
    assert_eq!(normalize_request("  a   b\tc\n"), "a b c");
    assert_eq!(
        normalize_request("ssh-server, please"),
        "sshserver please",
        "deleted, not spaced"
    );
    assert_eq!(normalize_request("Café?"), "café");
    assert_eq!(
        request_slug("What is the weather in Rome?"),
        "what-is-the-weather-in-rome"
    );
    assert_eq!(
        request_slug("Don't open the pod-bay doors, HAL!"),
        "dont-open-the-podbay-doors-hal"
    );
}

#[test]
fn matcher_shapes() {
    assert_eq!(
        parse_matcher(&json!({ "exact": "x" })),
        Ok(Matcher::Exact(json!("x")))
    );
    assert_eq!(
        parse_matcher(&json!({ "any_of": ["a", "b"] })),
        Ok(Matcher::AnyOf(vec![json!("a"), json!("b")]))
    );
    assert_eq!(parse_matcher(&json!({ "free": true })), Ok(Matcher::Free));
    assert_eq!(
        parse_matcher(&json!({ "set": ["a"] })),
        Ok(Matcher::Set(vec![json!("a")]))
    );
    for bad in [
        json!({ "free": false }),
        json!({ "any_of": [] }),
        json!({ "any_of": "a" }),
        json!({ "set": "a" }),
        json!({ "exact": 1, "free": true }),
        json!({}),
        json!({ "nothing": 1 }),
        json!("ssh"),
        json!(["ssh"]),
    ] {
        assert!(parse_matcher(&bad).is_err(), "{bad} must be refused");
    }
}

#[test]
fn matchers_compare_after_normalization() {
    let name = ParamKind::Name;
    assert!(matches(
        &Matcher::Exact(json!("sshd")),
        name,
        &json!("SSHD.service")
    ));
    assert!(
        matches(&Matcher::Exact(json!("SSHD.service")), name, &json!("sshd")),
        "both sides"
    );
    assert!(!matches(
        &Matcher::Exact(json!("sshd")),
        name,
        &json!("ssh")
    ));
    let any = Matcher::AnyOf(vec![json!("sshd"), json!("ssh")]);
    assert!(matches(&any, name, &json!("ssh")) && matches(&any, name, &json!("sshd.service")));
    assert!(!matches(&any, name, &json!("nginx")));
    let set = Matcher::Set(vec![json!("a"), json!("b")]);
    let text = ParamKind::Text;
    assert!(matches(&set, text, &json!(["b", "a"])) && matches(&set, text, &json!(["a", "b"])));
    assert!(!matches(&set, text, &json!(["a"])) && !matches(&set, text, &json!(["a", "b", "c"])));
    assert!(!matches(&set, text, &json!(["a", "a"])) && !matches(&set, text, &json!("a")));
    assert!(matches(&Matcher::Free, text, &json!("x")));
    for empty in [json!(""), json!("  "), Value::Null] {
        assert!(
            !matches(&Matcher::Free, text, &empty),
            "{empty} is not present and non-empty"
        );
    }
    let path = ParamKind::Path;
    assert!(!matches(
        &Matcher::Exact(json!("/etc/ssh/sshd_config")),
        path,
        &json!("etc/ssh/sshd_config")
    ));
    assert!(matches(
        &Matcher::Exact(json!("/etc/ssh/sshd_config")),
        path,
        &json!("/etc//ssh/sshd_config/")
    ));
    assert!(matches(
        &Matcher::Exact(json!(3)),
        ParamKind::Number,
        &json!("3")
    ));
    assert!(matches(
        &Matcher::Exact(json!("3")),
        ParamKind::Number,
        &json!(3)
    ));
}

// ---------------------------------------------------------------------------------------------
// Report and compare

/// Wilson 95% interval with z = 1.96, written out here independently of the implementation.
fn wilson_reference(count: f64, n: f64) -> Interval {
    let z = 1.96_f64;
    let p = count / n;
    let d = 1.0 + z * z / n;
    let centre = (p + z * z / (2.0 * n)) / d;
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / d;
    Interval {
        low: centre - half,
        high: centre + half,
    }
}

fn assert_interval(got: Interval, want: Interval, what: &str) {
    assert!(
        (got.low - want.low).abs() < 1e-9 && (got.high - want.high).abs() < 1e-9,
        "{what}: {got:?} vs {want:?}"
    );
}

fn far_from(got: Interval, other: Interval) -> bool {
    (got.low - other.low).abs() > 1e-3 || (got.high - other.high).abs() > 1e-3
}

#[test]
fn wilson_matches_the_formula() {
    for (c, n) in [(410, 500), (0, 500), (500, 500), (8, 10), (1, 1)] {
        assert_interval(
            wilson(c, n),
            wilson_reference(c as f64, n as f64),
            &format!("{c}/{n}"),
        );
    }
}

fn runs(passes: [usize; 3]) -> Vec<Run> {
    passes
        .iter()
        .map(|p| run_with_passes("m", 500, *p))
        .collect()
}

fn three_file_figure(passes: [usize; 3], count: usize, accuracy: f64) {
    let all = runs(passes);
    let orders: [[usize; 3]; 2] = [[0, 1, 2], [2, 0, 1]];
    for order in orders {
        let ordered: Vec<Run> = order.iter().map(|i| all[*i].clone()).collect();
        let rep = report(&ordered).expect("three files");
        assert_eq!(rep.runs, 3);
        assert_eq!(
            (rep.overall.n, rep.overall.count),
            (500, count),
            "{passes:?} in order {order:?}"
        );
        assert!(
            (rep.overall.accuracy - accuracy).abs() < 1e-9,
            "{passes:?}: {}",
            rep.overall.accuracy
        );
        assert_interval(
            rep.overall.interval,
            wilson_reference(count as f64, 500.0),
            "interval of the rounded mean",
        );
    }
}

/// 400, 410, 420 of 500: mean accuracy 0.82 and the interval of 410 of 500, not the interval of
/// the pooled 1230 of 1500, not that of the first run.
#[test]
fn three_file_report_uses_the_mean_count() {
    three_file_figure([400, 410, 420], 410, 0.82);
    let want = wilson_reference(410.0, 500.0);
    assert!(
        far_from(wilson_reference(1230.0, 1500.0), want),
        "the pooled interval differs"
    );
    assert!(
        far_from(wilson_reference(400.0, 500.0), want),
        "the first run's interval differs"
    );
}

/// 400, 400, 430: mean 410, median 400. A median or middle-file rule gets another interval.
#[test]
fn three_file_report_is_not_the_median() {
    three_file_figure([400, 400, 430], 410, 410.0 / 500.0);
    assert!(far_from(
        wilson_reference(400.0, 500.0),
        wilson_reference(410.0, 500.0)
    ));
}

/// 401, 402, 428: mean 410.33 rounds to 410; the median is 402.
#[test]
fn three_file_report_rounds_the_mean_count() {
    three_file_figure([401, 402, 428], 410, 1231.0 / 1500.0);
}

#[test]
fn one_file_gives_that_runs_figures() {
    let rep = report(&[run_with_passes("m", 500, 410)]).expect("one file");
    assert_eq!(rep.runs, 1);
    assert_eq!((rep.overall.n, rep.overall.count), (500, 410));
    assert_interval(
        rep.overall.interval,
        wilson_reference(410.0, 500.0),
        "one run",
    );
}

#[test]
fn other_numbers_of_files_and_other_case_lists_are_errors() {
    let three = runs([400, 410, 420]);
    assert!(report(&three[..2]).is_err(), "two files");
    let mut four = three.clone();
    four.push(three[0].clone());
    assert!(report(&four).is_err(), "four files");
    assert!(report(&[]).is_err(), "no file");
    let mut other = three.clone();
    other[2].records[17].id = "case-other".into();
    assert!(report(&other).is_err(), "different case lists");
    let mut shorter = three.clone();
    shorter[1].records.pop();
    assert!(report(&shorter).is_err(), "different case counts");
}

/// The same refusals at the command line: exit status 2, nothing on standard output.
#[test]
fn report_command_refuses_with_status_two_and_no_figures() {
    let dir = scratch("report-command");
    let three = runs([400, 410, 420]);
    let write = |name: &str, run: &Run| {
        let path = dir.join(name);
        run.write(&path).expect("write run file");
        path
    };
    let files: Vec<_> = three
        .iter()
        .enumerate()
        .map(|(i, r)| write(&format!("r{i}.jsonl"), r))
        .collect();
    let extra = write("r3.jsonl", &three[0]);
    let mut other = three[2].clone();
    other.records[0].id = "case-other".into();
    let other_file = write("other.jsonl", &other);
    let sets = [
        vec![files[0].clone(), files[1].clone()],
        vec![files[0].clone(), files[1].clone(), files[2].clone(), extra],
        vec![files[0].clone(), files[1].clone(), other_file],
    ];
    for set in sets {
        let out = Command::new(env!("CARGO_BIN_EXE_evalrun"))
            .arg("report")
            .args(&set)
            .output()
            .expect("start evalrun");
        assert_eq!(
            out.status.code(),
            Some(2),
            "{set:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stdout.is_empty(), "{set:?}: figures were printed");
    }
    let ok = Command::new(env!("CARGO_BIN_EXE_evalrun"))
        .arg("report")
        .args(&files)
        .output()
        .expect("start evalrun");
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(!ok.stdout.is_empty());
}

#[test]
fn per_kind_per_module_and_verdict_counts() {
    use Verdict::*;
    let records = vec![
        record("a", "services", "act", Pass),
        record("b", "services", "act", WrongAction),
        record("c", "network", "act", Pass),
        record("d", "none", "none", Pass),
        record("e", "services", "ambiguous", WrongKind),
        record("f", "firewall", "ambiguous", Pass),
    ];
    let rep = report(&[run_of("m", records)]).expect("report");
    assert_eq!((rep.per_kind["act"].n, rep.per_kind["act"].count), (3, 2));
    assert_eq!((rep.per_kind["none"].n, rep.per_kind["none"].count), (1, 1));
    assert_eq!(
        (rep.per_kind["ambiguous"].n, rep.per_kind["ambiguous"].count),
        (2, 1)
    );
    assert_eq!(
        (
            rep.per_module["services"].n,
            rep.per_module["services"].count
        ),
        (3, 1)
    );
    assert_eq!(
        (rep.per_module["network"].n, rep.per_module["network"].count),
        (1, 1)
    );
    assert_eq!(
        (rep.per_module["none"].n, rep.per_module["none"].count),
        (1, 1)
    );
    assert_eq!(rep.verdicts[&Pass], 4);
    assert_eq!(rep.verdicts[&WrongAction], 1);
    assert_eq!(rep.verdicts[&WrongKind], 1);
    assert!(!rep.verdicts.contains_key(&Invalid) || rep.verdicts[&Invalid] == 0);
    assert_interval(
        rep.per_kind["act"].interval,
        wilson_reference(2.0, 3.0),
        "act",
    );
}

/// The group figures follow the same rule as the overall one: mean count of the runs.
#[test]
fn groups_of_three_runs_use_the_mean_count_too() {
    let mk = |model: &str, passes: usize| {
        let records = (0..10)
            .map(|i| {
                record(
                    &format!("c{i}"),
                    "services",
                    "act",
                    if i < passes {
                        Verdict::Pass
                    } else {
                        Verdict::Invalid
                    },
                )
            })
            .collect();
        run_of(model, records)
    };
    let rep = report(&[mk("m", 7), mk("m", 8), mk("m", 9)]).expect("report");
    assert_eq!(rep.per_kind["act"].count, 8);
    assert_eq!(rep.per_module["services"].count, 8);
    assert_interval(
        rep.per_kind["act"].interval,
        wilson_reference(8.0, 10.0),
        "act group",
    );
    assert_eq!(
        rep.verdicts[&Verdict::Pass],
        24,
        "verdict counts are summed over the runs"
    );
}

#[test]
fn majority_verdict_table() {
    use Verdict::*;
    let table: [([Verdict; 3], Verdict); 7] = [
        ([Pass, Pass, Pass], Pass),
        ([Pass, Pass, Invalid], Pass),
        ([Pass, Invalid, Invalid], Invalid),
        ([Invalid, WrongKind, WrongKind], WrongKind),
        // A tie between failing verdicts goes to the one first in the precedence order.
        ([WrongAction, WrongKind, Pass], WrongKind),
        ([WrongArguments, WrongModule, Pass], WrongModule),
        ([Invalid, WrongAction, WrongAction], WrongAction),
    ];
    for (verdicts, want) in table {
        assert_eq!(majority(&verdicts), want, "{verdicts:?}");
    }
}

#[test]
fn mcnemar_exact_values() {
    let cases = [
        (9, 1, 22.0 / 1024.0),
        (0, 0, 1.0),
        (5, 5, 1.0),
        (0, 6, 2.0 / 64.0),
        (1, 1, 1.0),
        (1, 0, 1.0),
    ];
    for (a, b, want) in cases {
        let got = mcnemar_exact(a, b);
        assert!((got - want).abs() < 1e-12, "({a}, {b}): {got} vs {want}");
        assert!((got - mcnemar_exact(b, a)).abs() < 1e-15, "symmetric");
    }
}

/// Two models whose run 1 and run 3 disagree: the result follows the majority verdicts. Taking
/// any single run, or the first and last, gives other counts.
#[test]
fn compare_reduces_each_model_to_the_majority_verdict() {
    use Verdict::*;
    let mut a: Vec<[Verdict; 3]> = Vec::new();
    let mut b: Vec<[Verdict; 3]> = Vec::new();
    for _ in 0..3 {
        a.push([Pass, WrongKind, Pass]);
        b.push([Invalid, Pass, Invalid]);
    }
    for _ in 0..3 {
        a.push([WrongKind, Pass, Pass]);
        b.push([Pass, Invalid, Invalid]);
    }
    for _ in 0..3 {
        a.push([Pass, Pass, WrongKind]);
        b.push([Invalid, Invalid, Pass]);
    }
    a.push([WrongAction, WrongAction, Pass]);
    b.push([Pass, Pass, WrongKind]);
    for _ in 0..5 {
        a.push([Pass, Pass, Pass]);
        b.push([Pass, Pass, Pass]);
    }
    for _ in 0..5 {
        a.push([WrongKind, WrongKind, WrongKind]);
        b.push([WrongKind, Pass, WrongAction]);
    }
    let cmp = compare(&runs_from("a", &a), &runs_from("b", &b)).expect("compare");
    assert_eq!(
        (
            cmp.a_pass_b_fail,
            cmp.b_pass_a_fail,
            cmp.both_pass,
            cmp.both_fail
        ),
        (9, 1, 5, 5)
    );
    assert!(
        (cmp.p_value - 22.0 / 1024.0).abs() < 1e-12,
        "{}",
        cmp.p_value
    );
    let mut want_a = vec![Pass; 9];
    want_a.push(WrongAction);
    want_a.extend([Pass; 5]);
    want_a.extend([WrongKind; 5]);
    let mut want_b = vec![Invalid; 9];
    want_b.push(Pass);
    want_b.extend([Pass; 5]);
    want_b.extend([WrongKind; 5]);
    assert_eq!(cmp.a_verdicts, want_a);
    assert_eq!(cmp.b_verdicts, want_b);
}

#[test]
fn compare_refuses_other_sets_and_other_settings() {
    use Verdict::*;
    let same: Vec<[Verdict; 3]> = vec![[Pass, Pass, Pass]; 4];
    let a = runs_from("a", &same);
    let b = runs_from("b", &same);
    assert!(compare(&a, &b).is_ok());
    assert!(compare(&a[..2], &b).is_err(), "two files");
    let mut four = b.clone();
    four.push(b[0].clone());
    assert!(compare(&a, &four).is_err(), "four files");
    let mut other_cases = b.clone();
    other_cases[1].records[2].id = "case-other".into();
    assert!(compare(&a, &other_cases).is_err(), "different case lists");
    let mut other_constrain = b.clone();
    other_constrain[2].header.constrain = false;
    assert!(compare(&a, &other_constrain).is_err(), "different settings");
    let mut other_prompt = b.clone();
    for r in &mut other_prompt {
        r.header.prompt_sha256 = "2".repeat(64);
    }
    assert!(compare(&a, &other_prompt).is_err(), "different prompts");
}
