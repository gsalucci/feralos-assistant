//! The model files: `assistant models check` and `assistant models fetch`, and the check the
//! service makes at its start. `docs/designs/launcher-and-windows.md`, step 8.
//!
//! `packaging/models.toml` (installed as `/usr/share/feralos-assistant/models.toml`) names each
//! file the assistant needs: the name it has in the models folder, its size, its SHA-256 and,
//! when it is decided, the address to fetch it from. A file with another size or hash is never
//! used. A download goes to `<name>.part` in the same folder, is checked, and only then renamed,
//! so no half file ever has the real name; an interrupted one resumes from the bytes it has.

use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Where the package installs the manifest.
pub const SYSTEM_MANIFEST: &str = "/usr/share/feralos-assistant/models.toml";
const FIX: &str = "run `assistant models fetch`";
/// When a download is stopped (it resumes at the next fetch): after `idle` with no byte at all,
/// and when over a window of `window` it brings fewer than `min_bytes_per_second` on average (a
/// server that sends a byte now and then is never idle, and never finishes either).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub idle: Duration,
    pub window: Duration,
    pub min_bytes_per_second: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            idle: Duration::from_secs(60),
            window: Duration::from_secs(60),
            // 16 KiB a second: a 1.1 GB file in 19 hours, the slowest line worth waiting on
            min_bytes_per_second: 16 << 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Entry {
    /// The name in the models folder (`chat.gguf`).
    pub name: String,
    /// The file it is: the last part of its address, and what the people who made it call it.
    pub file: String,
    pub size_bytes: u64,
    pub sha256: String,
    /// Where to fetch it; not set until the owner decides where the files are kept.
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Deserialize)]
struct Manifest {
    model: Vec<Entry>,
}

pub fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let manifest: Manifest = toml::from_str(text).map_err(|e| format!("models.toml: {e}"))?;
    for e in &manifest.model {
        // a name is one plain file name: it is joined to the models folder, and a path in it
        // (`../x`, `/etc/x`) would write outside it
        let mut parts = Path::new(&e.name).components();
        if !matches!((parts.next(), parts.next()), (Some(Component::Normal(n)), None) if n == e.name.as_str())
        {
            return Err(format!(
                "models.toml: the name {:?} is not a plain file name",
                e.name
            ));
        }
        if e.sha256.len() != 64 || !e.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "models.toml: the SHA-256 of {} is not 64 hex digits",
                e.name
            ));
        }
    }
    Ok(manifest.model)
}

pub fn load(path: &Path) -> Result<Vec<Entry>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut chunk)? {
            0 => return Ok(format!("{:x}", hash.finalize())),
            n => hash.update(&chunk[..n]),
        }
    }
}

/// Why the file at `path` is not the file `entry` names, if it is not: its size first (cheap),
/// then its hash.
fn mismatch(entry: &Entry, path: &Path) -> Result<(), String> {
    let name = &entry.name;
    let said = |e: std::io::Error| format!("{name}: {}: {e}", path.display());
    let size = std::fs::metadata(path).map_err(said)?.len();
    if size != entry.size_bytes {
        return Err(format!(
            "{name}: {} has {size} bytes, models.toml says {}",
            path.display(),
            entry.size_bytes
        ));
    }
    if sha256_of(path).map_err(said)? != entry.sha256.to_ascii_lowercase() {
        return Err(format!(
            "{name}: {} has another SHA-256 than models.toml",
            path.display()
        ));
    }
    Ok(())
}

/// The text of a check record, when it is a plain file of this user that no other user can write:
/// a record anyone else could have made proves nothing.
fn trusted_record(record: &Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::symlink_metadata(record).ok()?;
    let ours = meta.uid() == rustix::process::getuid().as_raw();
    if !meta.is_file() || !ours || meta.permissions().mode() & 0o022 != 0 {
        return None;
    }
    std::fs::read_to_string(record).ok()
}

