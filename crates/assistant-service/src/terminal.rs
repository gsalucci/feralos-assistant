//! The bare `assistant`: the conversation of the service in this terminal. It connects to the
//! service, starting it when none runs (one progress line for each change of a model server), then
//! drives `assistant_proto::view::Front`, the model of every front end, with the lines of the
//! terminal. The rules of what may be sent live in `Front`, not here: a digit typed at a choice
//! answers it, the word of a destructive confirmation is only ever what was typed, a hidden value
//! is read with the echo off and is sent once.

use std::io::Write;

use assistant_proto::view::{table_lines, Front};
use assistant_proto::{Block, Client, ClientKind, ErrorCode, Event, Input, Request, MAIN};

use crate::launch::connect_or_start;
use crate::tty;

/// Written before a line that is typed.
const PROMPT: &str = "> ";
/// The gutter of the daemon's text: nothing the assistant says itself starts with it.
const GUTTER: &str = "| ";
/// Removes the line the cursor is on.
const ERASE_LINE: &str = "\r\x1b[2K";
/// Fewest characters of a piece of a wrapped line, so a very narrow terminal cannot make one
/// character a line.
const MIN_PIECE: usize = 10;

/// Where a conversation reads its lines and learns the size of the screen. A line is read hidden
/// when the first argument says so; `None` is the end of the input, or a hidden line not given.
pub struct Terminal<'a, W: Write> {
    pub read: &'a mut dyn FnMut(bool) -> Option<String>,
    pub size: &'a mut dyn FnMut() -> Option<(usize, usize)>,
    pub out: W,
    /// Erase the waiting line when it ends (a real terminal; not a file or a pipe).
    pub erase: bool,
}

/// One line of text of the daemon behind the gutter. Where the terminal is narrower, the line is
/// cut here, so every piece has the gutter: the terminal's own wrapping would leave the
/// continuation without one, looking like the assistant's own words.
/// shortcut: width is counted in characters, so wide characters can still wrap on their own;
/// upgrade with a column-width table when text of the daemon in such scripts matters.
fn write_gutter(out: &mut impl Write, line: &str, width: Option<usize>) -> std::io::Result<()> {
    let room = width.map(|w| w.saturating_sub(GUTTER.len()).max(MIN_PIECE));
    let chars: Vec<char> = line.chars().collect();
    match room {
        Some(room) if chars.len() > room => chars
            .chunks(room)
            .try_for_each(|piece| writeln!(out, "{GUTTER}{}", piece.iter().collect::<String>())),
        _ => writeln!(out, "{GUTTER}{line}"),
    }
}

fn write_block(out: &mut impl Write, block: &Block, width: Option<usize>) -> std::io::Result<()> {
    match block {
        // what was typed is on the screen already, typed here
        Block::Person { text } => writeln!(out, "{PROMPT}{text}"),
        Block::Assistant { text } => writeln!(out, "{text}"),
        Block::Untrusted { lines } => lines.iter().try_for_each(|l| write_gutter(out, l, width)),
        Block::Table { columns, rows } => table_lines(columns, rows)
            .iter()
            .try_for_each(|l| write_gutter(out, l, width)),
    }
}

