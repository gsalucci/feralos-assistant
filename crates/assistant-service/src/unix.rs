//! A small HTTP client for a model server that listens on a socket file
//! (`llama-server --host <path>.sock`, which llama.cpp 1.0.0 supports). The servers are closed
//! to everyone but the service: the socket sits in the service's folder (mode 0700) and every
//! request but the health check carries the key in `KEY_FILE` beside it.
//!
//! An address is `unix:///path/chat.sock`; anything else is for the web client of the caller.
//! One request per connection, `Connection: close`, the answer read to its end.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

/// The file, beside the sockets, that holds the key the servers were started with.
pub const KEY_FILE: &str = "model.key";
/// More than this in one answer is not a model server's.
const ANSWER_LIMIT: u64 = 64 << 20;
/// A header longer than this without its blank line is not a model server's.
const HEADER_LIMIT: usize = 64 << 10;

/// Writes `content` to a new file at `path` that only this user can read, whatever was there.
/// It is written whole to `<path>.new` (made new, no link followed, mode 0600) and renamed over
/// `path`: the mode of the new file holds, a link at `path` is replaced and not followed, and a
/// crash never leaves a cut file under the name.
pub fn write_private(path: &Path, content: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let temp = PathBuf::from(temp);
    match std::fs::remove_file(&temp) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .mode(0o600)
        .open(&temp)
        .and_then(|mut f| f.write_all(content.as_bytes()))
        .and_then(|()| std::fs::rename(&temp, path));
    if made.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    made
}

pub fn endpoint(socket: &Path) -> String {
    format!("unix://{}", socket.display())
}

/// The socket file of an address made by `endpoint`; `None` for any other address.
pub fn socket_of(endpoint: &str) -> Option<PathBuf> {
    endpoint.strip_prefix("unix://").map(PathBuf::from)
}

fn decode_chunked(mut rest: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "the answer's chunks are not well formed".to_string();
    let mut out = Vec::new();
    loop {
        let end = rest.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size = std::str::from_utf8(&rest[..end]).map_err(|_| bad())?;
        let size = usize::from_str_radix(size.split(';').next().unwrap_or_default().trim(), 16)
            .map_err(|_| bad())?;
        rest = &rest[end + 2..];
        if size == 0 {
            return Ok(out);
        }
        out.extend_from_slice(rest.get(..size).ok_or_else(bad)?);
        rest = rest.get(size + 2..).ok_or_else(bad)?;
    }
}

/// One request: the status and the body of the answer. `limit` is the longest the whole request
/// may take: a server that sends a little at a time does not keep it alive.
pub fn request(
    socket: &Path,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: Option<&[u8]>,
    limit: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let said = |what: &str, e: std::io::Error| format!("{}: {what}: {e}", socket.display());
    let mut stream = UnixStream::connect(socket).map_err(|e| said("connect", e))?;
    let deadline = Instant::now() + limit;
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: model\r\nConnection: close\r\n");
    if let Some(key) = key {
        head += &format!("Authorization: Bearer {key}\r\n");
    }
    if let Some(body) = body {
        head += &format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
    }
    head += "\r\n";
    // the whole write is bounded by the deadline, not each call
    let sending = [head.as_bytes(), body.unwrap_or_default()].concat();
    let mut sent = 0;
    while sent < sending.len() {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| {
                format!(
                    "{}: the request was not taken in {limit:?}",
                    socket.display()
                )
            })?;
        stream
            .set_write_timeout(Some(left))
            .map_err(|e| said("timeout", e))?;
        match stream.write(&sending[sent..]) {
            Ok(n) => sent += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(format!(
                    "{}: the request was not taken in {limit:?}",
                    socket.display()
                ))
            }
            Err(e) => return Err(said("write", e)),
        }
    }
    let mut raw = Vec::new();
    let mut chunk = [0u8; 16 << 10];
    let mut split = None;
    let mut ended = false;
    while (raw.len() as u64) < ANSWER_LIMIT {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| format!("{}: the answer did not end in {limit:?}", socket.display()))?;
        stream
            .set_read_timeout(Some(left))
            .map_err(|e| said("timeout", e))?;
        let read = stream.read(&mut chunk).map_err(|e| match e.kind() {
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {
                format!("{}: the answer did not end in {limit:?}", socket.display())
            }
            _ => said("read", e),
        });
        match read? {
            0 => {
                ended = true;
                break;
            }
            n => raw.extend_from_slice(&chunk[..n]),
        }
        if split.is_none() {
            split = raw.windows(4).position(|w| w == b"\r\n\r\n");
            if split.is_none() && raw.len() > HEADER_LIMIT {
                return Err(format!(
                    "{}: the answer's header is too long",
                    socket.display()
                ));
            }
        }
    }
    if !ended {
        return Err(format!(
            "{}: the answer is longer than the {ANSWER_LIMIT} bytes allowed",
            socket.display()
        ));
    }
    let split = split.ok_or("the answer has no end of header")?;
    let header = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = header
        .lines()
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or("the answer has no status")?;
    let rest = &raw[split + 4..];
    let body = if header.contains("transfer-encoding: chunked") {
        decode_chunked(rest)?
    } else {
        rest.to_vec()
    };
    // an answer that ends before its length is a cut answer, not a short one
    let length = header
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok());
    if length.is_some_and(|n| n != body.len()) && !header.contains("transfer-encoding: chunked") {
        return Err(format!(
            "{}: the answer has {} bytes of body, its header says {}",
            socket.display(),
            body.len(),
            length.unwrap_or_default()
        ));
    }
    Ok((status, body))
}

/// `post` of a JSON body to the server at `endpoint` (an address of `endpoint()`), with the key
/// of the folder of its socket; the JSON of the answer. A status that is not 2xx is an error.
pub fn post_json(
    endpoint: &str,
    path: &str,
    body: &Value,
    limit: Duration,
) -> Result<Value, String> {
    let socket =
        socket_of(endpoint).ok_or_else(|| format!("{endpoint} is not a socket address"))?;
    let key = socket
        .parent()
        .and_then(|d| std::fs::read_to_string(d.join(KEY_FILE)).ok())
        .map(|k| k.trim().to_string());
    let (status, answer) = request(
        &socket,
        "POST",
        path,
        key.as_deref(),
        Some(body.to_string().as_bytes()),
        limit,
    )?;
    if !(200..300).contains(&status) {
        return Err(format!("the model server answered {status}"));
    }
    serde_json::from_slice(&answer)
        .map_err(|e| format!("the model server's answer is not JSON: {e}"))
}
