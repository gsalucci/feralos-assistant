//! The terminal as the assistant's front ends use it: one line read, hidden or not (echo off, the
//! interrupt key ending the line as not given), and the size of the terminal as the page of a
//! result. Shared by `assistant chat` (crate `assistant`) and the bare `assistant` (`terminal`).

use std::io::{BufRead, IsTerminal};

/// The interrupt key (Ctrl-C) as a byte of the line read.
const INTERRUPT: u8 = 3;

/// One line of `input` without its line end; `None` at the end of the input. With `interrupt` the
/// byte 0x03 ends the line too, and the line then counts as not given (`Err`): the terminal hands
/// over what was typed at that key without a line end, and no further byte is waited for.
fn take_line(input: &mut impl BufRead, interrupt: bool) -> Result<Option<String>, ()> {
    let mut line = Vec::new();
    while let Ok(buf) = input.fill_buf() {
        if buf.is_empty() {
            break;
        }
        let end = buf
            .iter()
            .position(|b| *b == b'\n' || (interrupt && *b == INTERRUPT));
        let n = end.map_or(buf.len(), |i| i + 1);
        line.extend_from_slice(&buf[..n]);
        input.consume(n);
        if end.is_some() {
            break;
        }
    }
    if interrupt && line.last() == Some(&INTERRUPT) {
        return Err(());
    }
    if line.is_empty() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&line);
    Ok(Some(text.trim_end_matches(['\n', '\r']).to_string()))
}

/// The terminal's settings while a hidden line is read, put back when this is dropped.
struct Quiet(termios::Termios);

impl Drop for Quiet {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(0, termios::TCSANOW, &self.0);
    }
}

/// Stop the terminal showing what is typed, and check that it did. The interrupt key sends no
/// signal meanwhile: it ends the line as the byte 0x03, so the settings are always put back by the
/// code that changed them.
fn quiet_terminal() -> Result<Quiet, String> {
    let said = |e: std::io::Error| format!("the terminal cannot hide what is typed: {e}");
    let saved = termios::Termios::from_fd(0).map_err(said)?;
    let mut quiet = saved;
    quiet.c_lflag &= !(termios::ECHO | termios::ISIG);
    quiet.c_lflag |= termios::ECHONL | termios::ICANON;
    quiet.c_cc[termios::VEOL] = INTERRUPT;
    let restore = Quiet(saved);
    termios::tcsetattr(0, termios::TCSANOW, &quiet).map_err(said)?;
    // tcsetattr succeeds when any one change was made: read the settings back
    let now = termios::Termios::from_fd(0).map_err(said)?;
    if now.c_lflag & (termios::ECHO | termios::ISIG) != 0 {
        return Err("the terminal cannot hide what is typed".into());
    }
    Ok(restore)
}

/// The terminal kept from showing what is typed between two lines read, for a whole conversation
/// ([`hold`]); its settings are put back when this is dropped, and on the signals that would end or stop the program first.
pub struct Hold(#[allow(dead_code)] Quiet, signal_hook::iterator::Handle);

impl Drop for Hold {
    fn drop(&mut self) {
        self.1.close();
    }
}

/// Keeps the terminal from showing anything typed while the program is not reading a line (it waits
/// for the model or the service): a line typed or pasted ahead may be the answer to a hidden prompt
/// that has not opened yet, and the terminal itself would have shown it as it came in. Only the
/// line being read is shown, by [`read_line`] itself. `None` when the input is no terminal.
/// The interrupt key, a terminate or hangup signal and the stop key (Ctrl-Z) put the terminal back before they end or
/// stop the program (a shell such as ash does not), and the settings are held again when the program goes on.
pub fn hold() -> Option<Hold> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM, SIGTSTP};
    if !std::io::stdin().is_terminal() {
        return None;
    }
    let saved = termios::Termios::from_fd(0).ok()?;
    let mut held = saved;
    held.c_lflag &= !(termios::ECHO | termios::ECHONL);
    let restore = Quiet(saved);
    // the handlers first: no moment in which the echo is off and a signal finds none
    let mut signals = signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP, SIGTSTP]).ok()?;
    let handle = signals.handle();
    termios::tcsetattr(0, termios::TCSANOW, &held).ok()?;
    std::thread::spawn(move || {
        for signal in signals.forever() {
            let _ = termios::tcsetattr(0, termios::TCSANOW, &saved);
            if signal == SIGTSTP {
                let _ = signal_hook::low_level::emulate_default_handler(signal);
                let _ = termios::tcsetattr(0, termios::TCSANOW, &held);
            } else {
                std::process::exit(128 + signal);
            }
        }
    });
    Some(Hold(restore, handle))
}

