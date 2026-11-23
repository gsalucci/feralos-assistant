//! Case validation: run the accepted answers of the case files through `ursinectl` in a throwaway
//! machine and record what the daemon did. Design: docs/designs/case-validation.md.
//!
//! Three steps, three commands:
//! * `validate plan`   expands every case into probes (pure, runs anywhere);
//! * `validate run`    runs the probes with `ursinectl` (only inside the machine box, as root);
//! * `validate report` classifies the outcome records and counts them per module.
//!
//! Nothing here reads a case file for any purpose but validating it: no prompt, router or
//! synonym file is touched.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use toolgen::Tool;

use crate::case::{Case, CaseKind, Expect, Matcher};

/// The login user of the machine whose user installations the runner works on.
pub const AS_USER: &str = "fxuser";

/// Placeholder for an argument the request did not give.
pub const PLACEHOLDER: &str = "__not_given__";

/// One call of `ursinectl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    /// `dev` or `test`.
    pub file: String,
    pub case_id: String,
    /// The kind of the case: `act`, `ambiguous` or `none`.
    pub kind: String,
    /// `alt` (an accepted answer), `omit` (ambiguous case, the asked argument left out),
    /// `placeholder` (ambiguous case, the asked argument given a nonsense value) or `near`
    /// (the closest action to a `none` case).
    pub probe: String,
    /// Which alternative or which candidate action this probe is.
    pub label: String,
    pub module: String,
    pub action: String,
    pub args: Map<String, Value>,
}

/// What one call did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    /// `ok`, `api_error`, `job_failed`, `usage`, `timeout`, `spawn_failed`.
    pub status: String,
    pub exit: i32,
    /// The wire error code of an `api_error` (`invalid`, `not_found`, `conflict`,
    /// `unavailable`, `internal`, ...), or `invalid_arguments` for a refusal of the command line.
    pub code: Option<String>,
    pub message: String,
    pub fix: Option<String>,
    pub stdout: String,
}

/// A probe and its outcome: one line of the result file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(flatten)]
    pub probe: Probe,
    pub prepare: String,
    /// The arguments as run, when a device name was replaced by the stand-in loop device of the
    /// machine (the kernel cannot name a loop device `sdb`); absent when they are the probe's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran_args: Option<Map<String, Value>>,
    pub outcome: Outcome,
    pub seconds: f64,
}

/// A value that is accepted for a `free` argument.
pub fn free_sample(module: &str, action: &str, param: &str) -> Value {
    match (module, action, param) {
        ("crontab", _, "content") => json!("0 3 * * * /bin/true\n"),
        ("apparmor", _, "content") => json!(
            "#include <tunables/global>\n/usr/bin/true {\n  #include <abstractions/base>\n}\n"
        ),
        ("niri", _, "proposed") => json!("input {\n}\n"),
        (_, _, "description") => json!("Case validation sample"),
        (_, _, "location") => json!("Lab"),
        _ => json!("sample"),
    }
}

fn first(values: &[Value]) -> Value {
    values.first().cloned().unwrap_or(Value::Null)
}

fn base_value(m: &Matcher, module: &str, action: &str, name: &str) -> Value {
    match m {
        Matcher::Exact(v) => v.clone(),
        Matcher::AnyOf(vs) => first(vs),
        Matcher::Set(vs) => Value::Array(vs.clone()),
        Matcher::Free => free_sample(module, action, name),
    }
}

/// Every accepted answer of one `act` entry as concrete arguments: the first member of each
/// matcher, then each other `any_of` member alone with the rest at their first member. Labels
/// are `base` and `<param>=<value>`.
pub fn alternatives(
    module: &str,
    action: &str,
    args: &BTreeMap<String, Matcher>,
) -> Vec<(String, Map<String, Value>)> {
    let base: Map<String, Value> = args
        .iter()
        .map(|(k, m)| (k.clone(), base_value(m, module, action, k)))
        .collect();
    let mut out = vec![("base".to_string(), base.clone())];
    for (k, m) in args {
        if let Matcher::AnyOf(vs) = m {
            for v in vs.iter().skip(1) {
                let mut variant = base.clone();
                variant.insert(k.clone(), v.clone());
                out.push((format!("{k}={v}"), variant));
            }
        }
    }
    out
}

/// A hand-written near miss: the closest action to a `none` case, with the arguments the
/// request would give.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NearMiss {
    pub file: String,
    pub id: String,
    pub module: String,
    pub action: String,
    #[serde(default)]
    pub args: Map<String, Value>,
}

