//! Strategy `routed` against the stand-in endpoint: the router takes step one in code (no step-one
//! request, a decline sends nothing), one step-two request follows, and the two rules of code
//! (span check, optional-argument rule) apply. No clock: the tests look at the requests.

mod support;

use evalrun::case::parse_cases;
use evalrun::gated::{run_gated, Gates, Options};
use evalrun::grade::{module_names, Verdict};
use evalrun::run::{prepare_slots, slot_file, step2_prompt, Prompts, Record};
use support::*;
use toolgen::ToolList;

fn real_tools() -> ToolList {
    toolgen::load_tools(&root().join("data/tools.json")).expect("data/tools.json")
}

fn real_prompts() -> Prompts {
    let read = |f: &str| std::fs::read_to_string(root().join("data/prompts").join(f)).expect(f);
    Prompts {
        step1: read("step1.txt"),
        step2: read("step2.txt"),
    }
}

/// Full router text, both rules, and a threshold (4.5) the stand-in requests score above; the
/// default threshold of the command line is checked by the header test below.
fn routed() -> Options {
    Options {
        routed: Some(4.5),
        router_full: true,
        gates: Gates::parse("span,optional").expect("gates"),
        ..Options::default()
    }
}

fn cases(lines: &[&str]) -> Vec<evalrun::case::Case> {
    parse_cases(&lines.join("\n")).expect("cases")
}

const ACT: &str = r#"{"id":"c1","family":"f","request":"restart the ssh server","kind":"act","expect":[{"module":"services","action":{"action":"service_action","name":{"any_of":["ssh","sshd"]},"op":{"exact":"restart"}}}]}"#;
const ASK: &str = r#"{"id":"c2","family":"g","request":"connect to the wifi","kind":"ambiguous","expect":[{"module":"network","ask":["ssid"]}]}"#;
const NONE: &str = r#"{"id":"c3","family":"h","request":"what is the weather","kind":"none","expect":[{"decline":true}]}"#;
const LOG: &str = r#"{"id":"c9","family":"l","request":"read the syslog file forward from byte 1000","kind":"act","expect":[{"module":"logs","action":{"action":"log_read","file":{"exact":"syslog"},"cursor":{"exact":{"mode":"from","offset":1000}}}}]}"#;

fn go(script: Vec<Reply>, cases: &[evalrun::case::Case]) -> (Vec<Record>, StandIn) {
    let stand_in = StandIn::start(script);
    let records = run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        cases,
        &real_tools(),
        &routed(),
    );
    (records, stand_in)
}

fn chat(stand_in: &StandIn) -> Vec<Request> {
    stand_in
        .requests()
        .into_iter()
        .filter(|r| r.path == "/v1/chat/completions")
        .collect()
}

/// One request per case, and it is step two of the module the router picked: its system text lists
/// the actions of that module only, and the answer is forced to that module's schema. Step one's
/// text is never sent.
#[test]
fn one_step_two_request_and_no_step_one() {
    let answer = r#"{"action":"service_action","name":"sshd","op":"restart"}"#;
    let (records, stand_in) = go(vec![Reply::say(answer)], &cases(&[ACT]));
    assert_eq!(records[0].verdict, Verdict::Pass);
    let sent = chat(&stand_in);
    assert_eq!(sent.len(), 1, "one model call");
    let system = sent[0].body["messages"][0]["content"].as_str().unwrap();
    assert_eq!(
        system,
        step2_prompt(&real_prompts(), &real_tools(), "services")
    );
    assert_eq!(
        sent[0].body["response_format"]["json_schema"]["name"],
        "services"
    );
    assert_eq!(
        sent[0].body["messages"][1]["content"],
        "restart the ssh server"
    );
    // The step-one record names the router's choice without a request.
    let one = &records[0].step1;
    assert!(one.answer.contains("services"));
    assert_eq!((one.prompt_tokens, one.answer_tokens), (0, 0));
    assert!(records[0].gate.as_ref().unwrap().events[0].starts_with("router:services:"));
}

