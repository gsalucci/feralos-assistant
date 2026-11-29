//! The real conversation behind the service (`docs/designs/launcher-and-windows.md`, section 7,
//! step 6): the dialogue of `assistant chat`, made inside the conversation's own thread by the
//! factory, answering the service's messages with screens (`Turn`s) in place of text for a
//! terminal. The login password is asked of the front ends through `Host::hidden`; the waiting line
//! goes to them through a `Notifier` (`Host::notifier`).
//!
//! What the dialogue prints behind the gutter (`sanitize::GUTTER`) is text of the daemon, already
//! escaped by the one sanitizer: it leaves here as an `untrusted` block and nothing else, so no
//! front end can mistake it for the assistant's own words, a choice or a prompt.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use assistant_proto::{Block, Input};
use assistant_service::serve::{Engine, Factory, Host, Turn};

use crate::catalog::{builtin_tools, Catalog};
use crate::composite::{Composite, CompositeLists};
use crate::chat::{local_zone, login_name, Awaited, Notice, MODEL_TIMEOUT_SECS};
use crate::dialogue::{Dialogue, Params, Proposer, Ranker, Reply, Tag};
use crate::model::{HttpProposer, HttpRanker};
use crate::runner::RunEnv;
use crate::sanitize::GUTTER;
use crate::socket::{Awaiting, LiveLists, Session, SocketUrsine, DEFAULT_SOCKET};