/// The terminal set to hand over every byte as it is typed and show none: [`edit_line`] shows the
/// line itself, up to its end, so the line after it in a paste is never shown. The interrupt key is a
/// byte like any other (it ends the input), so the settings are always put back here.
fn typing_terminal() -> Result<Quiet, String> {
    let said = |e: std::io::Error| format!("the terminal cannot be read: {e}");
    let saved = termios::Termios::from_fd(0).map_err(said)?;
    let mut typing = saved;
    typing.c_lflag &= !(termios::ECHO | termios::ECHONL | termios::ICANON | termios::ISIG);
    typing.c_cc[termios::VMIN] = 1;
    typing.c_cc[termios::VTIME] = 0;
    let restore = Quiet(saved);
    termios::tcsetattr(0, termios::TCSANOW, &typing).map_err(said)?;
    Ok(restore)
}

/// One line typed at a terminal that shows nothing itself: each byte is shown on `out` as it is
/// read, up to the line end, and no byte after it is read. Erase (backspace, delete), erase the line
/// (Ctrl-U) and erase a word (Ctrl-W) edit it; an escape sequence (an arrow key) is dropped; the end
/// key (Ctrl-D) on an empty line and the interrupt key (Ctrl-C) end the input (`None`). Other control
/// characters are kept and not shown.
fn edit_line(input: &mut impl BufRead, out: &mut impl std::io::Write) -> Option<String> {
    let mut line: Vec<u8> = Vec::new();
    // 0: none, 1: after the escape key, 2: inside its sequence
    let mut escape = 0u8;
    let erase = |line: &mut Vec<u8>, out: &mut dyn std::io::Write| {
        // one character, all the bytes of it
        while line.last().is_some_and(|b| b & 0xC0 == 0x80) {
            line.pop();
        }
        if line.pop().is_some() {
            let _ = out.write_all(b"\x08 \x08");
        }
    };
    loop {
        let byte = match input.fill_buf() {
            Ok([]) | Err(_) => return (!line.is_empty()).then(|| String::from_utf8_lossy(&line).into_owned()),
            Ok(buf) => buf[0],
        };
        input.consume(1);
        match (escape, byte) {
            // a line end ends the line whatever the escape state: nothing a paste holds before it may pull the next line in
            (_, b'\n' | b'\r') => {
                let _ = out.write_all(b"\n");
                let _ = out.flush();
                return Some(String::from_utf8_lossy(&line).into_owned());
            }
            // the interrupt and end keys end the input even right after an escape byte: no escape state swallows them
            (_, INTERRUPT) => return None,
            (_, 0x04) if line.is_empty() => return None,
            // the sequences accepted (and dropped): `ESC [` or `ESC O`, parameter and intermediate bytes (0x20 to 0x3f), one final byte
            // (0x40 to 0x7e); a byte outside that ends the sequence and is dropped with it, a lone escape and its next byte too
            (1, b'[' | b'O') => escape = 2,
            (1, _) => escape = 0,
            (2, 0x20..=0x3f) => {}
            (2, _) => escape = 0,
            (_, 0x1b) => escape = 1,
            (_, 0x7f | 0x08) => erase(&mut line, &mut *out),
            (_, 0x15) => {
                while !line.is_empty() {
                    erase(&mut line, &mut *out);
                }
            }
            (_, 0x17) => {
                while line.last() == Some(&b' ') {
                    erase(&mut line, &mut *out);
                }
                while line.last().is_some_and(|b| *b != b' ') {
                    erase(&mut line, &mut *out);
                }
            }
            (_, b) if b < 0x20 && b != b'\t' => line.push(b),
            (_, b) => {
                line.push(b);
                let _ = out.write_all(&[b]);
            }
        }
        let _ = out.flush();
    }
}