/// A request the router declines gets no request at all and passes as a decline.
#[test]
fn a_decline_sends_nothing() {
    let (records, stand_in) = go(Vec::new(), &cases(&[NONE]));
    assert!(stand_in.requests().is_empty());
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert!(records[0].step2.is_none());
    assert!(records[0].gate.as_ref().unwrap().events[0].starts_with("router:none:"));
    // The same text as an action case is a wrong kind, so the decline is real and not a pass by luck.
    let act = NONE.replace(
        r#""kind":"none","expect":[{"decline":true}]"#,
        r#""kind":"act","expect":[{"module":"services","action":{"action":"list_services"}}]"#,
    );
    let (records, stand_in) = go(Vec::new(), &cases(&[&act]));
    assert!(stand_in.requests().is_empty());
    assert_ne!(records[0].verdict, Verdict::Pass);
}

/// With the threshold at zero nothing is declined; the router's first module is asked.
#[test]
fn a_low_threshold_declines_nothing() {
    let stand_in = StandIn::start(vec![Reply::say(r#"{"action":"list_services"}"#)]);
    let opts = Options {
        routed: Some(0.0),
        ..routed()
    };
    run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        &cases(&[NONE]),
        &real_tools(),
        &opts,
    );
    assert_eq!(chat(&stand_in).len(), 1);
}

/// The span check turns an invented required value into an ask, with no second request even when
/// the answer is broken: one model call per request.
#[test]
fn the_span_check_applies_and_never_retries() {
    let invented =
        r#"{"action":"connect_wifi","ssid":"your_wifi_ssid","password":"your_password"}"#;
    let (records, stand_in) = go(vec![Reply::say(invented)], &cases(&[ASK]));
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert!(records[0]
        .gate
        .as_ref()
        .unwrap()
        .events
        .contains(&"ask:ssid".to_string()));
    assert_eq!(
        records[0].step2.as_ref().unwrap().answer,
        invented,
        "raw answer kept"
    );
    assert_eq!(chat(&stand_in).len(), 1);

    let (records, stand_in) = go(vec![Reply::say("{\"action\":")], &cases(&[ACT]));
    assert_eq!(chat(&stand_in).len(), 1, "a broken answer is not retried");
    assert_eq!(records[0].verdict, Verdict::Invalid);
}

/// The optional-argument rule drops what the request does not mention.
#[test]
fn the_optional_rule_applies() {
    let answer = r#"{"action":"log_read","file":"syslog","lines":1000,"cursor":{"mode":"from","offset":1000}}"#;
    let (records, _) = go(vec![Reply::say(answer)], &cases(&[LOG]));
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert!(records[0]
        .gate
        .as_ref()
        .unwrap()
        .events
        .contains(&"drop:lines".to_string()));
    // With both rules off the same answer is graded as it is.
    let stand_in = StandIn::start(vec![Reply::say(answer)]);
    let off = Options {
        gates: Gates::default(),
        ..routed()
    };
    let records = run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        &cases(&[LOG]),
        &real_tools(),
        &off,
    );
    assert_ne!(records[0].verdict, Verdict::Pass);
}

/// With a slot directory the step-two state is restored before the request, in the file order of
/// the sorted or the given order alike; `prepare-slots` for `routed` saves the step-two prefixes
/// only.
#[test]
fn states_are_prepared_for_step_two_only_and_restored_before_the_request() {
    let (tools, prompts) = (real_tools(), real_prompts());
    let dir = scratch("routed_slots");
    let by = StandIn::start_with_slots(Vec::new(), Some(dir.clone()));
    let mut prep = config(&by.base, true);
    prep.strategy = "routed".into();
    prep.slot_dir = Some(dir.clone());
    let saved = prepare_slots(&prep, &prompts, &tools).expect("prepare");
    let modules = module_names(&tools);
    assert_eq!(saved.len(), modules.len(), "no step-one state");
    assert!(saved.iter().all(|s| s.file.starts_with("step2-")));

    let answer = r#"{"action":"service_action","name":"sshd","op":"restart"}"#;
    let run_on = StandIn::start_with_slots(vec![Reply::say(answer)], Some(dir.clone()));
    let mut cfg = config(&run_on.base, true);
    cfg.slot_dir = Some(dir.clone());
    cfg.keep_order = true;
    run_gated(&cfg, &prompts, &cases(&[ACT]), &tools, &routed());
    let paths: Vec<String> = run_on.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths, ["/slots/0?action=restore", "/v1/chat/completions"]);
    let wanted = slot_file(
        "step2-services",
        &step2_prompt(&prompts, &tools, "services"),
        "stand-in",
    );
    assert_eq!(run_on.requests()[0].body["filename"], wanted.as_str());
}