/// The order in which the probes of a module run: creations before reads before changes before
/// removals, so a later removal finds what an earlier creation made.
pub fn phase(action: &str) -> u8 {
    const REMOVE: [&str; 11] = [
        "remove",
        "delete",
        "forget",
        "unmount",
        "disconnect",
        "wipe",
        "cancel",
        "prune",
        "gc",
        "rollback",
        "restore",
    ];
    const CREATE: [&str; 6] = ["create", "add_", "install", "init", "mount_", "format"];
    let has = |words: &[&str]| words.iter().any(|w| action.contains(w));
    if has(&REMOVE) {
        3
    } else if has(&CREATE) || action == "install" {
        0
    } else if action.starts_with("list") || action.starts_with("get") || action.contains("status") {
        1
    } else {
        2
    }
}

fn find_tool<'a>(tools: &'a [Tool], module: &str, action: &str) -> Option<&'a Tool> {
    tools
        .iter()
        .find(|t| t.module == module && t.action == action)
}

/// A value that deserializes for a parameter, for the arguments a probe fills in itself.
fn example_args(tool: &Tool, leave_out: &[String]) -> Map<String, Value> {
    tool.params
        .iter()
        .filter(|p| p.required && !leave_out.contains(&p.name))
        .map(|p| (p.name.clone(), p.example.clone()))
        .collect()
}

/// Expand the cases of one file into probes. `ambiguous` cases give one `omit` and one
/// `placeholder` probe per candidate action: every action of the module that has all asked
/// parameters (the case names the module and the parameters, never the action).
pub fn plan(file: &str, cases: &[Case], tools: &[Tool], near: &[NearMiss]) -> Vec<Probe> {
    let mut out = Vec::new();
    let probe =
        |case: &Case, kind: &str, p: &str, label: String, module: &str, action: &str, args| Probe {
            file: file.to_string(),
            case_id: case.id.clone(),
            kind: kind.to_string(),
            probe: p.to_string(),
            label,
            module: module.to_string(),
            action: action.to_string(),
            args,
        };
    for case in cases {
        match case.kind {
            CaseKind::Act => {
                for (n, e) in case.expect.iter().enumerate() {
                    let Expect::Act {
                        module,
                        action,
                        args,
                    } = e
                    else {
                        continue;
                    };
                    for (label, a) in alternatives(module, action, args) {
                        out.push(probe(
                            case,
                            "act",
                            "alt",
                            format!("expect{n}/{label}"),
                            module,
                            action,
                            a,
                        ));
                    }
                }
            }
            CaseKind::Ambiguous => {
                for e in &case.expect {
                    let Expect::Ask { module, ask } = e else {
                        continue;
                    };
                    for tool in tools.iter().filter(|t| {
                        t.module == *module
                            && ask.iter().all(|a| t.params.iter().any(|p| p.name == *a))
                    }) {
                        let rest = example_args(tool, ask);
                        out.push(probe(
                            case,
                            "ambiguous",
                            "omit",
                            tool.action.clone(),
                            module,
                            &tool.action,
                            rest.clone(),
                        ));
                        // A placeholder only fits a text or a list of text; a number, a flag or an
                        // enumeration cannot carry one (the command line refuses it by its type).
                        let mut given = rest;
                        let mut fits = true;
                        for a in ask {
                            match tool
                                .params
                                .iter()
                                .find(|p| p.name == *a)
                                .map(|p| p.ty.as_str())
                            {
                                Some("String" | "Option<String>") => {
                                    given.insert(a.clone(), json!(PLACEHOLDER))
                                }
                                Some("Vec<String>") => {
                                    given.insert(a.clone(), json!([PLACEHOLDER]))
                                }
                                _ => {
                                    fits = false;
                                    None
                                }
                            };
                        }
                        if !fits {
                            continue;
                        }
                        out.push(probe(
                            case,
                            "ambiguous",
                            "placeholder",
                            tool.action.clone(),
                            module,
                            &tool.action,
                            given,
                        ));
                    }
                }
            }
            CaseKind::NoAction => {
                for n in near.iter().filter(|n| n.file == file && n.id == case.id) {
                    let mut args = n.args.clone();
                    if let Some(t) = find_tool(tools, &n.module, &n.action) {
                        for (k, v) in example_args(t, &[]) {
                            args.entry(k).or_insert(v);
                        }
                    }
                    out.push(probe(
                        case,
                        "none",
                        "near",
                        n.action.clone(),
                        &n.module,
                        &n.action,
                        args,
                    ));
                }
            }
        }
    }
    out
}

