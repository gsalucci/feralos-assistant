//! The case validation runner (`evalrun validate`): expansion of accepted answers, the command
//! line, reading the output of `ursinectl`, the classes, and one real call of a stand-in
//! `ursinectl` (a shell script) so the whole path from probe to record runs.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use evalrun::case::{parse_case, parse_cases, Matcher};
use evalrun::validate::*;
use serde_json::{json, Value};

fn tools() -> Vec<toolgen::Tool> {
    toolgen::load_tools(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/tools.json"
    )))
    .unwrap()
}

#[test]
fn any_of_members_become_one_probe_each_and_free_gets_a_sample() {
    let mut args = BTreeMap::new();
    args.insert(
        "name".to_string(),
        Matcher::AnyOf(vec![json!("cupsd"), json!("cups")]),
    );
    args.insert("op".to_string(), Matcher::Exact(json!("stop")));
    args.insert("content".to_string(), Matcher::Free);
    let alts = alternatives("services", "service_action", &args);
    let labels: Vec<_> = alts.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(labels, ["base", "name=\"cups\""]);
    assert_eq!(alts[0].1["name"], "cupsd");
    assert_eq!(alts[1].1["name"], "cups");
    assert_eq!(alts[1].1["op"], "stop");
    assert!(alts[0].1["content"].as_str().is_some_and(|s| !s.is_empty()));
}

#[test]
fn argv_quotes_strings_and_keeps_secrets_off_the_command_line() {
    let p = Probe {
        file: "dev".into(),
        case_id: "c".into(),
        kind: "act".into(),
        probe: "alt".into(),
        label: "base".into(),
        module: "users".into(),
        action: "set_password".into(),
        args: json!({"uid": 1001, "new_password": "s3cret", "note": "1234"})
            .as_object()
            .unwrap()
            .clone(),
    };
    let (v, stdin) = argv(&p);
    assert_eq!(v[..4], ["--json", "--yes", "users", "set_password"]);
    assert!(v.contains(&"uid=1001".to_string()));
    assert!(
        v.contains(&"note=\"1234\"".to_string()),
        "a string that looks like a number stays a string"
    );
    assert!(v.contains(&"new_password=-".to_string()));
    assert!(!v.iter().any(|a| a.contains("s3cret")));
    assert_eq!(stdin.as_deref(), Some("s3cret\n"));
}

#[test]
fn output_of_the_tool_is_read_into_an_outcome() {
    let ok = parse_outcome(0, "{\"users\":[]}\n", "");
    assert_eq!((ok.status.as_str(), ok.code.as_deref()), ("ok", None));
    let e = parse_outcome(
        1,
        "",
        "code: Invalid\nerror: partition number must be >= 1\nfix: use 1 or more\n",
    );
    assert_eq!(
        (e.status.as_str(), e.code.as_deref()),
        ("api_error", Some("invalid"))
    );
    assert_eq!(e.message, "partition number must be >= 1");
    assert_eq!(e.fix.as_deref(), Some("use 1 or more"));
    let nf = parse_outcome(1, "", "code: NotFound\nerror: unknown job\n");
    assert_eq!(nf.code.as_deref(), Some("not_found"));
    let u = parse_outcome(
        2,
        "",
        "error: invalid arguments for action \"delete_user\": invalid type\n",
    );
    assert_eq!(
        (u.status.as_str(), u.code.as_deref()),
        ("usage", Some("invalid_arguments"))
    );
    // A job that ran and failed has an exit code 1 and no code line.
    assert_eq!(
        parse_outcome(1, "ERROR: no such package\n", "").status,
        "job_failed"
    );
    // A finished check that says `valid: false` is an answer, not a failure.
    assert_eq!(parse_outcome(1, "{\"valid\":false}", "").status, "ok");
}

