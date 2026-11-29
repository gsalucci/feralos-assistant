//! Seam 1 of `docs/designs/recipe-core.md` (section 6): the executor trait. The composite sends a recipe to the
//! runner and every other action to ursine; the ursine side is never asked for a recipe and no login follows from
//! one; a refusal before a run and a timeout are told apart; what a program prints reaches no model input.
//! No test waits on the clock: the timeout test uses a program that sleeps far past a limit of one second.

mod acceptance;
mod recipe_support;
mod standin;

use std::cell::RefCell;
use std::rc::Rc;

use acceptance::World;
use assistant::catalog::Call;
use assistant::composite::{Composite, CompositeLists};
use assistant::dialogue::{Tag, Ursine};
use assistant::lists::StaticLists;
use assistant::runner::RunEnv;
use assistant::socket::{Session, SocketUrsine};
use recipe_support::*;
use serde_json::json;

const CANARY: &str = "CANARY-LINE-9f3a1c";

fn env(w: &World) -> RunEnv {
    RunEnv::new(vec![w.bin.clone()], w.home.clone(), vec![w.share.clone()], w.home.join(".local/share"))
}

fn leaked_catalog() -> &'static assistant::catalog::Catalog {
    Box::leak(Box::new(catalog()))
}

#[test]
fn a_recipe_goes_to_the_runner_and_an_ursine_action_goes_to_ursine() {
    let w = World::new(&[]);
    fake(&w.bin, &w.log, "wayle", "true");
    fake(&w.bin, &w.log, "swww", "true");
    let picture = w.picture("Pictures/bg.png");
    let asked = Rc::new(RefCell::new(Vec::new()));
    let mut c = Composite::new(leaked_catalog(), Box::new(Recording(asked.clone())), env(&w));

    let recipe = Call::new("wallpaper_set").with("image", json!(picture.to_str().unwrap()));
    assert!(c.execute(&recipe).is_ok());
    assert!(asked.borrow().is_empty(), "ursine was given a recipe: {:?}", asked.borrow());
    assert_eq!(w.runs().len(), 1);

    let ursine = Call::new("list_users");
    assert_eq!(c.execute(&ursine), Ok("ursine said ok".into()));
    assert_eq!(*asked.borrow(), [ursine]);
    assert_eq!(w.runs().len(), 1, "an ursine action started a program");
}

#[test]
fn a_recipe_timeout_is_an_unknown_outcome_and_a_refusal_before_a_run_is_not() {
    let w = World::new(&[]);
    // `exec` makes the sleeping program the one the runner kills; it sleeps far past the limit of one second
    fake(&w.bin, &w.log, "niri", "exec sleep 300");
    let mut c = Composite::new(leaked_catalog(), Box::new(Recording(Default::default())), env(&w));

    let late = c.execute(&Call::new("screen_wait"));
    assert!(late.is_err());
    assert!(c.outcome_unknown(), "a timeout may have changed something");
    assert!(!c.nothing_ran() && !c.login_failed());

    let refused = c.execute(&Call::new("wallpaper_set").with("image", json!("/etc/passwd")));
    assert!(refused.is_err());
    assert!(c.nothing_ran(), "a refused value starts nothing");
    assert!(!c.outcome_unknown() && !c.login_failed());

    // the next call forgets the last one's state
    let ok = c.execute(&Call::new("list_users"));
    assert!(ok.is_ok() && !c.nothing_ran() && !c.outcome_unknown());
}

#[test]
fn a_missing_program_runs_nothing_and_says_so_in_the_catalogue_s_words() {
    let w = World::new(&[]);
    let mut c = Composite::new(leaked_catalog(), Box::new(Recording(Default::default())), env(&w));
    let said = c.execute(&Call::new("volume_get")).unwrap_err();
    assert!(said.contains("wayle is not on this machine"), "{said}");
    assert!(c.nothing_ran() && !c.outcome_unknown());
}

