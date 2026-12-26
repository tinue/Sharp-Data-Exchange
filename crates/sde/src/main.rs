//! `sde` — SharpDataExchange: PC-1500 / PC-1600 BASIC tokenizer / de-tokenizer plus
//! `get`/`put` serial transfer.
//!
//! `sde convert [options] <infile> [<outfile>]` tokenizes/de-tokenizes a BASIC listing,
//! or adds (`--start-address`) / strips a machine-language header. Direction is chosen
//! from file content, not the name. With no `<infile>` and data on
//! stdin, reads stdin and writes stdout.
//!
//! `sde convert X.asm` / `sde put X.asm` assemble a cuasm source into its loadable file
//! (`asm` module).
//!
//! `sde info <file>` describes a file: content type, header, addresses, size.
//!
//! `sde get`/`sde put` transfer BASIC or machine-language data to/from a Pocket Computer
//! over serial, the emulator's socket or the sound of a tape, and with `sde dir`/`sde del` manage
//! the files on a PC-1600's drives (`S2:`); `sde convert` also moves files
//! onto and off a floppy image or a host drive, where `sde dir`/`sde del` list and delete them.
//!
//! Cassette WAV files (PC-1500 + CE-150, PC-1600 + CE-1600P, PC-1403 / PC-1360 + CE-126P) are read wherever a file is
//! (recognized by content), and written only with `-f wav`: `get -f wav` / `convert -f
//! wav` write a WAV file, `put -f wav` plays the tape through the audio output.

use std::io::{Read, Write};

use anyhow::{bail, Result};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

use sharpdx_io::command::{Shell, Style};
use sharpdx_io::disk_cmd::{self, StoreInput};
use sharpdx_io::link;
use sharpdx_io::location::{parse_pocket, PocketAddr};
use sharpdx_io::pocket_drive::{self, Reach};
use sde::text;
use sde::terminal::{directory_text, Terminal};
use sde::verbosity::{self, VerbosityFlag};
use sharpdx_io::{convert, get, put};
use sharpdx_io::settings::{first_computer, Output, Settings, TapeRequest};
use sharpdx_io::Monitor;
use sharpdx_io::wav_cmd;
use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::msg;
use sharpdx::registry::Device;
use sharpdx::transfer::Format;
use sharpdx::wav::Leader;
use sharpdx::LineEnding;

#[derive(Parser)]
#[command(
    name = "sde",
    version,
    about = "SharpDataExchange — move programs between a PC and a Sharp PC-1500 / PC-1600: serial, Calc-U-1600 disks, cassette WAVs, offline conversion"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Use a setting for this command only, e.g. `--set detect.extension=off` or
    /// `--set pc1600.eol=crlf` (may be given more than once; see `sde config list`).
    #[arg(long = "set", global = true, value_name = "KEY=VALUE")]
    set: Vec<String>,
}

mod interrupt;

#[derive(Subcommand)]
enum Command {
    /// Convert files on your computer, onto and off floppy images and host drives:
    /// tokenize / de-tokenize BASIC, add / strip a machine-language header, unpack a
    /// cassette WAV (direction detected from content); `-f wav` writes a cassette WAV. An
    /// `.asm` source is assembled (cuasm) into its loadable file. Never connects to a
    /// pocket computer.
    Convert(ConvertArgs),

    /// Describe a file: content type, header, addresses, size; for a cassette WAV, the
    /// tape format and every file on it.
    Info {
        /// The file to describe.
        file: String,
        /// `-v` also shows how a CPU guess was reached (on stderr).
        #[command(flatten)]
        verbosity: VerbosityArgs,
    },

    /// Receive one file from the Pocket Computer over serial or, for the PC-1403, its
    /// relatives and the PC-1360 (`-d pc1403`), through the audio input (the tape is decoded while it plays), and
    /// write it. To take files off a floppy image, a host drive or a cassette WAV, use
    /// `convert`.
    ///
    /// Off a drive of the PC-1600 (`S1:`, `S2:`, `X:`, `Y:`): `sde get S2:<NAME|'pattern'>
    /// [<file or folder>]`, through the sde manager, which sde sends there first.
    Get(GetArgs),

    /// Send one file to the Pocket Computer (over serial, to the emulator, or as a tape
    /// through the audio output: whichever link the computer has). sde decides the computer
    /// from the file and prints its decision. A cassette WAV (`<tape.wav>[:NAME]`) or a tape
    /// image is decoded first; an `.asm` source is assembled (cuasm) and its loadable file
    /// sent. To store files on a floppy image or a host drive, use `convert`.
    ///
    /// Onto a drive of the PC-1600 (`S1:`, `S2:`, `X:`, `Y:`): `sde put <file>... S2:`, through
    /// the sde manager, which sde sends there first.
    Put(PutArgs),

    /// List the files on a floppy image or a host drive:
    /// `sde dir <image>.floppy.yaml[:<side>:[pattern]]`, `sde dir host:<folder>:[pattern]`.
    /// Or those on a drive of the PC-1600: `sde dir S2:[pattern]`.
    Dir {
        /// `<image>`, `<image>:<side>:`, `<image>:<side>:<pattern>`, `host:<folder>:[pattern]`,
        /// `host:` (the host drive of the settings), or `S1:`, `S2:`, `X:`, `Y:`.
        target: String,
        /// `host:` alone: the computer whose host drive setting applies.
        #[arg(short, long, value_enum)]
        device: Option<DeviceArg>,
        #[command(flatten)]
        reach: ReachArgs,
        #[command(flatten)]
        verbosity: VerbosityArgs,
    },

    /// Delete files from a floppy image or a host drive:
    /// `sde del <image>.floppy.yaml:<side>:<NAME.EXT|pattern>...`, `sde del host:<folder>:<NAME.EXT|pattern>...`
    /// Or from a drive of the PC-1600: `sde del S2:<NAME.EXT|pattern>...`
    Del {
        /// One or more `<image>:<side>:<name or pattern>` or `host:<folder>:<name or pattern>`,
        /// or one or more `S2:<name or pattern>`.
        #[arg(required = true)]
        targets: Vec<String>,
        /// `host:` alone: the computer whose host drive setting applies.
        #[arg(short, long, value_enum)]
        device: Option<DeviceArg>,
        /// Delete write-protected files too.
        #[arg(long)]
        force: bool,
        /// Report what would be deleted without changing the image.
        #[arg(long)]
        dry_run: bool,
        #[command(flatten)]
        reach: ReachArgs,
        #[command(flatten)]
        verbosity: VerbosityArgs,
    },

    /// Show what a PC-1403, PC-1401, PC-1402 or PC-1245 to PC-1262 prints, through the Sharp
    /// Pocket Interface, until Ctrl-C. `sde printer > file` writes it to a file.
    Printer {
        /// The interface's serial port or a part of its name; only with several plugged in.
        #[arg(short, long)]
        port: Option<String>,
    },

    /// Give a PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 the disk drive X: through the Sharp Pocket Interface, until
    /// Ctrl-C: `sde drive host:<folder>:`, `sde drive <image>.floppy.yaml:<side>:`. Files pass
    /// as they are stored; `convert` brings them onto such a drive and off it. What the pocket
    /// computer prints meanwhile is shown.
    Drive {
        /// What is in drive X:, and with a second location in Y:. Default: `host:`, the folder
        /// of the setting `host.ce140f`. Typing another location here while it runs changes
        /// the disk in X:.
        #[arg(num_args = 0..=2)]
        locations: Vec<String>,
        /// The interface's serial port or a part of its name; only with several plugged in.
        #[arg(short, long)]
        port: Option<String>,
        #[command(flatten)]
        verbosity: VerbosityArgs,
    },

