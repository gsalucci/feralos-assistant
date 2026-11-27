//! The model servers closed to everyone but the service: socket files in the service's folder, a
//! key, and the servers a killed service leaves behind found and ended at the next start.
//! `docs/designs/launcher-and-windows.md`, step 9. Every wait is for a message, an exit or a
//! line of output; none is for time.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use assistant_service::serve::{bind, run, Config, FakeEngine};
use assistant_service::supervise::{llama_server, reap_leftovers, Probe, Spec, READY_MARKER};
use assistant_service::unix;
use serde_json::{json, Value};

fn folder(test: &str) -> PathBuf {
    // short: a socket path is at most 107 bytes
    let d = std::env::temp_dir().join(format!("fa-{}-c{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_model_server_is_started_on_a_socket_file_with_a_key_file_and_no_port() {
    let spec = llama_server(
        "chat",
        Path::new("/usr/bin/llama-server"),
        Path::new("/models/chat.gguf"),
        &["-c".to_string(), "4096".to_string()],
        4,
        Path::new("/run/user/1000/feralos-assistant/chat.sock"),
        Path::new("/run/user/1000/feralos-assistant/model.key"),
    );
    assert_eq!(
        spec.args.join(" "),
        "-m /models/chat.gguf -t 4 -c 4096 --device none --host /run/user/1000/feralos-assistant/chat.sock \
         --api-key-file /run/user/1000/feralos-assistant/model.key"
    );
    assert!(!spec.args.iter().any(|a| a == "--port"));
    assert_eq!(
        spec.socket.as_deref(),
        Some(Path::new("/run/user/1000/feralos-assistant/chat.sock"))
    );
}

/// A stand-in model server on a socket file: answers one request per connection, `GET /health`
/// with 200, and a post with what the test asks for; says what it was sent.
fn web_on(socket: &Path, key: &'static str) -> std::thread::JoinHandle<()> {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                head += &line;
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).unwrap();
            let first = head.lines().next().unwrap_or_default().to_string();
            let authorised = head.contains(&format!("Authorization: Bearer {key}"));
            let reply = if first.starts_with("GET /health") {
                (200, "{\"status\":\"ok\"}".to_string())
            } else if !authorised {
                (401, "{\"error\":\"no key\"}".to_string())
            } else {
                (
                    200,
                    json!({ "got": String::from_utf8_lossy(&body) }).to_string(),
                )
            };
            // chunked on purpose: llama-server's long answers are
            let text = format!(
                "HTTP/1.1 {} X\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                reply.0,
                reply.1.len(),
                reply.1
            );
            let _ = stream.write_all(text.as_bytes());
        }
    })
}