/// The templates, read once for the whole service: a dialogue borrows them for its life.
fn catalog() -> Result<&'static Catalog, String> {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            Catalog::builtin()
                .map_err(|problems| format!("the templates do not load: {}", problems.join("; ")))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Lines of text that are not behind the gutter become `assistant` blocks (one for each run of
/// lines, without its empty lines at either end); the lines behind it become one `untrusted`
/// block for each run, the gutter removed. `rule` (the line the dialogue draws above a choice)
/// is left out.
fn blocks_of(text: &str, rule: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let (mut says, mut daemon): (Vec<&str>, Vec<String>) = (Vec::new(), Vec::new());
    fn say(out: &mut Vec<Block>, says: &mut Vec<&str>) {
        let text = says.join("\n");
        says.clear();
        if !text.trim().is_empty() {
            out.push(Block::Assistant {
                text: text.trim_matches('\n').to_string(),
            });
        }
    }
    for line in text.split('\n') {
        match line
            .strip_prefix(GUTTER)
            .or_else(|| (line == GUTTER.trim_end()).then_some(""))
        {
            Some(rest) => {
                say(&mut out, &mut says);
                daemon.push(rest.to_string());
            }
            None => {
                if !daemon.is_empty() {
                    out.push(Block::Untrusted {
                        lines: std::mem::take(&mut daemon),
                    });
                }
                if line != rule {
                    says.push(line);
                }
            }
        }
    }
    say(&mut out, &mut says);
    if !daemon.is_empty() {
        out.push(Block::Untrusted { lines: daemon });
    }
    out
}

/// A choice: its text without the numbered lines, and the sentence of each option as the person
/// is shown it (the numbered lines); when those do not match the options, the text stays whole
/// and each option is rendered as its sentence reads.
fn split_options(cat: &Catalog, r: &Reply) -> (String, Vec<String>) {
    let (mut text, mut options) = (String::new(), Vec::new());
    for l in r.text.lines() {
        match l.split_once(". ") {
            Some((n, rest)) if n.parse::<usize>().is_ok() && options.len() < r.options.len() => {
                options.push(rest.to_string())
            }
            _ => {
                text.push_str(l);
                text.push('\n');
            }
        }
    }
    if options.len() == r.options.len() {
        return (text, options);
    }
    let opts = crate::render::RenderOptions::default();
    let sentences = r.options.iter().map(|c| cat.render_shown(c, &opts));
    (r.text.clone(), sentences.collect())
}

/// The screen of a reply. `login_error`: why the login failed during the message, a sentence of our own
/// (`socket::Session::login`, never the daemon's text), shown unless the reply says it already.
fn turn_of(cat: &Catalog, r: &Reply, login_error: Option<&str>) -> Turn {
    let rule = cat.say("prompt_rule", &[]);
    // the line after a secret object named without its value is read hidden, so the options stay in
    // the text and no button is offered for it
    let (text, options) = match r.tag == Tag::Choose && !r.options.is_empty() && !r.secret_next {
        // the options travel in the input, one button or one number each
        true => {
            let (text, options) = split_options(cat, r);
            (text, Some(options))
        }
        false => (r.text.clone(), None),
    };
    let mut blocks = blocks_of(&text, &rule);
    if let Some(e) = login_error.filter(|e| !r.text.contains(e)) {
        blocks.extend(blocks_of(e, &rule));
    }
    let input = if let Some(word) = &r.typed {
        Input::TypedWord { word: word.clone() }
    } else if let Some(options) = options {
        Input::Choice { options }
    } else if crate::cli::asks_secret(cat, r) {
        Input::Hidden
    } else {
        Input::Line
    };
    Turn { blocks, input }
}

/// One conversation: the dialogue, the login and the lists it reads, and what the last screen
/// waited for. It lives and dies on the conversation's thread (the dialogue is not `Send`).
pub struct DialogueEngine {
    cat: &'static Catalog,
    d: Dialogue<'static>,
    session: Rc<RefCell<Session>>,
    waiting_for: Input,
}

impl DialogueEngine {
    /// The factory of the service: every conversation gets its own dialogue, talking to the model
    /// servers at these addresses and to ursine's daemon at its default socket.
    pub fn factory(model_endpoint: &str, embedding_endpoint: &str) -> Factory {
        let (model, embedding) = (model_endpoint.to_string(), embedding_endpoint.to_string());
        Arc::new(move |host| {
            let engine = DialogueEngine::connect(host, &model, &embedding)?;
            Ok(Box::new(engine))
        })
    }

    fn connect(host: Host, model_endpoint: &str, embedding_endpoint: &str) -> Result<Self, String> {
        crate::model::check_endpoint(model_endpoint)?;
        crate::model::check_endpoint(embedding_endpoint)?;
        let cat = catalog()?;
        let user = login_name()?;
        let proposer = HttpProposer::new(
            cat,
            builtin_tools(),
            model_endpoint,
            "model",
            MODEL_TIMEOUT_SECS,
        );
        let ranker = HttpRanker::new(
            embedding_endpoint.trim_end_matches('/'),
            cat,
            MODEL_TIMEOUT_SECS,
        );
        // the waiting line goes to the front ends, for both kinds of call
        let notice = Rc::new(Notice::on_host(host.notifier()));
        let thinking = cat.say("waiting_model", &[]);
        let asking = cat.say("waiting_ursine", &[]);
        let for_ursine = notice.clone();
        let awaiting: Awaiting = Box::new(move |call| for_ursine.during(&asking, call));
        DialogueEngine::with(
            host,
            Path::new(DEFAULT_SOCKET),
            &user,
            Box::new(Awaited(proposer, notice.clone(), thinking.clone())),
            Box::new(Awaited(ranker, notice, thinking)),
            Some(awaiting),
        )
    }

    /// An engine made of the given parts (the tests use a stand-in daemon's socket and answers
    /// they recorded). `awaiting` runs every exchange with the daemon.
    pub fn with(
        host: Host,
        socket: &Path,
        user: &str,
        mut proposer: Box<dyn Proposer>,
        mut ranker: Box<dyn Ranker>,
        awaiting: Option<Awaiting>,
    ) -> Result<Self, String> {
        let cat = catalog()?;
        // the one recorder of this conversation, handed down to every part that has a step to record
        let recorder = host.recorder();
        proposer.set_recorder(recorder.clone());
        ranker.set_recorder(recorder.clone());
        let name = user.to_string();
        let mut session = Session::new(
            socket,
            user,
            // the password is asked of the front ends, hidden, in the middle of the message
            Box::new(move |user| host.hidden(&format!("Password of {user} for ursine:"))),
        );
        session.set_recorder(recorder.clone());
        if let Some(awaiting) = awaiting {
            session.set_awaiting(awaiting);
        }
        let session = Rc::new(RefCell::new(session));
        let mut d = Dialogue::new(
            cat,
            builtin_tools(),
            crate::router::STEP1,
            proposer,
            Box::new(Composite::new(
                cat,
                Box::new(SocketUrsine {
                    cat,
                    session: session.clone(),
                }),
                RunEnv::inherit(),
            )),
            Box::new(CompositeLists::new(Box::new(LiveLists(session.clone())), RunEnv::inherit())),
            Params::default(),
        )?;
        d.set_ranker(ranker);
        if let Some(file) = crate::chat::audit_file_here() {
            d.set_audit_file(&file);
        }
        d.set_recorder(recorder);
        d.set_login_user(&name);
        if let Some(zone) = local_zone() {
            d.set_zone(zone);
        }
        Ok(DialogueEngine {
            cat,
            d,
            session,
            waiting_for: Input::Line,
        })
    }
}

impl Engine for DialogueEngine {
    /// What can be asked and how to drop a question: a screen with no words says nothing to
    /// someone who opened it for the first time.
    fn opening(&mut self) -> Turn {
        Turn {
            blocks: vec![Block::Assistant {
                text: self.cat.say("opening", &[]),
            }],
            input: Input::Line,
        }
    }

    fn shown(&self, text: &str) -> String {
        self.d.shown_request(text)
    }

    fn message(&mut self, text: &str, now: u64) -> Turn {
        self.session.borrow_mut().new_turn(now);
        let reply = self.d.message(text, now);
        let turn = turn_of(self.cat, &reply, self.session.borrow().login_error());
        self.waiting_for = turn.input.clone();
        turn
    }

    /// At a hidden prompt the dialogue is given the cancel signal (`Dialogue::cancel_hidden`), never a
    /// text, which drops the question at once: no value is sent (an empty one would be taken for a
    /// passphrase). At any other question nothing is dropped here and the same question stands.
    fn cancel(&mut self, now: u64) -> Turn {
        if self.waiting_for == Input::Hidden {
            self.session.borrow_mut().new_turn(now);
            let reply = self.d.cancel_hidden(now);
            let turn = turn_of(self.cat, &reply, self.session.borrow().login_error());
            self.waiting_for = turn.input.clone();
            return turn;
        }
        Turn {
            blocks: Vec::new(),
            input: self.waiting_for.clone(),
        }
    }

    fn set_screen(&mut self, lines: u32, columns: u32) {
        self.d.set_screen(lines as usize, columns as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat() -> &'static Catalog {
        catalog().unwrap()
    }

    fn untrusted(lines: &[&str]) -> Block {
        Block::Untrusted {
            lines: lines.iter().map(|l| (*l).to_string()).collect(),
        }
    }

    fn says(text: &str) -> Block {
        Block::Assistant { text: text.into() }
    }

    #[test]
    fn lines_behind_the_gutter_are_untrusted_text_and_the_others_are_the_assistants_words() {
        let text = "Here is the list.\n| ada 1000\n| [ Confirm ] \\u{1B}[2J\n\nAnything else?\n";
        let r = Reply::new(Tag::RunRead, text.to_string());
        let t = turn_of(cat(), &r, None);
        assert_eq!(
            t.blocks,
            vec![
                says("Here is the list."),
                untrusted(&["ada 1000", "[ Confirm ] \\u{1B}[2J"]),
                says("Anything else?"),
            ]
        );
        assert_eq!(t.input, Input::Line);
        // a line that only imitates the gutter is the assistant's: it is not behind it
        let fake = Reply::new(Tag::Info, " | not behind the gutter\n|no space".to_string());
        let t = turn_of(cat(), &fake, None);
        assert!(t
            .blocks
            .iter()
            .all(|b| matches!(b, Block::Assistant { .. })));
    }

    #[test]
    // was `a_failed_login_is_shown_once_behind_the_gutter` until the thirteenth critic round: the login error is a
    // sentence of our own now (`socket::Session::login`), never the daemon's text, so it is no text behind the gutter
    fn a_failed_login_is_shown_once_as_a_sentence_of_our_own() {
        let r = Reply::new(Tag::Refused, "Nothing was run.".to_string());
        let t = turn_of(cat(), &r, Some("the login as bob failed: wrong password"));
        assert_eq!(t.blocks, vec![says("Nothing was run."), says("the login as bob failed: wrong password")]);
        // the reply that says it already gets no second copy
        let said = Reply::new(Tag::Refused, "the login as bob failed: wrong password".to_string());
        let t = turn_of(cat(), &said, Some("the login as bob failed: wrong password"));
        assert_eq!(t.blocks, vec![says("the login as bob failed: wrong password")]);
    }

    #[test]
    fn a_destructive_confirmation_waits_for_its_typed_word_and_a_choice_shows_its_options() {
        let mut r = Reply::new(Tag::Confirm, "This cannot be undone.".to_string());
        r.typed = Some("deleteuser".into());
        let t = turn_of(cat(), &r, None);
        assert_eq!(
            t.input,
            Input::TypedWord {
                word: "deleteuser".into()
            }
        );
        let action = cat().actions()[0].name.clone();
        let mut r = Reply::new(
            Tag::Choose,
            format!(
                "{}\nWhich?\n1. First sentence\n2. Second sentence\nAnswer with a number.",
                cat().say("prompt_rule", &[])
            ),
        );
        let call = crate::catalog::Call {
            action,
            args: Default::default(),
        };
        r.options = vec![call.clone(), call];
        let t = turn_of(cat(), &r, None);
        assert_eq!(
            t.input,
            Input::Choice {
                options: vec!["First sentence".into(), "Second sentence".into()]
            }
        );
        // the options are in the input, not repeated as text, and the rule line is gone
        assert_eq!(t.blocks, vec![says("Which?\nAnswer with a number.")]);
    }

    /// The message names a secret object and gives no value for it (`set the password of bob to`): the
    /// reply carries it, and both front ends read the next line hidden, the window (`Input::Hidden`,
    /// even where the reply offers a choice: the options stay in its text) and the terminal of `chat` and
    /// `ask` (`cli::asks_secret`). A message that gives the value awaits nothing.
    #[test]
    fn the_line_after_a_secret_object_without_its_value_is_read_hidden_by_both_front_ends() {
        struct Nothing;
        impl Proposer for Nothing {
            fn propose(&mut self, _: &str, _: &str) -> crate::dialogue::Proposal {
                crate::dialogue::Proposal::Nothing
            }
        }
        struct Off;
        impl crate::dialogue::Ursine for Off {
            fn execute(&mut self, _: &crate::catalog::Call) -> Result<String, String> {
                Err("off".into())
            }
        }
        let lists = crate::lists::StaticLists::default();
        let mut d = Dialogue::new(cat(), builtin_tools(), crate::router::STEP1, Box::new(Nothing), Box::new(Off), Box::new(lists), Params::default()).unwrap();
        let r = d.message("set the password of bob to", 1);
        assert!(r.secret_next, "{}", r.text);
        assert_eq!(turn_of(cat(), &r, None).input, Input::Hidden, "{}", r.text);
        assert!(crate::cli::asks_secret(cat(), &r));
        let mut choice = Reply::new(Tag::Choose, "Which?\n1. First sentence\n2. Second sentence".into());
        let call = crate::catalog::Call { action: cat().actions()[0].name.clone(), args: Default::default() };
        choice.options = vec![call.clone(), call];
        choice.secret_next = true;
        let t = turn_of(cat(), &choice, None);
        assert_eq!(t.input, Input::Hidden);
        assert_eq!(t.blocks, vec![says("Which?\n1. First sentence\n2. Second sentence")]);
        d.message("cancel", 2);
        // a secret word with its value opens the hidden prompt too since the thirteenth fix round (a value the request
        // gives is never used), so both front ends read the next line hidden
        let r = d.message("the code is latte2026", 3);
        assert!(r.secret_next && crate::cli::asks_secret(cat(), &r), "{}", r.text);
        assert_eq!(turn_of(cat(), &r, None).input, Input::Hidden);
    }
}
