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

/// A test folder that goes away with the test, also when the test fails.
struct Dir(PathBuf);

impl std::ops::Deref for Dir {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder(test: &str) -> Dir {
    // short: a socket path is at most 107 bytes
    let d = std::env::temp_dir().join(format!("fa-{}-c{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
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
}

/// What a stand-in process runs: until its parent is gone, so that no stand-in outlives the test
/// that started it, whether the test ends, panics or is killed.
const UNTIL_PARENT_GONE: &str = "p=$PPID; while kill -0 $p 2>/dev/null; do sleep 1; done";

/// A child process that is ended and collected when it goes out of scope (a test that panics too).
struct Guarded(Child);

impl std::ops::Deref for Guarded {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl std::ops::DerefMut for Guarded {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Guarded {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A process that stands for a model server: its command line holds `--host <socket>`.
fn standin(socket: &Path) -> Guarded {
    let child = Guarded(
        Command::new("/bin/sh")
            .args(["-c", UNTIL_PARENT_GONE, "sh", "--host"])
            .arg(socket)
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // until the program is started its command line is the test's own: wait for the real one
    let want = socket.as_os_str().as_encoded_bytes();
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while !std::fs::read(format!("/proc/{}/cmdline", child.id()))
        .is_ok_and(|c| c.split(|b| *b == 0).any(|a| a == want))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the stand-in never started"
        );
        std::thread::yield_now();
    }
    child
}

#[test]
fn a_leftover_server_is_ended_only_when_its_command_line_is_the_one_recorded() {
    let d = folder("reap");
    let (chat, other) = (d.join("chat.sock"), d.join("embedding.sock"));

    // a leftover: recorded, and its command line names the socket: ended
    let mut left = standin(&chat);
    std::fs::write(chat.with_extension("pid"), left.id().to_string()).unwrap();
    // a process that is not a model server of this service: its number was reused, say
    let mut innocent = Guarded(
        Command::new("/bin/sh")
            .args(["-c", UNTIL_PARENT_GONE])
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    );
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
            let script = format!(
                "echo 'srv  server_on_li: listening on unix://stand-in'; {UNTIL_PARENT_GONE}"
            );
            let spec = Spec {
                name: name.into(),
                model: format!("{name}.gguf"),
                program: "/bin/sh".into(),
                args: vec![
                    "-c".into(),
                    script,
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
        debug: assistant_service::debug::Recorder::off(),
    };
    run(bound, config, |_| {});
}

/// The processes that run `--host <socket>`, by the command line the kernel holds (a process
/// that has ended and waits to be collected has none, so it is not counted). A child that a
/// stand-in has forked and not yet replaced (the shell's `sleep`) still holds its parent's
/// command line: it is not another server, so a process whose parent is also in the list is left out.
fn running_on(socket: &Path) -> Vec<u32> {
    let want = socket.display().to_string();
    let all: Vec<u32> = std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|c| c.split(|b| *b == 0).any(|a| a == want.as_bytes()))
        })
        .collect();
    let parent = |pid: u32| -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // the name in parentheses may hold spaces: the fields start after its last parenthesis
        stat.rsplit_once(") ")?.1.split(' ').nth(1)?.parse().ok()
    };
    all.iter()
        .copied()
        .filter(|pid| !parent(*pid).is_some_and(|p| all.contains(&p)))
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
    // read on a thread, so that a service that never says it is up fails the test, not hangs it
    let (lines, heard) = std::sync::mpsc::channel();
    let output = service.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                return;
            }
        }
    });
    let mut up = Vec::new();
    while up.len() < 2 {
        let Ok(line) = heard.recv_timeout(Duration::from_secs(60)) else {
            break;
        };
        // libtest has written "test service_helper ... " on the same line
        if line.ends_with("up chat") || line.ends_with("up embedding") {
            up.push(line);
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

/// A server that answers each connection with what `act` writes, then holds it open until the
/// client closes it (a failed write ends `act`'s loop).
fn talker(socket: &Path, act: impl Fn(&mut std::os::unix::net::UnixStream) + Send + 'static) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            // the request's header is read first: a server that closes on an unread request resets
            let mut tail = Vec::new();
            while !tail.ends_with(b"\r\n\r\n") {
                let mut one = [0u8; 1];
                if stream.read(&mut one).unwrap_or(0) == 0 {
                    break;
                }
                tail.push(one[0]);
            }
            act(&mut stream);
        }
    });
}

