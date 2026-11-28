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
use std::time::Duration;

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
    /// The socket file the server listens on. A stale one is removed before each start, and the
    /// server's process number is kept beside it (`<socket>.pid`) while it runs, so a server a
    /// killed service left behind can be found (`reap_leftovers`).
    pub socket: Option<PathBuf>,
}

/// A llama-server on a socket file of the service's folder, closed by a key: the shared model
/// flags, then what belongs to this machine and this start. `--device none`: the processor only,
/// as measured.
pub fn llama_server(
    name: &str,
    program: &Path,
    model: &Path,
    shared: &[String],
    threads: usize,
    socket: &Path,
    key_file: &Path,
) -> Spec {
    let mut args = vec!["-m".to_string(), model.display().to_string()];
    args.extend(["-t".to_string(), threads.to_string()]);
    args.extend(shared.iter().cloned());
    args.extend(["--device", "none", "--host"].map(String::from));
    args.push(socket.display().to_string());
    args.push("--api-key-file".to_string());
    args.push(key_file.display().to_string());
    Spec {
        name: name.to_string(),
        model: model
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
        program: program.to_path_buf(),
        args,
        ready_marker: READY_MARKER.to_string(),
        socket: Some(socket.to_path_buf()),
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

/// `GET /health` of a llama-server on a socket file (the health address needs no key).
pub fn health_probe(socket: PathBuf) -> Probe {
    Box::new(move || {
        match crate::unix::request(
            &socket,
            "GET",
            "/health",
            None,
            None,
            Duration::from_secs(10),
        ) {
            Ok((200, _)) => Ok(()),
            Ok((status, _)) => Err(format!("its health address answered {status}")),
            Err(e) => Err(format!("its health address did not answer: {e}")),
        }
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
    // a socket file a server that was killed left is not ours to bind to
    if let Some(socket) = &spec.socket {
        let _ = std::fs::remove_file(socket);
    }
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
    // shortcut: the record is written after the start, so a service killed in between leaves one
    // server nobody knows; upgrade to a parent-death signal when the process can set one safely.
    if let Some(socket) = &spec.socket {
        let _ = crate::unix::write_private(&socket.with_extension("pid"), &child.id().to_string());
    }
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
    if let Some(socket) = &spec.socket {
        let _ = std::fs::remove_file(socket.with_extension("pid"));
    }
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

/// How long a leftover server is waited for after the kill signal.
const REAP_WAIT_SECONDS: i64 = 30;

/// Ends the model servers that a service killed with the kill signal left running, by the records
/// `<socket>.pid` it kept, and removes each record. A process is signalled only when its command
/// line (`/proc/<number>/cmdline`, read again after a handle to the process is held, so a number
/// that was reused cannot be hit) holds `--host <socket>`; any other process is left alone.
/// Returns one line for each server ended or left alone.
pub fn reap_leftovers(sockets: &[PathBuf]) -> Vec<String> {
    reap_with(sockets, REAP_WAIT_SECONDS, &|pid| {
        std::fs::read(format!("/proc/{pid}/cmdline")).ok()
    })
}

/// `reap_leftovers` with the way a process's command line is read, and the seconds a killed
/// process is waited for, named: the tests change what the second read of a command line sees.
pub fn reap_with(
    sockets: &[PathBuf],
    wait_seconds: i64,
    cmdline: &dyn Fn(u32) -> Option<Vec<u8>>,
) -> Vec<String> {
    use rustix::event::{poll, PollFd, PollFlags};
    use rustix::process::{pidfd_open, pidfd_send_signal, Pid, PidfdFlags, Signal};
    let names_socket = |pid: u32, socket: &Path| {
        cmdline(pid).is_some_and(|raw| {
            let args: Vec<&[u8]> = raw.split(|b| *b == 0).collect();
            args.windows(2)
                .any(|w| w[0] == b"--host" && w[1] == socket.as_os_str().as_encoded_bytes())
        })
    };
    let mut said = Vec::new();
    for socket in sockets {
        let record = socket.with_extension("pid");
        let number = std::fs::read_to_string(&record)
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok());
        let _ = std::fs::remove_file(&record);
        let name = socket
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let Some((number, pid)) =
            number.and_then(|n| Some((n, Pid::from_raw(i32::try_from(n).ok()?)?)))
        else {
            continue;
        };
        if !names_socket(number, socket) {
            if Path::new(&format!("/proc/{number}")).exists() {
                said.push(format!(
                    "{name}: process {number} is not a model server of this service, left alone"
                ));
            }
            continue;
        }
        let Ok(handle) = pidfd_open(pid, PidfdFlags::empty()) else {
            continue;
        };
        if !names_socket(number, socket) || pidfd_send_signal(&handle, Signal::KILL).is_err() {
            continue;
        }
        // the handle is readable when the process has ended; one stuck in the kernel is not waited for
        let ended = poll(
            &mut [PollFd::new(&handle, PollFlags::IN)],
            Some(&rustix::event::Timespec {
                tv_sec: wait_seconds,
                tv_nsec: 0,
            }),
        )
        .is_ok_and(|ready| ready > 0);
        said.push(if ended {
            format!("{name}: ended server {number} that a service killed earlier left running")
        } else {
            format!("{name}: server {number} that a service killed earlier is still alive after {wait_seconds} seconds")
        });
    }
    said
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
            Path::new("/run/feralos-assistant/chat.sock"),
            Path::new("/run/feralos-assistant/model.key"),
        );
        let line = spec.args.join(" ");
        assert_eq!(
            line,
            "-m /usr/share/feralos-assistant/models/chat.gguf -t 4 -c 4096 --parallel 1 \
             --load-mode none --cache-type-k f16 --cache-type-v f16 --jinja --chat-template-kwargs \
             {\"enable_thinking\":false} --cache-ram 512 --device none --host /run/feralos-assistant/chat.sock \
             --api-key-file /run/feralos-assistant/model.key"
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
