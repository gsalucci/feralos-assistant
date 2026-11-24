//! What a front end shows, as a function of the events it received: the model of the window (and
//! of the terminal front end), with no toolkit in it, so it is tested without a screen.
//!
//! The rules a front end must keep live here, not in its drawing code: a line is sent only when
//! the conversation waits for one; a number key answers a choice only while nothing is typed; a
//! destructive confirmation has no shortcut at all (the word is typed and sent as any line); a
//! hidden value is sent and forgotten, and what the model shows for it is the service's `[hidden]`.

use crate::{Block, ByeReason, Event, Input, Request, Screen, Typed};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub conversation: String,
    pub blocks: Vec<Block>,
    pub input: Input,
    /// The last screen of the conversation; `None` before the first one.
    pub seq: Option<u64>,
    /// The waiting line ("Thinking…"), while there is one.
    pub notice: Option<String>,
    /// The model servers on their way up, until they are ready.
    pub progress: Option<String>,
    /// The last refusal of the service, until the next screen.
    pub problem: Option<String>,
    /// The service ended: nothing more is sent on this connection.
    pub ended: Option<ByeReason>,
}

impl View {
    pub fn new(conversation: &str) -> View {
        View {
            conversation: conversation.to_string(),
            blocks: Vec::new(),
            input: Input::Busy,
            seq: None,
            notice: None,
            progress: None,
            problem: None,
            ended: None,
        }
    }

    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Screen(Screen {
                conversation,
                seq,
                blocks,
                input,
            }) => {
                // another conversation, or a screen that was already shown
                if conversation != self.conversation || self.seq.is_some_and(|s| seq <= s) {
                    return;
                }
                self.blocks.extend(blocks);
                self.input = input;
                self.seq = Some(seq);
                self.problem = None;
            }
            Event::Notice { conversation, text } => {
                if conversation == self.conversation {
                    self.notice = text;
                }
            }
            Event::Welcome { ready, .. } => {
                if ready {
                    self.progress = None;
                }
            }
            Event::Progress { text, ready } => self.progress = (!ready).then_some(text),
            Event::Error { message, .. } => self.problem = Some(message),
            Event::Bye { reason } => {
                self.ended = Some(reason);
                self.input = Input::Busy;
                self.notice = None;
            }
            Event::Status(_) => {}
        }
    }

    /// Whether the entry field hides what is typed.
    pub fn entry_hidden(&self) -> bool {
        self.input == Input::Hidden
    }

    /// Whether the entry field takes a line at all.
    pub fn waits(&self) -> bool {
        self.ended.is_none() && self.seq.is_some() && self.input != Input::Busy
    }

    /// The request for the line in the entry field (the Enter key); `None` when the conversation
    /// waits for nothing, and for an empty line outside a hidden prompt.
    pub fn say(&self, typed: &str) -> Option<Request> {
        if !self.waits() || (typed.trim().is_empty() && !self.entry_hidden()) {
            return None;
        }
        Some(Request::Say {
            conversation: self.conversation.clone(),
            reply_to: self.seq?,
            text: Typed(typed.to_string()),
        })
    }

    /// The request for option `number` (from 1) of a choice: its button, or its number key while
    /// the entry field is empty. `None` everywhere else, a destructive confirmation included.
    pub fn choose(&self, number: usize, entry: &str) -> Option<Request> {
        match &self.input {
            Input::Choice { options }
                if entry.is_empty() && (1..=options.len()).contains(&number) =>
            {
                self.say(&number.to_string())
            }
            _ => None,
        }
    }

    /// The request of the Escape key at a question: give no value, drop what was asked.
    pub fn cancel(&self) -> Option<Request> {
        if !self.waits() || self.input == Input::Line {
            return None;
        }
        Some(Request::Cancel {
            conversation: self.conversation.clone(),
            reply_to: self.seq?,
        })
    }
}

/// What the Escape key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Escape {
    /// At a question: send this, the question is dropped.
    Cancel(Request),
    /// The balloon closes; the button and the conversation stay.
    Close,
    Nothing,
}

/// A front end with one entry field: the model above and what is typed in the field. The window
/// is this and its drawing; the drawing decides nothing.
#[derive(Clone, PartialEq, Eq)]
pub struct Front {
    pub view: View,
    /// What is typed in the entry field. It may be a password: no debug print shows it.
    pub entry: String,
    /// The floating button with its balloon, not the ordinary window.
    pub overlay: bool,
    /// The conversation is on the screen: always for the ordinary window, for the overlay while
    /// its balloon is open.
    pub open: bool,
    /// An answer arrived while the balloon was closed: the button shows a mark until it opens.
    pub unread: bool,
}

