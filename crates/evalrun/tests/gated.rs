//! The three gates of `two_step_gated`, the oracle and the reversed order, against the stand-in
//! endpoint and tables of cases. No clock: the stand-in answers when a request arrives.

mod support;

use evalrun::case::parse_cases;
use evalrun::gated::{
    decline_reason, module_alts, offending, reverse_modules, run_gated, ungrounded, Gates, Options,
    StepOneMode,
};
use evalrun::grade::{module_names, Verdict};
use evalrun::run::{Prompts, Record};
use serde_json::{json, Map, Value};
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

fn names() -> Vec<String> {
    module_names(&real_tools())
        .into_iter()
        .chain(["none".to_string()])
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Gate B: the span check

/// (module, action object, request, the parameter that must become an ask, why)
#[allow(clippy::type_complexity)]
const SPAN: &[(&str, &str, &str, Option<&str>)] = &[
    // Derived values stay.
    (
        "services",
        r#"{"action":"service_action","name":"sshd","op":"restart"}"#,
        "restart the ssh server",
        None,
    ),
    (
        "services",
        r#"{"action":"service_action","name":"sshd.service","op":"restart"}"#,
        "restart the ssh server",
        None,
    ),
    (
        "services",
        r#"{"action":"service_action","name":"NGINX","op":"stop"}"#,
        "stop nginx",
        None,
    ),
    (
        "disks",
        r#"{"action":"format_disk","device":"/dev/sdb1","fstype":"ext4","confirm_device":"/dev/sdb1"}"#,
        "format /dev/sdb1 as ext4",
        None,
    ),
    (
        "disks",
        r#"{"action":"mount_disk","device":"/dev/sdc1"}"#,
        "mount sdc1",
        None,
    ),
    (
        "packages_apk",
        r#"{"action":"install_apk","package":"nginx-1.24.0-r1"}"#,
        "install nginx 1.24 from apk",
        None,
    ),
    (
        "logs",
        r#"{"action":"log_read","file":"/var/log/nginx/error.log","cursor":{}}"#,
        "show the nginx error log",
        None,
    ),
    (
        "network",
        r#"{"action":"connect_wifi","ssid":"Home  Net","password":"hunter2"}"#,
        "join home net with password hunter2",
        None,
    ),
    (
        "users",
        r#"{"action":"set_groups","uid":1000,"groups":["docker","wheel"]}"#,
        "add uid 1000 to docker and wheel",
        None,
    ),
    (
        "users",
        r#"{"action":"delete_user","uid":1001,"remove_files":false}"#,
        "delete user number one thousand and one",
        None,
    ),
    // An enumeration is not checked.
    (
        "services",
        r#"{"action":"service_action","name":"nginx","op":"restart"}"#,
        "bring nginx back",
        None,
    ),
    // Invented values become asks.
    (
        "services",
        r#"{"action":"service_action","name":"nginx","op":"restart"}"#,
        "restart the web server",
        Some("name"),
    ),
    (
        "network",
        r#"{"action":"connect_wifi","ssid":"your_wifi_ssid","password":"your_password"}"#,
        "connect to the wifi",
        Some("ssid"),
    ),
    (
        "network",
        r#"{"action":"connect_wifi","ssid":"HomeNet","password":"your_password"}"#,
        "connect to wifi HomeNet",
        Some("password"),
    ),
    (
        "disks",
        r#"{"action":"format_disk","device":"/dev/sdb","fstype":"ext4","confirm_device":"/dev/sdb"}"#,
        "format the usb stick as ext4",
        Some("device"),
    ),
    (
        "users",
        r#"{"action":"delete_user","uid":1001,"remove_files":false}"#,
        "delete the guest user",
        Some("uid"),
    ),
    (
        "users",
        r#"{"action":"set_groups","uid":1000,"groups":["sudo"]}"#,
        "put uid 1000 in the admin group",
        Some("groups"),
    ),
    (
        "packages_apk",
        r#"{"action":"install_apk","package":"htop"}"#,
        "install the process viewer",
        Some("package"),
    ),
    (
        "packages_apk",
        r#"{"action":"install_apk","package":"nginx-1.24.0-r1"}"#,
        "install nginx",
        None,
    ),
    (
        "packages_apk",
        r#"{"action":"install_apk","package":"nginx-1.24.0-r1"}"#,
        "install a web server",
        Some("package"),
    ),
];

#[test]
fn the_span_check_table() {
    let tools = real_tools();
    for (module, call, request, want) in SPAN {
        let call: Value = serde_json::from_str(call).expect("call");
        let map = call.as_object().expect("object");
        let tag = map["action"].as_str().expect("tag");
        let tool = tools
            .iter()
            .find(|t| t.module == *module && t.action == tag)
            .unwrap_or_else(|| panic!("no tool {module}/{tag}"));
        assert_eq!(
            ungrounded(tool, map, request).as_deref(),
            *want,
            "{tag} {call} for {request:?}"
        );
    }
}

#[test]
fn a_refused_action_names_the_parameter_it_can() {
    let tools = real_tools();
    let tool = tools
        .iter()
        .find(|t| t.action == "connect_wifi")
        .expect("tool");
    let call = |v: Value| v.as_object().expect("object").clone();
    // A required field is missing.
    let missing = call(json!({"action": "connect_wifi", "ssid": "x"}));
    assert_eq!(offending(tool, &missing).as_deref(), Some("password"));
    // A good call has no offender.
    let good = call(json!({"action": "connect_wifi", "ssid": "x", "password": "y"}));
    assert_eq!(offending(tool, &good), None);
    // A bad value of an enumeration is named by its text.
    let service = tools
        .iter()
        .find(|t| t.action == "service_action")
        .expect("tool");
    let bad = call(json!({"action": "service_action", "name": "sshd", "op": "reboot"}));
    assert_eq!(offending(service, &bad).as_deref(), Some("op"));
}

// ---------------------------------------------------------------------------------------------
// Gate A: log-probabilities

/// A reply of llama-server with log-probabilities: `{"module": "<chosen>"}`, tokens split like
/// Qwen's, `alts` the alternatives at the module position.
fn reply_with(chosen: &str, alts: &[(&str, f64)], merged_quote: bool) -> Value {
    reply_keyed("module", chosen, alts, merged_quote)
}

fn reply_keyed(key: &str, chosen: &str, alts: &[(&str, f64)], merged_quote: bool) -> Value {
    let alt = |l: &[(&str, f64)], pre: &str| -> Vec<Value> {
        l.iter()
            .map(|(t, p)| json!({"token": format!("{pre}{t}"), "logprob": p}))
            .collect()
    };
    let (mut tokens, text) = (vec![], json!({ key: chosen }).to_string());
    tokens.push(json!({"token": "{\"", "logprob": 0.0, "top_logprobs": []}));
    tokens.push(json!({"token": key, "logprob": 0.0, "top_logprobs": []}));
    if merged_quote {
        tokens.push(json!({"token": "\":", "logprob": 0.0, "top_logprobs": []}));
        tokens.push(json!({"token": format!(" \"{chosen}"), "logprob": 0.0,
            "top_logprobs": alt(alts, " \"")}));
    } else {
        tokens.push(json!({"token": "\": \"", "logprob": 0.0, "top_logprobs": []}));
        tokens.push(json!({"token": chosen, "logprob": 0.0, "top_logprobs": alt(alts, "")}));
    }
    tokens.push(json!({"token": "\"}", "logprob": 0.0, "top_logprobs": []}));
    json!({
        "choices": [{"message": {"content": text}, "logprobs": {"content": tokens}}],
        "usage": {"prompt_tokens": 100, "completion_tokens": 6},
        "timings": {"prompt_n": 100, "prompt_ms": 1.0, "predicted_n": 6, "predicted_ms": 1.0},
    })
}

#[test]
fn alternatives_are_read_at_the_module_position() {
    let names = names();
    // `{"module": "x"}` where the value is a token of its own, or merged with the quote.
    for merged in [false, true] {
        let r = reply_with(
            "system",
            &[
                ("```", -0.1),
                ("system", -0.2),
                ("sys", -1.0),
                ("system\"}", -3.0),
                ("cr", -2.0),
                ("weather", -2.5),
            ],
            merged,
        );
        let alts = module_alts(&r, &names);
        let kept: Vec<&str> = alts.iter().map(|(a, _)| a.as_str()).collect();
        // Not module starts (` ``` `, `weather`) are dropped; the same text with a closing quote
        // is summed into the plain one.
        assert_eq!(kept, ["system", "sys", "cr"], "merged = {merged}");
        assert!((alts[0].1 - (0.2f64.exp().recip() + 3.0f64.exp().recip()).ln()).abs() < 1e-9);
    }
    assert!(module_alts(
        &json!({"choices": [{"message": {"content": "{}"}}]}),
        &names
    )
    .is_empty());
}

#[test]
fn the_decline_rules() {
    let alts = |a: &[(&str, f64)]| -> Vec<(String, f64)> {
        a.iter().map(|(t, p)| (t.to_string(), *p)).collect()
    };
    let close = alts(&[("system", -0.5), ("config", -1.0), ("none", -4.0)]);
    let far = alts(&[("system", -0.1), ("config", -3.0), ("none", -4.0)]);
    let near_none = alts(&[("system", -0.5), ("none", -0.9), ("config", -5.0)]);
    let margin = Gates {
        margin: Some(1.0),
        ..Gates::default()
    };
    let none = Gates {
        none_gap: Some(1.0),
        ..Gates::default()
    };
    assert_eq!(decline_reason(&margin, &close), Some("margin"));
    assert_eq!(decline_reason(&margin, &far), None);
    assert_eq!(
        decline_reason(&margin, &alts(&[("system", -0.1)])),
        None,
        "no runner-up"
    );
    assert_eq!(decline_reason(&none, &near_none), Some("none"));
    assert_eq!(decline_reason(&none, &far), None);
    assert_eq!(
        decline_reason(&Gates::default(), &close),
        None,
        "no gate, no decline"
    );
    assert_eq!(
        Gates::parse("margin=1.5,none=2,span,fallback").unwrap(),
        Gates {
            margin: Some(1.5),
            none_gap: Some(2.0),
            span: true,
            fallback: true,
            null: false,
            optional: false
        }
    );
    assert!(Gates::parse("nonsense").is_err());
    assert_eq!(Gates::parse("off").unwrap(), Gates::default());
}

// ---------------------------------------------------------------------------------------------
// The strategy against the stand-in

fn cases(lines: &[&str]) -> Vec<evalrun::case::Case> {
    parse_cases(&lines.join("\n")).expect("cases")
}

const ACT: &str = r#"{"id":"c1","family":"f","request":"restart the ssh server","kind":"act","expect":[{"module":"services","action":{"action":"service_action","name":{"any_of":["ssh","sshd"]},"op":{"exact":"restart"}}}]}"#;
const ASK: &str = r#"{"id":"c2","family":"g","request":"connect to the wifi","kind":"ambiguous","expect":[{"module":"network","ask":["ssid"]}]}"#;
const NONE: &str = r#"{"id":"c3","family":"h","request":"what is the weather","kind":"none","expect":[{"decline":true}]}"#;

fn go(script: Vec<Reply>, cases: &[evalrun::case::Case], opts: &Options) -> (Vec<Record>, StandIn) {
    let stand_in = StandIn::start(script);
    let records = run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        cases,
        &real_tools(),
        opts,
    );
    (records, stand_in)
}