/// Sort for execution: module as listed, then phase, then the order of the case files.
pub fn sort_probes(probes: &mut [Probe], module_order: &[&str]) {
    let rank = |m: &str| {
        module_order
            .iter()
            .position(|x| *x == m)
            .unwrap_or(usize::MAX)
    };
    probes.sort_by_key(|p| (rank(&p.module), phase(&p.action)));
}

/// The command line of a probe: `--json --yes <module> <action> key=<json>...`, and the text for
/// standard input. Every value is JSON, strings quoted, so `"1234"` stays a string; secrets are
/// `-` and come from standard input as the tool demands.
pub fn argv(p: &Probe) -> (Vec<String>, Option<String>) {
    let mut v: Vec<String> = vec!["--json".into(), "--yes".into()];
    // A user Flatpak installation belongs to a login user; `ursinectl` is root and says so unless
    // it is told whose installation it works on.
    // Only these actions take a target (`flatpak_allows_as_user` in ursine's dispatch); the
    // remote and pattern actions do not, and `ursinectl` refuses the flag for them.
    const TARGETABLE: [&str; 9] = [
        "list_flatpak",
        "search_flatpak",
        "install_flatpak",
        "get_flatpak_info",
        "remove_flatpak",
        "update_flatpak",
        "update_flatpak_app",
        "remove_flatpak_orphans",
        "list_flatpak_updates",
    ];
    if p.module == "packages_flatpak"
        && (TARGETABLE.contains(&p.action.as_str()) || p.action == "list_flatpak_remotes")
        && p.args.get("system") == Some(&json!(false))
    {
        v.extend(["--as-user".to_string(), AS_USER.to_string()]);
    }
    v.extend([p.module.clone(), p.action.clone()]);
    let mut stdin = None;
    for (k, val) in &p.args {
        if k == "password" || k == "new_password" {
            v.push(format!("{k}=-"));
            stdin = Some(format!("{}\n", val.as_str().unwrap_or_default()));
        } else {
            v.push(format!("{k}={val}"));
        }
    }
    (v, stdin)
}

/// `NotFound` -> `not_found`: the patched build prints the Debug name of the error code.
pub fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// Read what `ursinectl` printed. The patched build prints `code: <Code>` before `error:`; the
/// stock lines (`error: <message>`, `fix: <text>`) are unchanged.
pub fn parse_outcome(exit: i32, stdout: &str, stderr: &str) -> Outcome {
    let line = |prefix: &str| {
        stderr
            .lines()
            .find_map(|l| l.strip_prefix(prefix))
            .map(|s| s.trim().to_string())
    };
    let message = line("error: ").unwrap_or_default();
    let fix = line("fix: ");
    let stdout = stdout.chars().take(4000).collect::<String>();
    let (status, code) = match (exit, line("code: ")) {
        (0, _) => ("ok", None),
        (2, _) => ("usage", Some("invalid_arguments".to_string())),
        (_, Some(c)) => ("api_error", Some(snake_case(&c))),
        // An exit code 1 with a valid-false answer is a finished check, not a failure.
        (1, None) if stdout.contains("\"valid\":false") => ("ok", None),
        (_, None) => ("job_failed", None),
    };
    let message = if message.is_empty() && status != "ok" {
        stderr.lines().next().unwrap_or_default().to_string()
    } else {
        message
    };
    Outcome {
        status: status.into(),
        exit,
        code,
        message,
        fix,
        stdout,
    }
}

