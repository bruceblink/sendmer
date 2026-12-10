//! Terminal-only bounded local input. Never echo the short code or approval.
use crate::invitation::admission::consent::{ConfirmationView, Decision};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const INPUT_LIMIT: usize = 256;
const INPUT_WINDOW: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);

pub fn interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal() && io::stderr().is_terminal()
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(result, "{byte:02x}").expect("write to String");
    }
    result
}

pub fn message(text: &str) -> io::Result<()> {
    let mut output = io::stderr().lock();
    writeln!(output, "{text}")?;
    output.flush()
}

struct RawMode;

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

enum Step {
    Continue,
    Finish,
    Reject,
}

fn key(input: &mut String, event: KeyEvent, limit: usize) -> Step {
    if event.kind == KeyEventKind::Release {
        return Step::Continue;
    }
    if event
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
    {
        return Step::Reject;
    }
    match event.code {
        KeyCode::Enter => Step::Finish,
        KeyCode::Backspace => {
            input.pop();
            Step::Continue
        }
        KeyCode::Char(value)
            if (value.is_ascii_alphabetic() || value == ' ' || value == '-')
                && input.len() < limit =>
        {
            input.push(value);
            Step::Continue
        }
        _ => Step::Reject,
    }
}

fn input(prompt: &str, limit: usize, stopped: &AtomicBool) -> Option<Zeroizing<String>> {
    if !interactive() || stopped.load(Ordering::Acquire) {
        return None;
    }
    enable_raw_mode().ok()?;
    let raw = RawMode;
    let result = (|| {
        // Discard pre-prompt typeahead. A stale ALLOW must not approve a
        // newly displayed summary. Continuous input fails closed.
        for _ in 0..512 {
            if !event::poll(Duration::ZERO).ok()? {
                break;
            }
            event::read().ok()?;
        }
        if event::poll(Duration::ZERO).ok()? {
            return None;
        }
        // Raw mode before printing the prompt, so fast input cannot echo.
        {
            let mut output = io::stderr().lock();
            write!(output, "{prompt}\r\n").ok()?;
            output.flush().ok()?;
        }
        let deadline = Instant::now() + INPUT_WINDOW;
        let mut text = Zeroizing::new(String::with_capacity(limit));
        loop {
            if stopped.load(Ordering::Acquire) || Instant::now() >= deadline {
                return None;
            }
            if !event::poll(POLL).ok()? {
                continue;
            }
            if let Event::Key(event) = event::read().ok()? {
                match key(&mut text, event, limit) {
                    Step::Continue => {}
                    Step::Finish => return Some(text),
                    Step::Reject => return None,
                }
            }
        }
    })();
    // Explicitly reject on restoration failure; Drop makes another attempt.
    let restored = disable_raw_mode();
    drop(raw);
    restored.ok()?;
    result
}

pub fn code(stopped: &AtomicBool) -> Option<crate::invitation::short_code::ShortCode> {
    let text = input(
        "Enter the six-word code locally (hidden), then Enter:",
        INPUT_LIMIT,
        stopped,
    )?;
    crate::invitation::short_code::ShortCode::parse(&text).ok()
}

pub fn decide(view: &ConfirmationView, stopped: &AtomicBool, recovery: &str) -> Decision {
    let prompt = format!(
        "Authenticated peer fingerprint: {}\r\nApproved file: {} bytes\r\nTM1 root: {}\r\nOne regular file; its name is not included in this summary.\r\n{recovery}\r\nType ALLOW then Enter to authorize; any other input rejects:",
        hex(&view.peer_fingerprint),
        view.summary.size,
        hex(&view.summary.root_hash),
    );
    if input(&prompt, 5, stopped).is_some_and(|text| text.as_str() == "ALLOW")
        && !stopped.load(Ordering::Acquire)
    {
        Decision::Allow
    } else {
        Decision::Reject
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_hidden_input_rejects_control_keys_and_extra_bytes() {
        let mut text = String::new();
        for value in "ALLOW".chars() {
            assert!(matches!(
                key(
                    &mut text,
                    KeyEvent::new(KeyCode::Char(value), KeyModifiers::SHIFT),
                    5
                ),
                Step::Continue
            ));
        }
        assert_eq!(text, "ALLOW");
        assert!(matches!(
            key(
                &mut text,
                KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
                5
            ),
            Step::Reject
        ));
        assert!(matches!(
            key(
                &mut text,
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                5
            ),
            Step::Reject
        ));
        assert!(matches!(
            key(
                &mut text,
                KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
                5
            ),
            Step::Reject
        ));
        assert!(matches!(
            key(
                &mut text,
                KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
                5
            ),
            Step::Finish
        ));
        assert!(matches!(
            key(
                &mut text,
                KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
                5
            ),
            Step::Continue
        ));
        assert_eq!(text, "ALLO");
    }
}
