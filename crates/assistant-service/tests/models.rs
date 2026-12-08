//! The model files: `models.toml`, the check of a file against it, and the download that resumes.
//! The web server here is a stand-in on the loopback, started by the test; nothing touches the
//! network. Every wait is for a message of that server, none is for time.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use assistant_service::models::{
    check_folders, fetch_entry, fetch_entry_limited, parse, verify, verify_cached, Entry, Fetched,
    Limits,
};
use sha2::{Digest, Sha256};
use std::time::Duration;

const PAYLOAD: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz-the-bytes-of-a-model-file";

fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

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
    let d = std::env::temp_dir().join(format!("fa-{}-m{test}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

fn entry(url: Option<String>) -> Entry {
    Entry {
        name: "chat.gguf".into(),
        file: "Model.Q4.gguf".into(),
        size_bytes: PAYLOAD.len() as u64,
        sha256: hex(PAYLOAD),
        url,
    }
}

/// A web server on the loopback: serves `body`, honours `Range: bytes=N-`, and can cut its first
/// answer short (the header says the whole length, the body stops half way).
struct Web {
    url: String,
    /// The start of the range of each request, in order (`None`: no range asked).
    requests: Arc<Mutex<Vec<Option<u64>>>>,
}

fn web(body: &'static [u8], cut_first: bool, honours_range: bool) -> Web {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(stream) = stream else { return };
            let range = read_head(&stream);
            seen.lock().unwrap().push(range);
            let from = if honours_range { range.unwrap_or(0) } else { 0 } as usize;
            let mut out = stream;
            let (status, extra) = if from > 0 {
                (
                    "206 Partial Content",
                    format!(
                        "Content-Range: bytes {from}-{}/{}\r\n",
                        body.len() - 1,
                        body.len()
                    ),
                )
            } else {
                ("200 OK", String::new())
            };
            let part = &body[from..];
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                part.len()
            );
            let sent = if cut_first && n == 0 {
                part.len() / 2
            } else {
                part.len()
            };
            let _ = out.write_all(head.as_bytes());
            let _ = out.write_all(&part[..sent]);
            let _ = out.flush();
            // the stream is dropped here: a cut answer ends before its length
        }
    });
    Web { url, requests }
}

fn read_head(stream: &TcpStream) -> Option<u64> {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut range = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            return range;
        }
        if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            range = r.trim().trim_end_matches('-').parse().ok();
        }
    }
}

#[test]
fn the_manifest_of_the_package_is_read_with_its_two_files() {
    let entries = parse(include_str!("../../../packaging/models.toml")).unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["chat.gguf", "embedding.gguf"]);
    // every file has an https address pinned to one commit, so a released package never sees it change
    assert!(entries.iter().all(|e| e.size_bytes > 0
        && e.sha256.len() == 64
        && e.url.as_deref().is_some_and(|u| u.starts_with(
            "https://huggingface.co/mozempk/feralos-assistant-models/resolve/e4f34a23bad7261f819bf385da8da39e8116f8b2/"
        ) && u.ends_with(&e.file))));
    assert!(
        parse("[[model]]\nname = \"x\"\n").is_err(),
        "a file without its hash"
    );
}

#[test]
fn a_file_with_another_hash_a_short_file_and_a_missing_file_are_each_named_with_the_fix() {
    let d = folder("check");
    let e = entry(None);
    let path = d.join("chat.gguf");

    std::fs::write(&path, PAYLOAD).unwrap();
    assert_eq!(verify(&e, &path), Ok(()));
    assert!(check_folders(std::slice::from_ref(&e), std::slice::from_ref(&*d)).is_empty());

    // the same size, other bytes
    let mut other = PAYLOAD.to_vec();
    other[3] ^= 1;
    std::fs::write(&path, &other).unwrap();
    let wrong = verify(&e, &path).unwrap_err();
    assert!(
        wrong.contains("chat.gguf")
            && wrong.contains("SHA-256")
            && wrong.contains("assistant models fetch"),
        "{wrong}"
    );

    // a short file: said by its size, without reading it
    std::fs::write(&path, &PAYLOAD[..10]).unwrap();
    let short = verify(&e, &path).unwrap_err();
    assert!(
        short.contains("10 bytes")
            && short.contains(&PAYLOAD.len().to_string())
            && short.contains("assistant models fetch"),
        "{short}"
    );

    // a missing file, from the folders asked
    std::fs::remove_file(&path).unwrap();
    let missing = check_folders(&[e], std::slice::from_ref(&*d));
    assert_eq!(missing.len(), 1);
    assert!(
        missing[0].contains("chat.gguf") && missing[0].contains("assistant models fetch"),
        "{missing:?}"
    );
}

