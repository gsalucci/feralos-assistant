//! The checks of a recipe's slot values (`docs/designs/recipe-core.md`, 4.3). One function, two callers: the
//! confirmation (so the person sees the resolved value) and the runner, again just before it starts the program
//! (so a file removed or relinked after "do it" is caught). Each slot value fills exactly one argument: nothing is
//! split at spaces, and no shell exists to expand anything.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::catalog::{Args, Catalog};
use crate::escape::{escape, NonAscii};
use crate::recipe::{Recipe, Shown, Slot, SlotKind};

/// Longest slot value (the confirmation's own name limit), in characters.
pub const MAX_VALUE_CHARS: usize = 1000;
pub const MAX_APPLICATION_CHARS: usize = 100;
pub const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;
pub const PICTURE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif", "avif"];
/// Folders of the person (relative to the home folder) no picture may come from. Starting values, awaiting the owner.
pub const SECRET_FOLDERS: &[&str] = &[
    ".ssh", ".gnupg", ".password-store", ".aws", ".kube", ".local/share/keyrings", ".local/share/kwalletd", ".mozilla",
    ".config/chromium", ".config/google-chrome", ".config/BraveSoftware",
];
const MAX_DESKTOP_ENTRIES: usize = 5000;
const MAX_DESKTOP_ENTRY_BYTES: u64 = 65536;

/// What a recipe reads of the world: the program search path, the home folder, the data folders.
#[derive(Debug, Clone)]
pub struct RunEnv {
    /// Absolute entries only, in order.
    pub path: Vec<PathBuf>,
    /// The canonical home folder; `None` when `HOME` is no absolute existing folder (every recipe that needs it refuses).
    pub home: Option<PathBuf>,
    pub data_dirs: Vec<PathBuf>,
    pub data_home: PathBuf,
}

impl RunEnv {
    /// For tests and for `inherit`: no process-wide variable is read or set here.
    pub fn new(path: Vec<PathBuf>, home: PathBuf, data_dirs: Vec<PathBuf>, data_home: PathBuf) -> RunEnv {
        let home = Some(home).filter(|h| h.is_absolute()).and_then(|h| std::fs::canonicalize(h).ok()).filter(|h| h.is_dir());
        RunEnv { path: path.into_iter().filter(|p| p.is_absolute()).collect(), home, data_dirs, data_home }
    }

    /// `PATH`, `HOME`, `XDG_DATA_DIRS` and `XDG_DATA_HOME` of this process. An unset or empty `XDG_DATA_DIRS` means
    /// `/usr/share` (the owner's default, not the `/usr/local/share:/usr/share` of the freedesktop specification);
    /// an unset `XDG_DATA_HOME` means `$HOME/.local/share`; an empty or relative `PATH` entry is dropped.
    pub fn inherit() -> RunEnv {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        let split = |v: std::ffi::OsString| std::env::split_paths(&v).collect::<Vec<_>>();
        let home = var("HOME").map(PathBuf::from).unwrap_or_default();
        let data_dirs = var("XDG_DATA_DIRS").map_or_else(|| vec![PathBuf::from("/usr/share")], split);
        let data_home = var("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
        RunEnv::new(var("PATH").map(split).unwrap_or_default(), home, data_dirs, data_home)
    }
}

/// Why a value was refused: the key of the reason in the language file, and its fills.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub key: &'static str,
    pub fill: Vec<(&'static str, String)>,
}

impl Refusal {
    fn new(key: &'static str) -> Refusal {
        Refusal { key, fill: Vec::new() }
    }

    /// What the person reads: the reason, then `Nothing was run.`. A missing application also offers the install.
    pub fn say(&self, cat: &Catalog) -> String {
        let fill: Vec<(&str, &str)> = self.fill.iter().map(|(k, v)| (*k, v.as_str())).collect();
        if self.key == "recipe_reason_not_installed" {
            return cat.say("recipe_missing_application", &fill);
        }
        let reason = cat.say(self.key, &fill);
        format!("{}\n{}", cat.say("recipe_refused", &[("reason", &reason)]), cat.say("nothing_run", &[]))
    }
}

/// A value that passed: the argument to start the program with, what a sentence shows, the canonical path of a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub argument: String,
    pub shown: String,
    pub resolved: Option<PathBuf>,
}

fn unsafe_value() -> Refusal {
    Refusal::new("recipe_reason_unsafe")
}

/// The checked values of a call, by slot name, in the order of the recipe's slots. A required slot that is not
/// given is refused; an absent optional slot is left out.
pub fn check_all(r: &Recipe, args: &Args, env: &RunEnv) -> Result<BTreeMap<String, Checked>, Refusal> {
    let mut out = BTreeMap::new();
    for s in &r.slots {
        match args.get(&s.name) {
            Some(v) => {
                out.insert(s.name.clone(), check(s, v, env)?);
            }
            None if s.required => return Err(Refusal { key: "recipe_reason_missing", fill: vec![("slot", s.name.clone())] }),
            None => {}
        }
    }
    Ok(out)
}

pub fn check(slot: &Slot, value: &Value, env: &RunEnv) -> Result<Checked, Refusal> {
    let text = match (slot.kind, value) {
        (_, Value::String(s)) => s.clone(),
        (SlotKind::Level, Value::Number(n)) => n.to_string(),
        _ => return Err(unsafe_value()),
    };
    if text.is_empty()
        || text.chars().count() > MAX_VALUE_CHARS
        || text.chars().any(char::is_control)
        || text.starts_with('-')
    {
        return Err(unsafe_value());
    }
    match slot.kind {
        SlotKind::Picture => picture(slot, &text, env),
        SlotKind::Application => application(&text, env),
        SlotKind::Level => level(&text),
        SlotKind::Word => match slot.words.iter().find(|w| **w == text) {
            Some(w) => Ok(plain(w)),
            None => Err(unsafe_value()),
        },
    }
}