/// Run one probe in the machine. `prepare` is the fixture script: `<script> prepare <module>
/// <action> <args-json>` runs before the call; its exit code is recorded, a failure does not stop
/// the probe.
pub fn execute(
    p: &Probe,
    ctl: &Path,
    prepare: Option<&Path>,
    timeout: Duration,
    device_map: &BTreeMap<String, String>,
) -> Record {
    let start = Instant::now();
    let mut ran = p.clone();
    for v in ran.args.values_mut() {
        if let Some(to) = v.as_str().and_then(|s| device_map.get(s)) {
            *v = json!(to);
        }
    }
    let ran_args = (ran.args != p.args).then(|| ran.args.clone());
    let original_args = p.args.clone();
    let p = &ran;
    let prepared = match prepare {
        Some(script) => Command::new("sh")
            .arg(script)
            .args([
                "prepare",
                &p.module,
                &p.action,
                &Value::Object(p.args.clone()).to_string(),
            ])
            .stdin(Stdio::null())
            .output()
            .map_or_else(
                |e| format!("prepare not run: {e}"),
                |o| format!("exit {}", o.status.code().unwrap_or(-1)),
            ),
        None => "none".to_string(),
    };
    let (args, stdin) = argv(p);
    // `timeout` bounds a hang from outside. The signal is KILL, so the tool cannot turn it into an
    // exit code of its own; `timeout` then ends with 124, with 137, or by the signal itself (GNU re-raises it).
    let spawned = Command::new("timeout")
        .args(["-s", "KILL"])
        .arg(timeout.as_secs().to_string())
        .arg(ctl)
        .args(&args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let failed = |message: String| Outcome {
        status: "spawn_failed".into(),
        exit: -1,
        code: None,
        message,
        fix: None,
        stdout: String::new(),
    };
    let outcome = match spawned {
        Err(e) => failed(e.to_string()),
        Ok(mut child) => {
            if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
                let _ = pipe.write_all(text.as_bytes());
            }
            match child.wait_with_output() {
                Ok(o) if matches!(o.status.code(), Some(124 | 137) | None) => Outcome {
                    status: "timeout".into(),
                    exit: o.status.code().unwrap_or(137),
                    code: None,
                    message: format!("killed after {} s", timeout.as_secs()),
                    fix: None,
                    stdout: String::from_utf8_lossy(&o.stdout)
                        .chars()
                        .take(1000)
                        .collect(),
                },
                Ok(o) => parse_outcome(
                    o.status.code().unwrap_or(-1),
                    &String::from_utf8_lossy(&o.stdout),
                    &String::from_utf8_lossy(&o.stderr),
                ),
                Err(e) => failed(e.to_string()),
            }
        }
    };
    let mut probe = p.clone();
    probe.args = original_args;
    Record {
        probe,
        prepare: prepared,
        ran_args,
        outcome,
        seconds: start.elapsed().as_secs_f64(),
    }
}

/// Texts of answers that say the target of the call is not in the machine (the daemon answers
/// some of these with the code `invalid` or `internal`, not `not_found`).
const ABSENT: [&str; 16] = [
    "not installed",
    "No installed refs",
    "not found",
    "does not exist",
    "no such package",
    "unknown job",
    "not present",
    "No Wi-Fi device",
    "not an active connection",
    "not managed by btrbk",
    "is not accessible",
    "is not configured",
    "not a valid name",
    "not in the runlevel",
    "already exists",
    "not mounted",
];

/// Texts of failures that come from what the machine lacks (kernel support, hardware, space), not
/// from the call.
const ENVIRONMENT: [&str; 12] = [
    "Cache read/write disabled",
    "/sys/kernel/security",
    "Traceback",
    "Not enough disk space",
    "WireGuard",
    "/lib/modules",
    "Host is down",
    "IPP Everywhere",
    "Resource busy",
    "unable to find a suitable fs",
    "not a normal login user",
    "not allowed for this principal",
];

/// The class of one record, by the rules of the design document: `accepted`, `invalid` (the daemon
/// refuses the arguments), `absent` (the target is not in the machine), `environment` (the machine
/// lacks what the call needs), `no_hardware`, `harness`, or `other` (read by hand).
pub fn class_of(r: &Record) -> &'static str {
    let o = &r.outcome;
    let text = format!("{} {}", o.message, o.stdout);
    let says = |list: &[&str]| list.iter().any(|w| text.contains(w));
    match (o.status.as_str(), o.code.as_deref()) {
        ("ok", _) => "accepted",
        ("skipped" | "timeout", _) => "no_hardware",
        ("spawn_failed", _) => "harness",
        (_, _) if says(&ENVIRONMENT) => "environment",
        (_, Some("not_found" | "notfound" | "conflict" | "unavailable")) => "absent",
        (_, Some("invalid")) if says(&ABSENT) => "absent",
        (_, Some("invalid" | "invalid_arguments")) => "invalid",
        _ if says(&ABSENT) => "absent",
        _ => "other",
    }
}

