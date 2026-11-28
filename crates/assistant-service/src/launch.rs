//! `assistant start`, `stop`, `status`, and `serve` (the service itself, which `start` runs in the
//! background). `docs/designs/launcher-and-windows.md`, "The single command".
//!
//! `start` returns when the service takes connections and both model servers answered their
//! health check, or says why not. It waits on what the service tells it (a line on a pipe, then
//! the protocol's `progress` events), never on a clock.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use assistant_proto::{Client, ClientKind, Event, Request, ServerState};

use serde_json::json;

use crate::debug::Recorder;
use crate::models::{self, SYSTEM_MANIFEST};
use crate::serve::{bind, default_socket, panic_line, run, Config, Factory, FakeEngine};
use crate::supervise::{
    health_probe, llama_server, shared_args, threads, with_cache_cap, CHAT_ARGS, EMBEDDING_ARGS,
};
use crate::unix;
use assistant_proto::settings::Settings;

pub const USAGE: &str = "assistant [OPTIONS]         the conversation in this terminal; starts the service when none runs\n       assistant start [OPTIONS]   start the assistant's service and its model servers\n       assistant stop              stop them\n       assistant status            what runs, which models, the memory they hold\n       assistant models check|fetch   the model files: are they right, download them (assistant models for the options)\n\nSettings: feralos-assistant/settings.conf in ~/.config, over the one in /etc/xdg.\nOPTIONS of start (and of serve, the service itself):\n  --socket PATH          the service's socket (default: $XDG_RUNTIME_DIR/feralos-assistant/service.sock)\n  --idle-seconds N       stop after N seconds without a message; 0: never (default: the settings, 600)\n  --models DIR           the folder with chat.gguf and embedding.gguf (default: the user's, then the system's)\n  --llama-server PATH    the model server program (default: llama-server)\n  --manifest FILE        the model files' manifest (default: /usr/share/feralos-assistant/models.toml)\n  --no-model-servers     start no model server (for tests of the service)\n  --debug, --no-debug    write the debug record of every conversation, or not (default: the settings, on); the flag wins";

/// The system's models, and the name each has there.
pub const SYSTEM_MODELS: &str = "/usr/share/feralos-assistant/models";
pub const CHAT_MODEL: &str = "chat.gguf";
pub const EMBEDDING_MODEL: &str = "embedding.gguf";
/// What makes the conversations of the service: from the addresses of the language model and of
/// the embedding model (`http://127.0.0.1:<port>`, the ports the service picked), the factory of
/// the conversation's engine. Without model servers (`--no-model-servers`) the stand-in answers.
pub type Engines<'a> = &'a dyn Fn(&str, &str) -> Factory;

/// What the service writes on its standard output once it takes connections.
const LISTENING: &str = "listening";

struct Options {
    socket: PathBuf,
    /// From the command line; else the settings say.
    idle_seconds: Option<u64>,
    /// The settings files of this user and machine, or why they cannot be used. Only starting
    /// needs them: a broken file must not keep anyone from stopping the service.
    settings: Result<Settings, String>,
    models: Option<PathBuf>,
    llama_server: PathBuf,
    model_servers: bool,
    /// The manifest of the model files; one that is not named and not there is no check.
    manifest: Option<PathBuf>,
    /// `--debug` (true) or `--no-debug` (false); else the settings say.
    debug: Option<bool>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        socket: PathBuf::new(),
        idle_seconds: None,
        settings: Settings::load(),
        models: std::env::var_os("FERALOS_ASSISTANT_MODELS").map(PathBuf::from),
        llama_server: PathBuf::from("llama-server"),
        model_servers: true,
        manifest: None,
        debug: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--socket" => o.socket = PathBuf::from(value()?),
            "--models" => o.models = Some(PathBuf::from(value()?)),
            "--manifest" => o.manifest = Some(PathBuf::from(value()?)),
            "--llama-server" => o.llama_server = PathBuf::from(value()?),
            "--idle-seconds" => {
                o.idle_seconds = Some(
                    value()?
                        .parse()
                        .map_err(|_| "--idle-seconds: a whole number of seconds")?,
                )
            }
            "--no-model-servers" => o.model_servers = false,
            "--debug" | "--no-debug" => {
                let on = a == "--debug";
                if o.debug.is_some_and(|before| before != on) {
                    return Err("--debug and --no-debug cannot be given together".into());
                }
                o.debug = Some(on);
            }
            other => return Err(format!("unknown option {other}\nusage: {USAGE}")),
        }
    }
    if o.socket.as_os_str().is_empty() {
        o.socket = default_socket()?;
    }
    Ok(o)
}

