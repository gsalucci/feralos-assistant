//! Command line of the `evalrun` binary.
//!
//! ```text
//! evalrun run --endpoint <address> --model <name> --cases <file> --strategy <name>
//!             --constrain <on|off> --out <file> [--data-dir <dir>] [--timeout <seconds>]
//!             [--slot-dir <dir>] [--order <sorted|given>] [--step2-prompt <file>]
//!             [--router-threshold <n>] [--router-ask <off|group:<ratio>:<floor>|numeric:<ratio>:<floor>>]
//!                                        (strategy routed: router, one step-two request, rules in code)
//! evalrun prepare-slots --endpoint <address> --model <name> --slot-dir <dir> [--data-dir <dir>]
//! evalrun report <run-file> [<run-file> <run-file>]
//! evalrun compare --a <run1> <run2> <run3> --b <run1> <run2> <run3>
//! evalrun pair <reference-run> <variant-run>
//! evalrun prompt <step1|step2 <module>> [--data-dir <dir>]
//! evalrun check <dev-file> <test-file> [--data-dir <dir>]
//! evalrun table [--reference <file>] [--data-dir <dir>] <row-file>...
//! evalrun trainset --out <dir> [--seed <n>] [--share <percent>]   (the training set: docs/designs/training.md)
//! evalrun traindiag --answers <file> [--list]   (why recorded step-two answers are wrong)
//! ```
//!
//! `--data-dir` (default `data`) holds `tools.json`, `prompts/step1.txt`, `prompts/step2.txt`,
//! `cases/test.jsonl`, `cases/test.sha256` and `cases/test-runs.log`. `run` decides by content
//! (see `freeze`): a frozen run appends `date<TAB>model<TAB>strategy<TAB>hash` to the log, a
//! refused one prints `error: refused: ...` and sends no request.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::case::{parse_case, parse_cases};
use crate::freeze::{decide, sha256_hex, Decision};
use crate::gated::{run_gated, Gates, Options, StepOneMode};
use crate::grade::module_names;
use crate::report::{compare, format_comparison, format_report, pair, report};
use crate::router::AskRule;
use crate::run::{
    prepare_slots, run_cases, step1_prompt, step2_prompt, Header, Prompts, Run, RunConfig,
};
use crate::table::{analyze, format_table, load_reference, load_row};
use crate::testset::{
    check_file, check_shares, check_split, check_stored_families, DEV_SHARES, TEST_SHARES,
};

const USAGE: &str = "usage:\n  evalrun run --endpoint <address> --model <name> --cases <file> \
--strategy <name> --constrain <on|off> --out <file> [--data-dir <dir>] [--timeout <seconds>] \
[--slot-dir <dir>] [--order <sorted|given>] [--step2-prompt <file>] [--router-threshold <n>] [--router-ask <rule>] [--encoder-gate <address>]\n  \
evalrun prepare-slots --endpoint <address> --model <name> --slot-dir <dir> [--data-dir <dir>] [--strategy routed] [--step2-prompt <file>]\n  \
evalrun report <run-file> [<run-file> <run-file>]\n  \
evalrun compare --a <run1> <run2> <run3> --b <run1> <run2> <run3>\n  \
evalrun prompt <step1|step2 <module>> [--data-dir <dir>]\n  \
evalrun check <dev-file> <test-file> [--data-dir <dir>]\n  \
evalrun table [--reference <file>] [--data-dir <dir>] <row-file>...\n  \
evalrun trainset --out <dir> [--seed <n>] [--share <percent>]\n  \
evalrun traindiag --answers <file> [--list]\n  \
evalrun gates fit <run> | pairs <a> <b> | steps <oracle> <base> | order <base> <reversed> | replay <run> <cases> <gates> <out>\n  \
(run: --strategy two_step_gated [--gates margin=<n>,none=<n>,span,fallback,null] [--oracle on] [--reverse on] [--step-one plain|labels|router] [--only-step-one on] [--router-text names|full])";

/// The measured defaults of strategy `routed` (docs/designs/routed-strategy.md).
const ROUTED_THRESHOLD: f64 = 4.5;
const ROUTED_GATES: &str = "span,optional";
/// The rule that asks which module is meant (the value fitted in docs/designs/routed-strategy.md).
const ROUTED_ASK: &str = "group:0.7:1.0:0.65";

