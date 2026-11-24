//! The model servers as children of the session service: started, awaited, stopped, and started
//! again once when one ends by itself. `docs/designs/launcher-and-windows.md`, "Model servers".
//!
//! Nothing here waits on a clock. A server is ready when its own log says that it listens (a line
//! read from its output) and one request to its health address then answers; it has ended when
//! its output ends. The flags are the files `data/model-servers/*.args`, which the measurement
//! scripts (`bench/lib.sh`, `bench/dialogue-embed.sh`) read too, so the product and the
//! measurements start the same server.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// The model flags of the language model's server, one argument per line.
pub const CHAT_ARGS: &str = include_str!("../../../data/model-servers/chat.args");
/// The model flags of the embedding server.
pub const EMBEDDING_ARGS: &str = include_str!("../../../data/model-servers/embedding.args");
/// What llama-server writes once it accepts connections (`srv  server_on_li: listening on …`,
/// llama.cpp 1.0.0 of Alpine).
pub const READY_MARKER: &str = "listening on";
/// The thread count of the measurements; the product never uses more, and never more than the
/// machine has physical cores.
pub const MEASURED_THREADS: usize = 4;
/// Lines of a server's output kept for the report of a start that failed.
const TAIL_LINES: usize = 6;

pub fn shared_args(file: &str) -> Vec<String> {
    file.lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// `args` with the cap of the cache of earlier prompts set to `mib` (`--cache-ram`): the value
/// in the shared flags is the default, the settings may name another.
pub fn with_cache_cap(mut args: Vec<String>, mib: u64) -> Vec<String> {
    match args.iter().position(|a| a == "--cache-ram") {
        Some(at) if at + 1 < args.len() => args[at + 1] = mib.to_string(),
        _ => args.extend(["--cache-ram".to_string(), mib.to_string()]),
    }
    args
}

/// Physical cores in the text of `/proc/cpuinfo`: the distinct pairs of `physical id` and
/// `core id`. A text without them (some virtual machines) counts its `processor` lines.
pub fn physical_cores(cpuinfo: &str) -> usize {
    let field = |block: &str, key: &str| {
        block
            .lines()
            .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == key))
            .map(|(_, v)| v.trim().to_string())
    };
    let blocks: Vec<&str> = cpuinfo
        .split("\n\n")
        .filter(|b| !b.trim().is_empty())
        .collect();
    let cores: std::collections::BTreeSet<_> = blocks
        .iter()
        .filter_map(|b| Some((field(b, "physical id")?, field(b, "core id")?)))
        .collect();
    if cores.is_empty() {
        blocks.len().max(1)
    } else {
        cores.len()
    }
}

/// The `-t` of both servers on this machine.
pub fn threads(cpuinfo: &str) -> usize {
    physical_cores(cpuinfo).min(MEASURED_THREADS)
}

/// One server to run.
#[derive(Debug, Clone)]
pub struct Spec {
    /// `chat` or `embedding`.
    pub name: String,
    /// The file name of the model, for `status`.
    pub model: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub ready_marker: String,
}

/// A llama-server on the loopback: the shared model flags, then what belongs to this machine and
/// this start. `--device none`: the processor only, as measured.
pub fn llama_server(
    name: &str,
    program: &Path,
    model: &Path,
    shared: &[String],
    threads: usize,
    port: u16,
) -> Spec {
    let mut args = vec!["-m".to_string(), model.display().to_string()];
    args.extend(["-t".to_string(), threads.to_string()]);
    args.extend(shared.iter().cloned());
    args.extend(
        ["--device", "none", "--host", "127.0.0.1", "--port"]
            .iter()
            .map(|s| (*s).to_string()),
    );
    args.push(port.to_string());
    Spec {
        name: name.to_string(),
        model: model
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
        program: program.to_path_buf(),
        args,
        ready_marker: READY_MARKER.to_string(),
    }
}