#[test]
fn a_server_that_sends_one_header_line_at_a_time_does_not_keep_the_request_alive() {
    let d = folder("drip");
    let socket = d.join("s.sock");
    talker(&socket, |s| {
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\n");
        // a line every 20 ms, for ever, until the client has gone: under a per-read time limit
        // each line is on time
        while s.write_all(b"X-Drip: 1\r\n").is_ok() {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let failed = unix::request(
        &socket,
        "GET",
        "/health",
        None,
        None,
        Duration::from_millis(300),
    )
    .unwrap_err();
    assert!(
        failed.contains("did not end") || failed.contains("too long"),
        "{failed}"
    );
}

#[test]
fn a_header_without_its_blank_line_is_cut_at_sixty_four_kibibytes() {
    let d = folder("long");
    let socket = d.join("s.sock");
    talker(&socket, |s| {
        let line = format!("X-Fill: {}\r\n", "a".repeat(1000));
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\n");
        // far more than the cap, then silence kept open: the client must not wait for more
        for _ in 0..200 {
            if s.write_all(line.as_bytes()).is_err() {
                return;
            }
        }
        let _ = s.read(&mut [0u8; 1]);
    });
    let failed = unix::request(
        &socket,
        "GET",
        "/health",
        None,
        None,
        Duration::from_secs(60),
    )
    .unwrap_err();
    assert!(failed.contains("too long"), "{failed}");
}

#[test]
fn a_private_file_has_mode_0600_even_where_an_older_one_had_0644_and_a_link_is_not_followed() {
    use std::os::unix::fs::PermissionsExt;
    let d = folder("private");
    let key = d.join("model.key");
    std::fs::write(&key, "old").unwrap();
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
    unix::write_private(&key, "new\n").unwrap();
    assert_eq!(
        std::fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(std::fs::read_to_string(&key).unwrap(), "new\n");

    // a link in its place is replaced, the file it pointed at is not written
    let victim = d.join("victim");
    std::fs::write(&victim, "keep").unwrap();
    std::fs::remove_file(&key).unwrap();
    std::os::unix::fs::symlink(&victim, &key).unwrap();
    unix::write_private(&key, "new\n").unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    assert_eq!(
        std::fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

fn ask(socket: &Path) -> Result<(u16, Vec<u8>), String> {
    unix::request(socket, "GET", "/x", None, None, Duration::from_secs(20))
}

#[test]
fn an_answer_cut_short_too_long_or_badly_chunked_is_an_error_not_a_result() {
    let d = folder("cut");
    let (cut, long, chunks, halfway) = (
        d.join("a.sock"),
        d.join("b.sock"),
        d.join("c.sock"),
        d.join("d.sock"),
    );
    talker(&cut, |s| {
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhello");
    });
    talker(&long, |s| {
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
        // 80 MiB, more than the limit, with no length to say where it ends
        let block = [b'x'; 1 << 20];
        for _ in 0..80 {
            if s.write_all(&block).is_err() {
                return;
            }
        }
    });
    talker(&chunks, |s| {
        let _ = s.write_all(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nhello\r\n0\r\n\r\n",
        );
    });
    talker(&halfway, |s| {
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n");
    });
    assert!(ask(&cut).unwrap_err().contains("bytes of body"));
    assert!(ask(&long).unwrap_err().contains("longer than"));
    assert!(ask(&chunks).unwrap_err().contains("chunks"));
    assert!(ask(&halfway).unwrap_err().contains("chunks"));
}

#[test]
fn a_status_that_is_not_2xx_is_an_error_of_post_json() {
    let d = folder("status");
    let socket = d.join("s.sock");
    talker(&socket, |s| {
        let _ = s.read_exact(&mut [0u8; 2]); // the body "{}"
        let _ = s.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
    });
    let failed = unix::post_json(
        &unix::endpoint(&socket),
        "/v1/x",
        &json!({}),
        Duration::from_secs(20),
    )
    .unwrap_err();
    assert!(failed.contains("500"), "{failed}");
}

#[test]
fn a_server_that_reads_a_little_at_a_time_does_not_stretch_the_write_past_the_limit() {
    let d = folder("slowread");
    let socket = d.join("s.sock");
    talker(&socket, |s| {
        // reads a kilobyte every 20 ms, for ever: every write call of the client makes progress
        let mut one = [0u8; 1024];
        while s.read(&mut one).is_ok_and(|n| n > 0) {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let big = vec![b'x'; 64 << 20];
    let failed = unix::request(
        &socket,
        "POST",
        "/x",
        None,
        Some(&big),
        Duration::from_millis(300),
    )
    .unwrap_err();
    assert!(failed.contains("not taken"), "{failed}");
}

#[test]
fn a_private_file_is_written_whole_under_a_new_name_and_a_stale_new_file_is_no_link_to_follow() {
    let d = folder("whole");
    let victim = d.join("victim");
    std::fs::write(&victim, "keep").unwrap();
    let file = d.join("chat.pid");
    std::os::unix::fs::symlink(&victim, d.join("chat.pid.new")).unwrap();
    unix::write_private(&file, "123").unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "123");
    assert!(
        !d.join("chat.pid.new").exists(),
        "no half file is left beside it"
    );
}

#[test]
fn a_stopped_service_leaves_no_socket_file_key_or_process_record_of_its_servers() {
    let d = folder("ended");
    let bound = bind(&d.join("s.sock")).unwrap();
    std::fs::write(d.join(unix::KEY_FILE), "key\n").unwrap();
    let (up, ready) = std::sync::mpsc::channel::<()>();
    let up = std::sync::Mutex::new(up);
    let socket = d.join("chat.sock");
    // the stand-in makes its socket file as llama-server does, and nothing removes it but the service
    let script = format!(
        ": > \"$2\"; echo 'srv  server_on_li: listening on unix://stand-in'; {UNTIL_PARENT_GONE}"
    );
    let spec = Spec {
        name: "chat".into(),
        model: "chat.gguf".into(),
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            script,
            "sh".into(),
            "--host".into(),
            socket.display().to_string(),
        ],
        ready_marker: READY_MARKER.into(),
        socket: Some(socket.clone()),
    };
    let probe: Probe = Box::new(move || {
        let _ = up.lock().unwrap().send(());
        Ok(())
    });
    let config = Config {
        idle: None,
        servers: vec![(spec, probe)],
        factory: FakeEngine::factory(),
        debug: assistant_service::debug::Recorder::off(),
    };
    let (got, handle) = std::sync::mpsc::channel();
    let service = std::thread::spawn(move || run(bound, config, |h| got.send(h).unwrap()));
    let handle = handle.recv().unwrap();
    ready.recv().unwrap();
    assert!(
        socket.exists() && socket.with_extension("pid").exists(),
        "the server runs"
    );
    handle.stop();
    service.join().unwrap();
    let left: Vec<_> = std::fs::read_dir(&*d)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(
        left.iter().all(|n| n == "service.lock"),
        "left in the folder: {left:?}"
    );
}

/// A listener that never accepts and whose queue holds `backlog` connections.
fn listener_that_never_accepts(path: &Path, backlog: i32) -> rustix::fd::OwnedFd {
    use rustix::net::{bind, listen, socket, AddressFamily, SocketAddrUnix, SocketType};
    let fd = socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap();
    bind(&fd, &SocketAddrUnix::new(path).unwrap()).unwrap();
    listen(&fd, backlog).unwrap();
    fd
}

#[test]
fn a_connect_to_a_listener_whose_queue_is_full_ends_at_the_deadline() {
    use rustix::net::{
        connect, socket_with, AddressFamily, SocketAddrUnix, SocketFlags, SocketType,
    };
    let d = folder("queue");
    let path = d.join("s.sock");
    let _listener = listener_that_never_accepts(&path, 5);
    // fill the queue: connects that do not wait, until one is told to try again
    let address = SocketAddrUnix::new(&path).unwrap();
    let mut held = Vec::new();
    loop {
        let fd = socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::NONBLOCK,
            None,
        )
        .unwrap();
        if connect(&fd, &address).is_err() {
            break;
        }
        held.push(fd);
        assert!(held.len() < 100, "the queue never filled");
    }
    // the request runs on a thread: a request that does not end fails the test, not hangs it
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(unix::request(
            &path,
            "GET",
            "/health",
            None,
            None,
            Duration::from_millis(300),
        ));
    });
    let answer = ended
        .recv_timeout(Duration::from_secs(30))
        .expect("the request did not end");
    let failed = answer.unwrap_err();
    assert!(failed.contains("did not take the connection"), "{failed}");
}

#[test]
fn a_header_that_could_hide_a_cut_answer_is_refused() {
    let d = folder("heads");
    let cases: [(&str, &[u8]); 6] = [
        ("repeated", b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\nhello"),
        ("signed", b"HTTP/1.1 200 OK\r\nContent-Length: +5\r\n\r\nhello"),
        ("overflow", b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999999999999999\r\n\r\nhello"),
        ("empty", b"HTTP/1.1 200 OK\r\nContent-Length:\r\n\r\nhello"),
        ("both", b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n"),
        ("no colon", b"HTTP/1.1 200 OK\r\nbroken line\r\n\r\nhello"),
    ];
    for (name, answer) in cases {
        let socket = d.join(format!("{}.sock", name.replace(' ', "")));
        talker(&socket, move |s| {
            let _ = s.write_all(answer);
        });
        assert!(
            ask(&socket).is_err(),
            "{name}: a header like this was taken"
        );
    }
    // chunked is read as a header value, whole: a word that holds it is not the header
    let fine = d.join("fine.sock");
    talker(&fine, |s| {
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nX-Note: Transfer-Encoding: chunked\r\n\r\nhello");
    });
    assert_eq!(ask(&fine).unwrap().1, b"hello");
    let listed = d.join("listed.sock");
    talker(&listed, |s| {
        let _ = s.write_all(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, Chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
        );
    });
    assert_eq!(ask(&listed).unwrap().1, b"hello");
}

#[test]
fn a_folder_of_the_state_is_tightened_to_this_user_and_a_folder_of_another_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let d = folder("state");
    let open = d.join("state");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
    unix::private_folder(&open).unwrap();
    assert_eq!(
        std::fs::metadata(&open).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // one that is not there is made, with its parents
    let fresh = d.join("a/b");
    unix::private_folder(&fresh).unwrap();
    assert_eq!(
        std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // /usr belongs to the administrator (the check is skipped for the administrator)
    if !rustix::process::geteuid().is_root() {
        let refused = unix::private_folder(Path::new("/usr")).unwrap_err();
        assert!(refused.contains("another user"), "{refused}");
    }
}

#[test]
fn a_process_whose_command_line_changes_after_the_handle_is_held_is_not_signalled() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let d = folder("race");
    let chat = d.join("chat.sock");
    let left = standin(&chat);
    std::fs::write(chat.with_extension("pid"), left.id().to_string()).unwrap();
    // the first read names the socket; the second, made once the process is held, shows another
    // program: its number was reused in between
    let reads = AtomicUsize::new(0);
    let said = assistant_service::supervise::reap_with(std::slice::from_ref(&chat), 30, &|pid| {
        let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        (reads.fetch_add(1, Ordering::SeqCst) == 0).then_some(raw)
    });
    assert!(said.is_empty(), "{said:?}");
    let mut left = left;
    assert!(left.try_wait().unwrap().is_none(), "it was signalled");
}
