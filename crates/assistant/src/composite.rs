//! The composite executor of `docs/designs/recipe-core.md`, section 5: it implements the executor trait of the
//! dialogue, sends an action that is a recipe to the runner and every other action to ursine. Routing is by the
//! catalogue, never by the call's own text; ursine's side is never given a recipe (and `Call::to_action` would refuse
//! it anyway), and no ursine login can follow from a recipe: only ursine's side holds a session.

use crate::catalog::{Call, Catalog};
use crate::dialogue::Ursine;
use crate::lists::{ListEntry, SystemLists};
use crate::recipe::{LIST_PREFIX, RECIPE_LISTS};
use crate::runner::{Availability, Ended, RunEnv, RunResult, Runner};

/// What the last call ended as, for the questions the dialogue asks after it.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    /// An ursine call (or none yet): ursine's side answers.
    Ursine,
    Recipe { unknown: bool, nothing: bool },
}

pub struct Composite<'a> {
    cat: &'a Catalog,
    ursine: Box<dyn Ursine + 'a>,
    runner: Runner<'a>,
    last: Last,
    /// The audit line of the last recipe run (`Ursine::ran`).
    ran: Option<String>,
}

impl<'a> Composite<'a> {
    pub fn new(cat: &'a Catalog, ursine: Box<dyn Ursine + 'a>, env: RunEnv) -> Composite<'a> {
        Composite { cat, ursine, runner: Runner::new(cat, env), last: Last::Ursine, ran: None }
    }

    /// The run of a recipe, as the dialogue reads it: the program's text for a read, an error for everything that is no
    /// success. An error that says "nothing ran" is a whole sentence of the language file; the others are the reason
    /// the dialogue words and frames.
    fn run(&mut self, call: &Call) -> Result<String, String> {
        let result = self.runner.run(call);
        self.ran = Some(audit_line(&result));
        let say = |key: &str, fill: &[(&str, &str)]| self.cat.say(key, fill);
        let program = result.program.clone();
        let (unknown, nothing, out) = match result.ended {
            Ended::Done { stdout } => (false, false, Ok(stdout)),
            Ended::Failed { code, stdout, stderr } => {
                let text = [stderr, stdout].into_iter().find(|t| !t.trim().is_empty());
                let reason = text.unwrap_or_else(|| format!("{program} ended with the status {}", code.map_or("none".to_string(), |c| c.to_string())));
                (false, false, Err(reason))
            }
            Ended::TimedOut { seconds } => {
                (true, false, Err(say("recipe_timed_out", &[("program", &program), ("seconds", &seconds.to_string())])))
            }
            Ended::Refused(refusal) => (false, true, Err(refusal.say(self.cat))),
            Ended::Missing(Availability::MissingProgram(p)) => {
                let package = self.cat.recipe(&call.action).and_then(|r| r.install.clone());
                let text = match package {
                    Some(package) => say("recipe_missing_program", &[("program", &p), ("package", &package)]),
                    None => say("recipe_missing_program_plain", &[("program", &p)]),
                };
                (false, true, Err(text))
            }
            Ended::Missing(Availability::MissingOneOf { say: key }) => (false, true, Err(say(&key, &[]))),
            Ended::Missing(Availability::Found(_)) => (false, true, Err(say("recipe_not_applied", &[("reason", "")]))),
            Ended::NotStarted(why) => (false, true, Err(say("recipe_not_applied", &[("reason", &why)]))),
        };
        self.last = Last::Recipe { unknown, nothing };
        out
    }
}

impl Ursine for Composite<'_> {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        if self.cat.recipe(&call.action).is_some() {
            return self.run(call);
        }
        (self.last, self.ran) = (Last::Ursine, None);
        self.ursine.execute(call)
    }

    fn outcome_unknown(&self) -> bool {
        match self.last {
            Last::Recipe { unknown, .. } => unknown,
            Last::Ursine => self.ursine.outcome_unknown(),
        }
    }

    fn login_failed(&self) -> bool {
        self.last == Last::Ursine && self.ursine.login_failed()
    }

    fn ran(&self) -> Option<String> {
        self.ran.clone()
    }

    fn nothing_ran(&self) -> bool {
        matches!(self.last, Last::Recipe { nothing: true, .. })
    }

    fn pause(&mut self, d: std::time::Duration) {
        self.ursine.pause(d);
    }
}

/// What the audit file keeps of a run: the program and its arguments with every slot place `[hidden]`, how it ended, how long
/// it took and how many bytes each stream held. Never a value of a slot and never a word the program printed (counts only).
fn audit_line(r: &RunResult) -> String {
    let ended = match &r.ended {
        Ended::Done { .. } => "exit 0".to_string(),
        Ended::Failed { code: Some(c), .. } => format!("exit {c}"),
        Ended::Failed { code: None, .. } => "ended by a signal".to_string(),
        Ended::TimedOut { .. } => "timeout".to_string(),
        Ended::Refused(_) | Ended::Missing(_) | Ended::NotStarted(_) => "not started".to_string(),
    };
    let words = std::iter::once(r.program.as_str()).chain(r.shown_arguments.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
    format!("{words} | {ended} | {} ms | out {} | err {}", r.millis, r.out_bytes, r.err_bytes)
}

/// The lists of the machine, and the world a recipe runs in. The keys of the recipe lists go to the provider of the
/// recipe core; every other key to the lists of ursine.
pub struct CompositeLists {
    inner: Box<dyn SystemLists>,
    env: RunEnv,
}

impl CompositeLists {
    pub fn new(inner: Box<dyn SystemLists>, env: RunEnv) -> CompositeLists {
        CompositeLists { inner, env }
    }
}

impl SystemLists for CompositeLists {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        if key.starts_with(LIST_PREFIX) {
            // a list of the recipe core is always had, even empty; a key it does not provide cannot be had
            return RECIPE_LISTS.contains(&key).then(|| crate::runner::pictures(&self.env));
        }
        self.inner.entries(key)
    }

    fn ready(&self) -> bool {
        self.inner.ready()
    }

    fn preview(&self, call: &Call) -> Option<serde_json::Value> {
        self.inner.preview(call)
    }

    fn fresh(&self) {
        self.inner.fresh();
    }

    fn run_env(&self) -> Option<RunEnv> {
        Some(self.env.clone())
    }
}
