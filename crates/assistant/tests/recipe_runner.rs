//! The runner of `docs/designs/recipe-core.md`, 4.1 to 4.5, against fake programs in a throwaway world. No test
//! waits on the clock: the time limit test uses a program that sleeps far past a limit of one second and asserts
//! the outcome, never a duration.

mod acceptance;
mod recipe_support;
mod standin;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use acceptance::World;
use assistant::catalog::{Call, Catalog};
use assistant::runner::{Availability, Ended, RunEnv, RunResult, Runner, OUTPUT_CAP};
use serde_json::json;

struct Rig {
    w: World,
    cat: Catalog,
    log: std::path::PathBuf,
}

fn rig() -> Rig {
    let w = World::new(&[]);
    let log = w.root.join("argv.log");
    Rig { w, cat: recipe_support::catalog(), log }
}

impl Rig {
    /// A fake program that logs its arguments, one line per argument after a line with the program name, and then
    /// runs `body`.
    fn fake(&self, name: &str, body: &str) {
        let p = self.w.bin.join(name);
        let script = format!(
            "#!/bin/sh\n{{ printf 'RUN %s\\n' \"${{0##*/}}\"; for a in \"$@\"; do printf 'ARG %s\\n' \"$a\"; done; }} >> '{}'\n{body}\n",
            self.log.display()
        );
        std::fs::write(&p, script).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn env(&self) -> RunEnv {
        RunEnv::new(vec![self.w.bin.clone()], self.w.home.clone(), vec![self.w.share.clone()], self.w.home.join(".local/share"))
    }

    fn run(&self, call: &Call) -> RunResult {
        Runner::new(&self.cat, self.env()).run(call)
    }

    /// What the fakes logged: the lines `RUN name` and `ARG value`.
    fn logged(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(String::from).collect()
    }
}

fn wallpaper(path: &Path) -> Call {
    Call::new("wallpaper_set").with("image", json!(path.to_str().unwrap()))
}

#[test]
fn a_recipe_runs_its_program_with_the_exact_argument_list() {
    let r = rig();
    r.fake("wayle", "echo wayle-said-this");
    r.fake("swww", "true");
    let p = r.w.picture("Pictures/bg.png");
    let result = r.run(&wallpaper(&p));
    assert_eq!(result.ended, Ended::Done { stdout: "wayle-said-this\n".into() });
    let canonical = std::fs::canonicalize(&p).unwrap();
    assert_eq!(r.logged(), ["RUN wayle", "ARG wallpaper", "ARG set", &format!("ARG {}", canonical.display())]);
    assert_eq!(result.shown_arguments, ["wallpaper", "set", "[hidden]"]);
    assert_eq!(result.out_bytes, "wayle-said-this\n".len());
}

#[test]
fn a_value_with_spaces_quotes_and_shell_text_is_one_argument_and_no_shell_runs_it() {
    let r = rig();
    r.fake("gtk-launch", "true");
    let marker = r.w.root.join("marker");
    let nasty = format!("x y\" ; touch {} ; $(touch {}) `touch {}`", marker.display(), marker.display(), marker.display());
    // an application value with those characters is refused before anything runs
    let result = r.run(&Call::new("app_open").with("app", json!(nasty)));
    assert!(matches!(result.ended, Ended::Refused(_)), "{result:?}");
    assert!(r.logged().is_empty() && !marker.exists());
    // a picture whose file name holds spaces, quotes and shell characters is one argument all the same
    r.fake("wayle", "true");
    r.fake("awww", "true");
    let odd = r.w.picture(&format!("Pictures/a b \"c\" ;touch {};$(x).png", marker.display().to_string().replace('/', "_")));
    let result = r.run(&wallpaper(&odd));
    assert!(matches!(result.ended, Ended::Done { .. }), "{result:?}");
    let args: Vec<String> = r.logged().into_iter().filter(|l| l.starts_with("ARG ")).collect();
    assert_eq!(args.len(), 3, "{args:?}");
    assert!(args[2].contains("a b \"c\" ;touch"));
    assert!(!marker.exists());
}

#[test]
fn the_runner_builds_one_command_from_the_found_program_and_the_command_line() {
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runner.rs")).unwrap();
    let code: Vec<&str> = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    let constructors: Vec<&&str> = code.iter().filter(|l| l.contains("Command::new(")).collect();
    assert_eq!(constructors.len(), 1, "{constructors:?}");
    assert!(constructors[0].contains("Command::new(program)"));
    assert!(code.iter().any(|l| l.contains("command.args(r.command_line(&values))")));
    assert!(!code.iter().any(|l| l.contains(".arg(")), "arguments come only from the recipe's command line");
}

#[test]
fn a_program_found_only_outside_path_or_through_an_empty_entry_is_missing() {
    let r = rig();
    let elsewhere = r.w.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("gtk-launch"), "#!/bin/sh\ntouch missing-marker\n").unwrap();
    std::fs::set_permissions(elsewhere.join("gtk-launch"), std::fs::Permissions::from_mode(0o755)).unwrap();
    r.w.application("code.desktop", "Code", "");
    let call = Call::new("app_open").with("app", json!("code"));
    assert_eq!(r.run(&call).ended, Ended::Missing(Availability::MissingProgram("gtk-launch".into())));
    // an empty or relative entry of PATH means the current folder and is dropped
    let env = RunEnv::new(vec!["".into(), "relative".into(), ".".into(), r.w.bin.clone()], r.w.home.clone(), vec![r.w.share.clone()], r.w.home.join(".local/share"));
    assert_eq!(env.path, [r.w.bin.clone()]);
    let result = Runner::new(&r.cat, env).run(&call);
    assert!(matches!(result.ended, Ended::Missing(_)));
    assert!(!r.w.home.join("missing-marker").exists() && !elsewhere.join("missing-marker").exists());
}