#[test]
fn an_interrupted_download_leaves_no_file_under_the_real_name_and_resumes() {
    let d = folder("resume");
    let server = web(PAYLOAD, true, true);
    let e = entry(Some(server.url.clone()));

    let first = fetch_entry(&e, &d, true).unwrap_err();
    assert!(first.contains("again"), "{first}");
    assert!(
        !d.join("chat.gguf").exists(),
        "a half file never has the real name"
    );
    let part = std::fs::metadata(d.join("chat.gguf.part")).unwrap().len();
    assert!(part > 0 && part < PAYLOAD.len() as u64, "{part}");

    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    assert!(!d.join("chat.gguf.part").exists());
    // the second request asked for the rest only
    assert_eq!(*server.requests.lock().unwrap(), [None, Some(part)]);

    // a file that is right is left alone: no request at all
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Already));
    assert_eq!(server.requests.lock().unwrap().len(), 2);
}

#[test]
fn a_server_that_ignores_the_range_gives_the_whole_file_again() {
    let d = folder("norange");
    let server = web(PAYLOAD, false, false);
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf.part"), &PAYLOAD[..7]).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
}

#[test]
fn a_download_with_the_wrong_hash_is_thrown_away_and_a_wrong_file_in_place_is_not_replaced() {
    let d = folder("bad");
    static OTHER: &[u8] = b"9876543210ABCDEFGHIJKLMNOPQRSTUVWXYZ-the-bytes-of-another-file";
    assert_eq!(OTHER.len(), PAYLOAD.len());
    let server = web(OTHER, false, true);
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf"), b"an old file").unwrap();

    let refused = fetch_entry(&e, &d, true).unwrap_err();
    assert!(refused.contains("SHA-256"), "{refused}");
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), b"an old file");
    assert!(
        !d.join("chat.gguf.part").exists(),
        "bad bytes are not kept to be resumed"
    );
}

#[test]
fn an_address_that_is_not_https_is_refused_before_any_request() {
    let d = folder("plain");
    let server = web(PAYLOAD, false, true);
    let e = entry(Some(server.url.clone()));
    let refused = fetch_entry(&e, &d, false).unwrap_err();
    assert!(refused.contains("https"), "{refused}");
    assert!(server.requests.lock().unwrap().is_empty());
    assert!(
        std::fs::read_dir(&*d).unwrap().next().is_none(),
        "nothing was written"
    );

    // no address at all: said, not guessed
    let none = fetch_entry(&entry(None), &d, false).unwrap_err();
    assert!(
        none.contains("no address") && none.contains("chat.gguf"),
        "{none}"
    );
}

/// A web server of the test's own making: `answer` gets the number of the request, the stream
/// and the start of the range asked, and writes whatever it wants.
fn raw(answer: impl Fn(usize, TcpStream, Option<u64>) + Send + 'static) -> Web {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(stream) = stream else { return };
            let range = read_head(&stream);
            seen.lock().unwrap().push(range);
            answer(n, stream, range);
        }
    });
    Web { url, requests }
}

fn small_entry(url: String) -> Entry {
    Entry {
        size_bytes: 10,
        sha256: hex(b"0123456789"),
        ..entry(Some(url))
    }
}

