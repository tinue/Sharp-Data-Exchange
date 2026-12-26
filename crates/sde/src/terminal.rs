//! What a command reports, as text: progress and messages on stderr, results on stdout.

use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use sharpdx::wav::live::Progress;
use sharpdx_io::disk_cmd::{Directory, Place};
use sharpdx_io::{Event, Monitor};

use crate::text;

pub struct Terminal {
    /// `-v`: show the notes.
    verbose: bool,
    tty: bool,
    /// When the status line of a tape being received was last drawn.
    drawn: Option<Instant>,
    /// Show how far a transfer is; the drives of a PC-1600 are slow, and it says no more.
    pub progress: bool,
}

impl Terminal {
    pub fn new(verbose: bool) -> Self {
        Terminal {
            verbose,
            tty: std::io::stderr().is_terminal(),
            drawn: None,
            progress: false,
        }
    }

    /// Something only `-v` shows.
    pub fn note(&mut self, text: &str) {
        if self.verbose {
            self.clear_status();
            eprintln!("{text}");
        }
    }

    /// So many bytes of a file are through.
    fn transferred(&mut self, done: usize, total: usize) {
        let due = self.drawn.is_none_or(|t| t.elapsed() >= Duration::from_millis(200));
        if self.progress && self.tty && due && total > 0 {
            self.drawn = Some(Instant::now());
            let n = |n| crate::numfmt::thousands(n as u64);
            eprint!("\r  {:3} %  {} / {} bytes\x1b[K", done * 100 / total, n(done), n(total));
        }
    }

    /// Take the status line away, before other text or at the end.
    pub fn clear_status(&mut self) {
        if self.drawn.take().is_some() {
            eprint!("\r\x1b[K");
        }
    }
}

impl Monitor for Terminal {
    fn event(&mut self, event: Event) {
        match event {
            Event::Note(m) => self.note(&text::message(&m)),
            Event::Detail(m) => self.note(&format!("  {}", text::message(&m))),
            Event::Status(m) => {
                self.clear_status();
                eprintln!("{}", text::message(&m));
            }
            Event::Warning(m) => {
                self.clear_status();
                eprintln!("WARNING: {}", text::message(&m));
            }
            Event::Result(m) => {
                self.clear_status();
                println!("{}", text::message(&m));
            }
            Event::Diagnostics(text) => eprint!("{text}"),
            Event::Hints(lines) => lines.iter().for_each(|l| eprintln!("{l}")),
            Event::Sent { done, total } | Event::Received { done, total: Some(total) } => self.transferred(done, total),
            Event::Received { .. } => {}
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
            // Of the GUI's settings.
            Event::Level { .. } => {}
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

/// `sde dir`: the files of a host drive, or of each side of a floppy image.
pub fn directory_text(dirs: &[Directory]) -> String {
    let texts: Vec<String> = dirs.iter().map(one_directory).collect();
    texts.join("\n").trim_end().to_string()
}

fn one_directory(d: &Directory) -> String {
    let (mut out, free) = match &d.place {
        Place::Host { folder, .. } => (format!("Host drive {}\n", folder.display()), String::new()),
        Place::Floppy {
            image,
            disk_name,
            side,
            free_bytes,
        } => (
            format!("Disk \"{disk_name}\" ({}), side {side}\n", image.display()),
            format!(", {free_bytes} bytes free"),
        ),
        Place::Pocket { drive, free_bytes } => {
            (format!("Drive {drive} of the PC-1600\n"), format!(", {free_bytes} bytes free"))
        }
    };
    let Some(files) = &d.files else {
        return out + "  not formatted\n";
    };
    for f in files {
        out.push_str(&format!(
            "  {:<12} {:>6}  {}  {}{}\n",
            f.name.to_string(),
            f.size,
            f.time,
            f.attributes,
            f.kind.as_ref().map(|k| format!("  {}", text::message(k))).unwrap_or_default()
        ));
    }
    let plural = if files.len() == 1 { "" } else { "s" };
    out.push_str(&format!("  {} file{plural}{free}\n", files.len()));
    out
}
