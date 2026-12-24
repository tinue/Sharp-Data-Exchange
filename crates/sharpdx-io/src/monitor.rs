//! What a running command reports, and how it is stopped. This crate never prints, and its
//! messages are codes: `sde` turns the events into its text, the GUI into its log and
//! progress bar.

use std::time::Duration;

use sharpdx::{msg, Message, Result};

/// Something a command reports while it runs.
#[derive(Clone, Debug)]
pub enum Event {
    /// A step along the way (`sde -v`).
    Note(Message),
    /// More about the note or status before it, with which it belongs (`sde -v`).
    Detail(Message),
    /// Something the user should know; the command goes on.
    Warning(Message),
    /// What is happening, always shown: the decision line, `Playing …`.
    Status(Message),
    /// Part of the result, shown before the command's last line.
    Result(Message),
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
    /// The level of an audio input being tried, in dBFS (minus infinity for silence).
    #[cfg(feature = "audio")]
    Level { dbfs: f64 },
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
    /// the error `run.cancelled`.
    fn cancelled(&self) -> bool {
        false
    }
}

impl dyn Monitor + '_ {
    pub(crate) fn note(&mut self, message: impl Into<Message>) {
        self.event(Event::Note(message.into()));
    }

    pub(crate) fn detail(&mut self, message: impl Into<Message>) {
        self.event(Event::Detail(message.into()));
    }

    pub(crate) fn warn(&mut self, message: impl Into<Message>) {
        self.event(Event::Warning(message.into()));
    }

    /// The warnings about a listing `data` that is tokenized for `device`.
    pub(crate) fn listing_warnings(&mut self, content: sharpdx::detect::Content, data: &[u8], device: sharpdx::Device) {
        if content == sharpdx::detect::Content::AsciiBasic {
            for w in sharpdx::convert::listing_warnings(data, device) {
                self.warn(w);
            }
        }
    }

    pub(crate) fn status(&mut self, message: impl Into<Message>) {
        self.event(Event::Status(message.into()));
    }

    /// An error once the command has been cancelled.
    pub(crate) fn check_cancelled(&self) -> Result<()> {
        if self.cancelled() {
            sharpdx::bail!(msg::run_cancelled());
        }
        Ok(())
    }
}

/// Reports nothing and is never cancelled.
pub struct Silent;

impl Monitor for Silent {
    fn event(&mut self, _: Event) {}
}