/// One line of standard input without its line end; `None` at the end of the input. With `hidden`
/// on a terminal nothing typed is shown; when that cannot be had, or the interrupt key is pressed,
/// nothing is read (`None`). A pipe shows nothing anyway. An ordinary line at a terminal is shown by
/// [`edit_line`], never by the terminal: a paste of a request and its password on the next line shows
/// the request only, and the password waits, unshown, for the hidden prompt.
pub fn read_line(hidden: bool) -> Option<String> {
    let terminal = std::io::stdin().is_terminal();
    if terminal && !hidden {
        let _typing = match typing_terminal() {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{e}");
                return None;
            }
        };
        return edit_line(&mut std::io::stdin().lock(), &mut std::io::stdout());
    }
    let _quiet = if hidden && terminal {
        match quiet_terminal() {
            Ok(q) => Some(q),
            Err(e) => {
                eprintln!("{e}");
                return None;
            }
        }
    } else {
        None
    };
    let read = take_line(&mut std::io::stdin().lock(), _quiet.is_some());
    if read.is_err() || (hidden && !terminal) {
        // the interrupt key, or not a terminal: nothing showed the line end of the answer
        println!();
    }
    read.unwrap_or(None)
}

/// Lines of the terminal that a page of a result leaves free: its title, the line that says how
/// to go on, the empty line and the prompt.
const SCREEN_MARGIN: usize = 4;

/// The size taken for a terminal that reports none.
const UNSIZED_ROWS: usize = 24;
const UNSIZED_COLUMNS: usize = 80;

/// The lines of a page and the characters of a line for a terminal whose size `stty size` wrote
/// ("rows columns"); `None` when that is no size.
fn screen_of(stty: &str) -> Option<(usize, usize)> {
    let mut numbers = stty.split_whitespace().map(|n| n.parse::<usize>().ok());
    let (rows, columns) = (numbers.next()??, numbers.next()??);
    // a terminal that reports no size (0 rows, 0 columns) is taken as the usual one
    let (rows, columns) = match (rows, columns) {
        (0, _) | (_, 0) => (UNSIZED_ROWS, UNSIZED_COLUMNS),
        sized => sized,
    };
    Some((rows.saturating_sub(SCREEN_MARGIN).max(5), columns))
}

