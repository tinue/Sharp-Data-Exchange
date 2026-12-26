//! The layer `sde` and the GUI share on top of `sharpdx`: files and folders, floppy images
//! and host drives, serial ports, audio, assembly sources, and the choice of link and port.
//! The formats themselves live in the `sharpdx` library.

/// The assembler, as pinned here (one pin for this crate and its users).
pub use cuasm;

pub use monitor::{Event, Monitor};

/// `.asm` sources for `convert` and `put`, assembled by the cuasm library.
pub mod asm;
/// What can carry a file to and from a pocket computer or the emulator.
pub mod carriers;
/// The `sde` commands that do the same as a request.
pub mod command;
/// `convert` of a file of your computer to a folder or file.
pub mod convert;
/// `dir`/`del`, and `convert` onto and off floppy images and host drives.
pub mod disk_cmd;
/// What to do on the pocket computer for a `put` or `get`.
pub mod hints;
/// Links, ports and audio devices.
pub mod link;
/// What a file is and what can be done with it.
pub mod examine;
/// Floppy image and host drive addresses.
pub mod location;
/// From where to where files can go.
pub mod pairs;
/// Filesystem glue (extension rules, output-path derivation).
pub mod paths;
/// What a conversion writes, made before it is written.
pub mod plan;
/// The four `get`/`put` transport targets (superset of [`sharpdx::registry::Device`]).
pub mod pocket_device;
/// `convert` from and to files, floppy sides and host drives, one input at a time.
pub mod anywhere;
/// What a transfer onto or off a drive of a PC-1600 would write.
pub mod pocket_plan;
/// What a command reports while it runs, and how it is stopped.
pub mod monitor;
/// The forms a `put` can send a file in.
pub mod send_as;
/// Options filled in from the settings of a computer.
pub mod settings;
/// The cassette-WAV forms of `get`/`put`/`convert`.
pub mod wav_cmd;

/// The audio input.
#[cfg(feature = "audio")]
pub mod audio_in;
/// The audio output.
#[cfg(feature = "audio")]
pub mod audio_out;
/// Trying an audio device: a tone, or the level.
#[cfg(feature = "audio")]
pub mod sound_check;
/// `get` from start to end.
#[cfg(all(feature = "serial", feature = "audio"))]
pub mod get;
/// A file handed to Calc-U-1600.
#[cfg(all(feature = "serial", feature = "audio"))]
pub mod load;
/// `put`, `get`, `dir` and `del` on the drives of a PC-1600, through the sde manager.
#[cfg(all(feature = "serial", feature = "audio"))]
pub mod pocket_drive;
/// `put` from start to end.
#[cfg(all(feature = "serial", feature = "audio"))]
pub mod put;

/// The frames of the Sharp Pocket Interface and of the sde manager.
#[cfg(feature = "serial")]
pub mod frame;
/// The Sharp Pocket Interface: its messages, what the Sharp prints, and its disk drive.
#[cfg(feature = "serial")]
pub mod interface;
/// The disks the interface gives a pocket computer.
#[cfg(feature = "serial")]
pub mod serve;
/// The sde manager, a program on a PC-1600 that keeps files on its drives.
#[cfg(feature = "serial")]
pub mod manager;
/// `get` over a serial line.
#[cfg(feature = "serial")]
pub mod get_cmd;
/// `put` over a serial line.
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