/// Counts of the classes of the records of one probe sort, per module.
pub fn count(
    records: &[Record],
    file: &str,
    probe: &str,
) -> BTreeMap<String, BTreeMap<&'static str, usize>> {
    let mut out: BTreeMap<String, BTreeMap<&'static str, usize>> = BTreeMap::new();
    for r in records
        .iter()
        .filter(|r| r.probe.file == file && r.probe.probe == probe)
    {
        *out.entry(r.probe.module.clone())
            .or_default()
            .entry(class_of(r))
            .or_default() += 1;
    }
    out
}

/// Parse a result file: one record per line.
pub fn read_records(text: &str) -> Result<Vec<Record>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect()
}

const USAGE: &str = "usage:
  evalrun validate plan --tools <tools.json> [--near <nearmiss.json>] --out <plan.jsonl> <cases.jsonl>...
  evalrun validate run --plan <plan.jsonl> --ctl <ursinectl> [--prepare <fixture.sh>] --out <records.jsonl> [--device-map <map.json>] [--hardware <module:action|module:*,...>] [--hardware-timeout <seconds>] [--skip-after <n>] [--only <module,...>] [--timeout <seconds>]
  evalrun validate report [--lines] <records.jsonl>...";

/// Does the call depend on hardware the machine may lack? `short` holds `module:*` or
/// `module:action`. Such calls get a short time limit, and an action whose calls keep timing out
/// is not run any further (see `skipped`).
pub fn is_hardware(short: &[String], p: &Probe) -> bool {
    short
        .iter()
        .any(|h| *h == format!("{}:*", p.module) || *h == format!("{}:{}", p.module, p.action))
}

/// The record of a probe that was not run because its action waits for absent hardware.
pub fn skipped(p: &Probe) -> Record {
    Record {
        probe: p.clone(),
        prepare: "none".into(),
        ran_args: None,
        outcome: Outcome {
            status: "skipped".into(),
            exit: -1,
            code: Some("no_hardware".into()),
            message:
                "not validated: no hardware (earlier calls of this action timed out waiting for it)"
                    .into(),
            fix: None,
            stdout: String::new(),
        },
        seconds: 0.0,
    }
}

/// The modules in the order the runner visits them.
pub const MODULE_ORDER: [&str; 21] = [
    "system",
    "capabilities",
    "config",
    "users",
    "disks",
    "snapshots",
    "firewall",
    "network",
    "services",
    "crontab",
    "logs",
    "booster",
    "apparmor",
    "printers",
    "scanners",
    "bluetooth",
    "niri",
    "theming",
    "packages_apk",
    "packages_flatpak",
    "packages_nix",
];

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn probe_key(p: &Probe) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        p.file,
        p.case_id,
        p.probe,
        p.label,
        Value::Object(p.args.clone())
    )
}