impl std::fmt::Debug for Front {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Front {{ view: {:?}, entry: [typed], overlay: {}, open: {}, unread: {} }}",
            self.view, self.overlay, self.open, self.unread
        )
    }
}

impl Front {
    /// The balloon of the overlay starts closed: the assistant shows nothing before it is asked.
    pub fn new(conversation: &str, overlay: bool) -> Front {
        Front {
            view: View::new(conversation),
            entry: String::new(),
            overlay,
            open: !overlay,
            unread: false,
        }
    }

    /// The button was clicked or the key pressed: the balloon opens or closes. Returns whether
    /// it is open now. Opening it is what reads the answers that came meanwhile.
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open || !self.overlay;
        self.unread &= !self.open;
        self.open
    }

    /// The balloon lost the focus.
    pub fn close(&mut self) {
        self.open = !self.overlay;
    }

    /// Whether the button shows that the assistant is working. It is the only thing the button
    /// ever shows by itself, and only after the person asked something.
    pub fn working(&self) -> bool {
        let view = &self.view;
        view.ended.is_none()
            && (view.notice.is_some() || (view.seq.is_some() && view.input == Input::Busy))
    }

    pub fn apply(&mut self, event: Event) {
        let (before, was_hidden) = (self.view.seq, self.view.entry_hidden());
        let shown = self.view.blocks.len();
        self.view.apply(event);
        // an answer (anything but the echo of the person's own line) while nobody looks
        let answered = |b: &Block| !matches!(b, Block::Person { .. });
        if !self.open && self.view.blocks[shown..].iter().any(answered) {
            self.unread = true;
        }
        // What was typed hidden is never shown by a later, open field, and what was typed in the
        // open is never taken for a hidden value.
        if self.view.seq != before && (was_hidden || self.view.entry_hidden() || !self.view.waits())
        {
            self.entry.clear();
        }
    }

    /// The entry field changed to `now`. A digit typed into the empty field at a choice answers
    /// it at once; everything else is only kept.
    pub fn typed(&mut self, now: String) -> Option<Request> {
        let digit = now.parse::<usize>().ok().filter(|_| now.len() == 1);
        let chosen = digit.and_then(|n| self.view.choose(n, &self.entry));
        if chosen.is_some() {
            self.entry.clear();
        } else if self.view.waits() {
            self.entry = now;
        }
        chosen
    }

    /// The Enter key: the request for the line typed, and the field is emptied.
    pub fn submit(&mut self) -> Option<Request> {
        let request = self.view.say(&self.entry)?;
        self.entry.clear();
        Some(request)
    }

    /// The button of option `number` at a choice.
    pub fn press(&mut self, number: usize) -> Option<Request> {
        let request = self.view.choose(number, "")?;
        self.entry.clear();
        Some(request)
    }

    pub fn escape(&mut self) -> Escape {
        match self.view.cancel() {
            Some(request) => {
                self.entry.clear();
                Escape::Cancel(request)
            }
            None if self.overlay => {
                self.open = false;
                Escape::Close
            }
            None => Escape::Nothing,
        }
    }
}