    /// Show and change settings (`~/.sderc`): every option is a setting with the same
    /// name, for all computers (`eol`) or for one (`pc1600.eol`). `sde config` alone walks
    /// through the settings most setups need, showing each current value.
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
}

// No doc comment: clap would take it for the help of `convert`.
#[derive(Args)]
struct ConvertArgs {
    /// `<input>` (to the current folder), `<input> <file>`, or `<input>... <location>`:
    /// a folder, `<image>.floppy.yaml:<side>:` or `host:<folder>:` (`host:` alone: the
    /// setting `host.ce1600f` / `host.ce140f`). An input may be `tape.wav[:NAME]`,
    /// `<image>.floppy.yaml:<side>:<NAME|'pattern'>` or `host:<folder>:<NAME|'pattern'>`.
    /// No input: read stdin, write stdout.
    args: Vec<String>,
    /// Keyword table + header flavor when tokenizing or adding a machine-code header
    /// (ignored when de-tokenizing). Off a floppy side or host drive: `pc1403` / `pc1360`
    /// reads text in that computer's characters. Default: found from the file, else the
    /// first computer of the setting `device`.
    #[arg(short, long, value_enum)]
    device: Option<DeviceArg>,
    /// Line ending for a de-tokenized listing (ignored when tokenizing — CR and
    /// CRLF input are always accepted). `auto` = CRLF on Windows, LF elsewhere.
    /// Default: the setting `eol`, else auto.
    #[arg(long, value_enum)]
    eol: Option<EolArg>,
    /// `wav`: write a cassette WAV file instead (a listing is tokenized first; `-d`
    /// picks the tape format for input without a header). `img`: tokenize a listing into
    /// bare program lines, no header (`.img`). `tap`: write the tape image (`.tap`) of
    /// what `wav` would record. Onto a floppy side or host drive, `binary` (default)
    /// tokenizes a listing and `ascii` stores it as text; off one, `ascii` (default)
    /// writes a program as a listing and `binary` keeps it as stored. An `.asm` source is
    /// text on a drive, and `binary` stores the assembled program. Otherwise the direction
    /// is detected from content.
    #[arg(short = 'f', long, value_enum)]
    format: Option<FormatArg>,
    #[command(flatten)]
    tape: TapeArgs,
    /// Add a machine-language header with this load address (hex, e.g. 38C5; PC-1600:
    /// 24-bit with the bank in the top byte) to a headerless input. An `.asm` source: the
    /// load address in the header, in place of `.org` (the code stays as assembled).
    #[arg(long, value_parser = parse_hex_u32)]
    start_address: Option<u32>,
    /// Auto-run address for the added header (hex). Default: no auto-start; for an `.asm`
    /// source its `.entry`.
    #[arg(long, value_parser = parse_hex_u32)]
    run_address: Option<u32>,
    /// An `.asm` source: look for includes in DIR as well, after the including
    /// file's directory (as cuasm's -I; may be given more than once).
    #[arg(short = 'I', value_name = "DIR")]
    include: Vec<String>,
    /// Onto a floppy side or host drive: replace a file of the same name (even
    /// write-protected).
    #[arg(long)]
    force: bool,
    /// Off a floppy side or host drive: write the file exactly as stored. Onto one: store
    /// a file that has no disk form (a PC-1500 file) as its bytes.
    #[arg(long)]
    raw: bool,
    /// Report what would be written and which files it would replace; write nothing.
    #[arg(long)]
    dry_run: bool,
    #[command(flatten)]
    verbosity: VerbosityArgs,
}

// No doc comment: clap would take it for the help of `get`.
#[derive(Args)]
struct GetArgs {
    /// Off a drive of the PC-1600: first the file there (`S2:NAME.EXT`, `'S2:*.*'`).
    /// Where to write: a file, or a folder (an existing one, or a name ending in `/`).
    /// Default: the current folder, the file named after the name in its header.
    #[arg(num_args = 0..=2)]
    args: Vec<String>,
    /// Serial: the computer when the port is not assigned to one (sets the baud rate;
    /// default: the first of the setting `device` with a serial port). A computer whose
    /// link is audio (`pc1403`, `pc1360`): record from the audio input.
    #[arg(short, long, value_enum)]
    device: Option<DeviceArg>,
    /// Serial port or audio input: a name or an unambiguous part of one. Default: the
    /// port assigned to a computer (setting `pc1600.port`, …), else the only one
    /// plugged in; for audio the setting `audio.input`, else the system default.
    #[arg(short, long)]
    port: Option<String>,
    /// Output format (default: per content: listings and text as ascii, machine code
    /// binary).
    /// `ascii` on machine-language content is an error; `wav` writes a cassette WAV.
    #[arg(short = 'f', long, value_enum)]
    format: Option<FormatArg>,
    #[command(flatten)]
    tape: TapeArgs,
    /// Omit the serial header from the saved binary file (`--format binary` only).
    #[arg(long)]
    skip_header: bool,
    /// Line ending for a de-tokenized listing or text file. `auto` = CRLF on
    /// Windows, LF elsewhere. Default: the setting `eol`, else auto.
    #[arg(long, value_enum)]
    eol: Option<EolArg>,
    /// Dump the received bytes verbatim, with no header/content detection at all
    /// (requires an output file).
    #[arg(long)]
    raw: bool,
    /// Perform the real receive, but don't write the output file — report what
    /// would have been written and where.
    #[arg(long)]
    dry_run: bool,
    /// Disable RTS/CTS hardware flow control (--device pc1600 only) and pace the
    /// transfer instead, as for pc1600emul. Use this if transfers hang because the
    /// cable has no working RTS/CTS.
    #[arg(long)]
    no_flowcontrol: bool,
    #[command(flatten)]
    hints: HintArgs,
    #[command(flatten)]
    verbosity: VerbosityArgs,
}