/// Both prompt files of `--data-dir`; `--step2-prompt <file>` replaces step two's text.
fn load_prompts(data: &Path, step2: Option<&str>) -> Result<Prompts, String> {
    Ok(Prompts {
        step1: read_text(&data.join("prompts/step1.txt"))?,
        step2: read_text(&step2.map_or_else(|| data.join("prompts/step2.txt"), PathBuf::from))?,
    })
}

/// The tool list of `data/tools.json` and, after it, one entry per recipe of `data/recipes.json` (none when the file is absent),
/// the list the program itself builds (`assistant::catalog::builtin_tools`), so a case that expects a recipe is graded.
pub fn load_tools_with_recipes(data: &Path) -> Result<toolgen::ToolList, String> {
    let mut tools = toolgen::load_tools(&data.join("tools.json"))?;
    if let Ok(text) = std::fs::read_to_string(data.join("recipes.json")) {
        let recipes = assistant::recipe::load(&text).map_err(|e| format!("recipes.json: {}", e.join("; ")))?;
        tools.extend(assistant::recipe::tools(&recipes));
    }
    Ok(tools)
}

/// Exit status 0 on success; an `Err` is printed by `main` as `error: <message>` with status 2
/// and nothing else on standard output.
pub fn run_cli(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let write =
        |out: &mut dyn Write, text: &str| out.write_all(text.as_bytes()).map_err(|e| e.to_string());
    match args.first().map(String::as_str) {
        Some("run") => run_command(&args[1..], out),
        Some("report") => {
            let runs = read_runs(&args[1..])?;
            write(out, &format_report(&report(&runs)?))
        }
        Some("compare") => {
            let (a, b) = split_sides(&args[1..])?;
            write(
                out,
                &format_comparison(&compare(&read_runs(&a)?, &read_runs(&b)?)?),
            )
        }
        Some("pair") => {
            let [a, b] = &args[1..] else {
                return Err(USAGE.into());
            };
            let c = pair(&Run::read(Path::new(a))?, &Run::read(Path::new(b))?)?;
            write(
                out,
                &format!(
                    "gained {} lost {} both_pass {} both_fail {} p {:.6}\n",
                    c.b_pass_a_fail, c.a_pass_b_fail, c.both_pass, c.both_fail, c.p_value
                ),
            )
        }
        Some("prepare-slots") => prepare_command(&args[1..], out),
        Some("prompt") => prompt_command(&args[1..], out),
        Some("check") => check_command(&args[1..], out),
        Some("table") => table_command(&args[1..], out),
        Some("validate") => crate::validate::command(&args[1..], out),
        Some("gates") => write(out, &crate::gatereport::command(&args[1..])?),
        Some("encoder") => write(out, &crate::encoder::command(&args[1..])?),
        Some("dialogue") => write(out, &crate::dialoguecmd::command(&args[1..])?),
        Some("injection") => write(out, &crate::injection::command(&args[1..])?),
        Some("traindiag") => write(out, &crate::traindiag::command(&args[1..])?),
        Some("trainset") => write(out, &crate::trainset::command(&args[1..])?),
        _ => Err(USAGE.into()),
    }
}

/// Print the system text a step sends: `prompt step1` or `prompt step2 <module>`, the prompt
/// files read from `--data-dir` (default `data`).
fn prompt_command(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let mut words = Vec::new();
    let mut data = PathBuf::from("data");
    let mut step2 = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "--step2-prompt" {
            step2 = Some(it.next().ok_or("--step2-prompt needs a value")?.as_str());
        } else if arg == "--data-dir" {
            data = PathBuf::from(it.next().ok_or("--data-dir needs a value")?);
        } else {
            words.push(arg.as_str());
        }
    }
    let tools = load_tools_with_recipes(&data)?;
    let prompts = load_prompts(&data, step2)?;
    let text = match words[..] {
        ["step1"] => step1_prompt(&prompts, &tools),
        ["step2", module] if module_names(&tools).iter().any(|m| m == module) => {
            step2_prompt(&prompts, &tools, module)
        }
        _ => return Err(USAGE.into()),
    };
    writeln!(out, "{text}").map_err(|e| e.to_string())
}