/// The size of the terminal the replies are written to, asked from `stty` (no library of this
/// build reads it without unsafe code); `None` when the output is no terminal or nothing says
/// the size, and the dialogue then keeps its fixed page.
pub fn terminal_screen() -> Option<(usize, usize)> {
    if !std::io::stdout().is_terminal() {
        return None;
    }
    let size = std::process::Command::new("stty")
        .arg("size")
        .stdin(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    screen_of(&String::from_utf8_lossy(&size.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hands over one piece per read, as a terminal does, and fails the test when more is asked
    /// for than was typed.
    struct Typed(Vec<&'static [u8]>);

    impl std::io::Read for Typed {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            unreachable!("only read through the buffer")
        }
    }

    impl BufRead for Typed {
        fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
            Ok(self
                .0
                .first()
                .expect("waited for input that was never typed"))
        }
        fn consume(&mut self, n: usize) {
            let rest = &self.0[0][n..];
            if rest.is_empty() {
                self.0.remove(0);
            } else {
                self.0[0] = rest;
            }
        }
    }

    #[test]
    fn the_interrupt_key_ends_a_hidden_line_at_once_and_nothing_is_given() {
        // the terminal hands over "abc" and the key without a line end: no further read
        assert_eq!(take_line(&mut Typed(vec![b"abc\x03"]), true), Err(()));
        assert_eq!(take_line(&mut Typed(vec![b"\x03"]), true), Err(()));
        // a line typed in pieces, the end of the input, and the next line left for the next read
        let mut typed = Typed(vec![b"pass", b"word\r\nnext\n", b""]);
        assert_eq!(take_line(&mut typed, true), Ok(Some("password".into())));
        assert_eq!(take_line(&mut typed, true), Ok(Some("next".into())));
        assert_eq!(take_line(&mut typed, true), Ok(None));
        // outside a hidden prompt the byte is a character like another
        let mut shown = Typed(vec![b"a\x03b\n"]);
        assert_eq!(take_line(&mut shown, false), Ok(Some("a\u{3}b".into())));
    }

    #[test]
    fn a_line_at_a_terminal_is_shown_and_edited_by_the_program_up_to_its_end() {
        let mut shown = Vec::new();
        // erase one character (of two bytes), an arrow key dropped, the line end; the next line is not read
        let mut typed = Typed(vec![b"ab\xc3\xa9\x7fc\x1b[Dd\n", b"secret\n"]);
        assert_eq!(edit_line(&mut typed, &mut shown), Some("abcd".into()));
        assert_eq!(shown, b"ab\xc3\xa9\x08 \x08cd\n");
        assert_eq!(typed.0, vec![&b"secret\n"[..]]);
        // erase the line and erase a word
        let mut shown = Vec::new();
        assert_eq!(edit_line(&mut Typed(vec![b"xy\x15list the uu\x17users\n"]), &mut shown), Some("list the users".into()));
        // the interrupt key and the end key on an empty line end the input; at the end of the input a line is kept
        assert_eq!(edit_line(&mut Typed(vec![b"abc\x03"]), &mut Vec::new()), None);
        assert_eq!(edit_line(&mut Typed(vec![b"\x04"]), &mut Vec::new()), None);
        assert_eq!(edit_line(&mut Typed(vec![b"abc", b""]), &mut Vec::new()), Some("abc".into()));
    }

    #[test]
    fn arrow_keys_of_both_modes_are_dropped_and_the_interrupt_key_after_an_escape_byte_still_ends_the_input() {
        // normal and application mode keys from the session
        let mut shown = Vec::new();
        let mut typed = Typed(vec![b"\x1b[A\x1b[A\x1bOA\x1b[B\x1bOB1\n"]);
        assert_eq!(edit_line(&mut typed, &mut shown), Some("1".into()));
        assert_eq!(shown, b"1\n");
        // an escape byte or an open sequence does not swallow the interrupt key or the end key
        assert_eq!(edit_line(&mut Typed(vec![b"ab\x1b\x03"]), &mut Vec::new()), None);
        assert_eq!(edit_line(&mut Typed(vec![b"ab\x1b[\x03"]), &mut Vec::new()), None);
        assert_eq!(edit_line(&mut Typed(vec![b"\x1b\x04"]), &mut Vec::new()), None);
    }

    #[test]
    fn a_page_is_the_height_of_the_terminal_less_the_lines_around_it() {
        assert_eq!(screen_of("50 132\n"), Some((46, 132)));
        // a very low window still shows a few lines; what is no size is no size
        assert_eq!(screen_of("6 80"), Some((5, 80)));
        // a terminal that reports no size is one of 24 rows by 80 columns
        assert_eq!(screen_of("0 0"), Some((20, 80)));
        assert_eq!(screen_of("0 132"), Some((20, 80)));
        for none in ["", "stty: not a terminal", "24"] {
            assert_eq!(screen_of(none), None, "{none}");
        }
    }
}
