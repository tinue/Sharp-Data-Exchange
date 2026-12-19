//! The `sde` program's modules besides its argument parser. Files, drives and transfers live
//! in the `sharpdx-io` library, the formats in `sharpdx`.

/// `-v`/`-q`/config-file verbosity precedence, shared by the commands.
pub mod verbosity;

/// `sde config`: the setup questions.
#[cfg(feature = "cli")]
pub mod setup;