/// `check <dev> <test>`: every integrity violation of the two case files, one line each with the
/// case id, then an error (status 2). Wraps the checks of scenario 3; prints `ok` when none.
fn check_command(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let (mut files, mut data) = (Vec::new(), PathBuf::from("data"));
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "--data-dir" {
            data = PathBuf::from(it.next().ok_or("--data-dir needs a value")?);
        } else {
            files.push(arg.as_str());
        }
    }
    let [dev_path, test_path] = files[..] else {
        return Err(USAGE.into());
    };
    let tools = load_tools_with_recipes(&data)?;
    let (dev_text, test_text) = (
        read_text(Path::new(dev_path))?,
        read_text(Path::new(test_path))?,
    );
    let mut found: Vec<String> = Vec::new();
    for (name, text) in [(dev_path, &dev_text), (test_path, &test_text)] {
        found.extend(
            check_file(text, &tools)
                .iter()
                .map(|v| format!("{name}: {v:?}")),
        );
    }
    // A line that does not parse is already reported by `check_file`; the rest is still checked.
    let parsed =
        |text: &str| -> Vec<_> { text.lines().filter_map(|l| parse_case(l).ok()).collect() };
    let (dev, test) = (parsed(&dev_text), parsed(&test_text));
    let all: Vec<_> = dev.iter().chain(&test).cloned().collect();
    for (name, cases, shares) in [
        (dev_path, &dev, &DEV_SHARES),
        (test_path, &test, &TEST_SHARES),
    ] {
        found.extend(
            check_shares(cases, &tools, shares)
                .iter()
                .map(|v| format!("{name}: {v:?}")),
        );
    }
    found.extend(
        check_stored_families(&all, &tools)
            .iter()
            .map(|v| format!("{v:?}")),
    );
    found.extend(
        check_split(&dev, &test, &tools)
            .iter()
            .map(|v| format!("{v:?}")),
    );
    if found.is_empty() {
        return writeln!(out, "ok").map_err(|e| e.to_string());
    }
    found.push(format!("{} violations", found.len()));
    Err(found.join("\n"))
}

/// `table [--reference <file>] [--data-dir <dir>] <row files>`: the Markdown baseline table and
/// the decision rule (see `table`).
fn table_command(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let (mut files, mut data, mut reference) = (Vec::new(), PathBuf::from("data"), None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--data-dir" => data = PathBuf::from(it.next().ok_or("--data-dir needs a value")?),
            "--reference" => {
                reference = Some(load_reference(Path::new(
                    it.next().ok_or("--reference needs a value")?,
                ))?);
            }
            file => files.push(file),
        }
    }
    let tools = load_tools_with_recipes(&data)?;
    let rows = files
        .iter()
        .map(|f| load_row(Path::new(f)))
        .collect::<Result<Vec<_>, _>>()?;
    let table = format_table(&analyze(&rows, &tools)?, reference.as_ref());
    out.write_all(table.as_bytes()).map_err(|e| e.to_string())
}

fn read_runs(files: &[String]) -> Result<Vec<Run>, String> {
    files.iter().map(|f| Run::read(Path::new(f))).collect()
}

/// `--a <files...> --b <files...>`.
fn split_sides(args: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut side: Option<&mut Vec<String>> = None;
    for arg in args {
        match arg.as_str() {
            "--a" => side = Some(&mut a),
            "--b" => side = Some(&mut b),
            file => match side.as_deref_mut() {
                Some(list) => list.push(file.to_string()),
                None => return Err(USAGE.into()),
            },
        }
    }
    Ok((a, b))
}

/// `--flag value` pairs.
fn flags(args: &[String]) -> Result<BTreeMap<&str, &str>, String> {
    let mut out = BTreeMap::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?;
        if !flag.starts_with("--") || out.insert(flag.as_str(), value.as_str()).is_some() {
            return Err(format!("unexpected or repeated argument {flag}\n{USAGE}"));
        }
    }
    Ok(out)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_text(path: &Path) -> Result<String, String> {
    String::from_utf8(read(path)?).map_err(|e| format!("{}: {e}", path.display()))
}