/// The folders a model is looked for in, the first that has it wins: the one named on the
/// command line or in `FERALOS_ASSISTANT_MODELS`, the user's own, the system's.
pub(crate) fn model_folders(named: Option<&Path>, data_home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = named.map(Path::to_path_buf).into_iter().collect();
    folders.extend(data_home.map(|d| d.join("feralos-assistant").join("models")));
    folders.push(PathBuf::from(SYSTEM_MODELS));
    folders
}

pub(crate) fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
}

/// The user's own models folder.
pub(crate) fn user_models() -> Option<PathBuf> {
    data_home().map(|d| d.join("feralos-assistant").join("models"))
}

fn find_model(folders: &[PathBuf], name: &str) -> Result<PathBuf, String> {
    folders
        .iter()
        .map(|f| f.join(name))
        .find(|p| p.is_file())
        .ok_or_else(|| {
            let looked: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
            format!("the model file {name} is in none of: {}", looked.join(", "))
        })
}

fn serve(args: &[String], engines: Engines<'_>) -> Result<i32, String> {
    // a panic writes where it happened, never what it said: that can be what a person typed
    std::panic::set_hook(Box::new(|info| eprintln!("{}", panic_line(info))));
    let o = options(args)?;
    let settings = o.settings.clone()?;
    let idle_seconds = o.idle_seconds.unwrap_or(settings.idle_seconds);
    // the servers' sockets and key sit in the folder of the service's own socket (mode 0700)
    let folder = std::path::absolute(&o.socket)
        .ok()
        .and_then(|s| s.parent().map(Path::to_path_buf))
        .ok_or("the socket path has no folder")?;
    let key_file = folder.join(unix::KEY_FILE);
    // the folder and the lock first: the checks of the model files below can take seconds, and a
    // second service must learn that one runs before it hashes anything
    let bound = bind(&o.socket)?;
    let mut servers = Vec::new();
    let mut endpoints = Vec::new();
    let prepared = (|| -> Result<(), String> {
        if o.model_servers {
            let folders = model_folders(o.models.as_deref(), data_home());
            let manifest = match (&o.manifest, Path::new(SYSTEM_MANIFEST)) {
                (Some(path), _) => models::load(path)?,
                (None, system) if system.is_file() => models::load(system)?,
                // a machine without the package (a build folder, a test) has no manifest to check against
                (None, _) => Vec::new(),
            };
            // the records of the checks live where a logout does not clear them
            // (a folder that is not this user's alone is not used, and no record is trusted then)
            let state = log_dir().ok().filter(|d| match unix::private_folder(d) {
                Ok(()) => true,
                Err(why) => {
                    eprintln!("service: no record of the model checks: {why}");
                    false
                }
            });
            let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
            let chat = with_cache_cap(shared_args(CHAT_ARGS), settings.prompt_cache_mib);
            for (name, file, named, shared) in [
                ("chat", CHAT_MODEL, &settings.chat_model, chat),
                (
                    "embedding",
                    EMBEDDING_MODEL,
                    &settings.embedding_model,
                    shared_args(EMBEDDING_ARGS),
                ),
            ] {
                // a file the settings name is taken as named, and must be there
                let model = match named {
                    Some(path) if path.is_file() => path.clone(),
                    Some(path) => {
                        return Err(format!(
                            "the model file {} of the settings is missing",
                            path.display()
                        ))
                    }
                    None => {
                        let found = find_model(&folders, file)?;
                        // a file that is not the one the manifest names is never used
                        if let Some(entry) = manifest.iter().find(|e| e.name == file) {
                            models::verify_cached(entry, &found, state.as_deref(), &|line| {
                                eprintln!("{line}")
                            })?;
                        }
                        found
                    }
                };
                let socket = folder.join(format!("{name}.sock"));
                endpoints.push(unix::endpoint(&socket));
                let spec = llama_server(
                    name,
                    &o.llama_server,
                    &model,
                    &shared,
                    threads(&cpuinfo),
                    &socket,
                    &key_file,
                );
                servers.push((spec, health_probe(socket)));
            }
        }
        Ok(())
    })();
    if let Err(why) = prepared {
        // the socket was made for a service that does not start
        let _ = std::fs::remove_file(&o.socket);
        return Err(why);
    }
    let factory = match endpoints.as_slice() {
        [chat, embedding] => engines(chat, embedding),
        _ => FakeEngine::factory(),
    };
    if o.model_servers {
        if let Err(why) = write_key(&key_file) {
            let _ = std::fs::remove_file(&o.socket);
            return Err(why);
        }
    }
    let debug = debug_record(&o, &settings, idle_seconds);
    let config = Config {
        idle: (idle_seconds > 0).then(|| Duration::from_secs(idle_seconds)),
        servers,
        factory,
        debug,
    };
    eprintln!("service: starts on {}", o.socket.display());
    // the service removes its socket file itself, before it lets the front ends go
    run(bound, config, |_| {
        // tells `assistant start` that connections are taken; nothing else is ever written here
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{LISTENING}").and_then(|()| out.flush());
    });
    Ok(0)
}

