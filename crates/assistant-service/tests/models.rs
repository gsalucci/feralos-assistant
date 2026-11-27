//! The model files: `models.toml`, the check of a file against it, and the download that resumes.
//! The web server here is a stand-in on the loopback, started by the test; nothing touches the
//! network. Every wait is for a message of that server, none is for time.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use assistant_service::models::{check_folders, fetch_entry, parse, verify, Entry, Fetched};
use sha2::{Digest, Sha256};

const PAYLOAD: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz-the-bytes-of-a-model-file";

fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn folder(test: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fa-{}-m{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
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
    assert!(entries
        .iter()
        .all(|e| e.size_bytes > 0 && e.sha256.len() == 64 && e.url.is_none()));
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
    assert!(check_folders(std::slice::from_ref(&e), std::slice::from_ref(&d)).is_empty());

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
    let missing = check_folders(&[e], std::slice::from_ref(&d));
    assert_eq!(missing.len(), 1);
    assert!(
        missing[0].contains("chat.gguf") && missing[0].contains("assistant models fetch"),
        "{missing:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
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
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_server_that_ignores_the_range_gives_the_whole_file_again() {
    let d = folder("norange");
    let server = web(PAYLOAD, false, false);
    let e = entry(Some(server.url.clone()));
    std::fs::write(d.join("chat.gguf.part"), &PAYLOAD[..7]).unwrap();
    assert_eq!(fetch_entry(&e, &d, true), Ok(Fetched::Downloaded));
    assert_eq!(std::fs::read(d.join("chat.gguf")).unwrap(), PAYLOAD);
    let _ = std::fs::remove_dir_all(&d);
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
    let _ = std::fs::remove_dir_all(&d);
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
        std::fs::read_dir(&d).unwrap().next().is_none(),
        "nothing was written"
    );

    // no address at all: said, not guessed
    let none = fetch_entry(&entry(None), &d, false).unwrap_err();
    assert!(
        none.contains("no address") && none.contains("chat.gguf"),
        "{none}"
    );
    let _ = std::fs::remove_dir_all(&d);
}
