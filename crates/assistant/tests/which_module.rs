//! The which-module question: a request that fits several modules of one family ("remove firefox":
//! Alpine packages, Flatpak, Nix) is answered with one line for each module of the family and
//! nothing else, the most likely first. A tester saw the three right lines followed by "The Flatpak
//! remotes" and "Remove an Alpine package repository".

mod support;
use support::ask;

const BIN: &str = env!("CARGO_BIN_EXE_assistant");

const REMOVE: &str = r#"{"module":"packages_apk","request":"remove firefox","answer":{"action":"remove_apk","package":"firefox"}}
{"module":"packages_flatpak","request":"remove firefox","answer":{"action":"remove_flatpak","app_id":"firefox"}}
{"module":"packages_nix","request":"remove firefox","answer":{"action":"remove_nix","package":"firefox"}}
"#;

fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| {
            l.split_once(". ")
                .is_some_and(|(n, _)| n.parse::<u8>().is_ok())
        })
        .collect()
}

#[test]
fn one_line_for_each_module_and_nothing_else() {
    let t = ask(BIN, REMOVE, "{}", "remove firefox\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    let l = lines(&t[0].text);
    assert_eq!(l.len(), 3, "{}", t[0].text);
    for word in ["Alpine", "Flatpak", "Nix"] {
        assert_eq!(l.iter().filter(|x| x.contains(word)).count(), 1, "{l:?}");
    }
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

/// The package is installed in one of the three (the system lists it there): that line is first,
/// whatever the order of the other signals.
#[test]
fn the_module_where_the_system_lists_the_name_comes_first() {
    for (key, word) in [
        ("list_apk.packages", "Alpine"),
        ("list_installed.packages", "Nix"),
    ] {
        let lists = format!(r#"{{"{key}": [{{"name": "firefox", "value": "firefox"}}]}}"#);
        let t = ask(BIN, REMOVE, &lists, "remove firefox\n");
        let l = lines(&t[0].text);
        assert_eq!(l.len(), 3, "{}", t[0].text);
        assert!(l[0].contains(word), "{key}: {l:?}");
        // the name is shown where a trusted list holds it; `list_installed.packages` is no list the
        // catalogue declares, so since the eleventh round its name is hidden from the model and no option
        // shows it
        assert_eq!(l[0].contains("firefox"), key == "list_apk.packages", "{key}: {l:?}");
    }
}

/// A module the model has no answer for keeps its line, after the answers: the person may mean it
/// all the same (the model answers nothing for Bluetooth when the wireless is to be turned off).
#[test]
fn a_module_without_an_answer_keeps_its_line_after_the_answers() {
    let p = r#"{"module":"packages_apk","request":"update firefox","answer":{"action":"upgrade_apk_package","package":"firefox"}}
{"module":"packages_flatpak","request":"update firefox","answer":{"action":"none"}}
{"module":"packages_nix","request":"update firefox","answer":{"action":"upgrade_nix","package":"firefox"}}
"#;
    let t = ask(BIN, p, "{}", "update firefox\n");
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    let l = lines(&t[0].text);
    assert_eq!(l.len(), 3, "{}", t[0].text);
    assert!(l[2].contains("Flatpak"), "{l:?}");
    assert!(!l[..2].iter().any(|x| x.contains("Flatpak")), "{l:?}");
}

/// The pick goes on as every pick does: the confirmation of that module's action.
#[test]
fn a_pick_opens_the_confirmation_of_its_module() {
    let lists = r#"{"list_apk.packages": [{"name": "firefox", "value": "firefox"}]}"#;
    let t = ask(BIN, REMOVE, lists, "remove firefox\n1\n");
    assert_eq!(t[1].state, "Confirm", "{}", t[1].text);
    assert!(
        t[1].text.contains("Alpine") && t[1].text.contains("firefox"),
        "{}",
        t[1].text
    );
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

mod family {
    use assistant::catalog::{builtin_tools, Call, Catalog};
    use assistant::dialogue::*;
    use assistant::lists::StaticLists;
    use serde_json::json;

    struct Says;
    impl Proposer for Says {
        fn propose(&mut self, module: &str, _request: &str) -> Proposal {
            let answer = match module {
                "packages_apk" => json!({"action": "remove_apk", "package": "firefox"}),
                "packages_flatpak" => json!({"action": "remove_flatpak", "app_id": "firefox"}),
                "packages_nix" => json!({"action": "remove_nix", "package": "firefox"}),
                _ => json!({"action": "none"}),
            };
            Proposal::from_value(&Catalog::builtin().unwrap(), module, &answer)
        }
    }
    struct Ranks(Vec<&'static str>);
    impl Ranker for Ranks {
        fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
            Some(self.0.iter().map(|s| s.to_string()).collect())
        }
    }
    struct Daemon;
    impl Ursine for Daemon {
        fn execute(&mut self, _call: &Call) -> Result<String, String> {
            Ok("ok".into())
        }
    }

    pub fn first(request: &str, ranking: &[&'static str]) -> Reply {
        let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
        let mut d = Dialogue::new(
            cat,
            builtin_tools(),
            assistant::router::STEP1,
            Box::new(Says),
            Box::new(Daemon),
            Box::new(StaticLists::default()),
            Params::default(),
        )
        .unwrap();
        d.set_ranker(Box::new(Ranks(ranking.to_vec())));
        d.message(request, 1)
    }
}

/// A request the router declines whose three best embedding actions all lie in one family, and
/// whose words the router also scores in that family, asks which module of the family: the lines
/// are that family's alone. The same request with an embedding that points elsewhere is not asked.
#[test]
fn a_declined_request_the_embedding_places_in_one_family_asks_that_family() {
    let request = "clear out the programs I no longer use";
    let r = family::first(request, &["remove_flatpak", "remove_apk", "remove_nix"]);
    assert_eq!(r.tag, assistant::dialogue::Tag::Choose, "{}", r.text);
    let l = lines(&r.text);
    assert_eq!(l.len(), 3, "{}", r.text);
    for word in ["Alpine", "Flatpak", "Nix"] {
        assert_eq!(l.iter().filter(|x| x.contains(word)).count(), 1, "{l:?}");
    }
    let r = family::first(
        request,
        &["set_wifi_enabled", "remove_nix", "remove_flatpak"],
    );
    assert!(
        !lines(&r.text).iter().any(|x| x.contains("Alpine")),
        "{}",
        r.text
    );
}

/// A module the model answers with a read, while the request reads closer to that module's change
/// ("switch the wireless back on": Bluetooth power), is listed with the change, not the read.
#[test]
fn a_read_answer_is_listed_as_the_change_the_request_names() {
    let p = r#"{"module":"network","request":"switch the wireless back on","answer":{"action":"set_wifi_enabled","enabled":true}}
{"module":"bluetooth","request":"switch the wireless back on","answer":{"action":"get_bluetooth"}}
"#;
    let t = ask(BIN, p, "{}", "switch the wireless back on\n");
    let l = lines(&t[0].text);
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert_eq!(l.len(), 2, "{}", t[0].text);
    assert!(
        l.iter().any(|x| x.contains("Turn the Bluetooth")),
        "{}",
        t[0].text
    );
    assert!(l.iter().any(|x| x.contains("Wi-Fi")), "{}", t[0].text);
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

/// The same when the model answers nothing for the module: its kept line is the change the request
/// says a value of, not the first read of the module.
#[test]
fn a_kept_line_is_the_change_the_request_names() {
    let p = r#"{"module":"network","request":"switch the wireless back on","answer":{"action":"set_wifi_enabled","enabled":true}}
{"module":"bluetooth","request":"switch the wireless back on","answer":{"action":"none"}}
"#;
    let t = ask(BIN, p, "{}", "switch the wireless back on\n");
    let l = lines(&t[0].text);
    assert_eq!(t[0].state, "Choose", "{}", t[0].text);
    assert_eq!(l.len(), 2, "{}", t[0].text);
    assert!(
        l.iter().any(|x| x.contains("Turn the Bluetooth")),
        "{}",
        t[0].text
    );
    assert!(t.iter().all(|x| x.calls.is_empty()));
}

/// A question about a state, or a request to show or check one, keeps the read: "on" in "is the wireless on" is the state asked about,
/// not the value of a power change.
#[test]
fn a_question_about_a_state_keeps_the_read() {
    for request in [
        "is the wireless on",
        "which wireless devices are on",
        "check whether the wireless is on",
        "show what is on the wireless",
        "list the wireless devices on",
        "show the wireless connections on",
        "can you tell me if the wireless is on",
        "wireless on?",
        "i want to know if the wireless is on",
        "please show me if the wireless is on",
    ] {
        let p = format!(
            r#"{{"module":"network","request":"{request}","answer":{{"action":"get_network"}}}}
{{"module":"bluetooth","request":"{request}","answer":{{"action":"get_bluetooth"}}}}
"#
        );
        let t = ask(BIN, &p, "{}", &format!("{request}\n"));
        let l = lines(&t[0].text);
        assert_eq!(t[0].state, "Choose", "{}", t[0].text);
        assert!(
            !l.iter().any(|x| x.contains("Turn the Bluetooth")),
            "{request}: {}",
            t[0].text
        );
        assert!(t.iter().all(|x| x.calls.is_empty()));
    }
}

/// The lists the redaction reads include those of the best module of a request the router declines (the module the
/// embedding vote may place it in): `can you bring eth0` is declined, and the device `eth0` of the network module's
/// list is kept for the model. Without that clause it is `can you bring [hidden]`.
#[test]
fn a_declined_request_keeps_a_name_of_its_best_modules_list() {
    let entry = assistant::lists::ListEntry { name: "eth0".into(), value: serde_json::json!("eth0") };
    let lists = assistant::lists::StaticLists([("get_network.devices".to_string(), vec![entry])].into_iter().collect());
    assert_eq!(support::shown(&lists, "can you bring eth0"), "can you bring eth0");
}