/// A state saved for another step-two text, or by another model, is never restored.
#[test]
fn a_state_of_another_prompt_text_or_model_is_not_restored() {
    let (tools, prompts) = (real_tools(), real_prompts());
    let dir = scratch("routed_stale");
    let by =
        StandIn::start_with_slots(Vec::new(), Some(dir.clone())).with_info("/m/a.gguf", "b1", 4);
    let mut prep = config(&by.base, true);
    prep.strategy = "routed".into();
    prep.slot_dir = Some(dir.clone());
    prepare_slots(&prep, &prompts, &tools).expect("prepare");

    let answer = r#"{"action":"service_action","name":"sshd","op":"restart"}"#;
    let restores = |prompts: &Prompts, path: &str| {
        let on = StandIn::start_with_slots(vec![Reply::say(answer)], Some(dir.clone()))
            .with_info(path, "b1", 4);
        let mut cfg = config(&on.base, true);
        cfg.slot_dir = Some(dir.clone());
        run_gated(&cfg, prompts, &cases(&[ACT]), &tools, &routed());
        on.requests()
            .iter()
            .any(|r| r.path == "/slots/0?action=restore")
    };
    assert!(
        restores(&prompts, "/m/a.gguf"),
        "the same text and model restore"
    );
    let edited = Prompts {
        step2: format!("{} Copy names exactly.", prompts.step2),
        ..prompts.clone()
    };
    assert!(!restores(&edited, "/m/a.gguf"), "another step-two text");
    assert!(!restores(&prompts, "/m/b.gguf"), "another model file");
}

/// The command line: defaults of `routed` are recorded in the header, `--step2-prompt` changes the
/// prompt hash and shows its own hash, and the flags that belong to other strategies are refused.
#[test]
fn the_command_line_records_the_settings() {
    let dir = scratch("routed_cli");
    let cases_file = dir.join("cases.jsonl");
    std::fs::write(&cases_file, format!("{NONE}\n")).unwrap();
    let alt = dir.join("step2.txt");
    std::fs::write(&alt, "Pick an action: {actions}\n").unwrap();
    let stand_in = StandIn::start(Vec::new());
    let run = |extra: &[&str], out: &str| -> Result<(), String> {
        let mut args: Vec<String> = [
            "run",
            "--endpoint",
            &stand_in.base,
            "--model",
            "m",
            "--cases",
            cases_file.to_str().unwrap(),
            "--strategy",
            "routed",
            "--constrain",
            "on",
            "--data-dir",
            root().join("data").to_str().unwrap(),
            "--out",
            dir.join(out).to_str().unwrap(),
        ]
        .map(String::from)
        .to_vec();
        args.extend(extra.iter().map(|s| s.to_string()));
        evalrun::cli::run_cli(&args, &mut Vec::new())
    };
    run(&[], "a.jsonl").expect("default run");
    run(&["--step2-prompt", alt.to_str().unwrap()], "b.jsonl").expect("alternative prompt");
    let (a, b) = (
        evalrun::run::Run::read(&dir.join("a.jsonl")).unwrap(),
        evalrun::run::Run::read(&dir.join("b.jsonl")).unwrap(),
    );
    assert_eq!(
        a.header.strategy,
        "routed[text=full,threshold=4.5,gates=span+optional,ask=group(0.7,1,0.65)]"
    );
    assert!(
        b.header.strategy.contains(",step2="),
        "{}",
        b.header.strategy
    );
    assert_ne!(a.header.prompt_sha256, b.header.prompt_sha256);
    assert!(stand_in.requests().is_empty(), "declines send nothing");
    assert!(run(&["--oracle", "on"], "c.jsonl").is_err());
    assert!(run(&["--step-one", "router"], "c.jsonl").is_err());
    let two_step = evalrun::cli::run_cli(
        &["run", "--strategy", "two_step", "--router-threshold", "3"].map(String::from),
        &mut Vec::new(),
    );
    assert!(two_step.is_err());
    run(
        &[
            "--router-threshold",
            "2.5",
            "--router-text",
            "names",
            "--gates",
            "off",
        ],
        "d.jsonl",
    )
    .expect("settings");
    assert_eq!(
        evalrun::run::Run::read(&dir.join("d.jsonl"))
            .unwrap()
            .header
            .strategy,
        "routed[text=names,threshold=2.5,gates=off,ask=group(0.7,1,0.65)]"
    );
}