/// UTC time as `2026-11-22T13:05:09Z`, from the system clock (days to civil date after Howard
/// Hinnant's algorithm). Only the log line reads the clock.
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn run_command(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let f = flags(args)?;
    let need = |name: &str| {
        f.get(name)
            .copied()
            .ok_or_else(|| format!("missing {name}\n{USAGE}"))
    };
    let strategy = need("--strategy")?;
    if !["two_step", "two_step_gated", "routed"].contains(&strategy) {
        return Err(format!(
            "unknown strategy {strategy}: two_step, two_step_gated and routed exist"
        ));
    }
    let routed = strategy == "routed";
    let gated = strategy == "two_step_gated";
    let on = |name: &str| -> Result<bool, String> {
        match f.get(name).copied() {
            None | Some("off") => Ok(false),
            Some("on") if gated => Ok(true),
            Some(other) => Err(format!(
                "{name} takes on or off, and only with two_step_gated: {other}"
            )),
        }
    };
    // Strategy `routed`, measured best on the development cases: the router reads the full text,
    // declines under a best score of 4.5, and both rules of code are on.
    let default_gates = if routed { ROUTED_GATES } else { "" };
    let opts = Options {
        gates: Gates::parse(f.get("--gates").copied().unwrap_or(default_gates))?,
        oracle: on("--oracle")?,
        reverse: on("--reverse")?,
        only_step_one: on("--only-step-one")?,
        routed: match (routed, f.get("--router-threshold")) {
            (true, t) => Some(
                t.map_or(Ok(ROUTED_THRESHOLD), |t| t.parse::<f64>())
                    .map_err(|e| format!("--router-threshold: {e}"))?,
            ),
            (false, None) => None,
            (false, Some(_)) => return Err("--router-threshold needs --strategy routed".into()),
        },
        ask: match (routed, f.get("--router-ask")) {
            (true, spec) => AskRule::parse(spec.copied().unwrap_or(ROUTED_ASK))?,
            (false, None) => AskRule::Off,
            (false, Some(_)) => return Err("--router-ask needs --strategy routed".into()),
        },
        router_full: match f.get("--router-text").copied() {
            None => routed,
            Some("names") => false,
            Some("full") => true,
            Some(other) => return Err(format!("--router-text takes names or full, not {other}")),
        },
        encoder: match (routed, f.get("--encoder-gate")) {
            (true, Some(endpoint)) => {
                let data = Path::new(f.get("--data-dir").copied().unwrap_or("data"));
                let config = serde_json::from_str(&read_text(&data.join("encoder/gate.json"))?)
                    .map_err(|e| format!("encoder/gate.json: {e}"))?;
                let timeout = f
                    .get("--timeout")
                    .map_or(Ok(120), |t| t.parse::<u64>())
                    .map_err(|e| format!("--timeout: {e}"))?;
                Some(crate::encoder::FlagGate::new(
                    endpoint,
                    config,
                    crate::encoder::load_statements(data)?,
                    timeout,
                )?)
            }
            (false, Some(_)) => return Err("--encoder-gate needs --strategy routed".into()),
            _ => None,
        },
        step_one: StepOneMode::parse(f.get("--step-one").copied().unwrap_or("plain"))?,
    };
    if !(gated || routed) && f.contains_key("--gates") {
        return Err("--gates needs --strategy two_step_gated or routed".into());
    }
    if routed
        && (opts.gates.margin.is_some() || opts.gates.none_gap.is_some() || opts.gates.fallback)
    {
        return Err("strategy routed runs the gates span, null and optional only".into());
    }
    if f.contains_key("--router-text") && !(routed || opts.step_one == StepOneMode::Router) {
        return Err("--router-text needs --strategy routed or --step-one router".into());
    }
    if routed && f.contains_key("--step-one") {
        return Err("--step-one does not apply to routed".into());
    }
    if !(gated || routed) && f.contains_key("--step-one") {
        return Err("--step-one needs --strategy two_step_gated".into());
    }
    let constrain = match need("--constrain")? {
        "on" => true,
        "off" => false,
        other => return Err(format!("--constrain takes on or off, not {other}")),
    };
    let timeout_secs = f
        .get("--timeout")
        .map_or(Ok(120), |t| t.parse::<u64>())
        .map_err(|e| format!("--timeout: {e}"))?;
    let keep_order = match f.get("--order").copied().unwrap_or("sorted") {
        "sorted" => false,
        "given" => true,
        other => return Err(format!("--order takes sorted or given, not {other}")),
    };
    let data = PathBuf::from(f.get("--data-dir").copied().unwrap_or("data"));
    let cases_path = Path::new(need("--cases")?);
    let out_path = Path::new(need("--out")?);

    let tools = load_tools_with_recipes(&data)?;
    let cases_bytes = read(cases_path)?;
    let cases = parse_cases(&String::from_utf8_lossy(&cases_bytes))
        .map_err(|e| format!("{}: {e}", cases_path.display()))?;
    let prompts = load_prompts(&data, f.get("--step2-prompt").copied())?;

    // Nothing is frozen until the owner has put test.jsonl in place.
    let frozen_text = read_text(&data.join("cases/test.jsonl")).unwrap_or_default();
    let recorded = read_text(&data.join("cases/test.sha256")).unwrap_or_default();
    let cases_sha256 = sha256_hex(&cases_bytes);
    let decision = decide(&cases_bytes, &cases, &frozen_text, &recorded);
    if let Decision::Refuse(why) = &decision {
        return Err(format!("refused: {why}"));
    }

    let config = RunConfig {
        endpoint: need("--endpoint")?.to_string(),
        model: need("--model")?.to_string(),
        strategy: strategy.to_string(),
        constrain,
        timeout_secs,
        slot_dir: f.get("--slot-dir").map(PathBuf::from),
        keep_order,
    };
    // Logged before the run starts, after every flag check: a run killed partway still leaves its line.
    if let Decision::Frozen { hash } = decision {
        let log = data.join("cases/test-runs.log");
        let line = format!("{}\t{}\t{strategy}\t{hash}\n", timestamp(), config.model);
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .and_then(|mut file| file.write_all(line.as_bytes()))
            .map_err(|e| format!("{}: {e}", log.display()))?;
    }
    let (label, records) = if routed {
        let step2 = f.get("--step2-prompt").map_or(String::new(), |_| {
            format!(",step2={}", &sha256_hex(prompts.step2.as_bytes())[..12])
        });
        let ask = if opts.ask == AskRule::Off {
            String::new()
        } else {
            format!(",ask={}", opts.ask.name())
        };
        let encoder = opts.encoder.as_ref().map_or(String::new(), |g| {
            format!(",encoder={}@{}", g.config.model, g.config.flag_floor)
        });
        let label = format!(
            "routed[text={},threshold={},gates={}{ask}{step2}{encoder}]",
            if opts.router_full { "full" } else { "names" },
            opts.routed.unwrap_or(ROUTED_THRESHOLD),
            opts.gates.names()
        );
        (label, run_gated(&config, &prompts, &cases, &tools, &opts))
    } else if gated {
        let label = format!(
            "two_step_gated[{}]{}{}+{}",
            f.get("--gates").copied().unwrap_or(""),
            if opts.oracle { "+oracle" } else { "" },
            if opts.reverse { "+reverse" } else { "" },
            format!("{:?}", opts.step_one).to_lowercase()
        );
        (label, run_gated(&config, &prompts, &cases, &tools, &opts))
    } else {
        (
            config.strategy.clone(),
            run_cases(&config, &prompts, &cases, &tools),
        )
    };
    let run = Run {
        header: Header {
            model: config.model.clone(),
            strategy: label,
            constrain,
            cases_sha256,
            prompt_sha256: prompts.sha256(),
        },
        records,
    };
    run.write(out_path)?;
    writeln!(
        out,
        "wrote {} records to {}",
        run.records.len(),
        out_path.display()
    )
    .map_err(|e| e.to_string())
}

/// `prepare-slots`: save the state of the 22 fixed prompt starts into `--slot-dir`, which must be
/// the directory the server runs with as `--slot-save-path`. One line per file: name, tokens, size.
fn prepare_command(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let f = flags(args)?;
    let need = |name: &str| {
        f.get(name)
            .copied()
            .ok_or_else(|| format!("missing {name}\n{USAGE}"))
    };
    let data = PathBuf::from(f.get("--data-dir").copied().unwrap_or("data"));
    let tools = load_tools_with_recipes(&data)?;
    let prompts = load_prompts(&data, f.get("--step2-prompt").copied())?;
    let config = RunConfig {
        endpoint: need("--endpoint")?.to_string(),
        model: need("--model")?.to_string(),
        strategy: f.get("--strategy").copied().unwrap_or("two_step").into(),
        constrain: true,
        timeout_secs: 120,
        slot_dir: Some(PathBuf::from(need("--slot-dir")?)),
        keep_order: false,
    };
    for s in prepare_slots(&config, &prompts, &tools)? {
        writeln!(out, "{}\t{} tokens\t{} bytes", s.file, s.tokens, s.bytes)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
