//! Step 1 of the interaction contract, "A confirmation is bound": one record, used once, void on
//! anything else. The calls that reach ursine's socket are counted by the test, not by the code.

mod support;

use assistant::catalog::Call;
use assistant::confirm::{Confirmation, Verdict, Void, CONFIRM_SECONDS};
use assistant::lists::{ListEntry, StaticLists};
use assistant::render::{ConfirmInputs, RenderOptions};
use serde_json::json;
use support::*;

fn lists_with(users: &[(&str, u64)]) -> StaticLists {
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        "list_users.users".to_string(),
        users
            .iter()
            .map(|(n, u)| ListEntry {
                name: (*n).into(),
                value: json!(u),
            })
            .collect(),
    );
    StaticLists(m)
}

fn inputs(lists: &StaticLists) -> ConfirmInputs<'_> {
    ConfirmInputs {
        opts: RenderOptions::default(),
        lists,
        repeat: false,
    }
}

/// A person at a keyboard; every `Verdict::Run` is a call at ursine's socket.
struct Socket(Vec<Call>);

impl Socket {
    fn take(&mut self, v: Verdict) -> Verdict {
        if let Verdict::Run(c) = &v {
            self.0.push(c.clone());
        }
        v
    }
}

#[test]
fn do_it_runs_a_plain_change_once_and_the_record_is_gone() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    let conf = Confirmation::open(&c, &call, &inputs(&l), 1000);
    assert!(!conf.destructive);
    let mut sock = Socket(vec![]);
    let v = sock.take(conf.answer(&c, "do it", &inputs(&l), 1010));
    assert_eq!(v, Verdict::Run(call));
    // `answer` took the record: there is nothing left for a second "do it"; the type system
    // is the proof, and the form test counts the calls of two "do it" in a row
    assert_eq!(sock.0.len(), 1);
}

#[test]
fn not_this_and_rephrase_leave_zero_calls() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    for (msg, want) in [
        ("not this", Verdict::NotThis),
        ("rephrase", Verdict::Rephrase),
    ] {
        let mut sock = Socket(vec![]);
        let v = sock.take(Confirmation::open(&c, &call, &inputs(&l), 0).answer(
            &c,
            msg,
            &inputs(&l),
            1,
        ));
        assert_eq!(v, want);
        assert!(sock.0.is_empty());
    }
}

#[test]
fn any_other_message_voids_the_record() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    for msg in [
        "install emacs",
        "yes",
        "DO IT now",
        "do it please",
        "",
        "1",
        "cancel",
    ] {
        let mut sock = Socket(vec![]);
        let v = sock.take(Confirmation::open(&c, &call, &inputs(&l), 0).answer(
            &c,
            msg,
            &inputs(&l),
            1,
        ));
        assert!(
            matches!(v, Verdict::Void(Void::OtherMessage))
                || (msg == "cancel" && matches!(v, Verdict::Void(_))),
            "{msg:?}: {v:?}"
        );
        assert!(sock.0.is_empty());
    }
}

#[test]
fn do_it_is_case_insensitive_and_trimmed_but_nothing_else() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    for msg in ["do it", "Do It", "  do it  "] {
        let v = Confirmation::open(&c, &call, &inputs(&l), 0).answer(&c, msg, &inputs(&l), 1);
        assert_eq!(v, Verdict::Run(call.clone()), "{msg:?}");
    }
}

#[test]
fn the_record_is_void_after_120_seconds() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    assert_eq!(CONFIRM_SECONDS, 120);
    let ok =
        Confirmation::open(&c, &call, &inputs(&l), 500).answer(&c, "do it", &inputs(&l), 500 + 119);
    assert_eq!(ok, Verdict::Run(call.clone()));
    let late =
        Confirmation::open(&c, &call, &inputs(&l), 500).answer(&c, "do it", &inputs(&l), 500 + 120);
    assert_eq!(late, Verdict::Void(Void::Expired));
}