/// `evalrun validate ...`
pub fn command(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let (mut tools, mut near, mut plan_out, mut plan_in, mut ctl) = (None, None, None, None, None);
    let (mut prepare, mut records_out, mut only, mut timeout) = (None, None, None, 300u64);
    let (mut device_map, mut short, mut short_timeout, mut skip_after) =
        (None, Vec::new(), 5u64, 3usize);
    let mut files = Vec::new();
    let mut lines = false;
    let mut it = args.iter().skip(1);
    let sub = args.first().map(String::as_str);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--tools" => tools = Some(value("--tools")?),
            "--near" => near = Some(value("--near")?),
            "--out" if sub == Some("plan") => plan_out = Some(value("--out")?),
            "--out" => records_out = Some(value("--out")?),
            "--plan" => plan_in = Some(value("--plan")?),
            "--ctl" => ctl = Some(value("--ctl")?),
            "--prepare" => prepare = Some(value("--prepare")?),
            "--device-map" => device_map = Some(value("--device-map")?),
            "--hardware" => short = value("--hardware")?.split(',').map(String::from).collect(),
            "--hardware-timeout" => {
                short_timeout = value("--hardware-timeout")?
                    .parse()
                    .map_err(|e| format!("--hardware-timeout: {e}"))?
            }
            "--skip-after" => {
                skip_after = value("--skip-after")?
                    .parse()
                    .map_err(|e| format!("--skip-after: {e}"))?
            }
            "--only" => only = Some(value("--only")?),
            "--timeout" => {
                timeout = value("--timeout")?
                    .parse()
                    .map_err(|e| format!("--timeout: {e}"))?
            }
            "--lines" => lines = true,
            f if !f.starts_with("--") => files.push(f.to_string()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    match sub {
        Some("plan") => {
            let tools = toolgen::load_tools(Path::new(&tools.ok_or(USAGE)?))?;
            let near: Vec<NearMiss> = match near {
                Some(p) => serde_json::from_str(&read(&p)?).map_err(|e| format!("{p}: {e}"))?,
                None => Vec::new(),
            };
            let mut probes = Vec::new();
            for f in &files {
                let label = Path::new(f)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("cases");
                probes.extend(plan(
                    label,
                    &crate::case::parse_cases(&read(f)?)?,
                    &tools,
                    &near,
                ));
            }
            sort_probes(&mut probes, &MODULE_ORDER);
            let text: String = probes.iter().map(|p| format!("{}\n", json!(p))).collect();
            let path = plan_out.ok_or(USAGE)?;
            std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
            writeln!(out, "{} probes written to {path}", probes.len()).map_err(|e| e.to_string())
        }
        Some("run") => {
            let plan_path = plan_in.ok_or(USAGE)?;
            let out_path = records_out.ok_or(USAGE)?;
            let ctl = ctl.ok_or(USAGE)?;
            let done: std::collections::HashSet<String> = match std::fs::read_to_string(&out_path) {
                Ok(t) => read_records(&t)?
                    .iter()
                    .map(|r| probe_key(&r.probe))
                    .collect(),
                Err(_) => Default::default(),
            };
            let only: Vec<String> = only
                .map(|s| s.split(',').map(String::from).collect())
                .unwrap_or_default();
            let mut sink = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&out_path)
                .map_err(|e| format!("{out_path}: {e}"))?;
            let device_map: BTreeMap<String, String> = match device_map {
                Some(p) => serde_json::from_str(&read(&p)?).map_err(|e| format!("{p}: {e}"))?,
                None => BTreeMap::new(),
            };
            let mut timeouts: BTreeMap<String, usize> = BTreeMap::new();
            let mut last_module = String::new();
            let reset = prepare.as_ref().map(Path::new);
            let mut n = 0;
            for line in read(&plan_path)?.lines().filter(|l| !l.trim().is_empty()) {
                let p: Probe =
                    serde_json::from_str(line).map_err(|e| format!("{plan_path}: {e}"))?;
                if (!only.is_empty() && !only.contains(&p.module)) || done.contains(&probe_key(&p))
                {
                    continue;
                }
                if p.module != last_module {
                    if let Some(script) = reset {
                        let _ = Command::new("sh")
                            .arg(script)
                            .args(["reset", &p.module])
                            .stdin(Stdio::null())
                            .output();
                    }
                    last_module.clone_from(&p.module);
                }
                let hw = is_hardware(&short, &p);
                let key = format!("{}:{}", p.module, p.action);
                // Only the answers of the cases are skipped; a call with an argument left out is refused
                // by the command line at once, so it costs nothing and is always run.
                let rec = if hw
                    && p.probe == "alt"
                    && timeouts.get(&key).copied().unwrap_or(0) >= skip_after
                {
                    skipped(&p)
                } else {
                    let limit = if hw { short_timeout } else { timeout };
                    let r = execute(
                        &p,
                        Path::new(&ctl),
                        reset,
                        Duration::from_secs(limit),
                        &device_map,
                    );
                    if hw && r.outcome.status == "timeout" {
                        *timeouts.entry(key).or_default() += 1;
                    }
                    r
                };
                writeln!(sink, "{}", json!(rec)).map_err(|e| e.to_string())?;
                n += 1;
            }
            writeln!(out, "{n} probes run, records in {out_path}").map_err(|e| e.to_string())
        }
        Some("report") => {
            let mut records = Vec::new();
            for f in &files {
                records.extend(read_records(&read(f)?)?);
            }
            if lines {
                for r in &records {
                    writeln!(
                        out,
                        "{}\t{}\t{}\t{}\t{}\t{}",
                        r.probe.file,
                        r.probe.case_id,
                        r.probe.probe,
                        r.probe.label,
                        r.probe.action,
                        class_of(r)
                    )
                    .map_err(|e| e.to_string())?;
                }
                return Ok(());
            }
            for file in ["dev", "test"] {
                for probe in ["alt", "omit", "placeholder", "near"] {
                    let counts = count(&records, file, probe);
                    if counts.is_empty() {
                        continue;
                    }
                    writeln!(out, "{file} {probe}").map_err(|e| e.to_string())?;
                    for (module, classes) in counts {
                        let cells: Vec<String> =
                            classes.iter().map(|(c, n)| format!("{c}={n}")).collect();
                        writeln!(out, "  {module}: {}", cells.join(" "))
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
