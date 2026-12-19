//! The `sde` program's modules besides its argument parser. Files, drives and transfers live
//! in the `sharpdx-io` library, the formats in `sharpdx`.

/// `-v`/`-q`/config-file verbosity precedence, shared by the commands.
pub mod verbosity;

/// Numbers with the platform's thousands separator (the audio receive status line).
#[cfg(feature = "cli")]
pub mod numfmt;

/// The text of what the libraries report.
pub mod text;

/// What a command reports, on the terminal.
#[cfg(feature = "cli")]
pub mod terminal;

/// `sde config`: the setup questions.
#[cfg(feature = "cli")]
pub mod setup;