fn plain(s: &str) -> Checked {
    Checked { argument: s.to_string(), shown: s.to_string(), resolved: None }
}

fn level(text: &str) -> Result<Checked, Refusal> {
    let digits = !text.is_empty() && text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit());
    let plain_number = text == "0" || !text.starts_with('0');
    match text.parse::<u32>() {
        Ok(n) if digits && plain_number && n <= 100 => Ok(plain(text)),
        _ => Err(unsafe_value()),
    }
}

fn picture(slot: &Slot, text: &str, env: &RunEnv) -> Result<Checked, Refusal> {
    let home = env.home.as_ref().ok_or_else(|| Refusal::new("recipe_reason_no_home"))?;
    let given = Path::new(text);
    let joined = match text.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if given.is_absolute() => given.to_path_buf(),
        None => home.join(given),
    };
    let real = std::fs::canonicalize(&joined).map_err(|_| Refusal::new("recipe_reason_no_file"))?;
    let shipped = env.data_dirs.iter().filter_map(|d| std::fs::canonicalize(d.join("wallpapers")).ok());
    if !std::iter::once(home.clone()).chain(shipped).any(|root| real.starts_with(root)) {
        return Err(Refusal::new("recipe_reason_folder"));
    }
    if let Ok(rel) = real.strip_prefix(home) {
        if SECRET_FOLDERS.iter().any(|f| rel.starts_with(f)) {
            return Err(Refusal::new("recipe_reason_secret"));
        }
    }
    let meta = std::fs::metadata(&real).map_err(|_| Refusal::new("recipe_reason_no_file"))?;
    let extension = real.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    if !meta.is_file() || !extension.is_some_and(|e| PICTURE_EXTENSIONS.contains(&e.as_str())) {
        return Err(Refusal::new("recipe_reason_not_a_picture"));
    }
    if meta.len() > MAX_PICTURE_BYTES {
        return Err(Refusal::new("recipe_reason_too_big"));
    }
    let name = real.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
    Ok(Checked {
        argument: real.to_str().ok_or_else(unsafe_value)?.to_string(),
        shown: if slot.shown == Shown::FileName { name } else { text.to_string() },
        resolved: Some(real),
    })
}

/// The unlocalised `Name`, the `Keywords`, and whether the entry is one a person launches.
struct Entry {
    names: Vec<String>,
}

fn read_entry(path: &Path, stem: &str) -> Option<Entry> {
    let mut text = String::new();
    std::fs::File::open(path).ok()?.take(MAX_DESKTOP_ENTRY_BYTES).read_to_string(&mut text).ok()?;
    let mut in_entry = false;
    let (mut kind, mut hidden) = (None, false);
    let mut names = vec![stem.to_lowercase()];
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry {
            match line.split_once('=') {
                Some(("Type", v)) => kind = Some(v.trim().to_string()),
                Some(("NoDisplay" | "Hidden", v)) if v.trim() == "true" => hidden = true,
                Some(("Name", v)) => names.push(v.trim().to_lowercase()),
                Some(("Keywords", v)) => names.extend(v.split(';').map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty())),
                _ => {}
            }
        }
    }
    (kind.as_deref() == Some("Application") && !hidden).then_some(Entry { names })
}

fn application(text: &str, env: &RunEnv) -> Result<Checked, Refusal> {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '+');
    if text.chars().count() > MAX_APPLICATION_CHARS || !text.chars().all(allowed) || text.starts_with(['.', '-']) {
        return Err(unsafe_value());
    }
    let want = text.to_lowercase();
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut seen = 0usize;
    let mut stems: BTreeSet<String> = BTreeSet::new();
    for dir in std::iter::once(&env.data_home).chain(&env.data_dirs) {
        let Ok(rd) = std::fs::read_dir(dir.join("applications")) else { continue };
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        files.sort();
        for path in files {
            let Some(stem) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".desktop")) else { continue };
            seen += 1;
            if seen > MAX_DESKTOP_ENTRIES {
                break;
            }
            // the file name becomes the launcher's only argument: never an option, never a control character
            if stem.starts_with('-') || stem.chars().any(char::is_control) {
                continue;
            }
            // the first folder to hold a file name wins, as it does for the desktop
            if !stems.insert(stem.to_string()) {
                continue;
            }
            if read_entry(&path, stem).is_some_and(|e| e.names.contains(&want)) {
                found.insert(stem.to_string());
            }
        }
    }
    let shown = escape(text, NonAscii::Always);
    match found.len() {
        0 => Err(Refusal { key: "recipe_reason_not_installed", fill: vec![("app", shown)] }),
        1 => {
            let stem = found.into_iter().next().unwrap_or_default();
            Ok(Checked { argument: stem.clone(), shown: stem, resolved: None })
        }
        _ => Err(Refusal {
            key: "recipe_reason_two_applications",
            fill: vec![("names", found.iter().map(|n| escape(n, NonAscii::Always)).collect::<Vec<_>>().join(", "))],
        }),
    }
}

/// The argument each checked slot gives the program: the one place the confirmation text and the runner both read, so
/// the command line the person confirms is the command line that runs (`Recipe::command_line` of these values).
pub fn arguments(checked: &BTreeMap<String, Checked>) -> BTreeMap<String, String> {
    checked.iter().map(|(k, c)| (k.clone(), c.argument.clone())).collect()
}