// No doc comment: clap would take it for the help of `put`.
#[derive(Args)]
struct PutArgs {
    /// The file to send; or files, and a drive of the PC-1600 (`S2:`, `X:NAME.EXT`) to store
    /// them on.
    #[arg(required = true)]
    inputs: Vec<String>,
    /// The computer. Default: from the file (header, keywords, characters …), else the
    /// setting `device`.
    #[arg(short, long, value_enum)]
    device: Option<DeviceArg>,
    /// Serial port or audio output: a name or an unambiguous part of one. Default: the
    /// setting (`pc1600.port`, `audio.output`), else the only USB serial port free, or
    /// the system's default output.
    #[arg(short, long)]
    port: Option<String>,
    /// `binary` (default) tokenizes a BASIC listing, `ascii` sends it as text;
    /// `wav` plays the file as a cassette tape (any computer).
    #[arg(short = 'f', long, value_enum)]
    format: Option<FormatArg>,
    #[command(flatten)]
    tape: TapeArgs,
    /// Gone: `--no-hints` sends at once.
    #[arg(short = 'y', long, hide = true)]
    yes: bool,
    /// Load address for a headerless machine-language input (hex, e.g. 38C5), or in place
    /// of an `.asm` source's `.org`.
    #[arg(long, value_parser = parse_hex_u32)]
    start_address: Option<u32>,
    /// Auto-run address for a headerless machine-language input (hex), or in place of an
    /// `.asm` source's `.entry`.
    #[arg(long, value_parser = parse_hex_u32)]
    run_address: Option<u32>,
    /// An `.asm` source: look for includes in DIR as well, after the including
    /// file's directory (as cuasm's -I; may be given more than once).
    #[arg(short = 'I', value_name = "DIR")]
    include: Vec<String>,
    /// Send the file exactly as read: no header, no conversion.
    #[arg(long)]
    raw: bool,
    /// Onto a drive of the PC-1600: replace a file of the same name (even write-protected).
    #[arg(long)]
    force: bool,
    /// Report what would be sent, without opening the serial port or the audio output.
    #[arg(long)]
    dry_run: bool,
    /// Disable RTS/CTS hardware flow control (--device pc1600 only) and pace the
    /// transfer instead, as for pc1600emul. Use this if transfers hang because the
    /// cable has no working RTS/CTS.
    #[arg(long)]
    no_flowcontrol: bool,
    #[command(flatten)]
    hints: HintArgs,
    #[command(flatten)]
    verbosity: VerbosityArgs,
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Every setting: its value, and where the value comes from.
    List,
    /// Print the value of `key` (for one computer: `pc1600.eol`).
    Get {
        /// The setting, e.g. `eol` or `pc1600.port` (`sde config list` shows them all).
        key: String,
    },
    /// Store `key = value`. Unknown keys and invalid values are refused.
    Set {
        /// The setting, e.g. `eol` or `pc1600.port` (`sde config list` shows them all).
        key: String,
        /// The value; a list may be given as several words (`device pc1600 pc1403`).
        #[arg(required = true, num_args = 1..)]
        value: Vec<String>,
    },
    /// Remove `key` (the built-in default applies again).
    Unset {
        /// The setting, e.g. `eol` or `pc1600.port`.
        key: String,
    },
    /// Choose a value from a numbered list: the words a setting takes, the serial ports
    /// plugged in, the audio outputs.
    Pick {
        /// The setting, e.g. `device`, `pc1600.port` or `audio.output`.
        key: String,
    },
}

#[derive(Copy, Clone, ValueEnum)]
enum DeviceArg {
    Pc1500,
    Pc1500a,
    Pc1600,
    /// The PC-1600 in Calc-U-1600: its RS-232C socket (`-d pc1600` plus the emulator link).
    Pc1600emul,
    /// The PC-1500 in Calc-U-1600: the emulated CE-158's socket (`-d pc1500` plus the
    /// emulator link). Also a PC-1600 there with its CE-158, as a PC-1500.
    Pc1500emul,
    /// PC-1403 / PC-1403H: tapes through the audio output and input (CE-126P), floppy images and host
    /// drives (CE-140F); tape images `.tap`.
    Pc1403,
    /// PC-1403H: a PC-1403.
    Pc1403h,
    /// EL-5500III: a PC-1403.
    El5500iii,
    /// PC-1401: tapes as the PC-1403 (CE-126P, `.tap`); no disk drive.
    Pc1401,
    /// PC-1402: a PC-1401.
    Pc1402,
    /// EL-5500II: a PC-1401.
    El5500ii,
    /// PC-1421: the PC-1401 with financial BASIC (n, i, PMT, DAYSI, …); no disk drive.
    Pc1421,
    /// EL-5510: a PC-1421.
    El5510,
    /// PC-1460: the PC-1403 with more keywords (CE-126P tapes, CE-140F disks, `.tap`); its
    /// serial port is not used.
    Pc1460,
    /// PC-1261: tapes as the PC-1403 (CE-126P, `.tap`); no disk drive.
    Pc1261,
    /// PC-1260: a PC-1261.
    Pc1260,
    /// PC-1262: a PC-1261.
    Pc1262,
    /// PC-1360: as the PC-1403 (CE-126P tapes, CE-140F disks, `.tap`).
    Pc1360,
    /// PC-1360K: the PC-1360 whose tokenizer also knows the kanji words (KLEN, KMID, …).
    Pc1360k,
    /// PC-1365: a PC-1360.
    Pc1365,
    /// PC-1365K: a PC-1360K.
    Pc1365k,
    /// PC-1450: tapes as the PC-1403 (CE-126P, `.tap`); no disk drive.
    Pc1450,
    /// EL-5520: a PC-1450.
    El5520,
    /// PC-1425: the PC-1403 with more keywords (CE-126P tapes, CE-140F disks, `.tap`).
    Pc1425,
    /// PC-1350: tapes as the PC-1403 (`.tap`); no disk drive.
    Pc1350,
    /// PC-2500: tapes as the PC-1403 (`.tap`); no disk drive.
    Pc2500,
    /// PC-1475: as the PC-1360 (CE-126P tapes, CE-140F disks, `.tap`), with its own keywords.
    Pc1475,
    /// PC-1250: `.tap` in the old tape format, small character set; no disk drive.
    Pc1250,
    /// PC-1250A: a PC-1250.
    Pc1250a,
    /// PC-1251: a PC-1250.
    Pc1251,
    /// PC-1255: a PC-1250.
    Pc1255,
    /// PC-1245: the PC-1250 without SETCOM.
    Pc1245,
    /// PC-1253: runs programs of the PC-1250 (without ERROR).
    Pc1253,
    /// PC-1252: a PC-1253.
    Pc1252,
}

impl DeviceArg {
    /// The name of the computer ([`sharpdx::config::DEVICES`]).
    fn scope(self) -> &'static str {
        match self {
            DeviceArg::Pc1500emul => "pc1500",
            DeviceArg::Pc1600emul => "pc1600",
            // The others are spelled as in the settings.
            _ => {
                let value = self.to_possible_value().expect("no computer is skipped");
                let mut names = sharpdx::config::DEVICES.iter().copied();
                names.find(|n| *n == value.get_name()).expect("a settings name")
            }
        }
    }

    /// In the emulator: a link, not a computer.
    fn is_emulator(self) -> bool {
        matches!(self, DeviceArg::Pc1600emul | DeviceArg::Pc1500emul)
    }
}

impl From<DeviceArg> for Device {
    fn from(d: DeviceArg) -> Self {
        decide::computer_from_key(d.scope()).expect("a scope names a computer")
    }
}

