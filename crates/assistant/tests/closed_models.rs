//! The dialogue's second reading over a socket file with a key (`model::HttpRanker`, a `unix://`
//! address), against a stand-in embedding server of the test: the service's own servers are
//! reached this way.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;

use assistant::catalog::Catalog;
use assistant::dialogue::Ranker;
use assistant::model::HttpRanker;
use assistant_service::unix;
use serde_json::{json, Value};

/// Answers every embedding request that carries `key` with one vector for each text, and any
/// other with 401.
fn embedding_server(listener: UnixListener, key: &'static str) {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { return };
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut keyed, mut length) = (false, 0usize);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            keyed |= line.trim() == format!("Authorization: Bearer {key}");
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
        }
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body).unwrap();
        let texts = serde_json::from_slice::<Value>(&body).unwrap()["input"]
            .as_array()
            .map_or(0, Vec::len);
        let (status, answer) = if keyed {
            let data: Vec<Value> = (0..texts)
                .map(|i| json!({"index": i, "embedding": [1.0, i as f64]}))
                .collect();
            (200, json!({ "data": data }).to_string())
        } else {
            (401, "{}".to_string())
        };
        let text = format!(
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        );
        let _ = stream.write_all(text.as_bytes());
    }
}

#[test]
fn the_ranker_reaches_an_embedding_server_over_a_socket_file_with_the_key_beside_it() {
    let d = std::env::temp_dir().join(format!("fa-{}-ranker", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let socket = d.join("embedding.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || embedding_server(listener, "k3y"));
    let cat = Catalog::builtin().unwrap();
    let mut ranker = HttpRanker::new(&unix::endpoint(&socket), &cat, 10);

    std::fs::write(d.join(unix::KEY_FILE), "wrong\n").unwrap();
    assert!(
        ranker.rank("a request").is_none(),
        "a wrong key is no answer"
    );

    std::fs::write(d.join(unix::KEY_FILE), "k3y\n").unwrap();
    let order = ranker.rank("a request").expect("the right key is answered");
    assert_eq!(order.len(), cat.actions().len());
    let _ = std::fs::remove_dir_all(&d);
}