#[test]
fn a_request_goes_over_the_socket_file_with_the_key_and_a_wrong_or_missing_key_is_refused() {
    let d = folder("http");
    let socket = d.join("chat.sock");
    let _server = web_on(&socket, "s3cret");
    let limit = Duration::from_secs(10);

    // the health address needs no key
    let health = unix::request(&socket, "GET", "/health", None, None, limit).unwrap();
    assert_eq!(health.0, 200);

    std::fs::write(d.join(unix::KEY_FILE), "s3cret\n").unwrap();
    let endpoint = unix::endpoint(&socket);
    assert_eq!(endpoint, format!("unix://{}", socket.display()));
    let answer: Value =
        unix::post_json(&endpoint, "/v1/embeddings", &json!({"input": ["a"]}), limit).unwrap();
    assert_eq!(answer["got"], "{\"input\":[\"a\"]}");

    std::fs::write(d.join(unix::KEY_FILE), "another\n").unwrap();
    let refused = unix::post_json(&endpoint, "/v1/embeddings", &json!({}), limit).unwrap_err();
    assert!(refused.contains("401"), "{refused}");

    // an address that is not a socket file is not this client's
    assert!(unix::socket_of("http://127.0.0.1:8080").is_none());
    assert_eq!(unix::socket_of(&endpoint), Some(socket.clone()));
    // no server behind the path: said, not hung
    std::fs::remove_file(&socket).unwrap();
    assert!(unix::request(&socket, "GET", "/health", None, None, limit).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

/// A process that stands for a model server: its command line holds `--host <socket>`.
fn standin(socket: &Path) -> Child {
    Command::new("/bin/sh")
        .args(["-c", "while :; do sleep 1; done", "sh", "--host"])
        .arg(socket)
        .stdin(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_leftover_server_is_ended_only_when_its_command_line_is_the_one_recorded() {
    let d = folder("reap");
    let (chat, other) = (d.join("chat.sock"), d.join("embedding.sock"));

    // a leftover: recorded, and its command line names the socket: ended
    let mut left = standin(&chat);
    std::fs::write(chat.with_extension("pid"), left.id().to_string()).unwrap();
    // a process that is not a model server of this service: its number was reused, say
    let mut innocent = Command::new("/bin/sh")
        .args(["-c", "while :; do sleep 1; done"])
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    std::fs::write(other.with_extension("pid"), innocent.id().to_string()).unwrap();

    let said = reap_leftovers(&[chat.clone(), other.clone()]);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].contains("ended") && said[0].contains("chat"),
        "{said:?}"
    );
    assert!(said[1].contains("not a model server"), "{said:?}");
    let status = left.wait().unwrap();
    assert!(!status.success(), "the leftover was killed: {status}");
    assert!(
        innocent.try_wait().unwrap().is_none(),
        "a process that does not match is never signalled"
    );
    assert!(!chat.with_extension("pid").exists() && !other.with_extension("pid").exists());
    innocent.kill().unwrap();
    innocent.wait().unwrap();

    // a record of a process that is gone, or of nonsense, is dropped quietly
    std::fs::write(chat.with_extension("pid"), "4194999").unwrap();
    std::fs::write(other.with_extension("pid"), "not a number").unwrap();
    assert!(reap_leftovers(&[chat.clone(), other.clone()]).is_empty());
    assert!(!chat.with_extension("pid").exists() && !other.with_extension("pid").exists());
    let _ = std::fs::remove_dir_all(&d);
}

// ---- the kill signal on the service, then a new start -------------------------------------

const HELPER: &str = "FA_CLOSED_SERVERS_HELPER";

/// Not a test: the service of `a_service_killed_...`, run as a process of its own when the
/// variable names its folder. Two stand-in servers; the health check says each one is up on the
/// output, which is what the test waits on.
#[test]
fn service_helper() {
    let Some(d) = std::env::var_os(HELPER).map(PathBuf::from) else {
        return;
    };
    let bound = bind(&d.join("s.sock")).unwrap();
    let servers = ["chat", "embedding"]
        .into_iter()
        .map(|name| {
            let socket = d.join(format!("{name}.sock"));
            let script =
                "echo 'srv  server_on_li: listening on unix://stand-in'; while :; do sleep 1; done";
            let spec = Spec {
                name: name.into(),
                model: format!("{name}.gguf"),
                program: "/bin/sh".into(),
                args: vec![
                    "-c".into(),
                    script.into(),
                    "sh".into(),
                    "--host".into(),
                    socket.display().to_string(),
                ],
                ready_marker: READY_MARKER.into(),
                socket: Some(socket),
            };
            let probe: Probe = Box::new(move || {
                println!("up {name}");
                let _ = std::io::stdout().flush();
                Ok(())
            });
            (spec, probe)
        })
        .collect();
    let config = Config {
        idle: None,
        servers,
        factory: FakeEngine::factory(),
    };
    run(bound, config, |_| {});
}

/// The processes that run `--host <socket>`, by the command line the kernel holds (a process
/// that has ended and waits to be collected has none, so it is not counted).
fn running_on(socket: &Path) -> Vec<u32> {
    let want = socket.display().to_string();
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|c| c.split(|b| *b == 0).any(|a| a == want.as_bytes()))
        })
        .collect()
}

fn start_service(d: &Path) -> (Child, Vec<u32>) {
    let mut service = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "service_helper",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(HELPER, d)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut up = Vec::new();
    for line in BufReader::new(service.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        // libtest has written "test service_helper ... " on the same line
        if line.ends_with("up chat") || line.ends_with("up embedding") {
            up.push(line);
        }
        if up.len() == 2 {
            break;
        }
    }
    assert_eq!(up.len(), 2, "both servers came up: {up:?}");
    let pids = ["chat", "embedding"]
        .iter()
        .flat_map(|n| running_on(&d.join(format!("{n}.sock"))))
        .collect();
    (service, pids)
}

/// Ends whatever the test started, by process number.
struct Cleanup(PathBuf, Vec<Child>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for c in &mut self.1 {
            let _ = c.kill();
            let _ = c.wait();
        }
        for n in ["chat", "embedding"] {
            for pid in running_on(&self.0.join(format!("{n}.sock"))) {
                let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
            }
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_service_killed_with_the_kill_signal_leaves_servers_that_the_next_start_ends() {
    let d = folder("kill");
    let mut cleanup = Cleanup(d.clone(), Vec::new());

    let (mut first, old) = start_service(&d);
    assert_eq!(old.len(), 2, "one pair runs: {old:?}");
    first.kill().unwrap(); // the kill signal: the service cannot end its servers
    first.wait().unwrap();
    assert_eq!(
        old.iter()
            .filter(|p| std::fs::read(format!("/proc/{p}/cmdline")).is_ok_and(|c| !c.is_empty()))
            .count(),
        2,
        "the servers outlive the killed service"
    );

    let (second, now) = start_service(&d);
    cleanup.1.push(second);
    assert_eq!(now.len(), 2, "one pair runs, not two: {now:?}");
    assert!(
        now.iter().all(|p| !old.contains(p)),
        "the old pair is gone: old {old:?} now {now:?}"
    );
}
