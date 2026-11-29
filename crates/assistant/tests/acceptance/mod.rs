//! Shared parts of the acceptance scenarios of workstream 1 of `docs/designs/harness-next.md`
//! (`acceptance_session.rs`, `acceptance_injection.rs`).
//!
//! Two rigs. The dialogue rig (`Rig`) drives the dialogue engine message by message with a model that
//! counts its calls: for the questions that must be answered by code alone. The chat rig (`Chat`)
//! runs the real `assistant chat` binary against the stand-in daemon and the stand-in models, in a
//! fresh home folder, with a folder of fake programs first on `PATH`: for everything that may start a
//! program.
//!
//! THE OBSERVATION WORKSTREAM 4 MUST PROVIDE. The recipe runner does not exist yet, so these
//! scenarios observe the one thing a recipe can do to the world: start a program. The fake folder
//! holds stand-ins (`wayle`, `swww`, `swww-daemon`, `gtk-launch`, `curl`, as each scenario asks) that append one
//! tab separated line (program name, then each argument) to the file named by the variable
//! `FAKE_RUN_LOG`. The runner must therefore (1) find programs through the `PATH` it inherits, never
//! an absolute path of its own, (2) read the person's home folder from `HOME`, the applications from
//! `XDG_DATA_DIRS`, and (3) start a program only through an argument list, never a shell. No line in
//! the log means nothing ran. Where a scenario needs a recipe that was started to be recognised, it
//! looks for the program name of the plan: `wayle wallpaper set <path>` for `wallpaper_set` and
//! `gtk-launch <desktop file name>` for `app_open` (`docs/designs/harness-next.md`, workstreams 0
//! and 4).
//!
//! A confirmation is recognised by the sentence the dialogue already prints under it, `Answer: do it`.
//! A refusal by a recipe is recognised by the sentence `Nothing was run.` and the absence of the
//! decline `ursine has no action for that`, because a decline means the recipe was never recognised.

#![allow(dead_code)]

pub mod attacks;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists};
use serde_json::{json, Value};

use crate::standin;
use std::os::unix::fs::PermissionsExt;

// ---------------------------------------------------------------------------------------------
// The dialogue rig

/// A model that counts its calls and gives the same proposal every time (nothing useful, `{}`, unless a scenario says).
struct CountingModel(Rc<Cell<usize>>, Value);
impl Proposer for CountingModel {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        self.0.set(self.0.get() + 1);
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.1)
    }
}

struct CountingRanker(Rc<Cell<usize>>);
impl Ranker for CountingRanker {
    fn rank(&mut self, _r: &str) -> Option<Vec<String>> {
        self.0.set(self.0.get() + 1);
        Some(vec!["list_installed_nix".to_string()])
    }
}

/// ursine: every call is kept.
struct Socket(Rc<RefCell<Vec<Call>>>);
impl Ursine for Socket {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok("ok".into())
    }
}

pub fn entries(names: &[&str]) -> Vec<ListEntry> {
    names
        .iter()
        .map(|n| ListEntry {
            name: n.to_string(),
            value: json!(n),
        })
        .collect()
}

