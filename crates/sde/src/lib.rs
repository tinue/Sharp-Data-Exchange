//! The `sde` program's modules: the serial and audio transports, the `get`/`put`/
//! `convert`/`dir`/`del` orchestration and the host-file glue. The formats themselves live in the
//! `sharpdx` library; this crate is a library only so its integration tests can reach
//! these modules.

/// `.asm` sources for `convert` and `put`, assembled by the cuasm library.
pub mod asm;
/// Filesystem glue (extension rules, output-path derivation).
pub mod paths;

/// `put -f wav` playback through the default audio output.
#[cfg(feature = "audio")]
pub mod audio_out;
/// `get` orchestration.
#[cfg(feature = "serial")]
pub mod get_cmd;
pub mod hints;
pub mod location;
pub mod link;
/// The four `get`/`put` transport targets (superset of [`sharpdx::registry::Device`]).
pub mod pocket_device;
/// `put` orchestration.
#[cfg(feature = "serial")]
pub mod put_cmd;
/// Receive/accumulate/end-of-transfer logic for `get`.
#[cfg(feature = "serial")]
pub mod receiver;
/// Paced/unpaced transmit logic for `put`.
#[cfg(feature = "serial")]
pub mod sender;
/// Serial transport abstraction (`get`/`put`), real and in-memory.
#[cfg(feature = "serial")]
pub mod serial;
/// `-v`/`-q`/config-file verbosity precedence, shared by `get`/`put`.
pub mod verbosity;
/// The cassette-WAV forms of `get`/`put`/`convert`.
pub mod wav_cmd;

#[cfg(feature = "audio")]
pub mod audio_in;
/// `dir`/`del`, and `convert` onto and off floppy images and host drives.
#[cfg(feature = "cli")]
pub mod disk_cmd;
/// Numbers with the platform's thousands separator (the audio receive status line).
#[cfg(feature = "audio")]
pub mod numfmt;

#[cfg(feature = "cli")]
pub mod setup;
