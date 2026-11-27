//! F4 of the thirteenth critic round: a value typed as the answer to a question went in the clear into the audit list
//! and `audit.jsonl` when its argument was not marked secret (a printer address with a password in it, a crontab line
//! with `curl -u bob:…`). The audit record, the logs and the state keep only closed values (a value of a choice) and
//! names a trusted system list holds; every other value is `[hidden]`. An address with a user-information part is
//! refused at its question and asked again; no screen shows that part.

mod support;

use assistant::catalog::{Call, Kind};
use assistant::lists::{ListEntry, StaticLists};
use assistant::render::RenderOptions;
use serde_json::json;
use support::{cat, example_call, feed, new_form};

const SECRET: &str = "Vv3sekretXw8";

fn lists() -> StaticLists {
    let mut m = std::collections::BTreeMap::new();
    m.insert("list_users.users".to_string(), vec![ListEntry { name: "bob".into(), value: json!(1001) }]);
    // a printer queue: a name a device on the network may have chosen, no trusted name
    m.insert("list_printers.printers".to_string(), vec![ListEntry { name: "hp".into(), value: json!("hp") }]);
    StaticLists(m)
}

/// The values of the finding, each in its argument.
fn cases() -> Vec<(&'static str, &'static str, String)> {
    vec![
        ("add_printer", "uri", format!("ipp://bob:{SECRET}@printer/ipp")),
        ("add_printer", "description", format!("office printer {SECRET}")),
        ("crontab_set", "content", format!("0 5 * * * curl -u bob:{SECRET} http://x")),
        ("add_apk_repository", "url", format!("https://bob:{SECRET}@mirror.example/alpine")),
        ("add_nix_repository", "url", format!("https://bob:{SECRET}@git.example/repo")),
        ("add_flatpak_remote", "url", format!("https://bob:{SECRET}@flathub.example/repo")),
        ("apparmor_profile_set", "content", format!("profile x {{ # {SECRET} }}")),
    ]
}

#[test]
fn the_audit_line_keeps_only_closed_values_and_trusted_names() {
    let c = cat();
    let lists = lists();
    let opts = RenderOptions::default();
    for (action, arg, value) in cases() {
        let mut call = example_call(c.action(action).unwrap(), true);
        call.args.insert(arg.into(), json!(value));
        let line = c.audit_line(&call, &opts, &lists);
        assert!(!line.contains(SECRET), "{action}.{arg}: {line}");
        // a screen shows the free text typed for this change, never the user information of an address
        let shown = c.render_shown(&call, &opts);
        assert_eq!(shown.contains(SECRET), !value.contains("://bob:"), "{action}.{arg}: {shown}");
        assert!(!c.masked_json(&call).to_string().contains(&format!("bob:{SECRET}@")), "{action}.{arg}");
    }
    // every text and number argument of every action: written as hidden; a value of a choice and a trusted name stay
    for a in c.actions() {
        let mut call = example_call(a, true);
        for x in a.args.iter().filter(|x| !x.secret) {
            match x.kind {
                Kind::Text => call.args.insert(x.name.clone(), json!(SECRET)),
                Kind::Number { .. } => call.args.insert(x.name.clone(), json!(4821977)),
                _ => None,
            };
        }
        let line = c.audit_line(&call, &opts, &lists);
        assert!(!line.contains(SECRET) && !line.contains("4821977"), "{}: {line}", a.name);
    }
    // a value the trusted list of users holds is kept, one it does not hold is not (`delete_user.name` reads no list, so it
    // is hidden whatever it is: only a list says a name is trusted)
    let delete = |uid: u64| c.audit_line(&Call::new("delete_user").with("uid", json!(uid)).with("name", json!("bob")), &opts, &lists);
    assert!(delete(1001).contains("1001") && !delete(1001).contains("bob"), "{}", delete(1001));
    assert!(!delete(4242).contains("4242"), "{}", delete(4242));
    // a name a list holds that another device may have chosen is no trusted name
    let printer = c.audit_line(&Call::new("remove_printer").with("name", json!("hp")), &opts, &lists);
    assert!(!printer.contains("hp"), "{printer}");
}

#[test]
fn an_address_with_a_user_name_or_password_is_asked_again_without_it() {
    let c = cat();
    for (action, arg, value) in cases().into_iter().filter(|(_, _, v)| v.contains("://bob:")) {
        let mut form = new_form(&c, lists());
        let mut call = example_call(c.action(action).unwrap(), true);
        call.args.remove(arg);
        let first = form.begin(call, vec![arg.into()], None, false, 1);
        let again = feed(&mut form, &value, 2);
        assert!(again.text.contains("user name or password before the @"), "{action}.{arg}: {}", again.text);
        assert_eq!(std::mem::discriminant(&again.prompt), std::mem::discriminant(&first.prompt), "{action}.{arg}: still asked");
        assert!(again.outcome.is_none());
        assert!(!again.text.contains(SECRET));
        // without the user information the value is taken
        let plain = value.replace(&format!("bob:{SECRET}@"), "");
        let next = feed(&mut form, &plain, 3);
        assert!(!next.text.contains("user name or password before the @"), "{action}.{arg}: {}", next.text);
    }
}
