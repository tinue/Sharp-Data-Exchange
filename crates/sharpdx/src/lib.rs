//! Sharp PC-1500 / PC-1600 BASIC tokenizer / de-tokenizer.
//!
//! ROM-style linear scanner (no grammar) for the offline `convert` verb. The pure core
//! (`convert`, `scanner`, `detokenize`, `detect`, `header`) has no file I/O and is shared
//! by the CLI (the `sde` crate) and the C ABI (the `sharpdx-ffi` crate).

pub mod bcd;
/// The CE-126P's characters and lines.
pub mod ce126p;
pub mod cp437;
pub mod cpu_guess;
pub mod decide;
pub mod detect;
pub mod detokenize;
pub mod header;
pub mod info;
pub mod keywords;
/// The loadable file of an assembled program (cuasm's plain output plus the header).
pub mod loadable;
/// What the libraries report: codes with values.
pub mod message;
/// PC-1403 / PC-1403H BASIC lines and tape-file images.
pub mod pc1250;
pub mod pc1360;
pub mod pc1403;
pub mod registry;
pub mod reserve;
pub mod scanner;
pub mod text;
pub mod variables;
/// Cassette-tape WAV files (PC-1500 + CE-150, PC-1600 + CE-1600P).
pub mod wav;

mod abbrev;
pub mod convert;
/// File names on the host and on the devices (extensions, synthesized names), shared by
/// [`transfer`] and `sde`'s `get`/`put`.
pub mod filename;
/// Host-file ⇄ device-bytes conversion shared by every transfer target.
pub mod transfer;

/// PC-1600 FAT filesystem on a CE-1600F floppy side.
pub mod diskfs;
/// Calc-U-1600 `.floppy.yaml` container (two 64 KB sides).
pub mod floppy_image;

/// Per-user config file (`~/.sderc`): `sde`'s defaults, which also steer the
/// decisions in [`decide`] and [`info`].
pub mod config;

pub use convert::{convert, convert_with, ConvertOutcome};
pub use detect::Content;
pub use detokenize::LineEnding;
pub use info::{classify, FileKind, FileSummary};
pub use message::{msg, Code, Error, Message, Result};
pub use registry::Device;
pub use scanner::SegmentMarker;

/// Crate version string (`CARGO_PKG_VERSION`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