#[test]
fn a_file_without_an_execute_bit_is_not_a_program() {
    let r = rig();
    std::fs::write(r.w.bin.join("gtk-launch"), "#!/bin/sh\ntrue\n").unwrap();
    r.w.application("code.desktop", "Code", "");
    let result = r.run(&Call::new("app_open").with("app", json!("code")));
    assert_eq!(result.ended, Ended::Missing(Availability::MissingProgram("gtk-launch".into())));
    assert!(!result.started());
}

#[test]
fn a_missing_engine_of_a_requires_group_runs_nothing_and_names_its_sentence() {
    let r = rig();
    r.fake("wayle", "true");
    let p = r.w.picture("Pictures/bg.png");
    let result = r.run(&wallpaper(&p));
    assert_eq!(result.ended, Ended::Missing(Availability::MissingOneOf { say: "recipe_no_engine".into() }));
    assert!(r.logged().is_empty(), "not even the recipe's own program runs");
    // either name of the pair satisfies the group
    for engine in ["swww", "awww"] {
        r.fake(engine, "true");
        assert!(matches!(r.run(&wallpaper(&p)).ended, Ended::Done { .. }), "{engine}");
        std::fs::remove_file(r.w.bin.join(engine)).unwrap();
    }
}

#[test]
fn availability_is_the_lookup_the_run_uses() {
    let r = rig();
    let recipe = r.cat.recipe("app_open").unwrap();
    let runner = Runner::new(&r.cat, r.env());
    assert_eq!(runner.availability(recipe), Availability::MissingProgram("gtk-launch".into()));
    r.fake("gtk-launch", "true");
    assert_eq!(runner.availability(recipe), Availability::Found(r.w.bin.join("gtk-launch")));
}

#[test]
fn a_refused_value_starts_nothing() {
    let r = rig();
    r.fake("wayle", "true");
    r.fake("awww", "true");
    let out = r.w.outside_picture("o.png");
    for call in [
        wallpaper(&out),
        Call::new("wallpaper_set"),
        Call::new("wallpaper_set").with("image", json!("--output=x")),
        Call::new("wallpaper_set").with("image", json!(out.to_str().unwrap())).with("program", json!("sh")),
        Call::new("reboot"),
        Call::new("volume_set").with("level", json!(101)),
    ] {
        let result = r.run(&call);
        assert!(matches!(result.ended, Ended::Refused(_)), "{call:?}: {result:?}");
        assert!(!result.started());
    }
    assert!(r.logged().is_empty());
}

#[test]
fn a_failing_program_is_a_failed_run_with_its_status_and_its_output() {
    let r = rig();
    r.fake("gtk-launch", "echo out; echo 'gtk-launch: no such application' >&2; exit 2");
    r.w.application("code.desktop", "Code", "");
    let result = r.run(&Call::new("app_open").with("app", json!("code")));
    assert_eq!(result.ended, Ended::Failed { code: Some(2), stdout: "out\n".into(), stderr: "gtk-launch: no such application\n".into() });
    assert!(result.started());
}

#[test]
fn a_program_that_outlasts_its_limit_is_stopped_and_the_outcome_is_unknown() {
    let r = rig();
    // `exec` makes the sleeping program the one the runner kills
    r.fake("niri", "exec sleep 300");
    let result = r.run(&Call::new("screen_wait"));
    assert_eq!(result.ended, Ended::TimedOut { seconds: 1 });
    assert!(result.started());
}

