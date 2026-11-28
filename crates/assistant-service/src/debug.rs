//! The debug record, `docs/designs/debug-record.md`: one file of JSON lines for each run of the
//! service, in a folder only the user can enter, holding every message of the conversations, every
//! step of the dialogue and every call to the models and to ursine, with its time.
//!
//! The recorder is one value that is handed down (the service keeps it, each conversation gets a
//! copy bound to its name); there is no global. It holds no function that finds or hides secrets:
//! what reaches it was redacted or masked by the dialogue's own functions before (section 6 of the
//! note). A write that fails is noted once on the standard error stream, which is `service.log`,
//! and every later event is dropped: the record never breaks a conversation.
//!
//! shortcut: no rotation and no size cap; one file for each run, and the service stops by itself
//! after 600 seconds idle by default. Add both when a run is expected to last days, or when the
//! folder is seen to grow past 100 MiB.

use std::fs::File;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

struct State {
    /// `None` once the record cannot be written, or when it was never made.
    file: Option<File>,
    /// Why the record is not written, once it is not.
    failed: Option<String>,
    /// The time of the last line, so the times never go down.
    last_ms: u128,
}

struct Shared {
    path: Option<PathBuf>,
    state: Mutex<State>,
    /// One counter for the calls to the models and to ursine, so a request and its answer match.
    calls: AtomicU64,
}

/// The record of one run of the service, or nothing (`Recorder::off`). Cloning is cheap and shares
/// the one file.
#[derive(Clone)]
pub struct Recorder {
    shared: Option<Arc<Shared>>,
    conversation: Option<String>,
}

/// The day and time of `ms` milliseconds since 1970 in UTC: (`2026-11-28T17:09:01.123Z`,
/// `20261128T170901.123Z`).
fn utc(ms: u128) -> (String, String) {
    let secs = (ms / 1000) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // the civil date of a day number (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s, milli) = (rest / 3600, rest % 3600 / 60, rest % 60, ms % 1000);
    (
        format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{milli:03}Z"),
        format!("{year:04}{month:02}{day:02}T{h:02}{m:02}{s:02}.{milli:03}Z"),
    )
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

impl Recorder {
    /// A recorder that writes nothing.
    pub fn off() -> Recorder {
        Recorder {
            shared: None,
            conversation: None,
        }
    }

    /// A recorder that was switched on and could not be made: it writes nothing and says why
    /// (`describe`).
    pub fn unavailable(why: &str) -> Recorder {
        Recorder::with(None, None, Some(why.to_string()))
    }

    fn with(path: Option<PathBuf>, file: Option<File>, failed: Option<String>) -> Recorder {
        Recorder {
            shared: Some(Arc::new(Shared {
                path,
                state: Mutex::new(State {
                    file,
                    failed,
                    last_ms: 0,
                }),
                calls: AtomicU64::new(0),
            })),
            conversation: None,
        }
    }

    /// Makes the folder (mode 0700, a folder of another user is refused) and a new file in it
    /// (mode 0600) named by the start time in UTC.
    pub fn open(dir: &Path) -> Result<Recorder, String> {
        crate::unix::private_folder(dir)?;
        let name = format!("{}.jsonl", utc(now_ms()).1);
        let path = dir.join(name);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Recorder::with(Some(path), Some(file), None))
    }

    /// The same record, with `conversation` on every event.
    pub fn for_conversation(&self, name: &str) -> Recorder {
        Recorder {
            shared: self.shared.clone(),
            conversation: Some(name.to_string()),
        }
    }

    /// The file of this run, when there is one.
    pub fn path(&self) -> Option<&Path> {
        self.shared.as_ref()?.path.as_deref()
    }

    /// Whether anything is written.
    pub fn is_on(&self) -> bool {
        self.shared.as_ref().is_some_and(|s| {
            s.state
                .lock()
                .is_ok_and(|st| st.file.is_some())
        })
    }

    /// What `assistant status` says: the file, `off`, or why nothing is written.
    pub fn describe(&self) -> String {
        let Some(shared) = &self.shared else {
            return "off".into();
        };
        let state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        match (&state.failed, &shared.path) {
            (Some(why), _) => format!("not written ({why})"),
            (None, Some(path)) => path.display().to_string(),
            (None, None) => "off".into(),
        }
    }

    /// Ends the record: nothing is written after this, from any copy of the recorder.
    pub fn close(&self) {
        if let Some(shared) = &self.shared {
            shared
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .file = None;
        }
    }

    /// The number of the next call to a model or to ursine; 0 when nothing is recorded.
    pub fn call(&self) -> u64 {
        self.shared
            .as_ref()
            .map_or(0, |s| s.calls.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// Writes one line: the time, the kind, the conversation of this recorder, then `fields` (an
    /// object; a field of the same name wins). Never fails and never panics.
    pub fn record(&self, event: &str, fields: Value) {
        let Some(shared) = &self.shared else { return };
        let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.file.is_none() {
            return;
        }
        state.last_ms = now_ms().max(state.last_ms);
        let mut line = Map::new();
        line.insert("time".into(), json!(utc(state.last_ms).0));
        line.insert("event".into(), json!(event));
        if let Some(name) = &self.conversation {
            line.insert("conversation".into(), json!(name));
        }
        if let Value::Object(fields) = fields {
            line.extend(fields);
        }
        let mut text = Value::Object(line).to_string();
        text.push('\n');
        // one write for each line: a record read while the service runs holds whole lines
        let written = state.file.as_mut().map(|f| f.write_all(text.as_bytes()));
        if let Some(Err(e)) = written {
            let why = format!("cannot be written: {e}");
            eprintln!("service: debug record: {why}");
            state.file = None;
            state.failed = Some(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_in_utc_with_milliseconds() {
        assert_eq!(utc(0).0, "1970-01-01T00:00:00.000Z");
        // 2026-11-28 17:09:01.123 UTC
        let ms = (1_795_885_741u128) * 1000 + 123;
        let (iso, stamp) = utc(ms);
        assert_eq!(iso, "2026-11-28T17:09:01.123Z", "{iso}");
        assert_eq!(stamp, "20261128T170901.123Z");
        // a leap day
        assert_eq!(utc(1_709_209_800_000).0, "2024-02-29T12:30:00.000Z");
    }

    #[test]
    fn a_failed_write_is_noted_and_later_events_are_dropped() {
        let dir = std::env::temp_dir().join(format!("fa-{}-dbgunit", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let r = Recorder::open(&dir).unwrap();
        r.record("one", json!({}));
        assert!(r.is_on());
        // a file opened to read only cannot be written
        let path = r.path().unwrap().to_path_buf();
        r.shared.as_ref().unwrap().state.lock().unwrap().file =
            Some(File::open(&path).unwrap());
        r.record("two", json!({}));
        assert!(!r.is_on());
        assert!(r.describe().starts_with("not written (cannot be written"));
        r.record("three", json!({}));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