/// What happened to a server, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Starting,
    Ready,
    /// It ended by itself (why) and is being started again: this happens once.
    Restarting(String),
    /// It ended by itself a second time, or could not be started (why). Nothing more follows.
    Failed(String),
    /// It was stopped. Nothing more follows.
    Stopped,
}

/// One request to the server that just said it listens; an error counts as the server ending.
pub type Probe = Box<dyn Fn() -> Result<(), String> + Send>;
pub type Report = Box<dyn Fn(Change) + Send>;

/// `GET /health` of a llama-server on the loopback.
pub fn health_probe(port: u16) -> Probe {
    Box::new(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(10)))
            .build()
            .into();
        agent
            .get(&format!("http://127.0.0.1:{port}/health"))
            .call()
            .map(|_| ())
            .map_err(|e| format!("its health address did not answer: {e}"))
    })
}

#[derive(Default)]
struct Slot {
    child: Option<Child>,
    stopping: bool,
}

/// A server under supervision. Dropping it stops the server.
pub struct Supervised {
    slot: Arc<Mutex<Slot>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Supervised {
    pub fn pid(&self) -> Option<u32> {
        let slot = self.slot.lock().ok()?;
        slot.child.as_ref().map(Child::id)
    }

    /// Ends the server and returns when it is gone (`Change::Stopped` was reported).
    pub fn stop(&mut self) {
        if let Ok(mut slot) = self.slot.lock() {
            slot.stopping = true;
            if let Some(child) = slot.child.as_mut() {
                // shortcut: the kill signal, no polite one first; llama-server keeps nothing that
                // needs saving. Upgrade when a server with state on disk is supervised.
                let _ = child.kill();
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Supervised {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Why one run of the server ended, or `None` when it was stopped on purpose.
fn run_once(spec: &Spec, probe: &Probe, report: &Report, slot: &Mutex<Slot>) -> Option<String> {
    let (reader, writer) = match std::io::pipe() {
        Ok(pipe) => pipe,
        Err(e) => return Some(format!("{}: no pipe for its output: {e}", spec.name)),
    };
    let spawned = writer.try_clone().and_then(|both| {
        Command::new(&spec.program)
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(both)
            .stderr(writer)
            .spawn()
        // the command, and with it this process's ends of the pipe, is dropped here: the output
        // ends when the server does
    });
    let child = match spawned {
        Ok(child) => child,
        Err(e) => {
            return Some(format!(
                "{}: {} could not be started: {e}",
                spec.name,
                spec.program.display()
            ))
        }
    };
    {
        let mut slot = slot.lock().ok()?;
        slot.child = Some(child);
        if slot.stopping {
            let _ = slot.child.as_mut().map(Child::kill);
        }
    }
    let mut tail: VecDeque<String> = VecDeque::new();
    let mut ready = false;
    let mut refused = None;
    let mut output = BufReader::new(reader);
    let mut line = Vec::new();
    while output.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        // once the server takes requests its lines are dropped unread: they are not ours to keep
        if !ready {
            let text = String::from_utf8_lossy(&line).trim_end().to_string();
            let listens = text.contains(&spec.ready_marker);
            if tail.len() == TAIL_LINES {
                tail.pop_front();
            }
            // control characters of the server's words are written out, never passed on
            tail.push_back(text.escape_debug().to_string());
            if listens {
                match probe() {
                    Ok(()) => {
                        ready = true;
                        report(Change::Ready);
                    }
                    Err(e) => {
                        refused = Some(e);
                        if let Ok(mut slot) = slot.lock() {
                            let _ = slot.child.as_mut().map(Child::kill);
                        }
                    }
                }
            }
        }
        line.clear();
    }
    let (child, stopping) = {
        let mut slot = slot.lock().ok()?;
        (slot.child.take(), slot.stopping)
    };
    let status = child.and_then(|mut c| c.wait().ok());
    if stopping {
        return None;
    }
    let status = status.map_or_else(|| "unknown".to_string(), |s| s.to_string());
    let last = match refused {
        Some(e) => e,
        None if ready => "after it was ready".to_string(),
        None => Vec::from(tail).join(" / "),
    };
    Some(format!("{} ended ({status}): {last}", spec.name))
}

/// Starts `spec` and keeps it running: `report` hears every change, from a thread of its own.
pub fn supervise(spec: Spec, probe: Probe, report: Report) -> Supervised {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let shared = slot.clone();
    let thread = std::thread::spawn(move || {
        report(Change::Starting);
        let Some(first) = run_once(&spec, &probe, &report, &shared) else {
            return report(Change::Stopped);
        };
        report(Change::Restarting(first));
        match run_once(&spec, &probe, &report, &shared) {
            Some(second) => report(Change::Failed(second)),
            None => report(Change::Stopped),
        }
    });
    Supervised {
        slot,
        thread: Some(thread),
    }
}

/// Resident memory of process `pid` in KiB, from the text of its `/proc/<pid>/status`.
pub fn resident_kib(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_flags_are_the_measured_ones_and_the_machine_adds_its_own() {
        let spec = llama_server(
            "chat",
            Path::new("/usr/bin/llama-server"),
            Path::new("/usr/share/feralos-assistant/models/chat.gguf"),
            &with_cache_cap(shared_args(CHAT_ARGS), 512),
            4,
            40123,
        );
        let line = spec.args.join(" ");
        assert_eq!(
            line,
            "-m /usr/share/feralos-assistant/models/chat.gguf -t 4 -c 4096 --parallel 1 \
             --load-mode none --cache-type-k f16 --cache-type-v f16 --jinja --chat-template-kwargs \
             {\"enable_thinking\":false} --cache-ram 512 --device none --host 127.0.0.1 --port 40123"
        );
        assert_eq!(spec.model, "chat.gguf");
        // the default cap is in the shared flags, and it is the default of the settings
        let cap = assistant_proto::settings::PROMPT_CACHE_MIB.to_string();
        let shared = shared_args(CHAT_ARGS);
        let at = shared
            .iter()
            .position(|a| a == "--cache-ram")
            .expect("the cap is a shared flag");
        assert_eq!(shared[at + 1], cap);
        assert_eq!(
            with_cache_cap(vec!["-c".into(), "4096".into()], 64).join(" "),
            "-c 4096 --cache-ram 64"
        );
        assert_eq!(
            shared_args(EMBEDDING_ARGS).join(" "),
            "-c 4096 -b 4096 -ub 4096 --parallel 1 --embedding"
        );
    }

    #[test]
    fn threads_are_the_physical_cores_and_never_more_than_was_measured() {
        let cpu = |n: usize, physical: usize, core: usize| {
            format!("processor\t: {n}\nphysical id\t: {physical}\ncore id\t\t: {core}\n")
        };
        // two cores, each with two threads
        let two = [cpu(0, 0, 0), cpu(1, 0, 1), cpu(2, 0, 0), cpu(3, 0, 1)].join("\n");
        assert_eq!((physical_cores(&two), threads(&two)), (2, 2));
        let twelve: Vec<String> = (0..24).map(|n| cpu(n, 0, n % 12)).collect();
        let twelve = twelve.join("\n");
        assert_eq!((physical_cores(&twelve), threads(&twelve)), (12, 4));
        // no core lines at all: the processors are counted
        assert_eq!(physical_cores("processor\t: 0\n\nprocessor\t: 1\n"), 2);
        assert_eq!(threads(""), 1);
    }

    #[test]
    fn resident_memory_is_read_from_the_line_of_the_kernel() {
        assert_eq!(
            resident_kib("Name:\tllama-server\nVmRSS:\t 1147016 kB\n"),
            Some(1_147_016)
        );
        assert_eq!(resident_kib("Name:\tx\n"), None);
    }
}
