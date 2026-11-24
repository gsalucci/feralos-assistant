//! Scenario 1, second half: the schemas are as strict as ursine's types, the committed `data/`
//! files are what `toolgen` generates from the pinned checkout, and (on demand, with a running
//! model server) llama.cpp accepts every schema as a `response_format`.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use ursine_api::Action;

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn valid(schema: &Value, instance: &Value) -> bool {
    jsonschema::validator_for(schema)
        .expect("schema compiles")
        .is_valid(instance)
}

/// Every property name that appears anywhere in a schema.
fn property_names(schema: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![schema];
    while let Some(v) = stack.pop() {
        match v {
            Value::Object(m) => {
                if let Some(Value::Object(p)) = m.get("properties") {
                    out.extend(p.keys().cloned());
                }
                stack.extend(m.values());
            }
            Value::Array(a) => stack.extend(a),
            _ => {}
        }
    }
    out
}

/// Differential test against the crate: for every parameter of every action, a set of probe
/// values (and the parameter missing) is accepted by the module schema exactly when
/// `ursine_api::Action` accepts the call. Fails where the schema is looser or stricter than the
/// type.
#[test]
fn schema_accepts_exactly_what_the_crate_accepts() {
    let tools = toolgen::generate(&workspace().join("vendor/ursine")).expect("generate");
    let probes = [
        json!("zzz"),
        json!(""),
        json!("auto"),
        json!("start"),
        json!(-1),
        json!(0),
        json!(3.5),
        json!(4_294_967_295_u64),
        json!(4_294_967_296_u64),
        json!(true),
        json!(null),
        json!([]),
        json!(["x"]),
        json!([1]),
        json!([-1]),
        json!({}),
        json!({"mode": "end"}),
        json!({"mode": "before"}),
        json!({"mode": "before", "offset": 1}),
        json!({"mode": "before", "offset": 1, "extra": 1}),
        json!({"mode": "zzz"}),
        json!({"compression": "zstd"}),
        json!({"compression": 1}),
        json!({"clear": ["x"]}),
    ];
    let mut checked = 0;
    for t in &tools {
        let schema = toolgen::module_schema(&tools, &t.module);
        let full = toolgen::example_call(t);
        for p in &t.params {
            // serde reads a struct from a JSON array (by position); the schema, rightly, does not.
            let positional = |v: &Value| v.is_array() && !p.ty.contains("Vec");
            let mut cases: Vec<(String, Value)> = probes
                .iter()
                .filter(|v| !positional(v))
                .map(|v| {
                    let mut call = full.clone();
                    call[&p.name] = v.clone();
                    (format!("{v}"), call)
                })
                .collect();
            let mut cut = full.clone();
            cut.as_object_mut().expect("object").remove(&p.name);
            cases.push(("<missing>".into(), cut));
            for (label, call) in cases {
                // serde ignores unknown keys; the schema closes every object on purpose.
                let unknown = call[&p.name].as_object().is_some_and(|o| {
                    !p.ty.contains("Value")
                        && o.keys().any(|k| !property_names(&p.schema).contains(k))
                });
                let by_crate = !unknown && serde_json::from_value::<Action>(call.clone()).is_ok();
                assert_eq!(
                    valid(&schema, &call),
                    by_crate,
                    "{}.{} = {label}: the crate says {by_crate}",
                    t.action,
                    p.name
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "only {checked} probes ran");
}

/// Every enum value of every parameter schema is accepted by the crate (the values come from the
/// source, so this proves the renames were applied).
#[test]
fn every_enum_value_deserializes() {
    fn values(schema: &Value, out: &mut Vec<Value>) {
        match schema {
            Value::Object(m) => {
                for (k, v) in m {
                    if k == "enum" {
                        out.extend(v.as_array().cloned().unwrap_or_default());
                    } else {
                        values(v, out);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|v| values(v, out)),
            _ => {}
        }
    }
    let tools = toolgen::generate(&workspace().join("vendor/ursine")).expect("generate");
    let mut seen = 0;
    for t in &tools {
        for p in &t.params {
            let mut vs = Vec::new();
            values(&p.schema, &mut vs);
            for v in vs.into_iter().filter(|v| !v.is_null()) {
                let mut call = toolgen::example_call(t);
                call[&p.name] = v.clone();
                serde_json::from_value::<Action>(call)
                    .unwrap_or_else(|e| panic!("{}.{} = {v}: {e}", t.action, p.name));
                seen += 1;
            }
        }
    }
    assert!(seen >= 20, "only {seen} enum values found");
}

/// The committed `data/tools.json` and `data/schemas/` are what `toolgen` writes from the pinned
/// checkout: a stale file fails here. Regenerate with
/// `cargo run -p toolgen -- --ursine vendor/ursine --out data`.
#[test]
fn committed_data_is_what_toolgen_generates() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("data-check");
    let _ = std::fs::remove_dir_all(&out);
    let tools = toolgen::generate(&workspace().join("vendor/ursine")).expect("generate");
    toolgen::write_outputs(&tools, &out).expect("write");
    let committed = workspace().join("data");
    let mut files = vec![
        PathBuf::from("tools.json"),
        PathBuf::from("action-aliases.json"),
    ];
    for e in std::fs::read_dir(out.join("schemas")).expect("schemas") {
        files.push(Path::new("schemas").join(e.expect("entry").file_name()));
    }
    for f in &files {
        let want = std::fs::read(out.join(f)).expect("generated");
        let got = std::fs::read(committed.join(f))
            .unwrap_or_else(|e| panic!("data/{} is missing: {e}", f.display()));
        assert!(got == want, "data/{} is stale: regenerate it", f.display());
    }
    let extra: Vec<_> = std::fs::read_dir(committed.join("schemas"))
        .expect("data/schemas")
        .map(|e| Path::new("schemas").join(e.expect("entry").file_name()))
        .filter(|f| !files.contains(f))
        .collect();
    assert!(
        extra.is_empty(),
        "data/ has files toolgen does not write: {extra:?}"
    );
}

/// One chat completion with `schema` as the `response_format`; returns the parsed answer.
fn ask(port: u16, schema: &Value, request: &str) -> Result<Value, String> {
    let body = json!({
        "messages": [
            {"role": "system", "content": "Answer with one JSON object that follows the schema."},
            {"role": "user", "content": request},
        ],
        "temperature": 0,
        "max_tokens": 200,
        "chat_template_kwargs": {"enable_thinking": false},
        "response_format": {
            "type": "json_schema",
            "json_schema": {"name": "answer", "strict": true, "schema": schema},
        },
    })
    .to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let head = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body.as_bytes()))
        .map_err(|e| e.to_string())?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).map_err(|e| e.to_string())?;
    let (head, payload) = raw.split_once("\r\n\r\n").ok_or("no response")?;
    if !head.starts_with("HTTP/1.1 200") {
        return Err(format!("{}: {payload}", head.lines().next().unwrap_or("")));
    }
    let reply: Value = serde_json::from_str(payload).map_err(|e| format!("{e}: {payload}"))?;
    let content = reply["choices"][0]["message"]["content"]
        .as_str()
        .ok_or("no content")?;
    serde_json::from_str(content).map_err(|e| format!("answer is not JSON ({e}): {content}"))
}

/// Start `llama-server` (see the plan) on port 48612, then
/// `cargo test -p toolgen -- --ignored llama_cpp`: every schema file is accepted as a
/// `response_format` and the answer validates against it.
#[test]
#[ignore = "needs a running model server"]
fn llama_cpp_accepts_every_schema() {
    let dir = workspace().join("data/schemas");
    let mut failures = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .expect("data/schemas")
        .map(|e| e.expect("entry").path())
        .collect();
    names.sort();
    for path in names {
        let schema: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        let outcome = ask(48612, &schema, "restart the ssh server").and_then(|a| {
            if valid(&schema, &a) {
                Ok(a)
            } else {
                Err(format!("invalid answer {a}"))
            }
        });
        match outcome {
            Ok(a) => println!("{}: ok {a}", path.display()),
            Err(e) => failures.push(format!("{}: {e}", path.display())),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `list_apk_updates` reads the cached index unless `refresh` is true; only then it runs
/// `apk update`, which rewrites the package index cache. So the action is a read, and the tool
/// list names the one argument that makes a call of it a change. No other read has such an argument.
#[test]
fn the_read_that_can_refresh_the_package_index_writes_only_when_asked() {
    let handler = std::fs::read_to_string(
        workspace().join("vendor/ursine/src/ursine-core/src/modules/packages_apk/mod.rs"),
    )
    .unwrap();
    assert!(
        handler.contains("Action::ListApkUpdates { refresh } =>")
            && handler.contains("updates(*refresh)"),
        "the handler no longer takes the refresh argument, look at this test again"
    );
    let tools = toolgen::load_tools(&workspace().join("data/tools.json")).unwrap();
    for t in &tools {
        let want: &[&str] = if t.action == "list_apk_updates" {
            &["refresh"]
        } else {
            &[]
        };
        assert_eq!(t.writes_when, want, "{}", t.action);
    }
    let t = tools
        .iter()
        .find(|t| t.action == "list_apk_updates")
        .unwrap();
    assert!(t.read_only && !t.destructive);
    // the mark is ursine's own, asked per call
    use ursine_api::Action;
    assert!(Action::ListApkUpdates { refresh: false }.is_read_only());
    assert!(Action::ListApkUpdates { refresh: true }.is_mutating());
}

/// The alias table is ursine's own: every older name deserializes to the action the table names,
/// and every renamed action of the tool list is in it.
#[test]
fn every_older_action_name_is_an_alias_ursine_itself_accepts() {
    let tools = toolgen::load_tools(&workspace().join("data/tools.json")).unwrap();
    let table: std::collections::BTreeMap<String, String> = serde_json::from_str(
        &std::fs::read_to_string(workspace().join("data/action-aliases.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(table.len(), 14, "the fourteen nix actions ursine renamed");
    for (old, new) in &table {
        assert!(
            new.ends_with("_nix") && *new == format!("{old}_nix"),
            "{old}"
        );
        let tool = tools.iter().find(|t| t.action == *new).expect("a tool");
        assert_eq!(tool.aliases, std::slice::from_ref(old));
        let mut call = toolgen::example_call(tool);
        let current: ursine_api::Action = serde_json::from_value(call.clone()).unwrap();
        call["action"] = serde_json::json!(old);
        let older: ursine_api::Action = serde_json::from_value(call).unwrap();
        assert_eq!(older, current);
        assert_eq!(toolgen::canonical(old), new);
        assert_eq!(toolgen::legacy_name(new), old);
    }
    assert_eq!(toolgen::canonical("list_users"), "list_users");
    assert_eq!(toolgen::legacy_name("reboot"), "reboot");
}

/// No generated schema holds a numeric bound above 2^53, the largest integer a double holds
/// exactly. llama.cpp reads the bounds as signed 64-bit integers when it builds the grammar, so
/// `"maximum": 18446744073709551615` became -1 and the rule for a `u64` argument was
/// `([0-9] | ([1-,] [0-9] | [-] [0-1]))`: a request for 2048 came back as 2.
#[test]
fn no_schema_has_a_bound_a_double_cannot_hold() {
    fn walk(v: &Value, at: &str, bounds: &mut u32) {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    if matches!(
                        k.as_str(),
                        "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum"
                    ) {
                        let n = x.as_f64().expect("a numeric bound");
                        assert!(n.abs() <= 9_007_199_254_740_992.0, "{at}: {k} = {x}");
                        *bounds += 1;
                    }
                    walk(x, at, bounds);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, at, bounds)),
            _ => {}
        }
    }
    let tools = toolgen::generate(&workspace().join("vendor/ursine")).expect("generate");
    let mut bounds = 0;
    walk(
        &serde_json::to_value(&tools).expect("tools"),
        "tools",
        &mut bounds,
    );
    for t in &tools {
        walk(
            &toolgen::module_schema(&tools, &t.module),
            &t.module,
            &mut bounds,
        );
    }
    assert!(bounds > 10, "only {bounds} bounds found");
}

/// The schema of a `u64` argument has no upper bound (see the test above), so the crate is what
/// refuses a number above `u64::MAX`; the schema still refuses a negative one.
#[test]
fn the_crate_checks_the_upper_bound_of_a_u64_argument() {
    let tools = toolgen::generate(&workspace().join("vendor/ursine")).expect("generate");
    let too_large: Value = serde_json::from_str("18446744073709551616").expect("number");
    let mut checked = 0;
    for t in &tools {
        let schema = toolgen::module_schema(&tools, &t.module);
        for p in t.params.iter().filter(|p| p.ty == "u64") {
            let call = |v: Value| {
                let mut call = toolgen::example_call(t);
                call[&p.name] = v;
                call
            };
            let at = format!("{}.{}", t.action, p.name);
            let max = call(json!(u64::MAX));
            assert!(valid(&schema, &max), "{at}: schema refuses u64::MAX");
            assert!(serde_json::from_value::<Action>(max).is_ok(), "{at}");
            let over = call(too_large.clone());
            assert!(serde_json::from_value::<Action>(over).is_err(), "{at}");
            assert!(!valid(&schema, &call(json!(-1))), "{at}: negative");
            checked += 1;
        }
    }
    assert!(checked >= 3, "only {checked} u64 arguments found");
}
