//! Defect `listing-after-change` of the first session in FeralOS (2026-11-28): after "install chromium" the profile
//! was listed at once and said `none` (the job had not ended), and after an Alpine install the first ten of 1240
//! packages were shown instead of the one asked for. The read back now runs only after the job ended well, and shows
//! the entry the change named. In-process, ursine is a stand-in with a job; the clock is not used.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

const JOB: &str = "f44a6ce109e3f34d";

#[derive(Clone, Default)]
struct Script(Rc<RefCell<BTreeMap<(String, String), Value>>>);

impl Proposer for Script {
    fn propose(&mut self, module: &str, request: &str) -> Proposal {
        let cat = Catalog::builtin().unwrap();
        match self.0.borrow().get(&(module.to_string(), request.to_string())) {
            Some(v) => Proposal::from_value(&cat, module, v),
            None => Proposal::Nothing,
        }
    }
}

impl Ranker for Script {
    fn rank(&mut self, request: &str) -> Option<Vec<String>> {
        self.0
            .borrow()
            .iter()
            .find(|((_, r), _)| r == request)
            .and_then(|(_, v)| v["action"].as_str())
            .map(|a| vec![a.to_string()])
    }
}

/// ursine with one job: the install starts it, the job reads `running` for `running_reads` reads and then ends
/// with `exit`; the profile is empty until it has ended.
#[derive(Clone)]
struct Daemon(Rc<RefCell<State>>);

struct State {
    calls: Vec<String>,
    job_reads: usize,
    running_reads: usize,
    exit: i32,
    package: &'static str,
    apk_rows: usize,
}

impl State {
    fn ended(&self) -> bool {
        self.job_reads > self.running_reads
    }
}

impl Ursine for Daemon {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        let mut s = self.0.borrow_mut();
        s.calls.push(call.action.clone());
        Ok(match call.action.as_str() {
            "install_nix" | "install_apk" => json!({"job_id": JOB}).to_string(),
            "job_output" => {
                assert_eq!(call.args["job_id"], json!(JOB));
                s.job_reads += 1;
                if s.ended() {
                    json!({"lines": "done\n", "offset": 5, "status": "done", "exit_code": s.exit}).to_string()
                } else {
                    json!({"lines": "", "offset": 0, "status": "running"}).to_string()
                }
            }
            "list_installed_nix" if !s.ended() => json!({"packages": []}).to_string(),
            "list_installed_nix" => json!({"packages": [
                {"name": "tmux", "attr_path": "legacyPackages.x86_64-linux.tmux", "version": "3.5"},
                {"name": s.package, "attr_path": format!("legacyPackages.x86_64-linux.{}", s.package), "version": "158"},
            ]})
            .to_string(),
            "list_apk" => {
                let mut rows: Vec<Value> = (0..s.apk_rows)
                    .map(|i| json!({"id": format!("aardvark-dns-{i}"), "version": "1.17.1-r0", "protected": false}))
                    .collect();
                rows.push(json!({"id": format!("{}-1.0-r0", s.package), "version": "1.0-r0", "protected": false}));
                json!({"packages": rows}).to_string()
            }
            _ => "{}".into(),
        })
    }

    fn pause(&mut self, _: Duration) {}
}

struct Rig {
    d: Dialogue<'static>,
    daemon: Daemon,
    script: Script,
}

fn rig(package: &'static str, running_reads: usize, exit: i32) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let daemon = Daemon(Rc::new(RefCell::new(State {
        calls: vec![],
        job_reads: 0,
        running_reads,
        exit,
        package,
        apk_rows: 1239,
    })));
    let script = Script::default();
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(script.clone()),
        Box::new(daemon.clone()),
        Box::new(StaticLists(BTreeMap::new())),
        Params::default(),
    )
    .expect("start");
    d.set_ranker(Box::new(script.clone()));
    // (the install is on the list of changes that run unconfirmed; a value matched by code still confirms)
    d.set_unconfirmed(Some(["install_nix", "install_apk"].iter().map(|s| s.to_string()).collect()));
    Rig { d, daemon, script }
}

