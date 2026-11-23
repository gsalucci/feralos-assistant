//! Gap 3 of "Known gaps of the build": the embedding reading cannot be switched off ("Settings",
//! "When is a candidate certain" item 4 (b)). `embed_top` 0 is refused at start; a dialogue with no
//! ranker gives no ranking for any request, so nothing is certain and every change is confirmed.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::json;

struct Wifi;
impl Proposer for Wifi {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        Proposal::from_value(
            &cat,
            module,
            &json!({"action": "set_wifi_enabled", "enabled": true}),
        )
    }
}

struct Socket(Rc<RefCell<Vec<Call>>>);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

fn start(params: Params, calls: Rc<RefCell<Vec<Call>>>) -> Result<Dialogue<'static>, String> {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Wifi),
        Box::new(Socket(calls)),
        Box::new(StaticLists::default()),
        params,
    )
}

#[test]
fn embed_top_zero_is_refused_at_start() {
    let params = Params {
        embed_top: 0,
        ..Params::default()
    };
    let e = start(params, Default::default()).err().expect("refused");
    assert!(e.contains("embed_top"), "{e}");
    assert!(start(Params::default(), Default::default()).is_ok());
}

#[test]
fn with_no_ranker_nothing_is_certain_and_the_screen_says_the_check_is_unavailable() {
    for policy in [ConfirmPolicy::DestructiveOnly, ConfirmPolicy::EveryChange] {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut d = start(
            Params {
                confirm: policy,
                ..Params::default()
            },
            calls.clone(),
        )
        .unwrap();
        // the action is on the list in force: without the embedding reading it still is not run
        d.set_unconfirmed(Some(BTreeSet::from(["set_wifi_enabled".to_string()])));
        let r = d.message("switch on the wifi", 1);
        assert_eq!(r.tag, Tag::Choose, "{}", r.text);
        assert!(calls.borrow().is_empty());
        let note = Catalog::builtin().unwrap().say("check_unavailable", &[]);
        assert_eq!(r.text.matches(&note).count(), 1, "{}", r.text);
    }
}

#[test]
fn the_driver_refuses_to_start_without_a_ranking_file() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_assistant"))
        .args(["ask", "--script", "/dev/null"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rankings"), "{err}");
}

// ---- gap 5: a failed write of the audit file is reported ("Prompt injection", item 8)

#[test]
fn a_failed_write_of_the_audit_file_is_reported_to_the_person_and_to_the_caller() {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let mut d = start(Params::default(), calls.clone()).unwrap();
    d.set_ranker(Box::new(FirstOnly));
    // a path under a file, so that opening it for append fails
    let dir = std::env::temp_dir().join(format!("fa-audit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plain"), "x").unwrap();
    d.set_audit_file(&dir.join("plain").join("audit.jsonl"));
    let r = drive(&mut d);
    // the change is confirmed first under the default list: the proposal is an audit entry
    assert!(r.audit_error.is_some(), "{r:?}");
    let note = Catalog::builtin().unwrap().say("audit_unsaved", &[]);
    assert!(!note.starts_with("[missing"));
    assert!(
        r.text.contains(note.split('{').next().unwrap().trim()),
        "{}",
        r.text
    );
    // the entry is kept in memory all the same
    assert!(!d.audit().is_empty());
    // a writable file reports nothing
    let mut ok = start(Params::default(), calls).unwrap();
    ok.set_ranker(Box::new(FirstOnly));
    ok.set_audit_file(&dir.join("audit.jsonl"));
    let r = drive(&mut ok);
    assert!(r.audit_error.is_none(), "{r:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

struct FirstOnly;
impl Ranker for FirstOnly {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(vec!["set_wifi_enabled".into()])
    }
}

/// Answer "1" to every list and question until the confirmation screen (an audit entry) is shown.
fn drive(d: &mut Dialogue<'static>) -> Reply {
    let mut r = d.message("switch on the wifi", 1);
    for t in 2..8 {
        if matches!(r.tag, Tag::Choose | Tag::FillIn) {
            r = d.message("1", t);
        }
    }
    assert_eq!(r.tag, Tag::Confirm, "{}", r.text);
    r
}