/// The debug record of this run: on by `--debug`, else by the settings; `service_start` is its first
/// line. A record that cannot be made is noted once in the log and the service starts all the same
/// (`assistant status` says so).
fn debug_record(o: &Options, settings: &Settings, idle_seconds: u64) -> Recorder {
    let on = o.debug.unwrap_or(settings.debug);
    if !on {
        return Recorder::off();
    }
    let made = log_dir().and_then(|d| Recorder::open(&d.join("debug")));
    let recorder = made.unwrap_or_else(|why| {
        eprintln!("service: debug record: cannot be made: {why}");
        Recorder::unavailable(&why)
    });
    let from = match o.debug {
        Some(_) => "flag",
        None if Settings::names("debug") => "settings",
        None => "default",
    };
    recorder.record(
        "service_start",
        json!({
            "socket": o.socket,
            "idle_seconds": idle_seconds,
            "model_servers": o.model_servers,
            "debug": {"on": true, "from": from},
            "settings": {
                "idle_seconds": idle_seconds,
                "overlay": settings.overlay,
                "overlay_corner": format!("{:?}", settings.overlay_corner),
                "chat_model": settings.chat_model,
                "embedding_model": settings.embedding_model,
                "prompt_cache_mib": settings.prompt_cache_mib,
                "debug": on,
            },
        }),
    );
    recorder
}

/// A new key for the model servers of this start, readable by this user only. The servers read it
/// with `--api-key-file`; the engines send it (`unix::post_json`).
fn write_key(path: &Path) -> Result<(), String> {
    let mut random = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut random))
        .map_err(|e| format!("no random bytes for the model servers' key: {e}"))?;
    let key: String = random.iter().map(|b| format!("{b:02x}")).collect();
    unix::write_private(path, &format!("{key}\n")).map_err(|e| format!("{}: {e}", path.display()))
}

fn log_dir() -> Result<PathBuf, String> {
    Ok(std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
        .ok_or("neither XDG_STATE_HOME nor HOME is set: no place for the service's log")?
        .join("feralos-assistant"))
}

fn log_file() -> Result<std::fs::File, String> {
    let dir = log_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    open_log(&dir.join("service.log"))
}

/// Past this size the log is started again at the next start.
const LOG_LIMIT: u64 = 256 * 1024;

/// The log of the service, opened to append: two commands that start at once both open it, and
/// the one that loses must not wipe what the winner has written. The file does not grow without
/// end: one past `LOG_LIMIT` is emptied (what the winner writes after that follows at the end,
/// as a file opened to append has it).
fn open_log(path: &Path) -> Result<std::fs::File, String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(said)?;
    if log.metadata().is_ok_and(|m| m.len() > LOG_LIMIT) {
        log.set_len(0)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(log)
}

