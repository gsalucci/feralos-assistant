//! The answer "which of these modules do you mean?" (`{"ask_module": [...]}`): the case
//! expectation, the verdicts, the family, the test-set checks, the router rule that produces it
//! and the strategy `routed` that sends it. Real tool list, no clock.

mod support;

use evalrun::case::{parse_case, parse_cases, Expect};
use evalrun::gated::{run_gated, Gates, Options};
use evalrun::grade::{grade, parse_step_one, StepOne, Verdict};
use evalrun::router::{self, AskRule, Route};
use evalrun::run::Prompts;
use evalrun::testset::{check_file, compute_families, ViolationKind};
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

const PACKAGES: &str = r#"["packages_nix","packages_apk","packages_flatpak"]"#;

fn ask_case(request: &str, modules: &str) -> String {
    format!(
        r#"{{"id":"a1","family":"x","request":"{request}","kind":"ambiguous","expect":[{{"ask_module":{modules}}}]}}"#
    )
}

fn verdict(case: &str, step1: &str, step2: Option<&str>) -> Verdict {
    grade(
        &parse_case(case).expect("case"),
        &real_tools(),
        step1,
        step2,
    )
}

// ---------------------------------------------------------------------------------------------
// The case expectation

#[test]
fn the_expectation_parses_and_keeps_its_modules_sorted() {
    let case = parse_case(&ask_case("uninstall htop", PACKAGES)).expect("case");
    assert_eq!(
        case.expect,
        vec![Expect::AskModule {
            modules: vec![
                "packages_apk".into(),
                "packages_flatpak".into(),
                "packages_nix".into()
            ]
        }]
    );
    assert_eq!(case.module(), "packages_apk", "the first of the sorted set");
}

#[test]
fn a_malformed_expectation_is_refused() {
    for bad in [
        r#"["packages_apk"]"#,
        r#"["packages_apk","packages_apk"]"#,
        r#"[]"#,
        r#"["packages_apk",3]"#,
        r#""packages_apk""#,
    ] {
        assert!(
            parse_case(&ask_case("uninstall htop", bad)).is_err(),
            "{bad}"
        );
    }
    // Only an ambiguous case can expect it.
    let act = ask_case("uninstall htop", PACKAGES).replace("ambiguous", "act");
    assert!(parse_case(&act).is_err());
}

#[test]
fn old_case_lines_still_load() {
    let old = r#"{"id":"c2","family":"g","request":"connect to the wifi","kind":"ambiguous","expect":[{"module":"network","ask":["ssid"]}]}"#;
    assert_eq!(parse_cases(old).expect("old line").len(), 1);
    for file in ["data/cases/dev.jsonl", "data/cases/test.jsonl"] {
        let text = std::fs::read_to_string(root().join(file)).expect(file);
        parse_cases(&text).expect(file);
    }
}

// ---------------------------------------------------------------------------------------------
// The answer and the verdicts