/// `-f img` and `-f tap` are convert outputs, not ones of `get` / `put`.
fn reject_convert_only(format: Option<FormatArg>) -> Result<()> {
    match format {
        Some(FormatArg::Img) => bail!("-f img only applies to convert"),
        Some(FormatArg::Tap) => bail!("-f tap only applies to convert"),
        _ => {}
    }
    Ok(())
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum FormatArg {
    Ascii,
    Binary,
    /// A cassette tape (PC-1500: CE-150, PC-1600: CE-1600P, PC-1403 and PC-1360: CE-126P).
    Wav,
    /// `convert` only: the bare tokenized program lines, no header (`.img`, as
    /// PocketTools' bas2img writes them).
    Img,
    /// `convert` only: a tape image (`.tap`), the bytes a tape carries without the sound,
    /// as PocketTools' bin2wav and wav2bin write them.
    Tap,
}

impl From<FormatArg> for Output {
    fn from(f: FormatArg) -> Self {
        match f {
            FormatArg::Ascii => Output::Ascii,
            FormatArg::Binary => Output::Binary,
            FormatArg::Wav => Output::Wav,
            FormatArg::Img => Output::Img,
            FormatArg::Tap => Output::Tap,
        }
    }
}

/// The file format of `-f`; `None` for tapes and bare lines, which are made separately.
fn file_format(f: Option<Output>) -> Option<Format> {
    f.and_then(Output::file_format)
}

/// How `dir` and `del` reach a drive of the PC-1600.
#[derive(Args)]
struct ReachArgs {
    /// `S1:`, `S2:`, `X:`, `Y:`: the PC-1600's serial port, a name or an unambiguous part of one.
    #[arg(short, long)]
    port: Option<String>,
    /// `S1:`, `S2:`, `X:`, `Y:`: send the sde manager without RTS/CTS.
    #[arg(long)]
    no_flowcontrol: bool,
    #[command(flatten)]
    hints: HintArgs,
}

impl ReachArgs {
    fn to(self, device: Option<DeviceArg>) -> Reach {
        reach(device, self.port, self.no_flowcontrol, self.hints)
    }

    /// They say nothing about a floppy image or a host drive.
    fn reject(&self) -> Result<()> {
        if self.port.is_some() || self.no_flowcontrol || self.hints.given().is_some() {
            bail!("--port, --no-flowcontrol and --hints only apply to a drive of the PC-1600 (S1:, S2:, X:, Y:)");
        }
        Ok(())
    }
}

fn reach(device: Option<DeviceArg>, port: Option<String>, no_flowcontrol: bool, hints: HintArgs) -> Reach {
    Reach {
        device: device.map(Device::from),
        link: device.is_some_and(DeviceArg::is_emulator).then_some(link::Link::Emulator),
        port,
        no_flow_control: no_flowcontrol.then_some(true),
        hints: hints.given(),
    }
}

/// `--hints`/`--no-hints`.
#[derive(Args, Clone, Copy)]
struct HintArgs {
    /// Say what to do on the pocket computer (set up, connect, type) and, for `put`,
    /// wait for Enter before sending; even if the setting `hints` is off.
    #[arg(long, conflicts_with = "no_hints")]
    hints: bool,
    /// No such hints, and no waiting for Enter (for scripts).
    #[arg(long)]
    no_hints: bool,
}

impl HintArgs {
    /// On or off as typed; `None`: the setting decides.
    fn given(self) -> Option<bool> {
        (self.hints || self.no_hints).then_some(self.hints)
    }
}

/// `-v`/`-q`, resolved against the config file's default.
#[derive(Args, Clone, Copy)]
struct VerbosityArgs {
    /// Narrate every non-obvious decision made along the way.
    #[arg(short, long, conflicts_with = "quiet")]
    verbose: bool,
    /// Force narration off, overriding a default-verbose config setting.
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,
}

impl VerbosityArgs {
    fn resolve(self, config: &Config) -> bool {
        let flag = if self.verbose {
            VerbosityFlag::Verbose
        } else if self.quiet {
            VerbosityFlag::Quiet
        } else {
            VerbosityFlag::Unset
        };
        verbosity::resolve(flag, config)
    }
}

/// `--name`, `--sample-rate`, `--leader`: how `-f wav` writes a tape.
#[derive(Args, Clone)]
struct TapeArgs {
    /// `-f wav`: file name on the tape (default: the header's name, else the input
    /// file's name). An `.asm` source: the name in its loadable file's header (default:
    /// the source's name).
    #[arg(long, value_name = "NAME")]
    name: Option<String>,
    /// `-f wav`: sample rate of a written WAV file, 16000 to 192000 (default 48000;
    /// playback uses the output device's own rate).
    #[arg(long, value_name = "HZ", value_parser = clap::value_parser!(u32).range(16000..=192000))]
    sample_rate: Option<u32>,
    /// `-f wav`: lead-in tone before each file, in seconds; `default` (about 2 s on the
    /// PC-1500, 3 s on the PC-1600) or `rom` (the original length, about 8 s / 3.3 s).
    #[arg(long, value_name = "SECONDS|rom", value_parser = parse_leader)]
    leader: Option<Leader>,
}

impl From<&TapeArgs> for TapeRequest {
    fn from(a: &TapeArgs) -> Self {
        TapeRequest {
            name: a.name.clone(),
            sample_rate: a.sample_rate,
            leader: a.leader,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum EolArg {
    /// CRLF on Windows, LF on macOS / Linux.
    Auto,
    /// `\n` (LF).
    Lf,
    /// `\r\n` (CRLF).
    Crlf,
    /// `\r` (CR) — the PC-1500's own line terminator.
    Cr,
}

impl From<EolArg> for LineEnding {
    fn from(e: EolArg) -> Self {
        match e {
            EolArg::Auto => LineEnding::Platform,
            EolArg::Lf => LineEnding::Lf,
            EolArg::Crlf => LineEnding::CrLf,
            EolArg::Cr => LineEnding::Cr,
        }
    }
}

/// Accepts an optional `0x`/`0X` prefix, otherwise plain hex digits.
fn parse_hex_u32(s: &str) -> Result<u32, String> {
    let s = s.trim();
    let digits = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u32::from_str_radix(digits, 16).map_err(|e| format!("invalid hex value {s:?}: {e}"))
}

fn parse_leader(s: &str) -> Result<sharpdx::wav::Leader, String> {
    wav_cmd::parse_leader(s).map_err(|e| text::message(e.message()))
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {}", text::error(&e));
        std::process::exit(1);
    }
}

/// The parser: clap's own `--help` / `help` are off, because help is a word anywhere in
/// the command (`sde help`, `sde config help`, `sde config pick help`; see [`help_path`]).
fn cli_command() -> clap::Command {
    fn no_help(c: clap::Command) -> clap::Command {
        c.disable_help_flag(true)
            .disable_help_subcommand(true)
            .mut_subcommands(no_help)
    }
    let mut cmd = no_help(Cli::command())
        .arg_required_else_help(true)
        .after_help("`sde <command> help` explains a command (e.g. `sde get help`), `sde config <action> help` one of config's actions.")
        .mut_subcommand("config", |c| c.after_help("`sde config <action> help` explains an action (e.g. `sde config pick help`)."));
    cmd.build();
    cmd
}

/// The command a help request is about: `args` (without the program name) are the word
/// `help` and, before and/or after it, a chain of command names (`config pick help`,
/// `help config pick`). `None` when it is not a help request, e.g. `put help.bas` or
/// `put foo help` (a file named `help`).
fn help_path(args: &[String], root: &clap::Command) -> Option<Vec<String>> {
    let at = args.iter().position(|a| a == "help")?;
    let mut cmd = root;
    let mut path = Vec::new();
    for a in args[..at].iter().chain(&args[at + 1..]) {
        cmd = cmd.find_subcommand(a)?;
        path.push(a.clone());
    }
    Some(path)
}

/// Print the help for the command at `path` (as found by [`help_path`]).
fn print_help(root: &mut clap::Command, path: &[String]) -> Result<()> {
    let mut cmd = root;
    for p in path {
        cmd = cmd
            .find_subcommand_mut(p)
            .expect("help_path checked the path");
    }
    cmd.print_long_help()?;
    Ok(())
}

/// A usage error: clap's message, its hint pointing to `help` instead of `--help`.
fn usage_error(e: clap::Error, args: &[String], root: &clap::Command) -> ! {
    use clap::error::ErrorKind;
    if matches!(
        e.kind(),
        ErrorKind::DisplayVersion | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    ) {
        e.exit();
    }
    // The commands typed so far, for the hint.
    let mut cmd = root;
    let mut words = vec!["sde".to_string()];
    for a in args {
        match cmd.find_subcommand(a) {
            Some(c) => {
                cmd = c;
                words.push(a.clone());
            }
            None if a.starts_with('-') => continue,
            None => break,
        }
    }
    let hint = format!("'{} help'", words.join(" "));
    // `--help` / `-h` are gone: help is a word.
    let before_dashes = args.iter().take_while(|a| *a != "--");
    if let Some(flag) = before_dashes
        .into_iter()
        .find(|a| *a == "--help" || *a == "-h")
    {
        eprintln!("error: there is no {flag}: help is a word. Try {hint}.");
        std::process::exit(2);
    }
    // With clap's help switched off, its message has no hint of its own.
    eprint!("{}", e.render());
    eprintln!("\nFor more information, try {hint}.");
    std::process::exit(2);
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut root = cli_command();
    if let Some(path) = help_path(&args[1..], &root) {
        return print_help(&mut root, &path);
    }
    let matches = match root.clone().try_get_matches_from(&args) {
        Ok(m) => m,
        Err(e) => usage_error(e, &args[1..], &root),
    };
    let cli = <Cli as clap::FromArgMatches>::from_arg_matches(&matches)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let config = Config::load_with(&cli.set)?;
    for p in config.problems() {
        eprintln!("WARNING: ~/.sderc: {}", text::message(p));
    }
    match cli.command {
        Command::Convert(a) => run_convert_command(a, &config),

        Command::Info { file, verbosity } => {
            let mut term = Terminal::new(verbosity.resolve(&config));
            let data = sharpdx_io::paths::read_input(std::path::Path::new(&file))?;
            let info = sharpdx::info::describe_file(std::path::Path::new(&file), &data, &config);
            println!("{}", info.summary);
            let width = info.details.iter().map(|(k, _)| k.len()).max().unwrap_or(0) + 1;
            for (key, value) in &info.details {
                println!("  {:<width$} {}", format!("{key}:"), text::value(value), width = width);
            }
            for w in &info.warnings {
                println!("  warning: {}", text::message(w));
            }
            for line in &info.evidence {
                term.note(&text::value(line));
            }
            Ok(())
        }

        Command::Get(a) => run_get_command(a, &config),
        Command::Put(a) => run_put_command(a, &config),

        Command::Dir { target, device, reach, verbosity } => {
            if let Some(addr) = parse_pocket(&target) {
                let mut mon = Connected::new(Terminal::new(verbosity.resolve(&config)));
                let mut manager = pocket_drive::connect(&reach.to(device), &config, &link::RealProbe::default(), &mut mon)?;
                let dir = pocket_drive::directory(&mut manager, &addr, &mut mon)?;
                println!("{}", directory_text(&[dir]));
                return Ok(());
            }
            reach.reject()?;
            println!(
                "{}",
                directory_text(&disk_cmd::directories(&target, device.map(Device::from), &config)?)
            );
            Ok(())
        }

        Command::Del {
            targets,
            device,
            force,
            dry_run,
            reach,
            verbosity,
        } => {
            let mut term = Terminal::new(verbosity.resolve(&config));
            if let Some(files) = pocket_drive::targets(&targets)? {
                let mut mon = Connected::new(term);
                let mut manager = pocket_drive::connect(&reach.to(device), &config, &link::RealProbe::default(), &mut mon)?;
                return Ok(pocket_drive::delete(&mut manager, &files, force, dry_run, &mut mon)?);
            }
            reach.reject()?;
            println!(
                "{}",
                text::lines(&disk_cmd::run_del(
                    &targets,
                    force,
                    dry_run,
                    &mut term,
                    device.map(Device::from),
                    &config
                )?)
            );
            Ok(())
        }

        Command::Printer { port } => {
            let mut term = Terminal::new(false);
            let mut out = std::io::stdout();
            // stdout closed (`| head`): the end, not an error.
            let mut line = |text: &str| writeln!(out, "{text}").and_then(|()| out.flush()).is_ok();
            Ok(sharpdx_io::interface::print(port.as_deref(), &mut line, &mut term)?)
        }

        Command::Drive { locations, port, verbosity } => {
            run_drive(&locations, port.as_deref(), Terminal::new(verbosity.resolve(&config)), &config)
        }

        Command::Config {
            action: Some(action),
        } => run_config(action, config),
        Command::Config { action: None } => run_setup(config),
    }
}

/// The terminal while open files must be closed at the end: Ctrl-C ends in order.
struct Connected(Terminal);

impl Connected {
    /// For a command on a drive of the PC-1600, which shows how far it is. After Ctrl-C the manager
    /// closes its file, and deletes a half written one.
    fn new(mut term: Terminal) -> Self {
        term.progress = true;
        interrupt::watch();
        Connected(term)
    }
}

impl Monitor for Connected {
    fn event(&mut self, event: sharpdx_io::Event) {
        self.0.event(event);
    }
    fn ready(&mut self) {
        // Nothing to end in order while it waits for Enter.
        interrupt::unwatch();
        self.0.ready();
        interrupt::watch();
    }
    fn cancelled(&self) -> bool {
        interrupt::asked()
    }
}

impl Drop for Connected {
    fn drop(&mut self) {
        self.0.clear_status();
    }
}

/// `sde get S2:NAME [<file or folder>]`.
fn get_off_pocket(addr: &PocketAddr, args: &[String], a: GetArgs, config: &Config) -> Result<()> {
    if args.len() > 2 {
        bail!("get takes one address on a drive and one file or folder to write to; {} were given", args.len());
    }
    let name = addr.require_name(&args[0], msg::drive_name_or_pattern())?;
    let format = a.format.map(Output::from);
    if format == Some(Output::Wav) || a.skip_header {
        bail!("-f wav and --skip-header don't apply to a drive of the PC-1600");
    }
    let s = Settings::of(config, Device::Pc1600);
    TapeRequest::from(&a.tape).for_format(None, &s)?;
    let dry_run = s.flag(a.dry_run, "dry-run");
    let to = args.get(1).map(String::as_str);
    let dest = if dry_run { sharpdx_io::paths::Dest::named(to)? } else { sharpdx_io::paths::Dest::of(to)? };
    let o = disk_cmd::DiskGetOptions {
        device: Some(Device::Pc1600),
        format: file_format(format),
        tape: None,
        raw: a.raw,
        eol: s.eol(a.eol.map(LineEnding::from)),
    };
    let mon = &mut Connected::new(Terminal::new(a.verbosity.resolve(config)));
    let reach = reach(a.device, a.port, a.no_flowcontrol, a.hints);
    let mut manager = pocket_drive::connect(&reach, config, &link::RealProbe::default(), mon)?;
    Ok(pocket_drive::get(&mut manager, (addr.drive, name), &dest, &o, dry_run, mon)?)
}

/// `sde put <file>... S2:[<NAME>]`.
fn put_onto_pocket(addr: &PocketAddr, a: PutArgs, config: &Config) -> Result<()> {
    let (arg, files) = a.inputs.split_last().expect("an address has been found");
    let s = Settings::of(config, Device::Pc1600);
    TapeRequest::from(&a.tape).for_format(None, &s)?;
    let mon = &mut Connected::new(Terminal::new(a.verbosity.resolve(config)));
    let inputs = store_inputs(files, None, config, mon)?;
    let o = drive_options(a.device.map(Device::from), a.format, (a.start_address, a.run_address), &a.include, a.raw, &inputs)?;
    let files = sharpdx_io::pocket_plan::store(inputs, arg, addr, o, config, mon)?;
    if s.flag(a.dry_run, "dry-run") {
        println!("{}", text::lines(&pocket_drive::describe_put(&files, addr.drive)));
        return Ok(());
    }
    let reach = reach(a.device, a.port, a.no_flowcontrol, a.hints);
    let mut manager = pocket_drive::connect(&reach, config, &link::RealProbe::default(), mon)?;
    Ok(pocket_drive::put(&mut manager, addr.drive, &files, a.force, mon)?)
}

/// The files that arguments name, for a drive: off another drive as they are stored there.
fn store_inputs(args: &[String], typed: Option<Device>, config: &Config, mon: &mut dyn Monitor) -> Result<Vec<StoreInput>> {
    let mut inputs = Vec::new();
    for a in args {
        match sharpdx_io::location::parse(a)? {
            Some(addr) => {
                let files = disk_cmd::read_files(a, &addr, typed, config, mon)?;
                inputs.extend(files.into_iter().map(StoreInput::Disk));
            }
            None => inputs.extend(sharpdx_io::location::expand_pattern(a)?.into_iter().map(StoreInput::Host)),
        }
    }
    Ok(inputs)
}

/// The options that say how files are stored on a drive.
fn drive_options(
    device: Option<Device>,
    format: Option<FormatArg>,
    (start_address, run_address): (Option<u32>, Option<u32>),
    include: &[String],
    raw: bool,
    inputs: &[StoreInput],
) -> Result<disk_cmd::DiskPutOptions> {
    if matches!(format, Some(FormatArg::Wav | FormatArg::Img | FormatArg::Tap)) {
        bail!("-f wav, -f img and -f tap don't apply onto a drive");
    }
    let assembles = format.map(Output::from) == Some(Output::Binary)
        && inputs.iter().any(|i| matches!(i, StoreInput::Host(p) if sharpdx_io::asm::is_source(p)));
    if !include.is_empty() && !assembles {
        bail!("-I only applies to assembling a source; on a disk an .asm source is text unless you add -f binary");
    }
    Ok(disk_cmd::DiskPutOptions {
        device,
        format: file_format(format.map(Output::from)),
        start_address,
        run_address,
        include_dirs: include.to_vec(),
        raw,
        propose_name: false,
    })
}

/// `sde drive`.
fn run_drive(locations: &[String], port: Option<&str>, term: Terminal, config: &Config) -> Result<()> {
    use sharpdx_io::serve::Disk;

    let x = Disk::at(locations.first().map_or("host:", String::as_str), config)?;
    let y = locations.get(1).map(|l| Disk::at(l, config)).transpose()?;
    // Another disk for X:, typed while it runs. Ends with stdin.
    let (typed, changes) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(std::io::Result::ok) {
            if typed.send(line).is_err() {
                break;
            }
        }
    });
    let mut change = || {
        let line = changes.try_recv().ok()?;
        let location = line.trim();
        if location.is_empty() {
            return None;
        }
        match Disk::at(location, config) {
            Ok(disk) => Some(disk),
            Err(e) => {
                eprintln!("error: {}", text::message(e.message()));
                None
            }
        }
    };
    let mut out = std::io::stdout();
    let mut line = |text: &str| writeln!(out, "{text}").and_then(|()| out.flush()).is_ok();
    interrupt::watch();
    Ok(sharpdx_io::interface::drive(port, x, y, &mut change, &mut line, &mut Connected(term))?)
}

/// The options of `sde convert`, its computer resolved.
struct ConvertOptions {
    args: ConvertArgs,
    typed: Option<Device>,
}

/// `sde get`.
fn run_get_command(mut a: GetArgs, config: &Config) -> Result<()> {
    reject_convert_only(a.format)?;
    let args = std::mem::take(&mut a.args);
    if let Some(addr) = args.first().and_then(|a| parse_pocket(a)) {
        return get_off_pocket(&addr, &args, a, config);
    }
    let request = get::Request {
        device: a.device.map(Device::from),
        link: a.device.is_some_and(DeviceArg::is_emulator).then_some(link::Link::Emulator),
        port: a.port,
        format: a.format.map(Output::from),
        tape: TapeRequest::from(&a.tape),
        eol: a.eol.map(LineEnding::from),
        skip_header: a.skip_header,
        raw: a.raw,
        dry_run: a.dry_run,
        no_flow_control: a.no_flowcontrol.then_some(true),
        hints: a.hints.given(),
        output: args.first().cloned(),
        place: None,
    };
    let to_tape = request.check(config)?;
    if let Some(cmd) = disk_command_for(&args, false) {
        bail!("floppy images and host drives are written with convert: {cmd}");
    }
    if let Some(first) = args.first() {
        // A cassette WAV is converted, not got. With -f wav the
        // first argument is the output file, never a source.
        if !to_tape && wav_cmd::tape_source(first).is_some() {
            let out = args.get(1).map(|o| format!(" {o}")).unwrap_or_default();
            bail!("{first} is a tape recording: `get` moves files from the pocket computer. To take the files off the tape: sde convert {first}{out}");
        }
    }
    if args.len() > 1 {
        bail!("get takes one file or folder to write to; {} were given", args.len());
    }
    let term = &mut Terminal::new(a.verbosity.resolve(config));
    let plan = get::plan(request, config, &link::RealProbe::default(), term)?;
    println!("{}", text::lines(&plan.run(term)?));
    Ok(())
}

/// `sde put`.
fn run_put_command(mut a: PutArgs, config: &Config) -> Result<()> {
    reject_convert_only(a.format)?;
    if a.yes {
        bail!("-y/--yes is gone: --no-hints sends at once, without hints or waiting for Enter (for good: sde config set hints false)");
    }
    if let [_, .., last] = &a.inputs[..] {
        if let Some(addr) = parse_pocket(last) {
            return put_onto_pocket(&addr, a, config);
        }
    }
    if a.force {
        bail!("--force only applies onto a drive of the PC-1600 (sde put <file>... S2:)");
    }
    if let Some(cmd) = disk_command_for(&a.inputs, true) {
        bail!("floppy images and host drives are written with convert: {cmd}");
    }
    if a.inputs.len() > 1 {
        bail!("put takes one file; {} were given. Several files go onto a drive of the PC-1600: name it last, as in sde put <file>... S2:", a.inputs.len());
    }
    let request = put::Request {
        input: a.inputs.remove(0),
        device: a.device.map(Device::from),
        link: a.device.is_some_and(DeviceArg::is_emulator).then_some(link::Link::Emulator),
        port: a.port,
        format: a.format.map(Output::from),
        tape: TapeRequest::from(&a.tape),
        start_address: a.start_address,
        run_address: a.run_address,
        include_dirs: a.include,
        raw: a.raw,
        dry_run: a.dry_run,
        no_flow_control: a.no_flowcontrol.then_some(true),
        hints: a.hints.given(),
        place: None,
    };
    let term = &mut Terminal::new(a.verbosity.resolve(config));
    put::plan(request, config, &link::RealProbe::default(), term)?.run(term)?;
    Ok(())
}

/// `sde convert <input>... [<file or location>]`: every input to the location.
fn run_convert_command(mut c: ConvertArgs, config: &Config) -> Result<()> {
    let args = std::mem::take(&mut c.args);
    let term = &mut Terminal::new(c.verbosity.resolve(config));
    let c = ConvertOptions {
        typed: c.device.map(Into::into),
        args: c,
    };
    if args.is_empty() {
        if c.args.start_address.is_some() || c.args.run_address.is_some() {
            bail!("--start-address needs an input file (stdin mode only tokenizes BASIC)");
        }
        if c.args.format.is_some() {
            bail!("-f needs an input file");
        }
        if c.args.dry_run {
            bail!("--dry-run needs an input file");
        }
        let scope = c.typed.unwrap_or_else(|| first_computer(config));
        return run_stdio(c.typed, Settings::of(config, scope).eol(c.args.eol.map(LineEnding::from)), config);
    }
    if let Some(why) = pocket_drive_in_convert(&args, Shell::here()) {
        bail!(why);
    }
    let (input_args, last) = match args.split_last() {
        Some((last, rest)) if !rest.is_empty() => (rest, Some(last.as_str())),
        _ => (&args[..], None),
    };
    let inputs = store_inputs(input_args, c.typed, config, term)?;
    let several = inputs.len() > 1;
    if let Some(arg) = last {
        if let Some(addr) = sharpdx_io::location::parse(arg)? {
            return convert_onto_drive(inputs, arg, &addr, &c, config, term);
        }
    }
    let dry_run = c.args.dry_run;
    let dest = if dry_run {
        sharpdx_io::paths::Dest::named(last)?
    } else {
        sharpdx_io::paths::Dest::of(last)?
    };
    if let (true, sharpdx_io::paths::Dest::File(f)) = (several, &dest) {
        bail!(
            "{}: not a folder; with several inputs the last argument must be a folder (an existing one, or a name ending in /), a floppy side or a host drive",
            f.display()
        );
    }
    if c.args.force {
        bail!("--force only applies onto a floppy side or a host drive");
    }
    let request = convert::Request {
        device: c.typed,
        format: c.args.format.map(Output::from),
        eol: c.args.eol.map(LineEnding::from),
        start_address: c.args.start_address,
        run_address: c.args.run_address,
        tape: TapeRequest::from(&c.args.tape),
        include_dirs: c.args.include.clone(),
        raw: c.args.raw,
        propose_name: false,
    };
    for input in &inputs {
        let report = match input {
            StoreInput::Disk(f) => {
                if matches!(c.args.format, Some(FormatArg::Img | FormatArg::Tap)) {
                    bail!("-f img and -f tap don't apply to a file off a floppy side or a host drive");
                }
                let s = Settings::for_typed(config, c.typed);
                let tape = request.tape.for_format(request.format, &s)?;
                let o = disk_cmd::DiskGetOptions {
                    device: c.typed,
                    format: file_format(request.format),
                    tape,
                    raw: c.args.raw,
                    eol: s.eol(request.eol),
                };
                disk_cmd::plan_off(f, &dest, &o, term)?.run_or_say(dry_run, term)?
            }
            StoreInput::Host(path) => convert::plan(path, &dest, &request, config, term)?.run_or_say(dry_run, term)?,
        };
        println!("{}", text::lines(&report));
    }
    Ok(())
}

/// `convert` onto a floppy side or a host drive: every input stored as its machine saves it.
fn convert_onto_drive(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &sharpdx_io::location::DiskAddr,
    c: &ConvertOptions,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let addresses = (c.args.start_address, c.args.run_address);
    let opts = drive_options(c.typed, c.args.format, addresses, &c.args.include, c.args.raw, &inputs)?;
    let plan = disk_cmd::plan_store(inputs, arg, addr, &opts, config, mon)?;
    println!("{}", text::lines(&plan.run(c.args.force, c.args.dry_run)?));
    Ok(())
}

/// `sde config …`.
fn run_config(action: ConfigAction, mut config: Config) -> Result<()> {
    use sharpdx::config::{alias_of, known_spec, ValueType};
    match action {
        ConfigAction::List => {
            let rows = config.list();
            let kw = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
            let vw = rows
                .iter()
                .map(|r| r.1.chars().count().max(7))
                .max()
                .unwrap_or(0)
                .min(40);
            for (k, v, src) in rows {
                let v = if v.is_empty() {
                    "(empty)".to_string()
                } else {
                    v
                };
                println!("{k:<kw$}  {v:<vw$}  {src}");
            }
        }
        ConfigAction::Get { key } => {
            let key = key.to_ascii_lowercase();
            let (spec, _) = known_spec(&key)?;
            match config.current(&key) {
                Some((v, src)) => println!("{v}    ({src})"),
                None if spec.default.is_empty() => println!("(not set)"),
                None => println!("{}    (built-in)", spec.default),
            }
        }
        ConfigAction::Set { key, value } => {
            let v = config.set(&key, &value.join(" "))?;
            println!("{} = {v}", key.to_ascii_lowercase());
        }
        ConfigAction::Unset { key } => {
            let key = key.to_ascii_lowercase();
            if config.unset(&key)? {
                println!("{key} removed");
            } else {
                println!("{key} was not set");
            }
        }
        ConfigAction::Pick { key } => {
            let key = key.to_ascii_lowercase();
            let (spec, _) = known_spec(&key)?;
            // The choices, each with a note.
            let (choices, many): (Vec<(String, String)>, bool) = match (spec.ty, spec.key) {
                (ValueType::Bool, _) => (
                    vec![
                        ("true".into(), String::new()),
                        ("false".into(), String::new()),
                    ],
                    false,
                ),
                (ValueType::Choice(w), _) => (
                    w.iter().map(|w| (w.to_string(), String::new())).collect(),
                    false,
                ),
                // A computer with several names is one entry.
                (ValueType::List { of, .. }, "device") => (
                    of.iter()
                        .filter(|w| alias_of(w).is_none())
                        .map(|w| {
                            let also: Vec<&str> =
                                of.iter().copied().filter(|a| alias_of(a) == Some(*w)).collect();
                            let note = match also[..] {
                                [] => String::new(),
                                _ => format!("also {}", also.join(", ")),
                            };
                            (w.to_string(), note)
                        })
                        .collect(),
                    true,
                ),
                (ValueType::List { of, .. }, _) => (
                    of.iter().map(|w| (w.to_string(), String::new())).collect(),
                    true,
                ),
                // The USB serial ports, as `put` and `get` see them (another port: `config set`).
                (ValueType::Name, "port") => {
                    let ports = sharpdx_io::serial::usb_serial_ports()?;
                    (
                        ports.into_iter().map(|p| (p, String::new())).collect(),
                        false,
                    )
                }
                (ValueType::Name, k) => {
                    let names = sharpdx_io::audio_out::device_names(k == "audio.input")?;
                    let note = |d: bool| {
                        if d {
                            "(system default)".to_string()
                        } else {
                            String::new()
                        }
                    };
                    (
                        names.into_iter().map(|(n, d)| (n, note(d))).collect(),
                        false,
                    )
                }
                _ => bail!("{key} has no fixed choice; use `sde config set {key} <value>`"),
            };
            if choices.is_empty() {
                bail!("nothing to choose from for {key}: none connected (`sde config set {key} <name>` takes any name)");
            }
            let current = config.current(&key).map(|(v, _)| v.to_string());
            let (stdin, mut stdout) = (std::io::stdin(), std::io::stdout());
            let question = if many { "Choose" } else { "Choose one" };
            let Some(picked) = sde::setup::choose(
                &mut stdin.lock(),
                &mut stdout,
                question,
                &choices,
                many,
                current.as_deref(),
            )?
            else {
                println!("{key} unchanged");
                return Ok(());
            };
            // A serial port is stored by its last name part, which is how it is shown elsewhere
            // (`cu.usbserial-…`, `usb-FTDI_…-if00-port0`, `COM3`).
            let value = picked.join(", ");
            let value = if spec.key == "port" {
                link::port_basename(&value).to_string()
            } else {
                value
            };
            let v = config.set(&key, &value)?;
            println!("{key} = {v}");
        }
    }
    Ok(())
}

/// `sde config` alone: the setup, then its changes written.
fn run_setup(mut config: Config) -> Result<()> {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        bail!("`sde config` asks questions and needs a terminal; `sde config list` shows the settings, `sde config set` changes one");
    }
    let probe = link::RealProbe::default();
    let changes = sde::setup::run(
        &config,
        &probe,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout(),
    )?;
    for c in &changes {
        match &c.value {
            Some(v) => {
                config.set(&c.key, v)?;
            }
            None => {
                config.unset(&c.key)?;
            }
        }
    }
    if !changes.is_empty() {
        println!(
            "Written. `sde config list` shows every setting, `sde config set` changes the rest."
        );
    }
    Ok(())
}