fn gates(spec: &str) -> Options {
    Options {
        gates: Gates::parse(spec).expect("gates"),
        ..Options::default()
    }
}

#[test]
fn without_gates_it_is_two_step_and_records_the_alternatives() {
    let step1 = reply_with("services", &[("services", -0.1), ("system", -3.0)], false);
    let script = vec![
        Reply::Body(step1),
        Reply::say(r#"{"action":"service_action","name":"sshd","op":"restart"}"#),
    ];
    let (records, stand_in) = go(script, &cases(&[ACT]), &Options::default());
    assert_eq!(records[0].verdict, Verdict::Pass);
    let gate = records[0].gate.as_ref().expect("gate info");
    assert_eq!(gate.alts[0].0, "services");
    assert!(gate.events.is_empty());
    let bodies = stand_in.requests();
    assert_eq!(bodies[0].body["top_logprobs"], 30);
    assert_eq!(bodies[0].body["logprobs"], true);
    assert!(
        bodies[1].body.get("logprobs").is_none(),
        "step two asks for none"
    );
}

#[test]
fn the_margin_gate_declines_a_thin_win_and_skips_step_two() {
    let thin = reply_with("services", &[("services", -0.5), ("system", -0.9)], false);
    for (opts, verdict, requests) in [
        (gates("margin=1"), Verdict::Pass, 1),
        (gates("margin=0.1"), Verdict::WrongKind, 2),
    ] {
        let script = vec![
            Reply::Body(thin.clone()),
            Reply::say(r#"{"action":"service_action","name":"x","op":"stop"}"#),
        ];
        let (records, stand_in) = go(script, &cases(&[NONE]), &opts);
        assert_eq!(records[0].verdict, verdict, "{:?}", opts.gates);
        assert_eq!(stand_in.requests().len(), requests);
    }
    let (records, _) = go(
        vec![Reply::Body(thin.clone())],
        &cases(&[ACT]),
        &gates("margin=1"),
    );
    assert_eq!(
        records[0].verdict,
        Verdict::WrongKind,
        "a real action declined is lost"
    );
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["decline:margin"]);
}

#[test]
fn the_none_gap_gate_declines_when_none_is_close() {
    let r = reply_with("services", &[("services", -0.5), ("none", -0.9)], false);
    let (records, _) = go(vec![Reply::Body(r)], &cases(&[NONE]), &gates("none=1"));
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["decline:none"]);
}