impl Rig {
    fn ask(&mut self, module: &str, request: &str, answer: Value) -> Reply {
        let shown = self.d.shown_request(request);
        self.script.0.borrow_mut().insert((module.into(), shown), answer);
        self.d.message(request, 0)
    }
    fn count(&self, action: &str) -> usize {
        self.daemon.0.borrow().calls.iter().filter(|c| *c == action).count()
    }
}

const NIX: &str = "install the chromium nix package";
const APK: &str = "install the vscode alpine package";

/// The name of a package no list holds is hidden from the model; since 2026-11-29 the code carries the typed word into
/// the call, which never runs directly (the confirmation shows it): the request, then the confirmation.
fn nix(r: &mut Rig, package: &str) -> Reply {
    let first = r.ask("packages_nix", NIX, json!({"action": "install_nix", "package": package}));
    assert_eq!(first.tag, Tag::Confirm, "{}", first.text);
    r.d.message("do it", 1)
}

fn apk(r: &mut Rig, package: &str) -> Reply {
    let first = r.ask("packages_apk", APK, json!({"action": "install_apk", "package": package}));
    assert_eq!(first.tag, Tag::Confirm, "{}", first.text);
    r.d.message("do it", 1)
}

#[test]
fn the_profile_is_read_after_the_job_ended_and_shows_the_package_that_was_installed() {
    // the job runs for two reads of its output: a read at once would have said `none`
    let mut r = rig("chromium", 2, 0);
    let a = nix(&mut r, "chromium");
    assert_eq!(a.tag, Tag::Executed, "{}", a.text);
    assert_eq!(r.count("job_output"), 3, "{}", a.text);
    assert!(a.text.contains("ursine reported success."), "{}", a.text);
    assert!(!a.text.contains("| none"), "{}", a.text);
    assert!(a.text.contains("chromium"), "{}", a.text);
    // the entry the change named, not the whole profile
    assert!(!a.text.contains("tmux"), "{}", a.text);
}

#[test]
fn a_package_that_is_not_in_the_list_after_the_change_is_said_so() {
    let mut r = rig("other", 0, 0);
    let a = nix(&mut r, "chromium");
    assert!(a.text.contains("‹chromium› is not in the list."), "{}", a.text);
}

#[test]
fn a_long_list_shows_the_row_of_the_package_asked_for_and_not_its_first_ten() {
    let mut r = rig("vscode", 0, 0);
    let a = apk(&mut r, "vscode");
    assert!(a.text.contains("vscode-1.0-r0"), "{}", a.text);
    assert!(!a.text.contains("aardvark-dns"), "{}", a.text);
    assert!(!a.text.contains("the first 10"), "{}", a.text);
}

#[test]
fn a_job_still_running_when_the_wait_is_spent_says_so_with_its_number_and_reads_nothing_back() {
    let mut r = rig("chromium", 99, 0);
    r.d.set_job_polls(1);
    let a = nix(&mut r, "chromium");
    assert_eq!(r.count("job_output"), 1, "{}", a.text);
    assert!(a.text.contains(&format!("job {JOB}")), "{}", a.text);
    assert!(a.text.contains("still running"), "{}", a.text);
    assert!(!a.text.contains("ursine reported success"), "{}", a.text);
    assert_eq!(r.count("list_installed_nix"), 0, "{}", a.text);
}

#[test]
fn a_job_that_failed_is_never_reported_as_success_and_reads_nothing_back() {
    let mut r = rig("chromium", 0, 1);
    let a = nix(&mut r, "chromium");
    assert!(!a.text.contains("ursine reported success"), "{}", a.text);
    assert!(a.text.contains("ursine refused:"), "{}", a.text);
    assert_eq!(r.count("list_installed_nix"), 0, "{}", a.text);
}