#[test]
fn a_body_longer_than_the_size_is_stopped_at_one_byte_too_many_and_thrown_away() {
    let d = folder("endless");
    let sent = Arc::new(Mutex::new(0usize));
    let counted = sent.clone();
    let server = raw(move |_, mut out, _| {
        let _ = out.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
        // endless, but not for ever if the client does not stop: 32 MiB at most
        let chunk = [b'x'; 1 << 16];
        while *counted.lock().unwrap() < 32 << 20 && out.write_all(&chunk).is_ok() {
            *counted.lock().unwrap() += chunk.len();
        }
    });
    let e = small_entry(server.url.clone());
    let refused = fetch_entry(&e, &d, true).unwrap_err();
    assert!(refused.contains("more than"), "{refused}");
    assert!(!d.join("chat.gguf.part").exists() && !d.join("chat.gguf").exists());
    // the client stopped reading: far less than the 32 MiB the server was ready to send went
    // into the part file (it is gone, so the check is the server's own count of what it wrote
    // after the client closed, which stops at the socket buffers)
    assert!(
        *sent.lock().unwrap() < 32 << 20,
        "the client read to the end"
    );
}

#[test]
fn a_name_that_is_not_one_plain_file_name_is_refused_in_the_manifest() {
    for bad in [
        "../outside.gguf",
        "/etc/passwd",
        "a/b.gguf",
        "..",
        ".",
        "",
        "x/",
    ] {
        let text = format!(
            "[[model]]\nname = {bad:?}\nfile = \"f\"\nsize_bytes = 1\nsha256 = \"{}\"\n",
            hex(b"x")
        );
        let refused = parse(&text).unwrap_err();
        assert!(refused.contains("plain file name"), "{bad:?}: {refused}");
    }
}

#[test]
fn a_part_file_that_is_a_link_is_refused_and_its_target_is_left_alone() {
    let d = folder("link");
    let server = web(PAYLOAD, false, true);
    let e = entry(Some(server.url.clone()));
    let target = d.join("victim");
    std::fs::write(&target, b"keep me").unwrap();
    std::os::unix::fs::symlink(&target, d.join("chat.gguf.part")).unwrap();
    let refused = fetch_entry(&e, &d, true).unwrap_err();
    assert!(refused.contains("not a plain file"), "{refused}");
    assert_eq!(std::fs::read(&target).unwrap(), b"keep me");
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn a_download_that_goes_quiet_is_stopped_after_the_idle_time_and_keeps_its_bytes() {
    let d = folder("idle");
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = Mutex::new(held);
    let server = raw(move |_, mut out, _| {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            PAYLOAD.len()
        );
        let _ = out.write_all(head.as_bytes());
        let _ = out.write_all(&PAYLOAD[..5]);
        let _ = out.flush();
        // quiet: the connection stays open until the test lets go
        let _ = held.lock().unwrap().recv();
    });
    let e = entry(Some(server.url.clone()));
    let stopped = fetch_entry_limited(&e, &d, true, quick()).unwrap_err();
    assert!(stopped.contains("5 bytes kept"), "{stopped}");
    assert_eq!(
        std::fs::read(d.join("chat.gguf.part")).unwrap(),
        &PAYLOAD[..5]
    );
    drop(release);
}

#[test]
fn a_part_file_that_is_already_the_whole_file_is_put_in_place_without_a_request() {
    let d = folder("whole");
    let server = web(PAYLOAD, false, true);
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf.part"), PAYLOAD).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    assert!(
        server.requests.lock().unwrap().is_empty(),
        "nothing was asked"
    );

    // the whole size but other bytes: dropped and fetched again, not kept
    std::fs::remove_file(d.join("chat.gguf")).unwrap();
    let mut other = PAYLOAD.to_vec();
    other[0] ^= 1;
    std::fs::write(d.join("chat.gguf.part"), &other).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    assert_eq!(*server.requests.lock().unwrap(), [None]);
}