/// Whether another process holds the lock of the service, which it takes before it makes its
/// socket and keeps until it ends.
fn lock_held(lock: &Path) -> bool {
    std::fs::File::open(lock)
        .is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

/// The service of another start holds the lock, so it is coming up: connects to it once it
/// listens. The wait ends with what is waited for (it listens) or when its lock is let go (it
/// died).
/// shortcut: the socket is asked again every 5 ms, for the short window between the lock and the
/// socket; upgrade to a watch on the folder when that window grows.
fn wait_for_winner<T>(
    lock: &Path,
    mut connect: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    loop {
        match connect() {
            Ok(connected) => return Ok(connected),
            Err(_) if lock_held(lock) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(e),
        }
    }
}

/// Follows the service's `progress` until the model servers are ready; `say` gets each line.
fn await_ready(client: &mut Client, mut say: impl FnMut(&str)) -> Result<(), String> {
    let mut ready = client.ready;
    while !ready {
        match client.event()? {
            Some(Event::Progress { text, ready: now }) => {
                say(&text);
                ready = now;
            }
            Some(Event::Error { message, .. }) => return Err(message),
            Some(_) => {}
            None => return Err("the service ended while the model servers were starting".into()),
        }
    }
    Ok(())
}

/// Connects to the service of `args`, starting it first when none runs. The returned client's
/// service has both model servers ready.
pub fn connect_or_start(
    args: &[String],
    kind: ClientKind,
    say: impl FnMut(&str),
) -> Result<(Client, bool), String> {
    let o = options(args)?;
    // a settings file that cannot be used is said here, by the command the person ran
    o.settings.clone()?;
    if let Ok(mut client) = Client::connect(&o.socket, kind) {
        await_ready(&mut client, say)?;
        return Ok((client, false));
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut service = Command::new(program)
        .arg("serve")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log_file()?)
        // a group of its own: the interrupt key of this terminal does not reach the service
        .process_group(0)
        .spawn()
        .map_err(|e| format!("the service could not be started: {e}"))?;
    let mut line = String::new();
    let out = service.stdout.take().ok_or("no pipe from the service")?;
    let _ = BufReader::new(out).read_line(&mut line);
    if line.trim() != LISTENING {
        let _ = service.wait();
        // Another start won: its service holds the lock and is coming up. This command is then
        // a front end like any that finds the service running.
        if let Some(lock) = o.socket.parent().map(|d| d.join("service.lock")) {
            if lock_held(&lock) {
                let mut client = wait_for_winner(&lock, || Client::connect(&o.socket, kind))?;
                await_ready(&mut client, say)?;
                return Ok((client, false));
            }
        }
        // the service said why on its last line before it ended
        let why = log_dir()
            .ok()
            .and_then(|d| std::fs::read_to_string(d.join("service.log")).ok())
            .and_then(|log| {
                log.lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_default();
        return Err(format!(
            "the service did not start: {why}\n(its log: ~/.local/state/feralos-assistant/service.log)"
        ));
    }
    let mut client = Client::connect(&o.socket, kind)?;
    await_ready(&mut client, say)?;
    Ok((client, true))
}

fn start(args: &[String]) -> Result<i32, String> {
    let (_, started) = connect_or_start(args, ClientKind::Control, |text| println!("{text}"))?;
    println!(
        "{}",
        if started {
            "The assistant is running."
        } else {
            "The assistant was already running."
        }
    );
    Ok(0)
}

fn stop(args: &[String]) -> Result<i32, String> {
    let o = options(args)?;
    let Ok(mut client) = Client::connect(&o.socket, ClientKind::Control) else {
        println!("The assistant is not running.");
        return Ok(0);
    };
    client.send(&Request::Stop)?;
    // the service closes the connection only after its socket file and lock are gone and its
    // model servers have ended, so the end of the connection means it is stopped
    while client.event().is_ok_and(|e| e.is_some()) {}
    println!("The assistant is stopped.");
    Ok(0)
}

fn status(args: &[String]) -> Result<i32, String> {
    let o = options(args)?;
    let Ok(mut client) = Client::connect(&o.socket, ClientKind::Control) else {
        println!("The assistant is not running.");
        return Ok(3);
    };
    client.send(&Request::Status)?;
    let status = loop {
        match client.event()? {
            Some(Event::Status(status)) => break status,
            Some(_) => {}
            None => return Err("the service ended before it answered".into()),
        }
    };
    println!("The assistant is running.");
    for s in &status.servers {
        let state = match s.state {
            ServerState::Starting => "starting",
            ServerState::Ready => "ready",
            ServerState::Restarting => "starting again",
            ServerState::Failed => "stopped after two failures",
            ServerState::Stopped => "stopped",
        };
        let memory = s
            .memory_kib
            .map_or_else(String::new, |k| format!(", {} MiB of memory", k / 1024));
        println!("  {} model: {} ({state}{memory})", s.name, s.model);
    }
    // this command is one of the front ends counted
    println!(
        "  front ends connected: {}, conversations: {}",
        status.clients.saturating_sub(1),
        status.conversations
    );
    println!("  debug record: {}", status.debug);
    match status.idle_stop_seconds {
        0 => println!("  it runs until `assistant stop`"),
        n => println!("  it stops by itself after {n} seconds without a message"),
    }
    Ok(0)
}

/// The subcommands of this file; `None` for any other first word. `engines` makes the
/// conversations of `serve`.
pub fn run_command(args: &[String], engines: Engines<'_>) -> Option<i32> {
    let rest = args.get(1..).unwrap_or_default();
    let done = match args.first().map(String::as_str)? {
        "start" => start(rest),
        "stop" => stop(rest),
        "status" => status(rest),
        "serve" => serve(rest, engines),
        "models" => crate::models::run(rest),
        _ => return None,
    };
    Some(done.unwrap_or_else(|e| {
        eprintln!("{e}");
        2
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_model_is_taken_from_the_named_folder_then_the_users_then_the_systems() {
        let folders = model_folders(
            Some(Path::new("/named")),
            Some(PathBuf::from("/home/ada/.local/share")),
        );
        let shown: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
        assert_eq!(
            shown,
            [
                "/named",
                "/home/ada/.local/share/feralos-assistant/models",
                SYSTEM_MODELS
            ]
        );
        let missing = find_model(&folders, CHAT_MODEL).unwrap_err();
        assert!(
            missing.contains("chat.gguf") && missing.contains("/named"),
            "{missing}"
        );
    }

    #[test]
    fn the_options_are_read_and_an_unknown_one_is_refused() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let o = options(&args(&[
            "--socket",
            "/run/x.sock",
            "--idle-seconds",
            "0",
            "--no-model-servers",
        ]))
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            (o.socket, o.idle_seconds, o.model_servers),
            (PathBuf::from("/run/x.sock"), Some(0), false)
        );
        assert!(options(&args(&["--socket", "/x", "--idle-seconds", "soon"])).is_err());
        assert!(options(&args(&["--socket", "/x", "--forever"])).is_err());
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fa-{}-l{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_second_start_keeps_what_the_first_wrote_in_the_log() {
        let d = folder("log");
        let path = d.join("service.log");
        let mut first = open_log(&path).unwrap();
        writeln!(first, "service: starts").unwrap();
        // the start that lost the race opens the same log, and the winner goes on writing
        let _second = open_log(&path).unwrap();
        writeln!(first, "service: listening").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "service: starts\nservice: listening\n"
        );
        // a log past the limit is emptied at the next start, so it does not grow without end
        first.set_len(0).unwrap();
        first
            .write_all(&vec![b'x'; LOG_LIMIT as usize + 1])
            .unwrap();
        open_log(&path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_start_that_lost_waits_for_the_winner_while_its_lock_is_held() {
        let d = folder("wait");
        let lock = d.join("service.lock");
        let held = std::fs::File::create(&lock).unwrap();
        held.lock().unwrap();
        assert!(lock_held(&lock));
        // the winner listens on the fourth try: the wait asks until then and no longer
        let mut asked = 0;
        let connected = wait_for_winner(&lock, || {
            asked += 1;
            if asked < 4 {
                Err("not yet".to_string())
            } else {
                Ok(asked)
            }
        });
        assert_eq!(connected, Ok(4));
        // the winner died: its lock is let go, and the wait ends with the last refusal
        drop(held);
        assert!(!lock_held(&lock));
        let mut asked = 0;
        let ended = wait_for_winner(&lock, || -> Result<(), String> {
            asked += 1;
            Err("refused".to_string())
        });
        assert_eq!((ended, asked), (Err("refused".to_string()), 1));
        // no lock file at all is no winner
        assert!(!lock_held(&d.join("none.lock")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
