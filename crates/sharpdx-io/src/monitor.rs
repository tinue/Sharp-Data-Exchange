//! What a running command reports, and how it is stopped. This crate never prints: `sde`
//! turns the events into its text, the GUI into its log and progress bar.

use std::fmt;
use std::time::Duration;

/// Something a command reports while it runs.
#[derive(Clone, Debug)]
pub enum Event {
    /// A step along the way (`sde -v`).
    Note(String),
    /// Something the user should know; the command goes on.
    Warning(String),
    /// What is happening, always shown: the decision line, `Playing …`.
    Status(String),
    /// Part of the result, shown before the command's last line.
    Result(String),
    /// The assembler's messages, in its own layout, line ends included.
    Diagnostics(String),
    /// What to do on the pocket computer.
    Hints(Vec<String>),
    /// A serial send: bytes handed to the port so far, of `total`.
    Sent { done: usize, total: usize },
    /// A serial receive: bytes so far; `total` once a header has named it.
    Received { done: usize, total: Option<usize> },
    /// A tape being played: the share heard so far (0 to 1), of `seconds`.
    Playing { done: f64, seconds: f64 },
    /// The tape was played to its end; `latency` is the audio output's.
    Played { latency: Duration },
    /// A tape being received, several times a second.
    #[cfg(feature = "audio")]
    Tape(sharpdx::wav::live::Progress),
    /// The recording has ended (received, failed or cancelled).
    #[cfg(feature = "audio")]
    TapeEnd,
}

/// Follows a command. Both the calls and the answers happen on the command's own thread.
pub trait Monitor {
    fn event(&mut self, event: Event);

    /// The hints are shown and the next step is to send: return when the pocket computer
    /// is waiting. The default returns at once.
    fn ready(&mut self) {}

    /// Asked wherever a command waits for the pocket computer; `true` ends it with
    /// [`Cancelled`].
    fn cancelled(&self) -> bool {
        false
    }
}

impl dyn Monitor + '_ {
    pub(crate) fn note(&mut self, text: impl Into<String>) {
        self.event(Event::Note(text.into()));
    }

    pub(crate) fn warn(&mut self, text: impl Into<String>) {
        self.event(Event::Warning(text.into()));
    }

    pub(crate) fn status(&mut self, text: impl Into<String>) {
        self.event(Event::Status(text.into()));
    }

    /// An error once the command has been cancelled.
    #[cfg(any(feature = "serial", feature = "audio"))]
    pub(crate) fn check_cancelled(&self) -> anyhow::Result<()> {
        if self.cancelled() {
            return Err(Cancelled.into());
        }
        Ok(())
    }
}

/// Reports nothing and is never cancelled.
pub struct Silent;

impl Monitor for Silent {
    fn event(&mut self, _: Event) {}
}

/// The error of a command that its [`Monitor`] cancelled (`downcast_ref` finds it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}