#[test]
fn a_partial_answer_that_starts_at_another_byte_is_not_appended() {
    let d = folder("badrange");
    let server = raw(|_, mut out, range| {
        // asked from 7, answers with the bytes from 0 under a 206: appended, they would corrupt
        let (status, from) = if range.is_some() {
            ("206 Partial Content", 0)
        } else {
            ("200 OK", 0)
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nConnection: close\r\n\r\n",
            PAYLOAD.len(),
            PAYLOAD.len() - 1,
            PAYLOAD.len()
        );
        let _ = out.write_all(head.as_bytes());
        let _ = out.write_all(PAYLOAD);
    });
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf.part"), &PAYLOAD[..7]).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    assert_eq!(*server.requests.lock().unwrap(), [Some(7), None]);
}

#[test]
fn a_file_that_was_found_right_is_not_hashed_again_until_it_changes() {
    let d = folder("cached");
    let e = entry(None);
    let path = d.join("chat.gguf");
    std::fs::write(&path, PAYLOAD).unwrap();
    let said = Mutex::new(Vec::<String>::new());
    let say = |l: &str| said.lock().unwrap().push(l.to_string());

    verify_cached(&e, &path, Some(&d), &say).unwrap();
    assert_eq!(
        said.lock().unwrap().len(),
        1,
        "the first start hashes and says so"
    );
    assert!(said.lock().unwrap()[0].contains("checking model files"));
    verify_cached(&e, &path, Some(&d), &say).unwrap();
    assert_eq!(said.lock().unwrap().len(), 1, "the second start does not");

    // a changed file (other bytes, same size) is hashed again and refused
    let mut other = PAYLOAD.to_vec();
    other[3] ^= 1;
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, &other).unwrap();
    let wrong = verify_cached(&e, &path, Some(&d), &say).unwrap_err();
    assert!(wrong.contains("SHA-256"), "{wrong}");
    assert_eq!(said.lock().unwrap().len(), 2);

    // a wrong size is said without a hash and without the progress line
    std::fs::write(&path, &PAYLOAD[..10]).unwrap();
    assert!(verify_cached(&e, &path, Some(&d), &say)
        .unwrap_err()
        .contains("10 bytes"));
    assert_eq!(said.lock().unwrap().len(), 2);
}

fn answering(status: &'static str) -> Web {
    raw(move |_, mut out, _| {
        let _ = out.write_all(
            format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        );
    })
}

#[test]
fn a_server_that_accepts_and_says_nothing_is_stopped_after_the_idle_time() {
    let d = folder("silent");
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = Mutex::new(held);
    // quiet before its header: the connection stays open until the test lets go
    let server = raw(move |_, _out, _| {
        let _ = held.lock().unwrap().recv();
    });
    let e = entry(Some(server.url.clone()));
    let stopped = fetch_entry_limited(&e, &d, true, quick()).unwrap_err();
    assert!(stopped.contains("did not answer"), "{stopped}");
    assert!(!d.join("chat.gguf").exists());
    drop(release);
}

#[test]
fn a_refused_range_starts_the_file_over() {
    let d = folder("range416");
    let server = raw(|_, mut out, range| {
        if range.is_some() {
            let _ = out.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        } else {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                PAYLOAD.len()
            );
            let _ = out.write_all(head.as_bytes());
            let _ = out.write_all(PAYLOAD);
        }
    });
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf.part"), &PAYLOAD[..7]).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    assert_eq!(*server.requests.lock().unwrap(), [Some(7), None]);
}

#[test]
fn a_hash_that_is_not_64_hex_digits_is_refused_in_the_manifest() {
    for bad in ["abc", &"g".repeat(64), &"a".repeat(65)] {
        let text =
            format!("[[model]]\nname = \"x\"\nfile = \"f\"\nsize_bytes = 1\nsha256 = \"{bad}\"\n");
        assert!(parse(&text).unwrap_err().contains("64 hex digits"), "{bad}");
    }
}

#[test]
fn a_part_file_larger_than_the_file_is_dropped_and_the_file_fetched_from_the_start() {
    let d = folder("bigpart");
    let server = web(PAYLOAD, false, true);
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf.part"), [PAYLOAD, b"extra"].concat()).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    assert_eq!(*server.requests.lock().unwrap(), [None]);
}