#[test]
fn the_answer_parses_sorted_and_only_with_known_distinct_modules() {
    let tools = real_tools();
    let got = parse_step_one(r#"{"ask_module":["packages_nix","packages_apk"]}"#, &tools);
    assert_eq!(
        got,
        Some(StepOne::AskModule(vec![
            "packages_apk".into(),
            "packages_nix".into()
        ]))
    );
    for bad in [
        r#"{"ask_module":["packages_apk"]}"#,
        r#"{"ask_module":["packages_apk","packages_apk"]}"#,
        r#"{"ask_module":["packages_apk","no_such_module"]}"#,
        r#"{"ask_module":"packages_apk"}"#,
        r#"{"ask_module":[]}"#,
    ] {
        assert_eq!(parse_step_one(bad, &tools), None, "{bad}");
    }
}

#[test]
fn the_same_set_passes_in_any_order_and_another_set_has_wrong_arguments() {
    let case = ask_case("uninstall htop", PACKAGES);
    for answer in [
        r#"{"ask_module":["packages_apk","packages_flatpak","packages_nix"]}"#,
        r#"{"ask_module":["packages_nix","packages_flatpak","packages_apk"]}"#,
    ] {
        assert_eq!(verdict(&case, answer, None), Verdict::Pass, "{answer}");
    }
    for answer in [
        r#"{"ask_module":["packages_apk","packages_nix"]}"#,
        r#"{"ask_module":["network","bluetooth"]}"#,
        r#"{"ask_module":["packages_apk","packages_flatpak","packages_nix","network"]}"#,
    ] {
        assert_eq!(
            verdict(&case, answer, None),
            Verdict::WrongArguments,
            "{answer}"
        );
    }
    assert_eq!(
        verdict(&case, r#"{"ask_module":["packages_apk"]}"#, None),
        Verdict::Invalid
    );
}

#[test]
fn acting_or_declining_where_the_ask_was_right_is_the_wrong_kind() {
    let case = ask_case("uninstall htop", PACKAGES);
    assert_eq!(
        verdict(&case, r#"{"module":"none"}"#, None),
        Verdict::WrongKind
    );
    assert_eq!(
        verdict(
            &case,
            r#"{"module":"packages_apk"}"#,
            Some(r#"{"action":"remove_apk","package":"htop"}"#)
        ),
        Verdict::WrongKind
    );
    // Asking for a parameter of the module the router picked is not the module ask either.
    assert_eq!(
        verdict(
            &case,
            r#"{"module":"packages_apk"}"#,
            Some(r#"{"ask":"package"}"#)
        ),
        Verdict::WrongKind
    );
}

#[test]
fn asking_which_module_where_another_answer_was_right_is_the_wrong_kind() {
    let answer = r#"{"ask_module":["packages_apk","packages_flatpak","packages_nix"]}"#;
    let act = r#"{"id":"c","family":"f","request":"uninstall htop with apk","kind":"act","expect":[{"module":"packages_apk","action":{"action":"remove_apk","package":{"exact":"htop"}}}]}"#;
    let none = r#"{"id":"c","family":"f","request":"what is the weather","kind":"none","expect":[{"decline":true}]}"#;
    let param = r#"{"id":"c","family":"f","request":"remove an apk package","kind":"ambiguous","expect":[{"module":"packages_apk","ask":["package"]}]}"#;
    for case in [act, none, param] {
        assert_eq!(verdict(case, answer, None), Verdict::WrongKind, "{case}");
    }
}

// ---------------------------------------------------------------------------------------------
// Family and test-set checks

#[test]
fn the_family_is_the_module_set_and_the_request_slug() {
    let tools = real_tools();
    let cases = parse_cases(
        &[
            ask_case("uninstall htop", PACKAGES),
            ask_case("uninstall htop", r#"["packages_apk","packages_nix"]"#).replace("a1", "a2"),
            ask_case(
                "uninstall htop",
                r#"["packages_nix","packages_flatpak","packages_apk"]"#,
            )
            .replace("a1", "a3"),
        ]
        .join("\n"),
    )
    .expect("cases");
    let families = compute_families(&cases, &tools);
    assert_eq!(
        families[0],
        "ask_module/packages_apk+packages_flatpak+packages_nix/uninstall-htop"
    );
    assert_ne!(families[0], families[1], "another set is another family");
    assert_eq!(
        families[0], families[2],
        "the order of the set is not part of it"
    );
}

#[test]
fn the_check_names_a_module_that_does_not_exist() {
    let line = ask_case("uninstall htop", r#"["packages_apk","packages_brew"]"#);
    let found = check_file(&line, &real_tools());
    assert!(
        found.iter().any(|v| v.kind == ViolationKind::UnknownName),
        "{found:?}"
    );
    let right = ask_case("uninstall htop", PACKAGES).replace(
        r#""family":"x""#,
        r#""family":"ask_module/packages_apk+packages_flatpak+packages_nix/uninstall-htop""#,
    );
    assert_eq!(check_file(&right, &real_tools()), vec![]);
}

// ---------------------------------------------------------------------------------------------
// The router rule

fn ranked(request: &str) -> Vec<(String, f64)> {
    let tools = real_tools();
    let descs = router::descriptions(&real_prompts().step1, &tools);
    router::rank(&tools, &descs, request, router::Text::Full)
}

const GROUP: AskRule = AskRule::Group {
    ratio: 0.7,
    floor: 1.0,
    members: 0.65,
};

fn route(request: &str, rule: AskRule) -> Route {
    router::decide(&ranked(request), request, 5.0, rule)
}

fn set(modules: &[&str]) -> Route {
    Route::AskModule(modules.iter().map(|m| m.to_string()).collect())
}

#[test]
fn a_package_request_without_a_cue_asks_among_the_three_managers() {
    let all = set(&["packages_apk", "packages_flatpak", "packages_nix"]);
    for request in [
        "uninstall htop",
        "install ripgrep",
        "which programs are installed right now?",
    ] {
        assert_eq!(route(request, GROUP), all, "{request}");
        assert!(
            !matches!(route(request, AskRule::Off), Route::AskModule(_)),
            "{request}: off never asks"
        );
    }
}

#[test]
fn a_cue_for_one_manager_keeps_the_normal_route() {
    for request in [
        "uninstall htop with apk",
        "install ripgrep on alpine",
        "install fd with nix",
        "install nixpkgs#hello",
        "uninstall org.videolan.VLC",
        "install it from flathub",
        "remove bat from my nix profile",
        "install github:owner/repo",
    ] {
        assert!(
            !matches!(route(request, GROUP), Route::AskModule(_)),
            "{request}"
        );
    }
}

#[test]
fn the_second_group_asks_between_the_two_radios() {
    let both = set(&["bluetooth", "network"]);
    assert_eq!(route("forget the saved device", GROUP), both);
    assert_eq!(route("disconnect the device", GROUP), both);
    for request in [
        "forget the saved wifi connection office",
        "forget the bluetooth device AA:BB:CC:00:11:22",
        "pair with my headphones",
        "forget 11:22:33:44:55:66",
    ] {
        assert!(
            !matches!(route(request, GROUP), Route::AskModule(_)),
            "{request}"
        );
    }
}

#[test]
fn a_request_that_fits_no_group_is_not_asked() {
    for request in [
        "restart the ssh server",
        "read the syslog file forward from byte 1000",
        "what is the weather",
        "",
    ] {
        assert!(
            !matches!(route(request, GROUP), Route::AskModule(_)),
            "{request}"
        );
    }
}

#[test]
fn the_floor_and_the_ratio_bound_the_rule() {
    // "uninstall htop": 1.37, 1.20, 1.13. A floor above the best score, or a member ratio above the
    // runner-up's share (0.88), gives no ask.
    for rule in [
        AskRule::Group {
            ratio: 0.7,
            floor: 1.5,
            members: 0.65,
        },
        AskRule::Group {
            ratio: 0.95,
            floor: 1.0,
            members: 0.95,
        },
    ] {
        assert!(
            !matches!(route("uninstall htop", rule), Route::AskModule(_)),
            "{rule:?}"
        );
    }
}

#[test]
fn the_numeric_rule_asks_among_whatever_is_close() {
    let rule = AskRule::Numeric {
        ratio: 0.7,
        floor: 1.0,
    };
    assert_eq!(
        route("uninstall htop", rule),
        set(&["packages_apk", "packages_flatpak", "packages_nix"])
    );
    // More than three close modules: no ask.
    let many: Vec<(String, f64)> = ["a", "b", "c", "d"]
        .iter()
        .map(|m| (m.to_string(), 5.0))
        .collect();
    assert_eq!(router::ask_set(rule, &many, "x"), None);
}

#[test]
fn rule_specs_round_trip() {
    for spec in ["off", "group:0.7:1.0:0.65", "numeric:0.8:0.5"] {
        let rule = AskRule::parse(spec).expect(spec);
        assert!(!rule.name().is_empty());
    }
    assert_eq!(AskRule::parse("group:0.7:1.0:0.65"), Ok(GROUP));
    for bad in [
        "",
        "group",
        "group:0.7",
        "group:x:1",
        "sometimes:1:1",
        "off:1",
    ] {
        assert!(AskRule::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn every_group_member_is_a_module() {
    let names: Vec<String> = evalrun::grade::module_names(&real_tools());
    let groups = router::groups();
    assert!(groups.len() >= 2);
    for group in groups {
        assert!(group.len() >= 2);
        for member in group {
            assert!(names.contains(&member.module), "{}", member.module);
            assert!(
                !member.words.is_empty()
                    || member.reverse_domain
                    || member.flake_reference
                    || member.device_address,
                "{} has no cue",
                member.module
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The strategy

fn options(ask: AskRule) -> Options {
    Options {
        routed: Some(5.0),
        router_full: true,
        gates: Gates::parse("span,optional").expect("gates"),
        ask,
        ..Options::default()
    }
}

#[test]
fn routed_answers_the_ask_without_a_model_call_and_passes_the_case() {
    let case = ask_case(
        "uninstall htop",
        r#"["packages_flatpak","packages_nix","packages_apk"]"#,
    );
    let stand_in = StandIn::start(Vec::new());
    let records = run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        &parse_cases(&case).expect("case"),
        &real_tools(),
        &options(GROUP),
    );
    assert!(stand_in.requests().is_empty(), "the ask sends nothing");
    assert_eq!(records[0].verdict, Verdict::Pass);
    assert_eq!(
        records[0].step1.answer,
        r#"{"ask_module":["packages_apk","packages_flatpak","packages_nix"]}"#
    );
    assert!(records[0].step2.is_none());
    assert!(records[0].gate.as_ref().expect("gate").events[0]
        .starts_with("router:ask:packages_apk+packages_flatpak+packages_nix:"));
}

#[test]
fn routed_without_the_rule_declines_the_same_request() {
    let case = ask_case("uninstall htop", PACKAGES);
    let stand_in = StandIn::start(Vec::new());
    let records = run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        &parse_cases(&case).expect("case"),
        &real_tools(),
        &options(AskRule::Off),
    );
    assert_eq!(records[0].verdict, Verdict::WrongKind);
    assert_eq!(records[0].step1.answer, r#"{"module":"none"}"#);
}

#[test]
fn an_action_the_rule_turns_into_an_ask_is_graded_wrong() {
    let act = r#"{"id":"c","family":"f","request":"uninstall htop","kind":"act","expect":[{"module":"packages_apk","action":{"action":"remove_apk","package":{"exact":"htop"}}}]}"#;
    let stand_in = StandIn::start(Vec::new());
    let records = run_gated(
        &config(&stand_in.base, true),
        &real_prompts(),
        &parse_cases(act).expect("case"),
        &real_tools(),
        &options(GROUP),
    );
    assert_eq!(records[0].verdict, Verdict::WrongKind);
}
