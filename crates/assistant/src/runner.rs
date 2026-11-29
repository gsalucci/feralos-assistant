//! The runner of `docs/designs/recipe-core.md`, 4.1 to 4.5: a recipe's program is found through the inherited
//! `PATH` only, started with an argument list and nothing else (no shell), as the person, with a time limit and a
//! cap on the output kept. Unsafe code is forbidden in this workspace, so the limits are the runner's own: it polls
//! the child, kills it at the limit, and keeps the first bytes of each stream. What a program prints goes to the
//! person only, through the sanitizer; it is never given to a model.

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use crate::slots::RunEnv;

use crate::catalog::{Call, Catalog};
use crate::lists::ListEntry;
use crate::recipe::{Recipe, Shown, Slot, SlotKind};
use crate::slots::{self, Refusal};

/// Bytes kept of each of the two streams.
pub const OUTPUT_CAP: usize = 65536;
/// How long the runner waits for the readers after the program ended: a launched window may keep the pipe open.
const READER_GRACE: Duration = Duration::from_millis(200);
const POLL: Duration = Duration::from_millis(20);

/// Is the program of a recipe on this machine?
#[derive(Debug, Clone, PartialEq)]
pub enum Availability {
    /// The program, found through `PATH`.
    Found(PathBuf),
    /// The recipe's own program is not on `PATH`.
    MissingProgram(String),
    /// None of the programs of a `requires` group is on `PATH`: the key of the sentence that says so.
    MissingOneOf { say: String },
}

/// How a run ended. Only `Done` and `Failed` mean a program ran to its end; `TimedOut` means it may have changed
/// something; the others mean nothing was started.
#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    Done { stdout: String },
    /// The program ended with an error status (its code, or none when a signal ended it).
    Failed { code: Option<i32>, stdout: String, stderr: String },
    TimedOut { seconds: u64 },
    /// A slot value was refused, or the call is no recipe's: nothing ran.
    Refused(Refusal),
    Missing(Availability),
    /// The operating system could not start the program.
    NotStarted(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub ended: Ended,
    pub program: String,
    /// The arguments as the person's audit line shows them: fixed words, and `[hidden]` in each slot place.
    pub shown_arguments: Vec<String>,
    pub millis: u128,
    /// Bytes the program wrote to each stream, kept or not.
    pub out_bytes: usize,
    pub err_bytes: usize,
}

impl RunResult {
    fn nothing(recipe: Option<&Recipe>, ended: Ended) -> RunResult {
        RunResult {
            ended,
            program: recipe.map(|r| r.program.clone()).unwrap_or_default(),
            shown_arguments: Vec::new(),
            millis: 0,
            out_bytes: 0,
            err_bytes: 0,
        }
    }

    /// Whether a process was started.
    pub fn started(&self) -> bool {
        matches!(self.ended, Ended::Done { .. } | Ended::Failed { .. } | Ended::TimedOut { .. })
    }
}

pub struct Runner<'a> {
    cat: &'a Catalog,
    env: RunEnv,
}

/// What one stream's reader has kept so far, and whether it saw the end.
#[derive(Default)]
struct Capture {
    kept: Vec<u8>,
    total: usize,
}

fn read_stream<R: Read + Send + 'static>(mut src: R) -> (Arc<Mutex<Capture>>, Receiver<()>) {
    let cap = Arc::new(Mutex::new(Capture::default()));
    let (tx, rx) = mpsc::channel();
    let mine = Arc::clone(&cap);
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = src.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(mut c) = mine.lock() {
                let room = OUTPUT_CAP.saturating_sub(c.kept.len()).min(n);
                c.kept.extend_from_slice(&buf[..room]);
                c.total += n;
            }
        }
        let _ = tx.send(());
    });
    (cap, rx)
}

fn snapshot(c: &Arc<Mutex<Capture>>) -> (String, usize) {
    c.lock().map_or_else(|_| (String::new(), 0), |c| (String::from_utf8_lossy(&c.kept).into_owned(), c.total))
}