fn run_args(extra: &[&str]) -> Result<(), String> {
    let mut args: Vec<String> = [
        "run",
        "--endpoint",
        "http://127.0.0.1:1",
        "--model",
        "m",
        "--cases",
        "/nonexistent",
        "--constrain",
        "off",
        "--data-dir",
        "data",
        "--timeout",
        "2",
        "--out",
        "/nonexistent/o.jsonl",
    ]
    .map(String::from)
    .to_vec();
    args.extend(extra.iter().map(|s| s.to_string()));
    evalrun::cli::run_cli(&args, &mut Vec::new())
}

/// Review round 1, F002: a flag the strategy would accept and never run is refused.
#[test]
fn routed_refuses_flags_it_never_runs() {
    for gates in ["margin=1", "none=2", "fallback", "span,fallback"] {
        let err = run_args(&["--strategy", "routed", "--gates", gates]).unwrap_err();
        assert!(
            err.contains("span, null and optional only"),
            "{gates}: {err}"
        );
    }
    let err = run_args(&["--strategy", "two_step", "--router-text", "full"]).unwrap_err();
    assert!(err.contains("--router-text needs"), "{err}");
    let err = run_args(&["--strategy", "two_step_gated", "--router-text", "full"]).unwrap_err();
    assert!(err.contains("--router-text needs"), "{err}");
    // Round 2: plain two_step never reads step-one modes, so it refuses them too.
    for mode in ["labels", "router"] {
        let err = run_args(&["--strategy", "two_step", "--step-one", mode]).unwrap_err();
        assert!(err.contains("--step-one needs"), "{mode}: {err}");
    }
    // Accepted: the flag is read by the router.
    for extra in [
        &["--strategy", "routed", "--router-text", "names"][..],
        &[
            "--strategy",
            "two_step_gated",
            "--step-one",
            "router",
            "--router-text",
            "full",
        ],
    ] {
        let err = run_args(extra).unwrap_err();
        assert!(
            !err.contains("needs --strategy") && !err.contains("only"),
            "{err}"
        );
    }
}

/// The benchmark container name and state folder carry the port and the process id of the
/// invocation, and the only `docker rm -f` is the cleanup of that name: two invocations for the same
/// model can never remove each other's container.
#[test]
fn benchmark_container_name_is_unique_per_invocation_and_removed_only_by_its_owner() {
    let script = std::fs::read_to_string(root().join("bench/routed-timing.sh")).unwrap();
    assert!(script.contains("-$port\n"), "port in the tag");
    assert!(
        script.contains("name=\"fa-routed-$tag-$$\""),
        "process id in the name"
    );
    assert!(
        script.contains("slots=\"$out/slots-$tag-$$\""),
        "process id in the state folder"
    );
    assert_eq!(script.matches("docker rm -f").count(), 1, "one removal");
    assert!(
        script.contains("docker rm -f \"$name\""),
        "removal of its own name"
    );
}