/// Runs the conversation `MAIN` on `client` until the input ends or the service does. The exit
/// status is 0 for an input that ended and for a service that said goodbye; the service going
/// away without a word is an error.
pub fn drive<W: Write>(mut client: Client, mut term: Terminal<'_, W>) -> Result<i32, String> {
    let said = |e: std::io::Error| e.to_string();
    let mut front = Front::new(MAIN, false);
    client.send(&Request::Open {
        conversation: MAIN.into(),
    })?;
    let mut shown = 0;
    // the service shows back what this terminal sent: the person has it on the screen already
    let mut echo_pending = false;
    let mut waiting_line = false;
    // a request went out and the service has not answered it yet: its first answer is a screen
    // (the line shown back, or the question dropped) or a refusal
    let mut unanswered = false;
    // the columns of the terminal as last asked; none for a pipe or a file, which are not wrapped
    let mut width = None;
    loop {
        // everything the service says, until it waits for the person (or ends)
        while unanswered || !front.view.waits() {
            if front.view.ended.is_some() {
                writeln!(term.out, "The assistant has stopped.").map_err(said)?;
                return Ok(0);
            }
            let Some(event) = client.event()? else {
                return Err("the service ended without a word".into());
            };
            // an error with a `reply_to` answers a request of this terminal: the line was not
            // taken, so nothing will be shown back. Any other error was not asked for (a model
            // server went down): it is no answer, and what is still owed stays owed.
            let refusal = matches!(event, Event::Error { reply_to: Some(_), .. });
            if let Event::Error {
                code: ErrorCode::Engine,
                message,
                ..
            } = &event
            {
                // the service could not make this conversation: nothing more will come
                return Err(message.clone());
            }
            if refusal {
                echo_pending = false;
            }
            if refusal || matches!(event, Event::Screen(_) | Event::Bye { .. }) {
                unanswered = false;
            }
            if let Event::Notice { text, .. } = &event {
                match text {
                    Some(text) => {
                        write!(term.out, "{text}").map_err(said)?;
                        waiting_line = true;
                    }
                    None if waiting_line && term.erase => {
                        write!(term.out, "{ERASE_LINE}").map_err(said)?;
                        waiting_line = false;
                    }
                    None => {
                        if std::mem::take(&mut waiting_line) {
                            writeln!(term.out).map_err(said)?;
                        }
                    }
                }
            }
            let is_screen = matches!(event, Event::Screen(_));
            front.apply(event);
            for block in &front.view.blocks[shown..] {
                if matches!(block, Block::Person { .. }) && std::mem::take(&mut echo_pending) {
                    continue;
                }
                write_block(&mut term.out, block, width).map_err(said)?;
            }
            shown = front.view.blocks.len();
            if let (true, Input::Choice { options }) = (is_screen, &front.view.input) {
                for (i, option) in options.iter().enumerate() {
                    writeln!(term.out, "{}. {option}", i + 1).map_err(said)?;
                }
            }
            if let Some(problem) = front.view.problem.take() {
                writeln!(term.out, "{problem}").map_err(said)?;
            }
        }
        let hidden = front.view.entry_hidden();
        write!(term.out, "{PROMPT}").map_err(said)?;
        term.out.flush().map_err(said)?;
        let Some(line) = (term.read)(hidden) else {
            if hidden {
                // no value was given: drop the question
                if let Some(cancel) = front.view.cancel() {
                    client.send(&cancel)?;
                    unanswered = true;
                    continue;
                }
            }
            writeln!(term.out).map_err(said)?;
            return Ok(0);
        };
        // a digit typed at a choice answers it; every other line is typed into the entry field and
        // entered, as a window does
        let request = front.typed(line).or_else(|| front.submit());
        let Some(request) = request else { continue };
        if let Some((lines, columns)) = (term.size)() {
            width = Some(columns);
            client.send(&Request::Size {
                conversation: MAIN.into(),
                lines: lines as u32,
                columns: columns as u32,
            })?;
        }
        echo_pending = true;
        client.send(&request)?;
        unanswered = true;
    }
}

/// `assistant` with no command: connect (start the service when none runs), print its progress,
/// then converse on the terminal.
pub fn run(args: &[String]) -> i32 {
    let (client, _) = match connect_or_start(args, ClientKind::Terminal, |text| println!("{text}"))
    {
        Ok(connected) => connected,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let erase = std::io::IsTerminal::is_terminal(&std::io::stdout());
    // nothing typed ahead is shown while the service is waited for: it may be a password
    let _held = tty::hold();
    let term = Terminal {
        read: &mut tty::read_line,
        size: &mut tty::terminal_screen,
        out: std::io::stdout(),
        erase,
    };
    drive(client, term).unwrap_or_else(|e| {
        eprintln!("{e}");
        2
    })
}