/// `put` or `get` with a floppy side or a host drive among its arguments: the `convert`
/// command that does it. A folder of your computer as the last of several arguments counts
/// too, since `put` used to store files there.
fn disk_command_for(args: &[String], put: bool) -> Option<String> {
    let last_is_folder =
        put && args.len() > 1 && std::path::Path::new(&args[args.len() - 1]).is_dir();
    if !args.iter().any(|a| sharpdx_io::location::is_disk_addr(a)) && !last_is_folder {
        return None;
    }
    let word = |(i, a): (usize, &String)| {
        if last_is_folder && i == args.len() - 1 {
            format!("host:{}:", a.trim_end_matches(['/', '\\']))
        } else {
            a.clone()
        }
    };
    Some(shown_command("convert", args.iter().enumerate().map(word), Shell::here()))
}

fn shown_command(verb: &str, words: impl Iterator<Item = String>, shell: Shell) -> String {
    let style = Style { shell, home: None };   // as typed, not shortened
    words.fold(format!("sde {verb}"), |line, w| line + " " + &style.quoted(&w))
}

/// `convert` with a drive of the PC-1600 among its arguments: why it doesn't take it, and the command
/// that does it. On Windows `X:` and `Y:` are drives of the computer.
fn pocket_drive_in_convert(args: &[String], shell: Shell) -> Option<String> {
    let on_pocket = |a: &String| {
        parse_pocket(a).map(|p| p.drive).filter(|d| !(shell == Shell::Windows && d.is_windows_letter()))
    };
    let (at, drive) = args.iter().enumerate().find_map(|(i, a)| Some((i, on_pocket(a)?)))?;
    let with = |verb| shown_command(verb, args.iter().cloned(), shell);
    let instead = match args {
        [_] => with("get"),
        // The first drive is the target: there is none among the files.
        _ if at == args.len() - 1 => with("put"),
        [_, to] if on_pocket(to).is_none() && !sharpdx_io::location::is_disk_addr(to) => with("get"),
        _ => "fetch the files into a folder with sde get first".to_string(),
    };
    Some(format!("{drive} is a drive of the PC-1600, and convert only works with files on your computer: {instead}"))
}