#[test]
fn classes_follow_the_error_code() {
    let rec = |status: &str, code: Option<&str>| Record {
        probe: Probe {
            file: "dev".into(),
            case_id: "c".into(),
            kind: "act".into(),
            probe: "alt".into(),
            label: "b".into(),
            module: "m".into(),
            action: "a".into(),
            args: Default::default(),
        },
        prepare: "none".into(),
        ran_args: None,
        outcome: Outcome {
            status: status.into(),
            exit: 1,
            code: code.map(Into::into),
            message: String::new(),
            fix: None,
            stdout: String::new(),
        },
        seconds: 0.0,
    };
    let rec_msg = |status: &str, code: Option<&str>, message: &str| {
        let mut r = rec(status, code);
        r.outcome.message = message.into();
        r
    };
    assert_eq!(class_of(&rec("ok", None)), "accepted");
    assert_eq!(class_of(&rec("api_error", Some("invalid"))), "invalid");
    assert_eq!(
        class_of(&rec("usage", Some("invalid_arguments"))),
        "invalid"
    );
    for c in ["not_found", "conflict", "unavailable"] {
        assert_eq!(class_of(&rec("api_error", Some(c))), "absent");
    }
    assert_eq!(class_of(&rec("api_error", Some("internal"))), "other");
    // The daemon says `invalid` for a device that is not there: that is an absent target.
    assert_eq!(
        class_of(&rec_msg(
            "api_error",
            Some("invalid"),
            "device /dev/sdb is not present in the system"
        )),
        "absent"
    );
    assert_eq!(
        class_of(&rec_msg(
            "api_error",
            Some("invalid"),
            "choose a driver or a PPD, not both"
        )),
        "invalid"
    );
    assert_eq!(
        class_of(&rec_msg(
            "api_error",
            Some("internal"),
            "Cache read/write disabled: interface file missing"
        )),
        "environment"
    );
    assert_eq!(class_of(&rec("job_failed", None)), "other");
    assert_eq!(class_of(&rec("timeout", None)), "no_hardware");
    assert_eq!(
        class_of(&rec("skipped", Some("no_hardware"))),
        "no_hardware"
    );
}

#[test]
fn plan_covers_act_alternatives_ambiguous_candidates_and_near_misses() {
    let cases = parse_cases(concat!(
        "{\"id\":\"a1\",\"family\":\"f\",\"request\":\"r1\",\"kind\":\"act\",\"expect\":[",
        "{\"module\":\"services\",\"action\":{\"action\":\"service_action\",\"name\":{\"any_of\":[\"sshd\",\"ssh\"]},\"op\":{\"exact\":\"restart\"}}},",
        "{\"module\":\"services\",\"action\":{\"action\":\"service_action\",\"name\":{\"exact\":\"sshd\"},\"op\":{\"exact\":\"start\"}}}]}\n",
        "{\"id\":\"q1\",\"family\":\"f\",\"request\":\"r2\",\"kind\":\"ambiguous\",\"expect\":[{\"module\":\"services\",\"ask\":[\"name\"]}]}\n",
        "{\"id\":\"n1\",\"family\":\"f\",\"request\":\"r3\",\"kind\":\"none\",\"expect\":[{\"decline\":true}]}\n",
    )).unwrap();
    let near: Vec<NearMiss> = serde_json::from_value(json!([
        {"file": "dev", "id": "n1", "module": "services", "action": "list_services"}
    ]))
    .unwrap();
    let probes = plan("dev", &cases, &tools(), &near);
    let sorts: Vec<_> = probes
        .iter()
        .map(|p| (p.kind.as_str(), p.probe.as_str(), p.label.as_str()))
        .collect();
    // act: entry 0 has two members, entry 1 one; ambiguous: service_action only (the one action
    // of the module with a `name`), once left out and once as a placeholder; one near miss.
    assert_eq!(sorts.iter().filter(|s| s.1 == "alt").count(), 3);
    let omit = probes.iter().find(|p| p.probe == "omit").unwrap();
    assert_eq!(omit.action, "service_action");
    assert!(!omit.args.contains_key("name") && omit.args.contains_key("op"));
    let ph = probes.iter().find(|p| p.probe == "placeholder").unwrap();
    assert_eq!(ph.args["name"], Value::String(PLACEHOLDER.into()));
    assert_eq!(probes.iter().filter(|p| p.probe == "near").count(), 1);
}

#[test]
fn probes_run_creations_first_and_removals_last_within_a_module() {
    assert!(phase("create_user") < phase("list_users"));
    assert!(phase("list_users") < phase("delete_user"));
    assert!(phase("install_apk") < phase("remove_apk"));
    assert!(phase("add_firewall_port") < phase("set_default_firewall_zone"));
    assert!(phase("set_default_firewall_zone") < phase("remove_firewall_port"));
}

