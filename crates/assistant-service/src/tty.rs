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

/// One line of standard input without its line end; `None` at the end of the input. With `hidden`
/// on a terminal nothing typed is shown; when that cannot be had, or the interrupt key is pressed,
/// nothing is read (`None`). A pipe shows nothing anyway.
pub fn read_line(hidden: bool) -> Option<String> {
    let terminal = std::io::stdin().is_terminal();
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