#[test]
fn the_span_gate_turns_an_invented_value_into_an_ask() {
    let step1 = || Reply::Body(reply_with("network", &[("network", -0.1)], false));
    let invented =
        r#"{"action":"connect_wifi","ssid":"your_wifi_ssid","password":"your_password"}"#;
    let (records, _) = go(
        vec![step1(), Reply::say(invented)],
        &cases(&[ASK]),
        &gates("span"),
    );
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["ask:ssid"]);
    assert_eq!(
        records[0].step2.as_ref().unwrap().answer,
        invented,
        "the raw answer is kept"
    );
    let (records, _) = go(
        vec![step1(), Reply::say(invented)],
        &cases(&[ASK]),
        &Options::default(),
    );
    assert_eq!(
        records[0].verdict,
        Verdict::WrongKind,
        "without the gate it stays an action"
    );
}

#[test]
fn the_span_gate_retries_once_and_never_passes_a_broken_answer_through() {
    let step1 = || Reply::Body(reply_with("services", &[("services", -0.1)], false));
    let good = r#"{"action":"service_action","name":"sshd","op":"restart"}"#;
    let (records, stand_in) = go(
        vec![step1(), Reply::say("{\"action\":"), Reply::say(good)],
        &cases(&[ACT]),
        &gates("span"),
    );
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["retry"]);
    let bodies = stand_in.requests();
    assert_eq!(bodies.len(), 3);
    assert_ne!(
        bodies[1].body["seed"], bodies[2].body["seed"],
        "the retry is not a repeat"
    );
    // Two broken answers: one retry only, and the verdict is invalid.
    let (records, stand_in) = go(
        vec![step1(), Reply::say("{\"action\":"), Reply::say("nope")],
        &cases(&[ACT]),
        &gates("span"),
    );
    assert_eq!(records[0].verdict, Verdict::Invalid);
    assert_eq!(stand_in.requests().len(), 3);
    // A refused action whose parameter can be named becomes an ask without a retry.
    let bad = r#"{"action":"service_action","name":"sshd","op":"reboot"}"#;
    let (records, stand_in) = go(
        vec![step1(), Reply::say(bad)],
        &cases(&[ACT]),
        &gates("span"),
    );
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["ask:op"]);
    assert_eq!(stand_in.requests().len(), 2);
}