#[test]
fn the_ursine_side_is_never_asked_for_a_recipe_and_no_login_happens() {
    let w = World::new(&[]);
    fake(&w.bin, &w.log, "wayle", "true");
    fake(&w.bin, &w.log, "swww", "true");
    w.picture("Pictures/bg.png");
    let daemon = standin::Daemon::start(Box::new(|a| standin::machine(a)));
    let session = Rc::new(RefCell::new(Session::new(&daemon.path, "skea999", Box::new(|_| Some(standin::PASSWORD.into())))));
    let cat = leaked_catalog();
    let ursine = SocketUrsine { cat, session: session.clone() };
    let lists = CompositeLists::new(Box::new(assistant::socket::LiveLists(session.clone())), env(&w));
    let composite = Composite::new(cat, Box::new(ursine), env(&w));
    let seen: Seen = Default::default();
    let mut d = dialogue(Box::new(composite), Box::new(lists), json!({"action": "wallpaper_set", "image": "Pictures/bg.png"}), &seen);

    let ask = request(&mut d, "set the background picture to Pictures/bg.png", "Set the background", "Pictures/bg.png", 1);
    assert_eq!(ask.tag, Tag::Confirm, "{}", ask.text);
    let done = d.message("do it", 9);
    assert_eq!(done.tag, Tag::Executed, "{}", done.text);
    assert_eq!(w.runs().len(), 1, "{}", done.text);
    assert_eq!(daemon.logins(), 0, "a recipe asked for the ursine login");
    assert!(daemon.calls().is_empty(), "ursine was called: {:?}", daemon.calls());
    assert!(!done.text.contains("Password"), "{}", done.text);
}

#[test]
fn a_program_output_never_reaches_a_model_input() {
    let w = World::new(&[]);
    fake(&w.bin, &w.log, "wayle", &format!("echo {CANARY}; echo {CANARY} >&2"));
    fake(&w.bin, &w.log, "swww", "true");
    w.picture("Pictures/bg.png");
    let seen: Seen = Default::default();
    let lists = CompositeLists::new(Box::new(StaticLists::default()), env(&w));
    let composite = Composite::new(leaked_catalog(), Box::new(Recording(Default::default())), env(&w));
    let mut d = dialogue(Box::new(composite), Box::new(lists), json!({"action": "volume_get"}), &seen);

    // a read recipe: its output is shown to the person, framed, and goes nowhere else
    let shown = request(&mut d, "show the sound volume", "Show the sound", "", 1);
    assert!(shown.text.contains(CANARY), "the person sees what the program said: {}", shown.text);
    // later requests, with the output on the screen, still give the models nothing of it
    request(&mut d, "show the sound volume", "Show the sound", "", 5);
    assert!(!seen.borrow().is_empty(), "no model was asked, the test proves nothing");
    let all = seen.borrow().join("\n");
    assert!(!all.contains(CANARY), "program output reached a model:\n{all}");
}

/// An ursine side whose every call fails its login.
struct LoginFails;

impl Ursine for LoginFails {
    fn execute(&mut self, _: &Call) -> Result<String, String> {
        Err("the login as skea999 failed: wrong password".into())
    }

    fn login_failed(&self) -> bool {
        true
    }
}

#[test]
fn a_failed_ursine_login_is_not_the_answer_for_the_recipe_that_ran_after_it() {
    let w = World::new(&[]);
    fake(&w.bin, &w.log, "wayle", "true");
    let mut c = Composite::new(leaked_catalog(), Box::new(LoginFails), env(&w));

    assert!(c.execute(&Call::new("list_users")).is_err());
    assert!(c.login_failed(), "the ursine call failed its login");
    assert!(c.execute(&Call::new("volume_get")).is_ok());
    assert!(!c.login_failed(), "a recipe run is never a failed login, whatever ursine said before it");
    assert_eq!(w.runs().len(), 1);
}