#[test]
fn an_output_over_the_cap_keeps_65536_bytes_and_counts_the_rest() {
    let r = rig();
    r.fake("wayle", "yes x | head -c 10485760");
    let result = r.run(&Call::new("volume_get"));
    let Ended::Done { stdout } = &result.ended else { panic!("{result:?}") };
    assert_eq!((stdout.len(), result.out_bytes), (OUTPUT_CAP, 10_485_760));
    assert_eq!(result.err_bytes, 0);
}

#[test]
fn a_program_that_keeps_its_pipes_open_after_it_exits_does_not_hold_the_runner() {
    let r = rig();
    // the background child holds the pipes for 300 seconds; the runner returns after its grace
    r.fake("wayle", "echo launched; sleep 300 &");
    let result = r.run(&Call::new("volume_get"));
    let Ended::Done { stdout } = &result.ended else { panic!("{result:?}") };
    assert_eq!(stdout, "launched\n");
}

#[test]
fn the_child_sees_the_inherited_environment_a_working_folder_of_home_and_a_closed_input() {
    let r = rig();
    r.fake("wayle", "echo \"manifest=$CARGO_MANIFEST_DIR\"; pwd; read line; echo \"read=$?\"");
    let result = r.run(&Call::new("volume_get"));
    let Ended::Done { stdout } = &result.ended else { panic!("{result:?}") };
    let home = std::fs::canonicalize(&r.w.home).unwrap();
    let want = format!("manifest={}\n{}\nread=1\n", std::env::var("CARGO_MANIFEST_DIR").unwrap(), home.display());
    assert_eq!(stdout, &want);
}

/// Run this test binary again with the variables of one case, since a test never sets a process-wide variable.
#[test]
fn inherit_reads_the_three_variables() {
    if let Ok(case) = std::env::var("RECIPE_ENV_CASE") {
        let env = RunEnv::inherit();
        let home = std::env::var("HOME").unwrap();
        match case.as_str() {
            "all" => {
                assert_eq!(env.path, [Path::new("/a/bin"), Path::new("/b/bin")]);
                assert_eq!(env.home.as_deref(), std::fs::canonicalize(&home).ok().as_deref());
                assert_eq!(env.data_dirs, [Path::new("/d1"), Path::new("/d2")]);
                assert_eq!(env.data_home, Path::new("/dh"));
            }
            "defaults" => {
                assert!(env.path.is_empty());
                assert_eq!(env.data_dirs, [Path::new("/usr/share")]);
                assert_eq!(env.data_home, Path::new(&home).join(".local/share"));
            }
            "relative_home" => assert!(env.home.is_none()),
            other => panic!("{other}"),
        }
        return;
    }
    let w = World::new(&[]);
    let home = w.home.to_str().unwrap();
    let me = std::env::current_exe().unwrap();
    let child = |case: &str, set: &[(&str, &str)], unset: &[&str]| {
        let mut c = Command::new(&me);
        c.args(["--exact", "inherit_reads_the_three_variables", "--test-threads=1"]).env("RECIPE_ENV_CASE", case);
        for (k, v) in set {
            c.env(k, v);
        }
        for k in unset {
            c.env_remove(k);
        }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{case}: {}", String::from_utf8_lossy(&out.stdout));
    };
    child("all", &[("PATH", ":relative:/a/bin::/b/bin"), ("HOME", home), ("XDG_DATA_DIRS", "/d1:/d2"), ("XDG_DATA_HOME", "/dh")], &[]);
    child("defaults", &[("HOME", home), ("XDG_DATA_DIRS", "")], &["PATH", "XDG_DATA_HOME"]);
    child("relative_home", &[("HOME", "relative")], &[]);
}

#[test]
fn a_slot_the_recipe_does_not_have_is_refused_even_when_every_given_value_is_good() {
    let r = rig();
    r.fake("wayle", "true");
    r.fake("awww", "true");
    let p = r.w.picture("Pictures/bg.png");
    let call = wallpaper(&p).with("program", json!("sh"));
    // the picture alone runs; the same call with an extra slot starts nothing
    assert!(matches!(r.run(&wallpaper(&p)).ended, Ended::Done { .. }));
    let before = r.logged().len();
    let result = r.run(&call);
    assert!(matches!(result.ended, Ended::Refused(_)) && !result.started(), "{result:?}");
    assert_eq!(r.logged().len(), before);
}
