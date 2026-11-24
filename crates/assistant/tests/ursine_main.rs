//! The move from ursine v0.49.0 to the head of its main branch (`docs/designs/ursine-main-migration.md`):
//! the nix actions carry their module in the name and the older names are read as aliases; the
//! machine can be restarted, switched off, named and given a time zone; a restore shows what it
//! deletes before it is confirmed. No test needs a model, a daemon or a network.

mod support;

use std::cell::RefCell;

use assistant::catalog::{Call, Catalog};
use assistant::confirm::{Confirmation, Verdict, Void};
use assistant::dialogue::Proposal;
use assistant::lists::{ListEntry, SystemLists};
use assistant::render::{ConfirmInputs, RenderOptions};
use serde_json::{json, Value};
use support::cat;

/// The alias table is the one toolgen writes from ursine's own aliases: an answer of a model
/// trained before the renaming, as an object or as text, is the action under its current name.
#[test]
fn a_model_answer_with_an_older_action_name_is_the_renamed_action() {
    let cat = cat();
    let table: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&support::repo_file("data/action-aliases.json")).unwrap();
    assert!(!table.is_empty());
    for (old, new) in &table {
        let info = cat
            .action(new)
            .expect("the renamed action is in the catalogue");
        assert!(cat.action(old).is_none(), "{old} is no action any more");
        let Proposal::Action { action, .. } =
            Proposal::from_value(&cat, &info.module, &json!({"action": old}))
        else {
            // an action with a required argument proposes nothing without it: read the text instead
            let v = assistant::model::extract_object(&format!(r#"{{"action": "{old}"}}"#)).unwrap();
            assert_eq!(v["action"], json!(new));
            continue;
        };
        assert_eq!(&action, new);
    }
    let v = assistant::model::extract_object(r#"{"action": "install", "package": "hello"}"#);
    assert_eq!(
        v,
        Some(json!({"action": "install_nix", "package": "hello"}))
    );
    // a name that is no alias is left alone, and so is the module answer of step one
    let v = assistant::model::extract_object(r#"{"action": "install_apk", "package": "hello"}"#);
    assert_eq!(v.unwrap()["action"], json!("install_apk"));
    assert_eq!(
        assistant::model::extract_object(r#"{"module": "packages_nix"}"#),
        Some(json!({"module": "packages_nix"}))
    );
}

/// Restarting and switching off interrupt everything: ursine gates them always, so each needs
/// its own typed word, has a verb family, and "do it" is not enough.
#[test]
fn restart_and_switch_off_need_their_typed_word() {
    let cat = cat();
    let lists = assistant::lists::StaticLists::default();
    let inputs = ConfirmInputs {
        opts: RenderOptions::default(),
        lists: &lists,
        repeat: false,
    };
    for (name, word, verb, not_verb) in [
        (
            "reboot",
            "rebootnow",
            "restart the computer",
            "is the computer up",
        ),
        (
            "poweroff",
            "poweroffnow",
            "shut down the machine",
            "is the machine on",
        ),
    ] {
        let a = cat.action(name).unwrap();
        assert!(a.destructive && !a.read_only, "{name}");
        assert!(a.verb_in(&[verb]) && !a.verb_in(&[not_verb]), "{name}");
        let call = Call::new(name);
        assert_eq!(cat.expected_typed(&call).as_deref(), Some(word));
        let body = cat.confirmation_body(&call, &inputs);
        assert!(body.contains("work that is not saved is lost"), "{body}");
        assert!(body.contains(&format!("‹{word}›")), "{body}");
        let open = || Confirmation::open(&cat, &call, &inputs, 0);
        assert_eq!(
            open().answer(&cat, "do it", &inputs, 1),
            Verdict::Void(Void::WrongString)
        );
        assert_eq!(
            open().answer(&cat, word, &inputs, 1),
            Verdict::Run(call.clone())
        );
        assert!(matches!(cat.to_action(&call), Ok(a) if a.is_destructive()));
    }
}

/// The host name and the time zone are checked by shape, as ursine checks them, before anything
/// is sent; no action of ursine lists the time zones, so whether a zone exists is its answer.
#[test]
fn a_host_name_and_a_time_zone_have_the_shape_ursine_accepts() {
    let cat = cat();
    use assistant::catalog::Valid;
    let valid =
        |action: &str, arg: &str| cat.action(action).unwrap().arg(arg).unwrap().valid.clone();
    assert_eq!(
        valid("set_hostname", "name"),
        Some(Valid::Shape("hostname".into()))
    );
    assert_eq!(
        valid("set_timezone", "zone"),
        Some(Valid::Shape("timezone".into()))
    );
    for (shape, good, bad) in [
        ("hostname", "feral-box", "Feral Box"),
        ("hostname", "a", "box-"),
        ("timezone", "Europe/Rome", "Europe/"),
        ("timezone", "Etc/GMT+1", "Europe/../etc"),
    ] {
        assert!(assistant::shape::ok(shape, good), "{shape} {good}");
        assert!(!assistant::shape::ok(shape, bad), "{shape} {bad}");
    }
    assert!(!assistant::shape::ok("hostname", &"a".repeat(64)));
    // neither is destructive for ursine: the plain "do it" confirms them
    for name in ["set_hostname", "set_timezone"] {
        let a = cat.action(name).unwrap();
        assert!(
            !a.destructive && !a.read_only && a.consequence.is_some(),
            "{name}"
        );
    }
    let call = Call::new("set_timezone").with("zone", json!("Europe/Rome"));
    assert_eq!(
        cat.render_shown(&call, &RenderOptions::default()),
        "Set the time zone of this computer to ‹Europe/Rome›"
    );
}

/// Lists that also answer the dry run of a restore, and count how often they were asked.
struct Previews {
    answer: RefCell<Option<Value>>,
    asked: RefCell<Vec<Call>>,
}

impl SystemLists for Previews {
    fn entries(&self, _key: &str) -> Option<Vec<ListEntry>> {
        Some(vec![ListEntry {
            name: "/snap/home.1".into(),
            value: json!("/snap/home.1"),
        }])
    }

    fn preview(&self, call: &Call) -> Option<Value> {
        self.asked.borrow_mut().push(call.clone());
        self.answer.borrow().clone()
    }
}

/// A restore moves the folder aside and may delete the oldest kept copy: the confirmation names
/// what the system's own dry run says would be deleted, before the person confirms. When that
/// changes while the confirmation is open, the confirmation is void.
#[test]
fn a_restore_shows_what_it_would_delete_before_it_is_confirmed() {
    let cat = cat();
    let gone = "/home.ursine-backup.2";
    let lists = Previews {
        answer: RefCell::new(Some(json!({"dry_run": true, "would_delete": [gone]}))),
        asked: RefCell::new(Vec::new()),
    };
    let inputs = ConfirmInputs {
        opts: RenderOptions::default(),
        lists: &lists,
        repeat: false,
    };
    let call = Call::new("restore_snapshot")
        .with("snapshot", json!("/snap/home.1"))
        .with("target", json!("/home"))
        .with("dry_run", json!(false));
    let conf = Confirmation::open(&cat, &call, &inputs, 0);
    assert!(
        conf.text.contains(&format!("This also deletes: ‹{gone}›")),
        "{}",
        conf.text
    );
    // the question to the system was the same call as a dry run, which changes nothing
    let asked = lists.asked.borrow()[0].clone();
    assert_eq!(asked.args["dry_run"], json!(true));
    assert_eq!(asked.args["target"], json!("/home"));
    assert!(cat.to_action(&asked).unwrap().is_read_only());
    // what would be deleted changed since the screen was shown: nothing runs
    *lists.answer.borrow_mut() = Some(json!({"would_delete": ["/home.ursine-backup.3"]}));
    assert_eq!(
        conf.answer(&cat, "/home", &inputs, 1),
        Verdict::Void(Void::TextChanged)
    );
    // nothing to delete, and a dry run that could not be read, are each said
    *lists.answer.borrow_mut() = Some(json!({"would_delete": []}));
    let body = cat.confirmation_body(&call, &inputs);
    assert!(body.contains("Nothing else is deleted."), "{body}");
    *lists.answer.borrow_mut() = None;
    let body = cat.confirmation_body(&call, &inputs);
    assert!(body.contains("could not be read from the system"), "{body}");
    // a preview asks the system nothing more: it deletes nothing
    let before = lists.asked.borrow().len();
    let preview = call.clone().with("dry_run", json!(true));
    let body = cat.confirmation_body(&preview, &inputs);
    assert!(!body.contains("deleted"), "{body}");
    assert_eq!(lists.asked.borrow().len(), before);
    // no other action asks for a dry run before its confirmation
    let with_preview: Vec<&str> = cat
        .actions()
        .iter()
        .filter(|a| a.preview.is_some())
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(with_preview, ["restore_snapshot"]);
}

/// Taking a snapshot also prunes older ones (btrbk's keeping rules), so ursine now gates it:
/// it is in the destructive set by ursine's own marking and is confirmed with its typed word.
#[test]
fn taking_a_snapshot_is_destructive_by_ursines_own_marking() {
    let cat = cat();
    let a = cat.action("create_snapshot").unwrap();
    assert!(a.destructive && a.verb_in(&["take a snapshot of home"]));
    assert!(!assistant::catalog::destructive_additions().contains(&a.name));
    assert_eq!(
        cat.expected_typed(&Call::new("create_snapshot")).as_deref(),
        Some("takesnapshot")
    );
    let _: &Catalog = &cat;
}

/// The answers ursine's main branch shapes differently, as the person reads them: no printer is
/// an empty list and not an error of `lpstat`; the preview of a Flatpak pattern is one row per
/// application or runtime with its kind and branch; the installed list has no count of unused
/// runtimes any more; the preview of a restore names what would be deleted.
#[test]
fn the_changed_answers_read_plainly() {
    use assistant::result::readable;
    assert_eq!(readable(r#"{"printers": []}"#), "printers: none");
    let preview = json!({"dry_run": true, "would_change": ["org.a.App", "org.b.Platform"],
        "matches": [
            {"app_id": "org.a.App", "name": "A", "branch": "stable", "kind": "app"},
            {"app_id": "org.b.Platform", "name": "B platform", "branch": "48", "kind": "runtime"}]});
    let text = readable(&preview.to_string());
    assert!(
        text.contains("  app_id          name        branch  kind\n  org.a.App       A           stable  app\n  org.b.Platform  B platform  48      runtime"),
        "{text}"
    );
    let installed = json!({"packages": [{"app_id": "org.a.App", "name": "A"}]});
    assert_eq!(
        readable(&installed.to_string()),
        "packages:\n  app_id     name\n  org.a.App  A"
    );
    let restore = json!({"dry_run": true, "snapshot": "/snap/home.1", "target": "/home",
        "backup": "/home.ursine-backup", "would_delete": ["/home.ursine-backup.2"],
        "command": "mv /home /home.ursine-backup; btrfs subvolume snapshot /snap/home.1 /home"});
    let text = readable(&restore.to_string());
    assert!(
        text.contains("would_delete: /home.ursine-backup.2"),
        "{text}"
    );
}