#[test]
fn an_answer_that_is_not_a_file_is_named_and_leaves_no_part_file() {
    for status in [
        "404 Not Found",
        "500 Internal Server Error",
        "206 Partial Content",
    ] {
        let d = folder("status");
        let server = answering(status);
        let e = entry(Some(server.url.clone()));
        let refused = fetch_entry(&e, &d, true).unwrap_err();
        assert!(
            refused.contains(&format!("answered {}", &status[..3])),
            "{refused}"
        );
        assert!(
            std::fs::read_dir(&*d).unwrap().next().is_none(),
            "{status}: nothing written"
        );
    }
}

#[test]
fn a_part_path_that_is_a_folder_is_refused() {
    let d = folder("partdir");
    let server = web(PAYLOAD, false, true);
    let e = entry(Some(server.url.clone()));
    std::fs::create_dir(d.join("chat.gguf.part")).unwrap();
    let refused = fetch_entry(&e, &d, true).unwrap_err();
    assert!(refused.contains("not a plain file"), "{refused}");
    assert!(server.requests.lock().unwrap().is_empty());
}

/// Short limits for a test: quiet for 300 ms stops a download; the pace is not looked at.
fn quick() -> Limits {
    Limits {
        idle: Duration::from_millis(300),
        window: Duration::from_secs(3600),
        min_bytes_per_second: 0,
    }
}

#[test]
fn a_server_that_sends_a_byte_now_and_then_is_stopped_for_being_too_slow() {
    let d = folder("slow");
    let server = raw(|_, mut out, _| {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            PAYLOAD.len()
        );
        let _ = out.write_all(head.as_bytes());
        // one byte every 20 ms: never quiet for the idle time, until the client has gone
        for byte in PAYLOAD.iter().take(PAYLOAD.len() - 1) {
            if out.write_all(&[*byte]).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = std::io::Read::read(&mut out, &mut [0u8; 1]);
    });
    let e = entry(Some(server.url.clone()));
    let limits = Limits {
        idle: Duration::from_secs(30),
        window: Duration::from_millis(200),
        min_bytes_per_second: 1000,
    };
    let stopped = fetch_entry_limited(&e, &d, true, limits).unwrap_err();
    assert!(
        stopped.contains("too slow") && stopped.contains("bytes kept"),
        "{stopped}"
    );
    assert!(
        d.join("chat.gguf.part").exists(),
        "the bytes kept stay for the next fetch"
    );
}

#[test]
fn a_check_record_that_others_could_have_written_is_not_believed() {
    use std::os::unix::fs::PermissionsExt;
    let d = folder("forged");
    let e = entry(None);
    let path = d.join("chat.gguf");
    let mut other = PAYLOAD.to_vec();
    other[3] ^= 1;
    std::fs::write(&path, &other).unwrap();
    let said = |_: &str| {};
    // a record that names the wrong file as checked, as an attacker's would
    let stamp = {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(&path).unwrap();
        format!(
            "{} {} {}.{} {} {}",
            path.display(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ino(),
            e.sha256
        )
    };
    let record = d.join("chat.gguf.checked");
    std::fs::write(&record, &stamp).unwrap();
    // written by this user and closed to others, this record would be believed: the control
    std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(verify_cached(&e, &path, Some(&d), &said), Ok(()));
    // open to others, the same record is not
    std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o666)).unwrap();
    let wrong = verify_cached(&e, &path, Some(&d), &said).unwrap_err();
    assert!(wrong.contains("SHA-256"), "{wrong}");
    // a link in its place is not followed
    std::fs::remove_file(&record).unwrap();
    std::fs::write(d.join("elsewhere"), &stamp).unwrap();
    std::os::unix::fs::symlink(d.join("elsewhere"), &record).unwrap();
    assert!(verify_cached(&e, &path, Some(&d), &said).is_err());
    // no state folder: nothing is believed
    assert!(verify_cached(&e, &path, None, &said).is_err());
}