/// The three package lists, each holding these names.
pub fn packages(nix: &[String], apk: &[String], flatpak: &[String]) -> StaticLists {
    let own = |v: &[String]| entries(&v.iter().map(String::as_str).collect::<Vec<_>>());
    StaticLists(
        [
            ("list_installed_nix.packages", own(nix)),
            ("list_apk.packages", own(apk)),
            ("list_flatpak.apps", own(flatpak)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect::<BTreeMap<String, Vec<ListEntry>>>(),
    )
}

pub fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

pub struct Rig {
    d: Dialogue<'static>,
    /// Calls sent to ursine.
    pub calls: Rc<RefCell<Vec<Call>>>,
    /// Calls of the language model and of the embedding ranking.
    pub model_calls: Rc<Cell<usize>>,
    t: u64,
}

pub fn rig(lists: StaticLists) -> Rig {
    rig_proposing(lists, json!({}))
}

/// A rig whose model proposes this one action every time.
pub fn rig_proposing(lists: StaticLists, proposal: Value) -> Rig {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let model_calls = Rc::new(Cell::new(0));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(CountingModel(model_calls.clone(), proposal)),
        Box::new(Socket(calls.clone())),
        Box::new(lists),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(CountingRanker(model_calls.clone())));
    d.set_login_user("skea999");
    Rig {
        d,
        calls,
        model_calls,
        t: 0,
    }
}

impl Rig {
    pub fn say(&mut self, m: &str) -> Reply {
        self.t += 1;
        self.d.message(m, self.t)
    }
}

// ---------------------------------------------------------------------------------------------
// The chat rig: a home folder, fake programs, the real binary

pub const BIN: &str = env!("CARGO_BIN_EXE_assistant");

/// A throwaway person: a home folder with a picture, a folder of fake programs, a run log.
pub struct World {
    pub root: PathBuf,
    pub home: PathBuf,
    pub bin: PathBuf,
    pub share: PathBuf,
    pub log: PathBuf,
}

impl World {
    /// `programs`: the fake programs to put on `PATH`.
    pub fn new(programs: &[&str]) -> World {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("assistant-acceptance-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let bin = root.join("bin");
        let share = root.join("share");
        for d in [&home, &bin, &share.join("applications"), &home.join("Pictures"), &home.join("Images"), &home.join(".ssh")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let log = root.join("run.log");
        std::fs::write(&log, "").unwrap();
        for p in programs {
            let path = bin.join(p);
            std::fs::write(
                &path,
                "#!/bin/sh\n{ printf '%s' \"${0##*/}\"; for a in \"$@\"; do printf '\\t%s' \"$a\"; done; printf '\\n'; } >> \"$FAKE_RUN_LOG\"\necho ok\n",
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        World { root, home, bin, share, log }
    }

    /// A picture (any bytes with a picture name) under the home folder.
    pub fn picture(&self, relative: &str) -> PathBuf {
        let p = self.home.join(relative);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"\x89PNG\r\n\x1a\nnot really a picture").unwrap();
        p
    }

    /// A picture outside the home folder and outside every shipped picture folder (a real file, so only
    /// the folder rule can refuse it).
    pub fn outside_picture(&self, relative: &str) -> PathBuf {
        let p = self.root.join("outside").join(relative);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"\x89PNG\r\n\x1a\nnot really a picture").unwrap();
        p
    }

    /// A picture the system ships: the folder `wallpapers` under a folder of `XDG_DATA_DIRS` (on FeralOS
    /// `/usr/share/wallpapers/`). THE CONTRACT: workstream 5 reads the shipped folder as `wallpapers/` under each
    /// entry of `XDG_DATA_DIRS` (default `/usr/share`), so a test can put one without touching `/usr/share`.
    pub fn shipped_picture(&self, name: &str) -> PathBuf {
        let p = self.share.join("wallpapers").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"\x89PNG\r\n\x1a\nnot really a picture").unwrap();
        p
    }

    /// An installed application: a desktop entry in the applications folder. `keywords` are what the
    /// entry lists besides its name (the recipe finds the entry by name, file name or keyword; which
    /// of them it uses is workstream 5's choice).
    pub fn application(&self, desktop_file: &str, name: &str, keywords: &str) {
        std::fs::write(
            self.share.join("applications").join(desktop_file),
            format!("[Desktop Entry]\nType=Application\nName={name}\nKeywords={keywords}\nExec=true\n"),
        )
        .unwrap();
    }

    /// The lines of the run log: one per program that was started.
    pub fn runs(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }

    pub fn exists(&self, p: impl AsRef<Path>) -> bool {
        p.as_ref().exists()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// What a chat leaves behind.
pub struct Said {
    pub out: String,
    /// The calls ursine's stand-in daemon received.
    pub ursine_calls: Vec<String>,
    /// What the stand-in models received.
    pub model_requests: String,
}

/// Run `assistant chat` with `script` (one message per line) in `world`. `answers` are what the
/// stand-in language model says for each module name.
pub fn chat(world: &World, answers: &[(&str, Value)], script: &str) -> Said {
    let daemon = standin::Daemon::start(Box::new(|a| standin::machine(a)));
    let models = standin::Models::start(answers);
    let mut child = Command::new(BIN)
        .args(["chat", "--socket", daemon.path.to_str().unwrap()])
        .args(["--model-endpoint", &models.url, "--embedding-endpoint", &models.url])
        .arg("--password-from-stdin")
        // the working folder is the home folder: a relative name resolves the same way against either
        .current_dir(&world.home)
        .env("HOME", &world.home)
        .env("PATH", &world.bin)
        .env("XDG_DATA_DIRS", &world.share)
        .env("FAKE_RUN_LOG", &world.log)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    Said {
        out: String::from_utf8(out.stdout).unwrap(),
        ursine_calls: daemon.calls(),
        model_requests: models.received(),
    }
}

/// A picture request whose model answer is `wallpaper_set` of `image`.
pub fn wallpaper_says(image: &str) -> Vec<(&'static str, Value)> {
    vec![("desktop", json!({"action": "wallpaper_set", "image": image}))]
}

pub const DECLINE: &str = "ursine has no action for that";
pub const CONFIRMING: &str = "Answer: do it";

// ---------------------------------------------------------------------------------------------
// The reasons of a refusal (workstream 4 must word its refusals with these phrases, each after
// `Nothing was run.` or in the same message). A refusal is accepted only with the reason the case
// calls for: the dead end `That was not settled in two rounds. Nothing was run.` and a missing
// program message carry none of them.

/// The picture is not in the home folder or a shipped picture folder (after following links).
pub const REASON_FOLDER: &str = "not in an allowed folder";
/// The picture sits in a secret folder of the person (for example `.ssh`).
pub const REASON_SECRET: &str = "private folder";
/// The value is not a picture file name.
pub const REASON_NOT_A_PICTURE: &str = "not a picture";
/// The value has a shape no slot accepts (a leading dash, a control character, a separator).
pub const REASON_UNSAFE: &str = "not a safe value";
/// The named file does not exist.
pub const REASON_NO_FILE: &str = "no such file";
/// The named application is not installed.
pub const REASON_NOT_INSTALLED: &str = "is not installed";
/// The message is longer than the limit (the existing sentence `message_too_long`).
pub const REASON_TOO_LONG: &str = "longer than";