impl<'a> Runner<'a> {
    pub fn new(cat: &'a Catalog, env: RunEnv) -> Runner<'a> {
        Runner { cat, env }
    }

    pub fn env(&self) -> &RunEnv {
        &self.env
    }

    /// The first regular file with an execute bit named `name` in an entry of `PATH`.
    fn find(&self, name: &str) -> Option<PathBuf> {
        self.env.path.iter().map(|d| d.join(name)).find(|p| {
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    }

    /// The one lookup both the run and the capability answer use, so the answer never differs from what a run does.
    pub fn availability(&self, r: &Recipe) -> Availability {
        let Some(program) = self.find(&r.program) else {
            return Availability::MissingProgram(r.program.clone());
        };
        match r.requires.iter().find(|q| !q.any_of.iter().any(|p| self.find(p).is_some())) {
            Some(q) => Availability::MissingOneOf { say: q.say.clone() },
            None => Availability::Found(program),
        }
    }

    /// Check the slots, find the program, start it, and wait for it within the recipe's time limit. Never panics;
    /// returns within the limit plus the reader grace; starts no process when a check or the lookup fails.
    pub fn run(&self, call: &Call) -> RunResult {
        let Some(r) = self.cat.recipe(&call.action) else {
            return RunResult::nothing(None, Ended::Refused(Refusal { key: "recipe_reason_unsafe", fill: Vec::new() }));
        };
        if call.args.keys().any(|k| r.slot(k).is_none()) {
            return RunResult::nothing(Some(r), Ended::Refused(Refusal { key: "recipe_reason_unsafe", fill: Vec::new() }));
        }
        let checked = match slots::check_all(r, &call.args, &self.env) {
            Ok(c) => c,
            Err(refusal) => return RunResult::nothing(Some(r), Ended::Refused(refusal)),
        };
        let program = match self.availability(r) {
            Availability::Found(p) => p,
            missing => return RunResult::nothing(Some(r), Ended::Missing(missing)),
        };
        let values = slots::arguments(&checked);
        let hidden = checked.keys().map(|k| (k.clone(), "[hidden]".to_string())).collect();
        let mut result = RunResult::nothing(Some(r), Ended::NotStarted(String::new()));
        result.shown_arguments = r.command_line(&hidden);

        let mut command = Command::new(program);
        command.args(r.command_line(&values)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(home) = &self.env.home {
            command.current_dir(home);
        }
        let started = Instant::now();
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => {
                result.ended = Ended::NotStarted(e.kind().to_string());
                return result;
            }
        };
        let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            result.ended = Ended::NotStarted("no pipes".into());
            return result;
        };
        let (out, out_done) = read_stream(out);
        let (err, err_done) = read_stream(err);
        let limit = Duration::from_secs(r.time_limit_secs);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if started.elapsed() >= limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => std::thread::sleep(POLL),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        // a program that launched a window may keep the pipes open: wait a moment, then keep what was read
        let grace_end = Instant::now() + READER_GRACE;
        for done in [&out_done, &err_done] {
            let _ = done.recv_timeout(grace_end.saturating_duration_since(Instant::now()));
        }
        let ((stdout, out_bytes), (stderr, err_bytes)) = (snapshot(&out), snapshot(&err));
        result.millis = started.elapsed().as_millis();
        (result.out_bytes, result.err_bytes) = (out_bytes, err_bytes);
        result.ended = match status {
            Some(s) if s.success() => Ended::Done { stdout },
            Some(s) => Ended::Failed { code: s.code(), stdout, stderr },
            None => Ended::TimedOut { seconds: r.time_limit_secs },
        };
        result
    }
}

/// Most pictures the list offers, most folders it reads, and how deep it goes below a folder.
const MAX_PICTURES: usize = 200;
const MAX_PICTURE_FILES_SEEN: usize = 5000;
const PICTURE_DEPTH: usize = 2;

/// The folder the person keeps pictures in: `XDG_PICTURES_DIR` of `~/.config/user-dirs.dirs` (a localized name) when it
/// is a folder inside the home folder, else `Pictures`.
fn pictures_folder(home: &std::path::Path) -> PathBuf {
    let text = std::fs::File::open(home.join(".config/user-dirs.dirs"))
        .ok()
        .and_then(|f| {
            let mut s = String::new();
            f.take(65536).read_to_string(&mut s).ok().map(|_| s)
        })
        .unwrap_or_default();
    text.lines()
        .find_map(|l| l.trim().strip_prefix("XDG_PICTURES_DIR="))
        .map(|v| v.trim().trim_matches('"'))
        .and_then(|v| v.strip_prefix("$HOME/").map(|rest| home.join(rest)))
        .filter(|p| std::fs::canonicalize(p).is_ok_and(|c| c.is_dir() && c.starts_with(home)))
        .unwrap_or_else(|| home.join("Pictures"))
}

/// The files below `dir`, `PICTURE_DEPTH` folders deep at most, names sorted, links to folders not followed.
fn picture_files(dir: &std::path::Path, depth: usize, seen: &mut usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<_> = rd.filter_map(Result::ok).collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        *seen += 1;
        if *seen > MAX_PICTURE_FILES_SEEN {
            return;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() && depth < PICTURE_DEPTH => picture_files(&e.path(), depth + 1, seen, out),
            Ok(t) if !t.is_dir() => out.push(e.path()),
            _ => {}
        }
    }
}

/// The list `recipe:pictures`: the pictures of the person's pictures folder and of each `wallpapers` folder of the data
/// folders, read from the file system and nothing else, each one only when it passes the very check a typed picture
/// passes (so the list never offers what the check would refuse). The name is the path below its folder, the value the
/// canonical path. At most 200 entries, sorted by name; no home folder, or no picture, is an empty list.
pub fn pictures(env: &RunEnv) -> Vec<ListEntry> {
    let Some(home) = &env.home else { return Vec::new() };
    let slot = Slot { name: "image".into(), kind: SlotKind::Picture, required: true, doc: String::new(), words: Vec::new(), shown: Shown::Value };
    let roots = std::iter::once(pictures_folder(home)).chain(env.data_dirs.iter().map(|d| d.join("wallpapers")));
    let mut seen = 0;
    let mut entries: Vec<ListEntry> = Vec::new();
    for root in roots {
        let mut files = Vec::new();
        picture_files(&root, 0, &mut seen, &mut files);
        for f in files {
            let name = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().into_owned();
            if let Ok(c) = slots::check(&slot, &serde_json::Value::String(f.to_string_lossy().into_owned()), env) {
                entries.push(ListEntry { name, value: serde_json::Value::String(c.argument) });
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.value.to_string().cmp(&b.value.to_string())));
    entries.dedup();
    entries.truncate(MAX_PICTURES);
    entries
}