#[test]
fn the_fallback_gate_tries_the_second_module_once() {
    let first = Reply::Body(reply_with("system", &[("system", -0.1)], false));
    let second = Reply::Body(reply_with("services", &[("services", -0.1)], false));
    let script = vec![
        first,
        Reply::say(r#"{"no_action":true}"#),
        second,
        Reply::say(r#"{"action":"service_action","name":"sshd","op":"restart"}"#),
    ];
    let (records, stand_in) = go(script, &cases(&[ACT]), &gates("fallback"));
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(
        records[0].gate.as_ref().unwrap().events,
        ["fallback:services"]
    );
    let bodies = stand_in.requests();
    assert_eq!(bodies.len(), 4);
    let enum_of = |i: usize| {
        bodies[i].body["response_format"]["json_schema"]["schema"]["properties"]["module"]["enum"]
            .clone()
    };
    assert!(enum_of(0).as_array().unwrap().contains(&json!("system")));
    assert!(
        !enum_of(2).as_array().unwrap().contains(&json!("system")),
        "the first module is out"
    );
    let one_of = |i: usize| {
        bodies[i].body["response_format"]["json_schema"]["schema"]["oneOf"]
            .as_array()
            .unwrap()
            .len()
    };
    // the branches of each module's own schema, and one more where the escape is offered
    let own = |module: &str| {
        toolgen::module_schema(&real_tools(), module)["oneOf"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(
        (one_of(1), one_of(3)),
        (own("system") + 1, own("services")),
        "only the first step two offers the escape"
    );
    assert!(bodies[1].body["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("no_action"));
    assert!(!bodies[3].body["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("no_action"));
    // Without the gate no escape is offered.
    let script = vec![
        Reply::Body(reply_with("system", &[("system", -0.1)], false)),
        Reply::say(r#"{"action":"service_action","name":"sshd","op":"restart"}"#),
    ];
    let (_, stand_in) = go(script, &cases(&[ACT]), &Options::default());
    assert!(!stand_in.requests()[1]
        .body
        .to_string()
        .contains("no_action"));
}

#[test]
fn the_fallback_gate_follows_a_decline_of_the_second_try() {
    let script = vec![
        Reply::Body(reply_with("system", &[("system", -0.1)], false)),
        Reply::say(r#"{"no_action":true}"#),
        Reply::Body(reply_with("none", &[("none", -0.1)], false)),
    ];
    let (records, stand_in) = go(script, &cases(&[NONE]), &gates("fallback"));
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(stand_in.requests().len(), 3, "at most one fallback");
}

#[test]
fn the_oracle_skips_step_one_and_the_declines() {
    let script = vec![
        Reply::say(r#"{"ask":"ssid"}"#),
        Reply::say(r#"{"action":"service_action","name":"sshd","op":"restart"}"#),
    ];
    let (records, stand_in) = go(
        script,
        &cases(&[ACT, ASK, NONE]),
        &Options {
            oracle: true,
            ..Options::default()
        },
    );
    // Run order is by module: network (the ask), then services.
    assert_eq!(
        records.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["c2", "c1"]
    );
    assert!(records.iter().all(|r| r.verdict == Verdict::Pass));
    assert_eq!(stand_in.requests().len(), 2);
}

#[test]
fn the_reversed_order_reverses_the_module_lines_and_the_schema() {
    let names = names();
    let text = "intro\nsystem: a\nconfig: b\nnone: c\nAnswer";
    assert_eq!(
        reverse_modules(text, &names),
        "intro\nconfig: b\nsystem: a\nnone: c\nAnswer"
    );
    let script = vec![Reply::Body(reply_with("none", &[("none", -0.1)], false))];
    let (_, stand_in) = go(
        script,
        &cases(&[NONE]),
        &Options {
            reverse: true,
            ..Options::default()
        },
    );
    let body = &stand_in.requests()[0].body;
    let list = body["response_format"]["json_schema"]["schema"]["properties"]["module"]["enum"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(list.first(), Some(&json!("apparmor")));
    assert_eq!(list.last(), Some(&json!("none")));
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(system.find("apparmor:").unwrap() < system.find("system:").unwrap());
}

/// The span check must not ask when the answer is the right one: every value a development case
/// accepts (the first of each matcher, and every `any_of` alternative) is supported by its request.
#[test]
fn the_span_check_keeps_every_accepted_development_answer() {
    use evalrun::case::{Expect, Matcher};
    let tools = real_tools();
    let text = std::fs::read_to_string(root().join("data/cases/dev.jsonl")).expect("dev.jsonl");
    let mut flagged = Vec::new();
    for case in parse_cases(&text).expect("cases") {
        for e in &case.expect {
            let Expect::Act {
                module,
                action,
                args,
            } = e
            else {
                continue;
            };
            let tool = tools
                .iter()
                .find(|t| t.module == *module && t.action == *action)
                .expect("tool");
            let options = |m: &Matcher| -> Vec<Value> {
                match m {
                    Matcher::Exact(v) => vec![v.clone()],
                    Matcher::AnyOf(v) | Matcher::Set(v) => v.clone(),
                    Matcher::Free => vec![],
                }
            };
            for i in 0..4 {
                let mut call = Map::new();
                call.insert("action".into(), json!(action));
                for (name, m) in args {
                    let o = options(m);
                    if let Some(v) = o.get(i.min(o.len().saturating_sub(1))) {
                        call.insert(name.clone(), v.clone());
                    }
                }
                if let Some(p) = ungrounded(tool, &call, &case.request) {
                    flagged.push(format!(
                        "{} {p}={} for {:?}",
                        case.id, call[&p], case.request
                    ));
                    break;
                }
            }
        }
    }
    // The one known cost: `input.mouse` is derived from "mouse", and `input` is not in the request.
    flagged.retain(|f| !f.starts_with("niri-mouse-114 "));
    assert!(
        flagged.is_empty(),
        "{} accepted answers asked about:\n{}",
        flagged.len(),
        flagged.join("\n")
    );
}

// ---------------------------------------------------------------------------------------------
// Saved prompt states

/// The gated strategy sends the same step prompts as `two_step`, so the state saved by
/// `prepare-slots` is restored before each step. A variant whose system text differs (the
/// reversed module list) finds no file under its hash, so a wrong state is never restored.
#[test]
fn saved_prompt_states_are_restored_for_unchanged_prompts_only() {
    use evalrun::run::{slot_file, step1_prompt, step2_prompt};
    let (tools, prompts) = (real_tools(), real_prompts());
    let dir = scratch("gated_slots");
    for (name, system) in [
        ("step1", step1_prompt(&prompts, &tools)),
        ("step2-services", step2_prompt(&prompts, &tools, "services")),
    ] {
        std::fs::write(dir.join(slot_file(name, &system, "stand-in")), b"state").expect("write");
    }
    let run = |script: Vec<Reply>, opts: &Options| {
        let stand_in = StandIn::start_with_slots(script, Some(dir.clone()));
        let mut config = config(&stand_in.base, true);
        config.slot_dir = Some(dir.clone());
        let records = run_gated(&config, &prompts, &cases(&[ACT]), &tools, opts);
        let paths: Vec<String> = stand_in.requests().into_iter().map(|r| r.path).collect();
        (records, paths)
    };

    let step1 = reply_with("services", &[("services", -0.1), ("system", -3.0)], false);
    let script = vec![
        Reply::Body(step1.clone()),
        Reply::say(r#"{"action":"service_action","name":"sshd","op":"restart"}"#),
    ];
    let (records, paths) = run(script, &Options::default());
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(
        paths,
        [
            "/slots/0?action=restore",
            "/v1/chat/completions",
            "/slots/0?action=restore",
            "/v1/chat/completions"
        ]
    );

    let reversed = Options {
        reverse: true,
        ..Options::default()
    };
    let (_, paths) = run(vec![Reply::Body(step1)], &reversed);
    assert_eq!(
        paths,
        ["/v1/chat/completions"],
        "another prompt, no restore"
    );
}

/// A labelled or router step one has other system text than the saved plain one, so no saved
/// state is restored for it (the file name carries the hash of the text).
#[test]
fn a_labelled_step_one_does_not_restore_the_state_saved_for_the_plain_text() {
    use evalrun::run::{slot_file, step1_prompt};
    let (tools, prompts) = (real_tools(), real_prompts());
    let dir = scratch("gated_slots_labels");
    let system = step1_prompt(&prompts, &tools);
    std::fs::write(dir.join(slot_file("step1", &system, "stand-in")), b"state").expect("write");
    for mode in [StepOneMode::Labels, StepOneMode::Router] {
        let reply = Reply::Body(reply_keyed("choice", "Z", &[("Z", -0.1)], false));
        let stand_in = StandIn::start_with_slots(vec![reply], Some(dir.clone()));
        let mut cfg = config(&stand_in.base, true);
        cfg.slot_dir = Some(dir.clone());
        run_gated(
            &cfg,
            &prompts,
            &cases(&[NONE]),
            &tools,
            &labels(mode, false),
        );
        let paths: Vec<String> = stand_in.requests().into_iter().map(|r| r.path).collect();
        assert_eq!(paths, ["/v1/chat/completions"], "{mode:?}");
    }
}

/// Without the fallback gate no escape is offered: a step-two `no_action` is graded as it is and
/// no fallback step runs.
#[test]
fn without_the_fallback_gate_a_no_action_answer_does_not_start_a_fallback() {
    let script = vec![
        Reply::Body(reply_with("services", &[("services", -0.1)], false)),
        Reply::say(r#"{"no_action":true}"#),
    ];
    let (records, stand_in) = go(script, &cases(&[ACT]), &Options::default());
    assert_eq!(stand_in.requests().len(), 2, "step one and step two only");
    assert!(records[0].gate.as_ref().unwrap().events.is_empty());
}

/// `keep_order` runs the gated strategy in the file order too.
#[test]
fn gated_runs_follow_keep_order() {
    let all = cases(&[ACT, ASK, NONE]);
    let sorted: Vec<&str> = evalrun::run::order_cases(&all)
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_ne!(
        sorted,
        ["c1", "c2", "c3"],
        "the fixture is not already sorted"
    );
    let script = (0..3)
        .map(|_| Reply::Body(reply_with("none", &[("none", -0.1)], false)))
        .collect();
    let stand_in = StandIn::start(script);
    let mut cfg = config(&stand_in.base, true);
    cfg.keep_order = true;
    let records = run_gated(
        &cfg,
        &real_prompts(),
        &all,
        &real_tools(),
        &Options::default(),
    );
    let ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["c1", "c2", "c3"]);
}

// Round two: null as a value, labels, the router

#[test]
fn a_null_in_a_required_parameter_becomes_an_ask_for_the_first_one() {
    let tools = real_tools();
    let gate = |text: &str| evalrun::gated::null_gate(text, "network", &tools);
    let (text, event) = gate(r#"{"action":"connect_wifi","ssid":null,"password":null}"#);
    assert_eq!(text, r#"{"ask":"ssid"}"#);
    assert_eq!(event.as_deref(), Some("null:ssid"));
    // The parameter order of the action decides, not the order in the answer.
    let (text, _) = gate(r#"{"password":null,"action":"connect_wifi","ssid":"home"}"#);
    assert_eq!(text, r#"{"ask":"password"}"#);
    // Nothing to do: all stated, an ask already, another module's action, not an object.
    for unchanged in [
        r#"{"action":"connect_wifi","ssid":"home","password":"x"}"#,
        r#"{"ask":"ssid"}"#,
        r#"{"action":"nonsense","ssid":null}"#,
        "not json",
    ] {
        assert_eq!(gate(unchanged), (unchanged.to_string(), None));
    }
    assert_eq!(
        evalrun::gated::null_gate(
            r#"{"action":"connect_wifi","ssid":null}"#,
            "services",
            &tools
        )
        .1,
        None,
        "an action of another module is not this module's"
    );
}

#[test]
fn the_nullable_schema_lets_required_parameters_be_null_and_nothing_else() {
    let tools = real_tools();
    for module in module_names(&tools) {
        let plain = toolgen::module_schema(&tools, &module);
        let nullable = toolgen::module_schema_nullable(&tools, &module);
        let own: Vec<_> = tools.iter().filter(|t| t.module == module).collect();
        for (i, tool) in own.iter().enumerate() {
            let (p, n) = (&plain["oneOf"][i], &nullable["oneOf"][i]);
            assert_eq!(p["required"], n["required"], "{module} {}", tool.action);
            for param in &tool.params {
                let (a, b) = (&p["properties"][&param.name], &n["properties"][&param.name]);
                if param.required {
                    assert_eq!(*b, json!({"anyOf": [a, {"type": "null"}]}));
                } else {
                    assert_eq!(a, b, "optional parameters are as they were");
                }
            }
        }
        assert_eq!(
            plain["oneOf"].as_array().unwrap().last(),
            nullable["oneOf"].as_array().unwrap().last(),
            "the ask branch is as it was"
        );
    }
}

#[test]
fn the_null_gate_changes_step_two_and_asks_for_a_null() {
    let step1 = || Reply::Body(reply_with("network", &[("network", -0.1)], false));
    let nulled = r#"{"action":"connect_wifi","ssid":null,"password":null}"#;
    let (records, stand_in) = go(
        vec![step1(), Reply::say(nulled)],
        &cases(&[ASK]),
        &gates("null"),
    );
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["null:ssid"]);
    let two = &stand_in.requests()[1].body;
    let system = two["messages"][0]["content"].as_str().unwrap();
    assert!(system.ends_with("Write null for a required parameter the request does not state."));
    let schema = two["response_format"]["json_schema"]["schema"].to_string();
    assert!(schema.contains(r#"{"type":"null"}"#), "{schema}");
    // Switched off: the prompt and the schema are the old ones, and a null is an invalid answer.
    let (records, stand_in) = go(
        vec![step1(), Reply::say(nulled)],
        &cases(&[ASK]),
        &Options::default(),
    );
    assert_eq!(records[0].verdict, Verdict::Invalid);
    let two = &stand_in.requests()[1].body;
    assert!(!two["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("null"));
    let wifi = two["response_format"]["json_schema"]["schema"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["properties"]["action"]["const"] == "connect_wifi")
        .unwrap();
    assert!(wifi["properties"]["ssid"].get("anyOf").is_none());
    // With the span check on as well: a null is asked about first, the span check sees an ask.
    let (records, _) = go(
        vec![step1(), Reply::say(nulled)],
        &cases(&[ASK]),
        &gates("null,span"),
    );
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["null:ssid"]);
    assert_eq!(records[0].verdict, Verdict::Pass);
}

fn labels(mode: StepOneMode, reverse: bool) -> Options {
    Options {
        step_one: mode,
        reverse,
        only_step_one: true,
        ..Options::default()
    }
}

#[test]
fn labelled_step_one_names_each_module_by_a_letter_and_maps_it_back() {
    let tools = real_tools();
    let modules = module_names(&tools);
    let at = modules.iter().position(|m| m == "services").unwrap();
    let letter = evalrun::gated::label_of(at);
    let reply = reply_keyed(
        "choice",
        &letter,
        &[(&letter, -0.2), ("A", -2.0), ("Z", -3.0), ("```", -0.1)],
        false,
    );
    let (records, stand_in) = go(
        vec![Reply::Body(reply)],
        &cases(&[ACT]),
        &labels(StepOneMode::Labels, false),
    );
    let body = &stand_in.requests()[0].body;
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(
        system.contains(&format!("\n{letter} services: ")),
        "{system}"
    );
    assert!(system.contains("\nA system: "));
    assert!(system.contains("\nZ none: "));
    assert!(system.ends_with(r#"{"choice": "<letter>"}"#));
    assert_eq!(body["messages"][1]["content"], "restart the ssh server");
    let schema = &body["response_format"]["json_schema"]["schema"];
    assert_eq!(
        schema["properties"]["choice"]["enum"]
            .as_array()
            .unwrap()
            .len(),
        22
    );
    // The record holds module names, so the decline gate and the tables read it as before.
    let r = &records[0];
    assert_eq!(r.step1.answer, r#"{"module":"services"}"#);
    let alts: Vec<&str> = r
        .gate
        .as_ref()
        .unwrap()
        .alts
        .iter()
        .map(|a| a.0.as_str())
        .collect();
    assert_eq!(alts, ["services", "system", "none"]);
    assert!(r.step2.is_none(), "step one only");
}

#[test]
fn reversed_labels_give_the_last_module_the_first_letter() {
    let tools = real_tools();
    let last = module_names(&tools).pop().unwrap();
    let (records, stand_in) = go(
        vec![Reply::Body(reply_keyed(
            "choice",
            "A",
            &[("A", -0.1)],
            false,
        ))],
        &cases(&[ACT]),
        &labels(StepOneMode::Labels, true),
    );
    let system = stand_in.requests()[0].body["messages"][0]["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(system.contains(&format!("\nA {last}: ")), "{system}");
    assert!(system.contains("\nZ none: "));
    assert_eq!(records[0].step1.answer, json!({"module": last}).to_string());
}

#[test]
fn router_step_one_shows_three_modules_and_none_after_the_request() {
    let two = [ACT, NONE];
    let replies = vec![
        Reply::Body(reply_keyed("choice", "Z", &[("Z", -0.1)], false)),
        Reply::Body(reply_keyed(
            "choice",
            "A",
            &[("A", -0.1), ("Z", -2.0)],
            false,
        )),
    ];
    let (records, stand_in) = go(replies, &cases(&two), &labels(StepOneMode::Router, false));
    let requests = stand_in.requests();
    let system = |i: usize| {
        requests[i].body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(
        system(0),
        system(1),
        "the fixed text does not depend on the request"
    );
    assert!(
        !system(0).contains("services:"),
        "no module list in the fixed text"
    );
    let user = requests[1].body["messages"][1]["content"].as_str().unwrap();
    assert!(
        user.starts_with("Request: restart the ssh server\nModules:\n"),
        "{user}"
    );
    let lines: Vec<&str> = user.lines().skip(2).collect();
    assert_eq!(lines.len(), 4, "{user}");
    assert!(lines[0].starts_with("A ") && lines[3].starts_with("Z none: "));
    assert!(lines.iter().any(|l| l.contains(" services: ")), "{user}");
    let schema = &requests[1].body["response_format"]["json_schema"]["schema"];
    assert_eq!(
        schema["properties"]["choice"]["enum"],
        json!(["A", "B", "C", "Z"])
    );
    // Run order is by module: the `none` case first, then services.
    let named: Vec<&str> = records.iter().map(|r| r.step1.answer.as_str()).collect();
    assert_eq!(named.len(), 2);
    assert!(named.contains(&r#"{"module":"none"}"#));
}

#[test]
fn the_router_ranks_the_module_of_an_obvious_request_first() {
    let tools = real_tools();
    let prompts = real_prompts();
    let descs = evalrun::router::descriptions(&prompts.step1, &tools);
    assert_eq!(descs.len(), 22, "21 modules and none");
    let top = |request: &str, text| {
        evalrun::router::rank(&tools, &descs, request, text)[0]
            .0
            .clone()
    };
    for text in [evalrun::router::Text::Names, evalrun::router::Text::Full] {
        assert_eq!(
            top("install the flatpak app org.gimp.GIMP", text),
            "packages_flatpak"
        );
        assert_eq!(top("list the printers", text), "printers");
        assert_eq!(
            top("take a btrfs snapshot of the root volume", text),
            "snapshots"
        );
    }
    assert_eq!(
        evalrun::router::terms("Restarting the services"),
        ["restart", "servic"]
    );
}

/// Words the module descriptions lack (`data/router-synonyms.txt`) route, and the common English
/// stop words do not: `uninstall` and `wifi` score, `from` and `about` add nothing.
#[test]
fn synonyms_route_and_stop_words_do_not() {
    let tools = real_tools();
    let descs = evalrun::router::descriptions(&real_prompts().step1, &tools);
    let rank =
        |request: &str| evalrun::router::rank(&tools, &descs, request, evalrun::router::Text::Full);
    assert_eq!(rank("join the wifi guestnet")[0].0, "network");
    assert!(
        rank("uninstall htop")[0].0.starts_with("packages_"),
        "{:?}",
        rank("uninstall htop")[0]
    );
    assert_eq!(
        evalrun::router::terms("about the printers from here"),
        ["printer"]
    );
}

#[test]
fn optional_arguments_the_request_does_not_speak_of_are_dropped() {
    let tools = real_tools();
    let drop =
        |text: &str, request: &str| evalrun::gated::drop_optional(text, "logs", request, &tools);
    // `lines` is not mentioned (1000 is a byte offset): dropped. `cursor` is required: kept.
    let (text, event) = drop(
        r#"{"action":"log_read","file":"syslog","lines":1000,"cursor":{"mode":"from","offset":1000}}"#,
        "read the syslog file forward from byte 1000",
    );
    assert_eq!(event.as_deref(), Some("drop:lines"));
    let kept: Value = serde_json::from_str(&text).unwrap();
    assert!(
        kept.get("lines").is_none() && kept.get("file").is_some() && kept.get("cursor").is_some()
    );
    // The request names it ("40 lines", a word related to the name): kept.
    let same = r#"{"action":"log_read","file":"dmesg","lines":40,"cursor":{"mode":"end"}}"#;
    assert_eq!(
        drop(same, "give me the most recent 40 lines from dmesg"),
        (same.to_string(), None)
    );
    // A null optional, an ask, a broken answer and another module's action are left alone.
    for unchanged in [
        r#"{"action":"log_search","file":"syslog","query":"x","limit":null}"#,
        r#"{"ask":"file"}"#,
        "nonsense",
    ] {
        assert_eq!(drop(unchanged, "search_nix"), (unchanged.to_string(), None));
    }
    // Through the strategy: the gate shows up as an event and the raw answer is kept.
    let step1 = Reply::Body(reply_with("logs", &[("logs", -0.1)], false));
    let case = r#"{"id":"c9","family":"l","request":"read the syslog file forward from byte 1000","kind":"act","expect":[{"module":"logs","action":{"action":"log_read","file":{"exact":"syslog"},"cursor":{"exact":{"mode":"from","offset":1000}}}}]}"#;
    let answer = r#"{"action":"log_read","file":"syslog","lines":1000,"cursor":{"mode":"from","offset":1000}}"#;
    let (records, _) = go(
        vec![step1, Reply::say(answer)],
        &cases(&[case]),
        &gates("optional"),
    );
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(records[0].gate.as_ref().unwrap().events, ["drop:lines"]);
    assert_eq!(records[0].step2.as_ref().unwrap().answer, answer);
}

/// Step two's decline `{"action": "none"}`: right when no action fits, the wrong kind of answer
/// when one does, and an answer the span gate lets through without a retry.
#[test]
fn a_decline_in_step_two_passes_a_none_case_and_is_the_wrong_kind_for_an_act_case() {
    let step1 = || Reply::Body(reply_with("services", &[("services", -0.1)], false));
    let decline = || Reply::say(r#"{"action": "none"}"#);
    let (records, _) = go(vec![step1(), decline()], &cases(&[NONE]), &gates(""));
    assert_eq!(records[0].verdict, Verdict::Pass);
    let (records, stand_in) = go(vec![step1(), decline()], &cases(&[ACT]), &gates("span"));
    assert_eq!(records[0].verdict, Verdict::WrongKind);
    assert!(records[0].gate.as_ref().unwrap().events.is_empty());
    assert_eq!(stand_in.requests().len(), 2);
    // with another key it is no decline: an action the crate does not know
    let odd = Reply::say(r#"{"action": "none", "name": "sshd"}"#);
    let (records, _) = go(vec![step1(), odd], &cases(&[NONE]), &gates(""));
    assert_eq!(records[0].verdict, Verdict::Invalid);
}