/// `verify`, but a file whose size, modification time and inode are those of the last check that
/// found it right is not read again: the hash of a model file takes seconds. The record is a
/// file in `state` (a folder of this user only, see `unix::private_folder`; none means no record); `say` is told when a hash has to be made.
// shortcut: a file changed in place with the same size, time and inode passes; the folders are
// owned by the administrator or this user, so only its owner could, upgrade if that changes.
pub fn verify_cached(
    entry: &Entry,
    path: &Path,
    state: Option<&Path>,
    say: &dyn Fn(&str),
) -> Result<(), String> {
    let record = state.map(|s| s.join(format!("{}.checked", entry.name)));
    let stamp = std::fs::metadata(path).ok().map(|m| {
        format!(
            "{} {} {}.{} {} {}",
            path.display(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ino(),
            entry.sha256.to_ascii_lowercase()
        )
    });
    if stamp.is_some() && record.as_deref().and_then(trusted_record) == stamp {
        return Ok(());
    }
    // the size is looked at first and every time, so a wrong size never costs a hash
    if std::fs::metadata(path).is_ok_and(|m| m.len() == entry.size_bytes) {
        say(&format!(
            "checking model files: {} ({} bytes)",
            entry.name, entry.size_bytes
        ));
    }
    verify(entry, path)?;
    if let (Some(stamp), Some(record)) = (stamp, record) {
        let _ = crate::unix::write_private(&record, &stamp);
    }
    Ok(())
}

/// `mismatch`, with the command that fixes it.
pub fn verify(entry: &Entry, path: &Path) -> Result<(), String> {
    mismatch(entry, path).map_err(|e| format!("{e}; {FIX}"))
}

/// The problems of the files of `entries`, each looked for in `folders` (the first that has it
/// wins). Empty when every file is there and right.
pub fn check_folders(entries: &[Entry], folders: &[PathBuf]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|e| {
            match folders
                .iter()
                .map(|f| f.join(&e.name))
                .find(|p| p.is_file())
            {
                Some(path) => verify(e, &path).err(),
                None => Some(format!(
                    "{}: the file is in none of {}; {FIX}",
                    e.name,
                    folders
                        .iter()
                        .map(|f| f.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            }
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// The file was there and right; nothing was requested.
    Already,
    Downloaded,
}

fn interrupted(name: &str, kept: u64, why: &str) -> String {
    format!("{name}: the download stopped ({why}) with {kept} bytes kept; run `assistant models fetch` again to go on from there")
}

/// Puts the file `entry` names into `folder`. `plain_ok` allows an address that is not https;
/// the command line never sets it, only the tests that run a web server of their own.
pub fn fetch_entry(entry: &Entry, folder: &Path, plain_ok: bool) -> Result<Fetched, String> {
    fetch_entry_limited(entry, folder, plain_ok, Limits::default())
}

/// `fetch_entry` with the limits of a download named.
pub fn fetch_entry_limited(
    entry: &Entry,
    folder: &Path,
    plain_ok: bool,
    limits: Limits,
) -> Result<Fetched, String> {
    let name = &entry.name;
    let target = folder.join(name);
    if verify(entry, &target).is_ok() {
        return Ok(Fetched::Already);
    }
    let url = entry.url.as_deref().ok_or_else(|| {
        format!("{name}: models.toml has no address for it, so there is nothing to fetch")
    })?;
    if !plain_ok && !url.starts_with("https://") {
        return Err(format!(
            "{name}: the address must start with https://, not {url}"
        ));
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let part = folder.join(format!("{name}.part"));
    // a stop in the middle of one try costs one more try: the first answer may be a refusal of
    // the range, which starts the file again
    for _ in 0..2 {
        // a link or a folder under the part file's name is never followed
        let have = match std::fs::symlink_metadata(&part) {
            Ok(m) if m.is_file() => m.len(),
            Ok(_) => {
                return Err(format!(
                    "{name}: {} is not a plain file, remove it",
                    part.display()
                ))
            }
            Err(_) => 0,
        };
        if have >= entry.size_bytes {
            // a part file that is already the whole file is put in place, not fetched again
            if have == entry.size_bytes && mismatch(entry, &part).is_ok() {
                std::fs::rename(&part, &target)
                    .map_err(|e| format!("{}: {e}", target.display()))?;
                return Ok(Fetched::Downloaded);
            }
            let _ = std::fs::remove_file(&part);
            continue;
        }
        if download(entry, url, &part, have, plain_ok, limits)? {
            return finish(entry, &part, &target);
        }
    }
    Err(format!("{name}: the server did not give the file"))
}

/// The web client: https only unless `plain_ok` (it holds for every address a redirect leads to).
fn agent(plain_ok: bool, idle: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(!plain_ok)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        // a server that says nothing, before its header or in the middle of the body, is stopped
        .timeout_resolve(Some(idle))
        .timeout_recv_response(Some(idle))
        .timeout_per_read(Some(idle))
        .build()
        .into()
}

/// Where the bytes of a 206 answer start, from its `Content-Range: bytes 100-199/200`.
fn range_start(response: &ureq::http::Response<ureq::Body>) -> Option<u64> {
    let value = response.headers().get("content-range")?.to_str().ok()?;
    value
        .strip_prefix("bytes ")?
        .split('-')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// One request. `Ok(true)`: the part file holds the whole size now; `Ok(false)`: the part file
/// was dropped and a new try starts from nothing.
fn download(
    entry: &Entry,
    url: &str,
    part: &Path,
    have: u64,
    plain_ok: bool,
    limits: Limits,
) -> Result<bool, String> {
    let name = &entry.name;
    let mut request = agent(plain_ok, limits.idle).get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = request
        .call()
        .map_err(|e| format!("{name}: {url} did not answer: {e}"))?;
    let status = response.status().as_u16();
    if status == 206 && have > 0 && range_start(&response) != Some(have) {
        // the bytes that come are not the ones asked for: start again from nothing
        let _ = std::fs::remove_file(part);
        return Ok(false);
    }
    if status == 416 {
        let _ = std::fs::remove_file(part);
        return Ok(false);
    }
    if !(status == 200 || (status == 206 && have > 0)) {
        return Err(format!("{name}: {url} answered {status}"));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(part)
        .map_err(|e| format!("{}: {e}", part.display()))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(format!(
            "{name}: {} is not a plain file, remove it",
            part.display()
        ));
    }
    let mut kept = have;
    if status == 200 {
        // no range given: the whole file comes again
        file.set_len(0)
            .map_err(|e| format!("{}: {e}", part.display()))?;
        kept = 0;
    }
    // never read past one byte more than the file has; a server that goes quiet ends the read
    // with an error after `idle` (the agent's per-read timeout)
    let mut body = response
        .into_body()
        .into_reader()
        .take(entry.size_bytes - kept + 1);
    let mut chunk = vec![0u8; 1 << 20];
    let (mut window_start, mut window_bytes) = (Instant::now(), 0u64);
    loop {
        match body.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                window_bytes += n as u64;
                file.write_all(&chunk[..n])
                    .map_err(|e| format!("{}: {e}", part.display()))?;
                kept += n as u64;
                if kept > entry.size_bytes {
                    let _ = std::fs::remove_file(part);
                    return Err(format!(
                        "{name}: the server sent more than the {} bytes of the file; the download was thrown away",
                        entry.size_bytes
                    ));
                }
                let elapsed = window_start.elapsed();
                if elapsed >= limits.window {
                    if (window_bytes as f64)
                        < limits.min_bytes_per_second as f64 * elapsed.as_secs_f64()
                    {
                        return Err(interrupted(name, kept, &format!(
                            "too slow: {window_bytes} bytes in {elapsed:.0?}, at least {} a second wanted",
                            limits.min_bytes_per_second
                        )));
                    }
                    (window_start, window_bytes) = (Instant::now(), 0);
                }
            }
            Err(e) => return Err(interrupted(name, kept, &e.to_string())),
        }
    }
    if kept < entry.size_bytes {
        return Err(interrupted(name, kept, "the server ended early"));
    }
    file.sync_all()
        .map_err(|e| format!("{}: {e}", part.display()))?;
    Ok(true)
}

/// Checks the finished part file and puts it in place; a file that does not match is dropped, so
/// the next try starts from nothing and never resumes bad bytes.
fn finish(entry: &Entry, part: &Path, target: &Path) -> Result<Fetched, String> {
    if let Err(e) = mismatch(entry, part) {
        let _ = std::fs::remove_file(part);
        return Err(format!("{e}; the download was thrown away"));
    }
    std::fs::rename(part, target).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(Fetched::Downloaded)
}

struct Options {
    manifest: PathBuf,
    models: Option<PathBuf>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        manifest: PathBuf::from(SYSTEM_MANIFEST),
        models: std::env::var_os("FERALOS_ASSISTANT_MODELS").map(PathBuf::from),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--manifest" => o.manifest = value()?,
            "--models" => o.models = Some(value()?),
            other => return Err(format!("unknown option {other}\nusage: {USAGE}")),
        }
    }
    Ok(o)
}

pub const USAGE: &str = "assistant models check [--manifest FILE] [--models DIR]   are the model files there, and the ones models.toml names\n       assistant models fetch [--manifest FILE] [--models DIR]   download the ones that are not\n  --models DIR  the folder (default: for the system's administrator the system's folder, else the user's)";

/// `assistant models check` and `fetch`.
pub fn run(args: &[String]) -> Result<i32, String> {
    let (command, rest) = args
        .split_first()
        .ok_or_else(|| format!("usage: {USAGE}"))?;
    let o = options(rest)?;
    let entries = load(&o.manifest)?;
    match command.as_str() {
        "check" => {
            let folders =
                crate::launch::model_folders(o.models.as_deref(), crate::launch::data_home());
            let problems = check_folders(&entries, &folders);
            for p in &problems {
                println!("{p}");
            }
            if problems.is_empty() {
                println!("All {} model files are there and right.", entries.len());
            }
            Ok(i32::from(!problems.is_empty()))
        }
        "fetch" => {
            let folder = o.models.unwrap_or_else(|| {
                if rustix::process::geteuid().is_root() {
                    PathBuf::from(crate::launch::SYSTEM_MODELS)
                } else {
                    crate::launch::user_models()
                        .unwrap_or_else(|| PathBuf::from(crate::launch::SYSTEM_MODELS))
                }
            });
            let mut failed = false;
            for e in &entries {
                match fetch_entry(e, &folder, false) {
                    Ok(Fetched::Already) => println!("{}: already in {}", e.name, folder.display()),
                    Ok(Fetched::Downloaded) => {
                        println!("{}: downloaded to {}", e.name, folder.display())
                    }
                    Err(why) => {
                        failed = true;
                        println!("{why}");
                    }
                }
            }
            Ok(i32::from(failed))
        }
        other => Err(format!("unknown command models {other}\nusage: {USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::agent;

    /// The library checks https for every address of a redirect too (it is checked at each hop of
    /// one request), so the setting is what keeps a 302 to a plain address out.
    #[test]
    fn the_web_client_refuses_plain_addresses_unless_allowed_and_follows_redirects() {
        assert!(agent(false, std::time::Duration::from_secs(1))
            .config()
            .https_only());
        assert!(!agent(true, std::time::Duration::from_secs(1))
            .config()
            .https_only());
        assert!(
            agent(false, std::time::Duration::from_secs(1))
                .config()
                .max_redirects()
                > 0
        );
    }
}