/// A table as lines of plain text, its columns padded to one width: what a front end shows in
/// the block of the daemon's text, in a fixed-width font. Nothing in a cell can become a control.
pub fn table_lines(columns: &[String], rows: &[Vec<String>]) -> Vec<String> {
    let width = |i: usize| {
        rows.iter()
            .filter_map(|r| r.get(i))
            .chain(columns.get(i))
            .map(|c| c.chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..columns.len()).map(width).collect();
    let line = |cells: &[String]| {
        let padded: Vec<String> = widths
            .iter()
            .enumerate()
            .map(|(i, w)| format!("{:w$}", cells.get(i).map_or("", String::as_str)))
            .collect();
        padded.join("  ").trim_end().to_string()
    };
    std::iter::once(line(columns))
        .chain(rows.iter().map(|r| line(r)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(seq: u64, blocks: Vec<Block>, input: Input) -> Event {
        Event::Screen(Screen {
            conversation: "main".into(),
            seq,
            blocks,
            input,
        })
    }

    fn says(text: &str) -> Block {
        Block::Assistant { text: text.into() }
    }

    #[test]
    fn a_screen_adds_its_blocks_once_and_sets_what_is_waited_for() {
        let mut v = View::new("main");
        assert_eq!(
            v.say("hello"),
            None,
            "nothing is sent before the first screen"
        );
        v.apply(screen(1, vec![says("Hello.")], Input::Line));
        v.apply(screen(1, vec![says("Hello.")], Input::Line));
        v.apply(Event::Screen(Screen {
            conversation: "other".into(),
            seq: 9,
            blocks: vec![says("not mine")],
            input: Input::Hidden,
        }));
        assert_eq!(v.blocks, vec![says("Hello.")]);
        assert_eq!(v.seq, Some(1));
        assert_eq!(v.say("  "), None);
        assert_eq!(
            v.say("users"),
            Some(Request::Say {
                conversation: "main".into(),
                reply_to: 1,
                text: Typed("users".into())
            })
        );
        v.apply(screen(2, vec![], Input::Busy));
        assert_eq!(v.say("more"), None, "the service is working");
    }

    #[test]
    fn a_number_key_answers_a_choice_only_while_nothing_is_typed() {
        let mut v = View::new("main");
        let options = vec!["Restart".to_string(), "Stop".to_string()];
        v.apply(screen(4, vec![], Input::Choice { options }));
        assert!(matches!(v.choose(2, ""), Some(Request::Say { text, .. }) if text.0 == "2"));
        assert_eq!(v.choose(3, ""), None);
        assert_eq!(v.choose(0, ""), None);
        assert_eq!(
            v.choose(1, "restart the"),
            None,
            "the digit belongs to the line"
        );
    }

    #[test]
    fn a_destructive_confirmation_has_no_shortcut_the_word_is_typed() {
        let mut v = View::new("main");
        let word = "delete".to_string();
        v.apply(screen(7, vec![], Input::TypedWord { word }));
        for n in 0..10 {
            assert_eq!(v.choose(n, ""), None);
        }
        assert_eq!(v.say(""), None, "the Enter key alone confirms nothing");
        assert!(matches!(
            v.say("delete"),
            Some(Request::Say { reply_to: 7, .. })
        ));
        assert!(matches!(
            v.cancel(),
            Some(Request::Cancel { reply_to: 7, .. })
        ));
    }

    #[test]
    fn a_hidden_prompt_hides_the_entry_and_takes_an_empty_value() {
        let mut v = View::new("main");
        v.apply(screen(3, vec![says("Password:")], Input::Hidden));
        assert!(v.entry_hidden());
        assert!(v.say("").is_some());
        let request = v.say("hunter2").expect("sent");
        assert!(!format!("{request:?}").contains("hunter2"), "{request:?}");
        v.apply(screen(
            4,
            vec![Block::Person {
                text: crate::HIDDEN_SHOWN.into(),
            }],
            Input::Busy,
        ));
        assert!(!format!("{v:?}").contains("hunter2"));
    }

    #[test]
    fn notices_progress_refusals_and_the_end_are_kept_apart_from_the_conversation() {
        let mut v = View::new("main");
        v.apply(Event::Progress {
            text: "Loading the language model…".into(),
            ready: false,
        });
        assert_eq!(v.progress.as_deref(), Some("Loading the language model…"));
        v.apply(Event::Progress {
            text: "Ready.".into(),
            ready: true,
        });
        assert_eq!(v.progress, None);
        v.apply(screen(1, vec![], Input::Line));
        v.apply(Event::Notice {
            conversation: "main".into(),
            text: Some("Thinking…".into()),
        });
        v.apply(Event::Notice {
            conversation: "other".into(),
            text: None,
        });
        assert_eq!(v.notice.as_deref(), Some("Thinking…"));
        v.apply(Event::Error {
            code: crate::ErrorCode::Stale,
            message: "That screen was already answered.".into(),
            reply_to: Some(0),
        });
        assert!(v.problem.is_some() && v.blocks.is_empty());
        v.apply(screen(2, vec![], Input::Line));
        assert_eq!(v.problem, None);
        v.apply(Event::Bye {
            reason: ByeReason::Idle,
        });
        assert_eq!((v.say("hello"), v.ended), (None, Some(ByeReason::Idle)));
    }

    fn front_at(input: Input, overlay: bool) -> Front {
        let mut f = Front::new("main", overlay);
        f.toggle();
        f.apply(screen(1, vec![], input));
        f
    }

    #[test]
    fn the_window_sends_a_line_on_enter_and_a_digit_at_a_choice_at_once() {
        let options = vec!["Restart".to_string(), "Stop".to_string()];
        let mut f = front_at(Input::Choice { options }, false);
        assert_eq!(
            f.typed("7".into()),
            None,
            "no seventh option: the digit is text"
        );
        assert_eq!(f.entry, "7");
        assert_eq!(f.typed("72".into()), None);
        f.entry.clear();
        assert!(matches!(f.typed("2".into()), Some(Request::Say { text, .. }) if text.0 == "2"));
        assert_eq!(f.entry, "");
        assert!(matches!(f.press(1), Some(Request::Say { text, .. }) if text.0 == "1"));
        // a line: nothing is sent before the Enter key
        let mut f = front_at(Input::Line, false);
        assert_eq!(f.typed("1".into()), None);
        assert_eq!(f.typed("1 more user".into()), None);
        assert!(matches!(f.submit(), Some(Request::Say { text, .. }) if text.0 == "1 more user"));
        assert_eq!(f.entry, "");
        assert_eq!(f.submit(), None);
    }

    #[test]
    fn the_window_confirms_a_destructive_action_only_with_the_word_typed_and_entered() {
        let word = "delete".to_string();
        let mut f = front_at(Input::TypedWord { word }, false);
        assert_eq!(f.submit(), None);
        for n in 1..10 {
            assert_eq!(f.press(n), None);
            assert_eq!(f.typed(n.to_string()), None);
            f.entry.clear();
        }
        for (i, _) in "delete".char_indices() {
            assert_eq!(
                f.typed("delete"[..=i].to_string()),
                None,
                "typing sends nothing"
            );
        }
        assert!(matches!(f.submit(), Some(Request::Say { text, .. }) if text.0 == "delete"));
    }

    #[test]
    fn a_hidden_value_leaves_the_window_with_the_request_and_shows_in_no_debug_print() {
        let mut f = front_at(Input::Hidden, true);
        assert_eq!(f.typed("hunter2".into()), None);
        assert!(!format!("{f:?}").contains("hunter2"));
        let sent = f.submit().expect("sent");
        assert_eq!(f.entry, "");
        assert!(!format!("{sent:?} {f:?}").contains("hunter2"));
        // half a hidden value is gone when the field opens again
        f.typed("half a password".into());
        f.apply(screen(2, vec![], Input::Line));
        assert_eq!(f.entry, "");
        // a line being typed survives a screen caused by another front end, but is never taken
        // for a hidden value
        f.typed("half a line".into());
        f.apply(screen(3, vec![], Input::Line));
        assert_eq!(f.entry, "half a line");
        f.apply(screen(4, vec![], Input::Hidden));
        assert_eq!(f.entry, "");
    }

    #[test]
    fn escape_drops_a_question_first_and_closes_only_the_balloon() {
        let mut floating = front_at(Input::Hidden, true);
        assert!(matches!(
            floating.escape(),
            Escape::Cancel(Request::Cancel { reply_to: 1, .. })
        ));
        floating.apply(screen(2, vec![], Input::Line));
        assert_eq!(floating.escape(), Escape::Close);
        assert!(!floating.open);
        let mut window = front_at(Input::Line, false);
        assert_eq!(window.escape(), Escape::Nothing);
    }

    #[test]
    fn the_button_shows_work_and_an_unread_answer_and_nothing_before_it_is_asked() {
        let mut f = Front::new("main", true);
        // connected, greeted, the opening screen: the balloon stays closed and nothing is marked
        f.apply(screen(1, vec![], Input::Line));
        assert_eq!((f.open, f.unread, f.working()), (false, false, false));
        assert!(f.toggle());
        // the person asks and closes the balloon while the assistant works
        let asked = Block::Person {
            text: "users".into(),
        };
        f.apply(screen(2, vec![asked], Input::Busy));
        assert!(!f.toggle());
        assert_eq!(
            (f.unread, f.working()),
            (false, true),
            "the echo of the own line is no answer"
        );
        f.apply(screen(3, vec![says("These are the users.")], Input::Line));
        assert_eq!((f.unread, f.working()), (true, false));
        // opening the balloon reads it; losing the focus closes it again
        assert!(f.toggle());
        assert!(!f.unread);
        f.close();
        assert!(!f.open);
        // the ordinary window is always open and marks nothing
        let mut window = Front::new("main", false);
        window.apply(screen(1, vec![says("Hello.")], Input::Line));
        assert_eq!((window.open, window.unread), (true, false));
        assert!(window.toggle());
        window.close();
        assert!(window.open);
    }

    #[test]
    fn a_table_is_plain_lines_with_padded_columns() {
        let columns = vec!["name".to_string(), "number".to_string()];
        let rows = vec![
            vec!["ada".to_string(), "1000".to_string()],
            vec!["[ Confirm ]".to_string()],
        ];
        assert_eq!(
            table_lines(&columns, &rows),
            ["name         number", "ada          1000", "[ Confirm ]"]
        );
    }
}
