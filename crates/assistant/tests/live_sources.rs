//! A check against a real ursine daemon, not part of the gate (`--ignored`): every row of
//! `socket::SOURCES` is read and the entries its path yields are printed next to the shape of the
//! reply, so a row whose path misses the list shows as "0 entries" beside a non-empty array.
//! Run on the machine of the daemon, as a person ursine lets in:
//! `LIVE_USER=<login> LIVE_PASSWORD_FILE=<file> [LIVE_SOCKET=/run/ursine.sock] <test binary> --ignored --nocapture`

use assistant::socket::{entries_of, list_action, Session, DEFAULT_SOCKET, SOURCES};
use serde_json::Value;

fn shape(v: &Value, depth: usize) -> String {
    match v {
        Value::Array(a) => format!(
            "[{} x {}]",
            a.len(),
            a.first().map(|x| shape(x, depth + 1)).unwrap_or_default()
        ),
        Value::Object(o) if depth < 3 => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, x)| format!("{k}: {}", shape(x, depth + 1)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(_) => "{..}".into(),
        Value::String(_) => "text".into(),
        other => other.to_string(),
    }
}

#[test]
#[ignore = "needs a real ursine daemon"]
fn every_source_yields_its_list_from_the_real_daemon() {
    let user = std::env::var("LIVE_USER").expect("LIVE_USER");
    let file = std::env::var("LIVE_PASSWORD_FILE").expect("LIVE_PASSWORD_FILE");
    let socket = std::env::var("LIVE_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET.into());
    let mut session = Session::new(
        std::path::Path::new(&socket),
        &user,
        Box::new(move |_| {
            std::fs::read_to_string(&file)
                .ok()
                .map(|p| p.trim_end().to_string())
        }),
    );
    for (key, action, args, path, name, value) in SOURCES {
        let started = std::time::Instant::now();
        let result = list_action(action, args).and_then(|a| session.call(&a));
        let took = started.elapsed().as_millis();
        match result {
            Err(e) => println!("{key} <- {action} {args}: ERROR {e} ({took} ms)"),
            Ok(v) => {
                let entries = entries_of(&v, path, name, value);
                let first: Vec<String> = entries
                    .iter()
                    .take(3)
                    .map(|e| format!("{}={}", e.name, e.value))
                    .collect();
                println!(
                    "{key} <- {action} {args} at {path:?}/{name:?}: {} entries {first:?} ({took} ms)\n    reply: {}",
                    entries.len(),
                    shape(&v, 0)
                );
            }
        }
    }
}