fn run_stdio(typed: Option<Device>, eol: LineEnding, config: &Config) -> Result<()> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    if input.is_empty() {
        bail!("no input on stdin");
    }
    let kind = decide::kind_of(None, &input, config);
    let device =
        decide::decide_device(&kind, &input, typed, &[], &decide::COMPUTERS, &[], config)?.device;
    let outcome = sharpdx::convert_with(
        &input,
        device,
        None,
        true,
        eol,
        sharpdx::SegmentMarker::Wire,
    )?;
    std::io::stdout().write_all(&outcome.bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn help_is_a_word() {
        let root = cli_command();
        let path = |s: &str| help_path(&words(s), &root);
        assert_eq!(path("help"), Some(vec![]));
        assert_eq!(path("config help"), Some(words("config")));
        assert_eq!(path("config pick help"), Some(words("config pick")));
        assert_eq!(path("help config pick"), Some(words("config pick")));
        assert_eq!(path("config help pick"), Some(words("config pick")));
        assert_eq!(path("put help.bas"), None);
        assert_eq!(path("put foo help"), None);
        assert_eq!(path("config frob help"), None);
        assert_eq!(path("get"), None);
    }

    #[test]
    fn there_is_no_help_option() {
        fn check(c: &clap::Command) {
            assert!(
                c.get_arguments()
                    .all(|a| a.get_long() != Some("help") && a.get_short() != Some('h')),
                "{}",
                c.get_name()
            );
            assert!(
                c.find_subcommand("help").is_none(),
                "{} has a help subcommand",
                c.get_name()
            );
            c.get_subcommands().for_each(check);
        }
        check(&cli_command());
    }

    /// Every option is a setting with the same name, except the ones that
    /// belong to one file, `-q` and `--no-hints` (the opposites of `verbose` and `hints`),
    /// `--set` itself, and hidden ones that only say they are gone.
    #[test]
    fn every_option_is_a_setting() {
        let cli = cli_command();
        for cmd in cli.get_subcommands() {
            for arg in cmd.get_arguments() {
                let Some(long) = arg.get_long() else { continue };
                if ["version", "set", "quiet", "no-hints"].contains(&long)
                    || arg.is_hide_set()
                    || sharpdx::config::NOT_SETTINGS.contains(&long)
                {
                    continue;
                }
                assert!(
                    sharpdx::config::spec_for(long).is_some(),
                    "sde {} --{long} has no setting",
                    cmd.get_name()
                );
            }
        }
    }

    #[test]
    fn device_scopes_are_setting_scopes() {
        for d in DeviceArg::value_variants() {
            assert!(sharpdx::config::DEVICES.contains(&d.scope()));
        }
        // `-d` takes every name the setting `device` takes, spelled the same.
        for name in sharpdx::config::DEVICES {
            assert_eq!(DeviceArg::from_str(name, false).unwrap().scope(), *name);
        }
    }

    #[test]
    fn convert_names_the_command_for_a_drive_of_the_pc1600() {
        let hint = |line: &str, shell| {
            let args: Vec<String> = line.split_whitespace().map(String::from).collect();
            pocket_drive_in_convert(&args, shell).map(|why| why.rsplit_once(": ").unwrap().1.to_string())
        };
        let mac = |line| hint(line, Shell::Unix);
        assert_eq!(mac("a.bas S2:").as_deref(), Some("sde put a.bas S2:"));
        assert_eq!(mac("a.bas P.floppy.yaml:0:B.BAS s2:").as_deref(), Some("sde put a.bas P.floppy.yaml:0:B.BAS s2:"));
        assert_eq!(mac("S2:A.BAS").as_deref(), Some("sde get S2:A.BAS"));
        assert_eq!(mac("S2:*.BAS out/").as_deref(), Some("sde get 'S2:*.BAS' out/"));
        for no_single_command in ["S2:A.BAS P.floppy.yaml:0:", "S2:A.BAS X:", "S1:A.BAS b.bas out/"] {
            assert!(mac(no_single_command).unwrap().starts_with("fetch"), "{no_single_command}");
        }
        // Files of this computer.
        for local in ["a.bas ./S2:", "a.bas out/", "host:A.BAS .", "X:/a.bas ."] {
            assert_eq!(mac(local), None, "{local}");
        }
        assert_eq!(mac("a.bas X:").as_deref(), Some("sde put a.bas X:"));
        assert_eq!(hint("a.bas X:", Shell::Windows), None);
        assert_eq!(hint("a.bas S2:", Shell::Windows).as_deref(), Some("sde put a.bas S2:"));
        assert_eq!(hint("S2:*.BAS out/", Shell::Windows).as_deref(), Some("sde get \"S2:*.BAS\" out/"));
    }
}