#[test]
fn a_probe_runs_through_a_stand_in_tool_and_a_hang_is_cut_off() {
    let dir = std::env::temp_dir().join(format!("validate-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ctl = dir.join("ctl");
    // Echoes the arguments; refuses an argument `bad=1` with a wire error code; hangs on `hang=1`.
    std::fs::write(&ctl, "#!/bin/sh\nfor a in \"$@\"; do case $a in bad=1) printf 'code: Invalid\\nerror: nope\\n' >&2; exit 1;; hang=1) sleep 30;; esac; done\necho \"$@\"\n").unwrap();
    std::fs::set_permissions(&ctl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let probe = |args: Value| Probe {
        file: "dev".into(),
        case_id: "c".into(),
        kind: "act".into(),
        probe: "alt".into(),
        label: "b".into(),
        module: "users".into(),
        action: "list_users".into(),
        args: args.as_object().unwrap().clone(),
    };
    let ok = execute(
        &probe(json!({"x": 1})),
        &ctl,
        None,
        Duration::from_secs(5),
        &Default::default(),
    );
    assert_eq!(ok.outcome.status, "ok");
    assert!(ok
        .outcome
        .stdout
        .contains("--json --yes users list_users x=1"));
    let bad = execute(
        &probe(json!({"bad": 1})),
        &ctl,
        None,
        Duration::from_secs(5),
        &Default::default(),
    );
    assert_eq!(
        (bad.outcome.status.as_str(), bad.outcome.code.as_deref()),
        ("api_error", Some("invalid"))
    );
    let hang = execute(
        &probe(json!({"hang": 1})),
        &ctl,
        None,
        Duration::from_secs(1),
        &Default::default(),
    );
    assert_eq!(hang.outcome.status, "timeout");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_case_of_both_files_expands_to_at_least_one_probe_or_is_a_none_case() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/cases/");
    for f in ["dev", "test"] {
        let cases =
            parse_cases(&std::fs::read_to_string(format!("{root}{f}.jsonl")).unwrap()).unwrap();
        let probes = plan(f, &cases, &tools(), &[]);
        // A `none` case has no action, and an `ask_module` case has nothing to execute.
        let runnable = |c: &&evalrun::case::Case| {
            c.kind != evalrun::case::CaseKind::NoAction
                && !c
                    .expect
                    .iter()
                    .any(|e| matches!(e, evalrun::case::Expect::AskModule { .. }))
        };
        for c in cases.iter().filter(runnable) {
            assert!(
                probes.iter().any(|p| p.case_id == c.id),
                "{f}: no probe for {}",
                c.id
            );
        }
    }
    assert!(parse_case("{}").is_err());
}

#[test]
fn hardware_actions_are_cut_short_and_skipped_after_repeated_timeouts() {
    let p = |module: &str, action: &str| Probe {
        file: "dev".into(),
        case_id: "c".into(),
        kind: "act".into(),
        probe: "alt".into(),
        label: "b".into(),
        module: module.into(),
        action: action.into(),
        args: Default::default(),
    };
    let short = vec![
        "bluetooth:*".to_string(),
        "network:connect_wifi".to_string(),
    ];
    assert!(is_hardware(&short, &p("bluetooth", "scan_bluetooth")));
    assert!(is_hardware(&short, &p("network", "connect_wifi")));
    assert!(!is_hardware(&short, &p("network", "get_network")));
    let s = skipped(&p("bluetooth", "scan_bluetooth"));
    assert_eq!(s.outcome.status, "skipped");
    assert!(s.outcome.message.starts_with("not validated: no hardware"));
}

#[test]
fn a_user_flatpak_call_names_the_login_user() {
    let p = |system: bool| Probe {
        file: "dev".into(),
        case_id: "c".into(),
        kind: "act".into(),
        probe: "alt".into(),
        label: "b".into(),
        module: "packages_flatpak".into(),
        action: "list_flatpak".into(),
        args: json!({"system": system}).as_object().unwrap().clone(),
    };
    assert_eq!(argv(&p(false)).0[2..4], ["--as-user", AS_USER]);
    assert!(!argv(&p(true)).0.contains(&"--as-user".to_string()));
    // The remote and pattern actions take no target: the flag would be refused.
    let mut q = p(false);
    q.action = "add_flatpak_remote".into();
    assert!(!argv(&q).0.contains(&"--as-user".to_string()));
}
