//! What a command reports, as text: progress and messages on stderr, results on stdout.

use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use sharpdx::wav::live::Progress;
use sharpdx_io::{Event, Monitor};

pub struct Terminal {
    /// `-v`: show the notes.
    verbose: bool,
    tty: bool,
    /// When the status line of a tape being received was last drawn.
    drawn: Option<Instant>,
}

impl Terminal {
    pub fn new(verbose: bool) -> Self {
        Terminal {
            verbose,
            tty: std::io::stderr().is_terminal(),
            drawn: None,
        }
    }

    /// Take the status line away, before other text or at the end.
    fn clear_status(&mut self) {
        if self.drawn.take().is_some() {
            eprint!("\r\x1b[K");
        }
    }
}

impl Monitor for Terminal {
    fn event(&mut self, event: Event) {
        match event {
            Event::Note(_) if !self.verbose => {}
            Event::Note(text) | Event::Status(text) => {
                self.clear_status();
                eprintln!("{text}");
            }
            Event::Warning(text) => {
                self.clear_status();
                eprintln!("WARNING: {text}");
            }
            Event::Result(text) => println!("{text}"),
            Event::Diagnostics(text) => eprint!("{text}"),
            Event::Hints(lines) => lines.iter().for_each(|l| eprintln!("{l}")),
            Event::Sent { .. } | Event::Received { .. } => {}
            Event::Playing { done, seconds } => {
                eprint!("\r  {:3.0} %  {:5.1} / {seconds:.1} s", done * 100.0, done * seconds);
                std::io::stderr().flush().ok();
            }
            Event::Played { latency } => {
                eprintln!();
                if self.verbose {
                    eprintln!("Output latency: {:.0} ms", latency.as_secs_f64() * 1000.0);
                }
            }
            Event::Tape(p) => {
                let due = self.drawn.is_none_or(|t| t.elapsed() >= Duration::from_millis(200));
                if self.tty && due {
                    self.drawn = Some(Instant::now());
                    eprint!("\r{}\x1b[K", status_line(&p));
                }
            }
            Event::TapeEnd => self.clear_status(),
        }
    }

    /// Wait for Enter (stdin at its end counts as Enter).
    fn ready(&mut self) {
        eprint!("Press Enter here when it is waiting (--no-hints skips this)… ");
        std::io::stderr().flush().ok();
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).ok();
    }
}

fn status_line(p: &Progress) -> String {
    let level = if p.level_dbfs.is_finite() {
        format!("{:.0} dBFS", p.level_dbfs)
    } else {
        "silence".into()
    };
    if p.lock.is_none() && p.seconds == 0.0 {
        return format!("Listening … (input level {level})");
    }
    let what = match (&p.name, p.kind) {
        (Some(n), Some(k)) => format!("{} \"{n}\"", k.describe()),
        (Some(n), None) => format!("\"{n}\""),
        (None, Some(k)) => k.describe().to_string(),
        (None, None) => "tape".into(),
    };
    let bytes = p
        .bytes
        .map(|n| format!("{} bytes, ", crate::numfmt::thousands(n as u64)))
        .unwrap_or_default();
    format!(
        "Receiving {what} … {bytes}{:.1} s (level {level})",
        p.seconds
    )
}