#[test]
fn a_listed_user_removed_after_the_screen_voids_the_record() {
    let c = cat();
    let before = lists_with(&[("bob", 1001), ("eve", 1002)]);
    let after = lists_with(&[("eve", 1002)]);
    let call = Call::new("set_groups")
        .with("uid", json!(1001))
        .with("groups", json!(["wheel"]));
    let conf = Confirmation::open(&c, &call, &inputs(&before), 0);
    assert!(
        conf.text.contains("bob"),
        "the screen names the listed user: {}",
        conf.text
    );
    let mut sock = Socket(vec![]);
    let v = sock.take(conf.answer(&c, "replacegroups", &inputs(&after), 5));
    assert_eq!(v, Verdict::Void(Void::TextChanged));
    assert!(sock.0.is_empty());
    // unchanged lists: it runs
    let conf = Confirmation::open(&c, &call, &inputs(&before), 0);
    assert_eq!(
        conf.answer(&c, "replacegroups", &inputs(&before), 5),
        Verdict::Run(call)
    );
}

#[test]
fn a_destructive_change_accepts_only_its_typed_string_by_code_point() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("remove_apk").with("package", json!("bash"));
    let open = || Confirmation::open(&c, &call, &inputs(&l), 0);
    assert!(open().destructive);
    assert!(open().text.contains("cannot be undone"));
    for msg in [
        "do it",
        "Do it",
        "yes",
        "BASH",
        "bash ",
        "b\u{430}sh",
        "ba sh",
        "",
    ] {
        let v = open().answer(&c, msg, &inputs(&l), 1);
        assert!(!matches!(v, Verdict::Run(_)), "{msg:?} was accepted: {v:?}");
    }
    assert_eq!(
        open().answer(&c, "bash", &inputs(&l), 1),
        Verdict::Run(call.clone())
    );
    // not this and rephrase still work, and a different string is void
    assert_eq!(
        open().answer(&c, "not this", &inputs(&l), 1),
        Verdict::NotThis
    );
    assert_eq!(
        open().answer(&c, "basx", &inputs(&l), 1),
        Verdict::Void(Void::WrongString)
    );
}

#[test]
fn a_look_alike_cannot_satisfy_the_string_of_the_other_name() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("remove_apk").with("package", json!("b\u{430}sh"));
    // the chosen name is the look-alike; the plain one does not confirm it, and the reverse
    assert!(!matches!(
        Confirmation::open(&c, &call, &inputs(&l), 0).answer(&c, "bash", &inputs(&l), 1),
        Verdict::Run(_)
    ));
    assert_eq!(
        Confirmation::open(&c, &call, &inputs(&l), 0).answer(&c, "b\u{430}sh", &inputs(&l), 1),
        Verdict::Run(call)
    );
}

#[test]
fn a_destructive_action_without_a_target_argument_takes_its_word() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("rollback_nix");
    let word = c
        .action("rollback_nix")
        .unwrap()
        .confirm_word
        .clone()
        .unwrap();
    assert!(!matches!(
        Confirmation::open(&c, &call, &inputs(&l), 0).answer(&c, "do it", &inputs(&l), 1),
        Verdict::Run(_)
    ));
    assert_eq!(
        Confirmation::open(&c, &call, &inputs(&l), 0).answer(&c, &word, &inputs(&l), 1),
        Verdict::Run(call)
    );
}

#[test]
fn the_text_a_confirmation_is_bound_to_includes_the_repeat_line() {
    let c = cat();
    let l = StaticLists::default();
    let call = Call::new("install_apk").with("package", json!("vim"));
    let a = Confirmation::open(&c, &call, &inputs(&l), 0);
    let b = Confirmation::open(
        &c,
        &call,
        &ConfirmInputs {
            repeat: true,
            ..inputs(&l)
        },
        0,
    );
    assert_ne!(a.text, b.text);
    // opened as a repeat, answered when the repeat no longer holds: the text differs, so void
    assert_eq!(
        b.answer(&c, "do it", &inputs(&l), 1),
        Verdict::Void(Void::TextChanged)
    );
}
