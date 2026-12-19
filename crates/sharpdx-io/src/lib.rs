//! The layer `sde` and the GUI share on top of `sharpdx`: files and folders, floppy images
//! and host drives, serial ports, audio, assembly sources, and the choice of link and port.
//! The formats themselves live in the `sharpdx` library.

/// The assembler, as pinned here (one pin for this crate and its users).
pub use cuasm;

/// `.asm` sources for `convert` and `put`, assembled by the cuasm library.
pub mod asm;
/// `dir`/`del`, and `convert` onto and off floppy images and host drives.
pub mod disk_cmd;
/// What to do on the pocket computer for a `put` or `get`.
pub mod hints;
/// Links, ports and audio devices.
pub mod link;
/// Floppy image and host drive addresses.
pub mod location;
/// Filesystem glue (extension rules, output-path derivation).
pub mod paths;
/// The four `get`/`put` transport targets (superset of [`sharpdx::registry::Device`]).
pub mod pocket_device;
pub mod verbosity;
/// The cassette-WAV forms of `get`/`put`/`convert`.
pub mod wav_cmd;

/// The audio input.
#[cfg(feature = "audio")]
pub mod audio_in;
/// The audio output.
#[cfg(feature = "audio")]
pub mod audio_out;
/// Numbers with the platform's thousands separator (the audio receive status line).
#[cfg(feature = "audio")]
pub mod numfmt;

/// `get` orchestration.
#[cfg(feature = "serial")]
pub mod get_cmd;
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
