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
//! `sde get`/`sde put` transfer BASIC or machine-language data to/from a real Pocket
//! Computer over serial, or to/from a Calc-U-1600 floppy image; `sde dir`/`sde del` list
//! and delete files on such an image.
//!
//! Cassette WAV files (PC-1500 + CE-150, PC-1600 + CE-1600P, PC-1403 / PC-1360 + CE-126P) are read wherever a file is
//! (recognized by content), and written only with `-f wav`: `get -f wav` / `convert -f
//! wav` write a WAV file, `put -f wav` plays the tape through the audio output.

use std::io::{Read, Write};

use anyhow::{bail, Context, Result};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

use sde::disk_cmd;
use sde::get_cmd::{self, GetOptions};
use sde::link::{self, Link};
use sde::pocket_device::PocketDevice;
use sde::put_cmd::{self, PutOptions};
use sde::verbosity::{self, VerbosityFlag};
use sde::wav_cmd::{self, TapeOptions, WavGetOptions};
use sharpdx::config::Config;
use sharpdx::decide;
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

#[derive(Subcommand)]
enum Command {
    /// Convert files on your computer, onto and off floppy images and host drives:
    /// tokenize / de-tokenize BASIC, add / strip a machine-language header, unpack a
    /// cassette WAV (direction detected from content); `-f wav` writes a cassette WAV. An
    /// `.asm` source is assembled (cuasm) into its loadable file. Never connects to a
    /// pocket computer.
    Convert {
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
        /// writes a program as a listing and `binary` keeps it as stored. Otherwise the
        /// direction is detected from content.
        #[arg(short = 'f', long, value_enum)]
        format: Option<FormatArg>,
        #[command(flatten)]
        tape: TapeArgs,
        /// Add a machine-language header with this load address (hex, e.g. 38C5; PC-1600:
        /// 24-bit with the bank in the top byte) to a headerless input.
        #[arg(long, value_parser = parse_hex_u32)]
        start_address: Option<u32>,
        /// Auto-run address for the added header (hex). Default: no auto-start.
        #[arg(long, value_parser = parse_hex_u32, requires = "start_address")]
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
        #[command(flatten)]
        verbosity: VerbosityArgs,
    },

    /// Describe a file: content type, header, addresses, size; for a cassette WAV, the
    /// tape format and every file on it.
    Info {
        /// The file to describe.
        file: String,
        /// `-v` also shows how a CPU guess was reached (on stderr).
        #[command(flatten)]
        verbosity: VerbosityArgs,
    },

    /// Receive one file from the Pocket Computer over serial or, for the PC-1403 and PC-1360
    /// (`-d pc1403`), through the audio input (the tape is decoded while it plays), and
    /// write it. To take files off a floppy image, a host drive or a cassette WAV, use
    /// `convert`.
    Get {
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
    },

    /// Send one file to the Pocket Computer (over serial, to the emulator, or as a tape
    /// through the audio output: whichever link the computer has). sde decides the computer
    /// from the file and prints its decision. A cassette WAV (`<tape.wav>[:NAME]`) or a tape
    /// image is decoded first; an `.asm` source is assembled (cuasm) and its loadable file
    /// sent. To store files on a floppy image or a host drive, use `convert`.
    Put {
        /// The file to send.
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
        /// Load address for a headerless machine-language input (hex, e.g. 38C5).
        #[arg(long, value_parser = parse_hex_u32)]
        start_address: Option<u32>,
        /// Auto-run address for a headerless machine-language input (hex).
        #[arg(long, value_parser = parse_hex_u32, requires = "start_address")]
        run_address: Option<u32>,
        /// An `.asm` source: look for includes in DIR as well, after the including
        /// file's directory (as cuasm's -I; may be given more than once).
        #[arg(short = 'I', value_name = "DIR")]
        include: Vec<String>,
        /// Send the file exactly as read: no header, no conversion.
        #[arg(long)]
        raw: bool,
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
    },

    /// List the files on a floppy image or a host drive:
    /// `sde dir <image>.floppy.yaml[:<side>:[pattern]]`, `sde dir host:<folder>:[pattern]`.
    Dir {
        /// `<image>`, `<image>:<side>:`, `<image>:<side>:<pattern>`, `host:<folder>:[pattern]`
        /// or `host:` (the host drive of the settings).
        target: String,
        /// `host:` alone: the computer whose host drive setting applies.
        #[arg(short, long, value_enum)]
        device: Option<DeviceArg>,
    },

    /// Delete files from a floppy image or a host drive:
    /// `sde del <image>.floppy.yaml:<side>:<NAME.EXT|pattern>...`, `sde del host:<folder>:<NAME.EXT|pattern>...`
    Del {
        /// One or more `<image>:<side>:<name or pattern>` or `host:<folder>:<name or pattern>`.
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
    /// PC-1401: tapes as the PC-1403 (CE-126P, `.tap`); no disk drive.
    Pc1401,
    /// PC-1402: a PC-1401.
    Pc1402,
    /// PC-1421: the PC-1401 with financial BASIC (n, i, PMT, DAYSI, …); no disk drive.
    Pc1421,
    /// PC-1360: as the PC-1403 (CE-126P tapes, CE-140F disks, `.tap`).
    Pc1360,
    /// PC-1360K: the PC-1360 whose tokenizer also knows the kanji words (KLEN, KMID, …).
    Pc1360k,
    /// PC-1365: a PC-1360.
    Pc1365,
    /// PC-1365K: a PC-1360K.
    Pc1365k,
}

impl DeviceArg {
    /// The name settings are scoped with (`pc1600.eol`).
    fn scope(self) -> &'static str {
        match self {
            DeviceArg::Pc1500 | DeviceArg::Pc1500emul => "pc1500",
            DeviceArg::Pc1500a => "pc1500a",
            DeviceArg::Pc1600 | DeviceArg::Pc1600emul => "pc1600",
            DeviceArg::Pc1403 => "pc1403",
            DeviceArg::Pc1401 => "pc1401",
            DeviceArg::Pc1402 => "pc1402",
            DeviceArg::Pc1421 => "pc1421",
            DeviceArg::Pc1360 => "pc1360",
            DeviceArg::Pc1360k => "pc1360k",
            DeviceArg::Pc1365 => "pc1365",
            DeviceArg::Pc1365k => "pc1365k",
        }
    }

    /// The computer a settings name stands for.
    fn from_scope(name: &str) -> Option<DeviceArg> {
        Some(match name {
            "pc1500" => DeviceArg::Pc1500,
            "pc1500a" => DeviceArg::Pc1500a,
            "pc1600" => DeviceArg::Pc1600,
            "pc1403" => DeviceArg::Pc1403,
            "pc1401" => DeviceArg::Pc1401,
            "pc1402" => DeviceArg::Pc1402,
            "pc1421" => DeviceArg::Pc1421,
            "pc1360" => DeviceArg::Pc1360,
            "pc1360k" => DeviceArg::Pc1360k,
            "pc1365" => DeviceArg::Pc1365,
            "pc1365k" => DeviceArg::Pc1365k,
            _ => return None,
        })
    }
}

impl From<DeviceArg> for Device {
    fn from(d: DeviceArg) -> Self {
        match d {
            DeviceArg::Pc1403 => Device::Pc1403,
            DeviceArg::Pc1401 | DeviceArg::Pc1402 => Device::Pc1401,
            DeviceArg::Pc1421 => Device::Pc1421,
            DeviceArg::Pc1360 | DeviceArg::Pc1365 => Device::Pc1360,
            DeviceArg::Pc1360k | DeviceArg::Pc1365k => Device::Pc1360K,
            _ => PocketDevice::from(d).to_registry_device(),
        }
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

impl From<DeviceArg> for PocketDevice {
    fn from(d: DeviceArg) -> Self {
        match d {
            DeviceArg::Pc1500 => PocketDevice::Pc1500,
            DeviceArg::Pc1500a => PocketDevice::Pc1500a,
            DeviceArg::Pc1600 => PocketDevice::Pc1600,
            DeviceArg::Pc1600emul => PocketDevice::Pc1600Emul,
            DeviceArg::Pc1500emul => PocketDevice::Pc1500Emul,
            DeviceArg::Pc1403
            | DeviceArg::Pc1401
            | DeviceArg::Pc1402
            | DeviceArg::Pc1421
            | DeviceArg::Pc1360
            | DeviceArg::Pc1360k
            | DeviceArg::Pc1365
            | DeviceArg::Pc1365k => unreachable!("the tape computers have no serial port"),
        }
    }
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

/// The host-file format of `-f`, `None` for `wav` (which is handled separately).
fn host_format(f: Option<FormatArg>) -> Option<Format> {
    match f? {
        FormatArg::Ascii => Some(Format::Ascii),
        FormatArg::Binary => Some(Format::Binary),
        FormatArg::Wav | FormatArg::Img | FormatArg::Tap => None,
    }
}

/// `--hints`/`--no-hints`, resolved against the setting `hints`.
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
    /// On or off for the computer whose settings `s` reads.
    fn resolve(self, s: &Settings) -> bool {
        !self.no_hints && (self.hints || s.config.flag("hints", s.scope))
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

/// The settings as seen by one command for one computer: an option typed
/// on the command line comes first, then `--set`, the computer's key, the key, the
/// built-in default.
struct Settings<'a> {
    config: &'a Config,
    scope: Option<&'static str>,
}

impl Settings<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.config.get_for(key, self.scope)
    }

    /// A true/false option: on if typed, else the setting.
    fn flag(&self, typed: bool, key: &str) -> bool {
        typed || self.config.flag(key, self.scope)
    }

    fn eol(&self, typed: Option<EolArg>) -> LineEnding {
        let set = match self.get("eol") {
            Some("lf") => Some(EolArg::Lf),
            Some("crlf") => Some(EolArg::Crlf),
            Some("cr") => Some(EolArg::Cr),
            _ => None,
        };
        typed.or(set).unwrap_or(EolArg::Auto).into()
    }

    /// `-f`, else the setting `format` (`ascii` / `binary`).
    fn format(&self, typed: Option<FormatArg>) -> Option<FormatArg> {
        typed.or(match self.get("format") {
            Some("ascii") => Some(FormatArg::Ascii),
            Some("binary") => Some(FormatArg::Binary),
            _ => None,
        })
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
    #[arg(long, value_name = "SECONDS|rom", value_parser = wav_cmd::parse_leader)]
    leader: Option<Leader>,
}

impl TapeArgs {
    /// The options, the settings `sample-rate` and `leader` filling in what isn't given.
    fn options(&self, s: &Settings) -> TapeOptions {
        let rate = s.get("sample-rate").and_then(|v| v.parse().ok());
        let leader = s.get("leader").and_then(|v| wav_cmd::parse_leader(v).ok());
        TapeOptions {
            name: self.name.clone(),
            sample_rate: self
                .sample_rate
                .or(rate)
                .unwrap_or(wav_cmd::DEFAULT_SAMPLE_RATE),
            leader: self.leader.or(leader).unwrap_or(Leader::Default),
        }
    }

    /// The options for `-f wav` (`-f tap`: only `--name`); an error if they're given
    /// without it.
    fn for_format(&self, format: Option<FormatArg>, s: &Settings) -> Result<Option<TapeOptions>> {
        if format == Some(FormatArg::Wav) {
            return Ok(Some(self.options(s)));
        }
        if format == Some(FormatArg::Tap) {
            if self.sample_rate.is_some() || self.leader.is_some() {
                bail!("--sample-rate and --leader only apply with -f wav");
            }
            return Ok(Some(self.options(s)));
        }
        if self.name.is_some() || self.sample_rate.is_some() || self.leader.is_some() {
            bail!("--name, --sample-rate and --leader only apply with -f wav");
        }
        Ok(None)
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

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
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
        eprintln!("WARNING: ~/.sderc: {p}");
    }
    match cli.command {
        Command::Convert {
            args,
            device,
            eol,
            format,
            tape,
            start_address,
            run_address,
            include,
            force,
            raw,
            verbosity,
        } => {
            let c = ConvertArgs {
                verbose: verbosity.resolve(&config),
                typed: device.map(Into::into),
                eol,
                format,
                tape,
                start_address,
                run_address,
                include,
                force,
                raw,
            };
            run_convert_command(args, c, &config)
        }

        Command::Info { file, verbosity } => {
            let verbose = verbosity.resolve(&config);
            let data = std::fs::read(&file).with_context(|| format!("cannot read {file}"))?;
            if data.is_empty() {
                bail!("{file} is empty");
            }
            let info = sharpdx::info::describe_file(std::path::Path::new(&file), &data, &config);
            println!("{}", info.summary);
            let width = info.details.iter().map(|(k, _)| k.len()).max().unwrap_or(0) + 1;
            for (key, value) in &info.details {
                println!("  {:<width$} {value}", format!("{key}:"), width = width);
            }
            for w in &info.warnings {
                println!("  warning: {w}");
            }
            for line in &info.evidence {
                verbosity::narrate(verbose, line);
            }
            Ok(())
        }

        Command::Get {
            args,
            device,
            port,
            format,
            tape,
            skip_header,
            eol,
            raw,
            dry_run,
            no_flowcontrol,
            hints,
            verbosity,
        } => {
            reject_convert_only(format)?;
            // Without -d, the first computer of the setting `device` that has a serial port.
            let serial_device = device.unwrap_or_else(|| {
                config
                    .device_order()
                    .iter()
                    .filter_map(|d| DeviceArg::from_scope(d))
                    .find(|d| matches!(Device::from(*d), Device::Pc1500 | Device::Pc1600))
                    .unwrap_or(DeviceArg::Pc1500)
            });
            let s = Settings {
                config: &config,
                scope: Some(serial_device.scope()),
            };
            let verbosity = verbosity.resolve(&config);
            let format = s.format(format);
            let cli_eol = eol;
            let eol = s.eol(eol);
            let dry_run = s.flag(dry_run, "dry-run");
            let tape = tape.for_format(format, &s)?;
            if tape.is_some() && (skip_header || raw) {
                bail!("--skip-header and --raw do not apply with -f wav");
            }
            // The setting only counts where --skip-header would apply.
            let skip_header =
                skip_header || (s.flag(false, "skip-header") && format == Some(FormatArg::Binary));
            if let Some(cmd) = disk_command_for(&args, false) {
                bail!("floppy images and host drives are written with convert: {cmd}");
            }
            if let Some(first) = args.first() {
                // A cassette WAV is converted, not got. With -f wav the
                // first argument is the output file, never a source.
                if wav_cmd::tape_source(first).is_some() && tape.is_none() {
                    let out = args.get(1).map(|o| format!(" {o}")).unwrap_or_default();
                    bail!("{first} is a tape recording: `get` moves files from the pocket computer. To take the files off the tape: sde convert {first}{out}");
                }
            }
            if args.len() > 1 {
                bail!("get takes one file or folder to write to; {} were given", args.len());
            }
            // -d for a computer whose first link is audio (the PC-1403; the PC-1600 with
            // `pc1600.link = audio`): record the tape from the audio input. Never without -d.
            let audio = device
                .filter(|d| !matches!(d, DeviceArg::Pc1600emul | DeviceArg::Pc1500emul))
                .map(Device::from)
                .filter(|d| link::links_for(*d, &config).first() == Some(&Link::Audio));
            if let Some(d) = audio {
                if raw || no_flowcontrol {
                    bail!("--raw and --no-flowcontrol do not apply to the audio input");
                }
                if args.len() > 1 {
                    bail!("get from the audio input takes at most one output file");
                }
                let link::Route::Audio { output, .. } = link::audio_route(
                    d,
                    port.as_deref(),
                    &config,
                    &link::RealProbe::default(),
                    true,
                )?
                else {
                    unreachable!("audio_route returns an audio route")
                };
                let ds = Settings {
                    config: &config,
                    scope: Some(decide::computer_key(d)),
                };
                let o = wav_cmd::AudioGetOptions {
                    hints: if hints.resolve(&ds) {
                        sde::hints::get(d, Link::Audio, false)
                    } else {
                        Vec::new()
                    },
                    device: d,
                    format: sharpdx::wav::TapeFormat::for_device(d),
                    input: output,
                    output: args.into_iter().next(),
                    get: WavGetOptions {
                        machine_as_ce140f: false,
                        device: Some(d),
                        format: host_format(format),
                        skip_header,
                        eol,
                        dry_run,
                        verbose: verbosity,
                    },
                    tape,
                };
                println!("{}", wav_cmd::run_get_audio(&o)?);
                return Ok(());
            }
            // Over serial: the port first, then the computer.
            let emul =
                device.filter(|d| matches!(d, DeviceArg::Pc1600emul | DeviceArg::Pc1500emul));
            let (pocket, port) = if let Some(d) = emul {
                let pocket = PocketDevice::from(d);
                let dev = pocket.to_registry_device();
                let socket = match port {
                    Some(p) => p,
                    None => link::emulator_socket(dev, &config)
                        .expect("PC-1500 and PC-1600 have a socket"),
                };
                eprintln!(
                    "Waiting on {socket} ({} in Calc-U-1600) …",
                    decide::computer_name(dev)
                );
                (pocket, socket)
            } else {
                let typed: Option<Device> = device.map(Into::into);
                let (port, dev, how) =
                    link::get_route(port.as_deref(), typed, &config, &link::RealProbe::default())?;
                let pocket = match dev {
                    Device::Pc1600 => PocketDevice::Pc1600,
                    _ if matches!(device, Some(DeviceArg::Pc1500a)) => PocketDevice::Pc1500a,
                    _ => PocketDevice::Pc1500,
                };
                eprintln!(
                    "Waiting on {} ({} ({how}), {} baud) …",
                    link::port_basename(&port),
                    decide::computer_name(dev),
                    pocket.baud_rate()
                );
                (pocket, port)
            };
            let s = Settings {
                config: &config,
                scope: Some(decide::computer_key(pocket.to_registry_device())),
            };
            let no_flow_control = no_flowcontrol
                || (pocket == PocketDevice::Pc1600 && s.flag(false, "no-flowcontrol"));
            if hints.resolve(&s) {
                let (via, flow) = serial_link(pocket, no_flow_control);
                sde::hints::show(&sde::hints::get(pocket.to_registry_device(), via, flow));
            }
            let opts = GetOptions {
                device: pocket,
                port,
                format: host_format(format),
                tape,
                skip_header,
                eol: s.eol(cli_eol),
                raw,
                dry_run,
                verbose: verbosity,
                no_flow_control,
                output_file: args.into_iter().next(),
            };
            let msg = get_cmd::run_get(&opts)?;
            println!("{msg}");
            Ok(())
        }

        Command::Put {
            inputs,
            device,
            port,
            format,
            mut tape,
            yes,
            start_address,
            run_address,
            include,
            raw,
            dry_run,
            no_flowcontrol,
            hints,
            verbosity,
        } => {
            reject_convert_only(format)?;
            if yes {
                bail!("-y/--yes is gone: --no-hints sends at once, without hints or waiting for Enter (for good: sde config set hints false)");
            }
            let s = Settings {
                config: &config,
                scope: device.map(DeviceArg::scope),
            };
            let verbosity = verbosity.resolve(&config);
            let format = s.format(format);
            let dry_run = s.flag(dry_run, "dry-run");
            if let Some(cmd) = disk_command_for(&inputs, true) {
                bail!("floppy images and host drives are written with convert: {cmd}");
            }
            if inputs.len() > 1 {
                bail!("put takes one file; {} were given", inputs.len());
            }
            if !include.is_empty() && !(sde::asm::is_source(&inputs[0]) && !raw) {
                bail!("-I only applies to sending one assembly source (.asm)");
            }
            let wav_format = format == Some(FormatArg::Wav);
            let mut input = inputs.into_iter().next().expect("one input");
            let mut start = sde::asm::StartInfo::default();
            // An assembly source is sent as its loadable file, assembled in memory (on an
            // error nothing is sent); `--raw` sends the text. On a disk it stays a text file.
            if sde::asm::is_source(&input) && std::path::Path::new(&input).is_file() && !raw {
                if start_address.is_some() {
                    bail!("--start-address does not apply to an assembly source (its .org and .entry decide)");
                }
                let o = sde::asm::AsmOptions {
                    include_dirs: include,
                    name: tape.name.take(),
                };
                (input, start) = sde::asm::stand_in(&input, &o)?;
            }

            // ① and ②: the file, and its computer.
            let (kind, data, certain) = put_input(&input, &config)?;
            let recording = kind.recording;
            let typed: Option<Device> = device.map(Into::into);
            let forced = if wav_format {
                Some(Link::Audio)
            } else if matches!(device, Some(DeviceArg::Pc1600emul | DeviceArg::Pc1500emul)) {
                Some(Link::Emulator)
            } else {
                None
            };
            let probe = link::RealProbe::default();
            let clues: Vec<decide::Clue> = match (forced, typed, certain.is_empty()) {
                (None, None, true) => link::ports_clue(port.as_deref(), &config, &probe)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            };
            let d = decide::decide_device(
                &kind,
                &data,
                typed,
                &certain,
                &decide::COMPUTERS,
                &clues,
                &config,
            )?;
            // ③ and ④: the link, and its port or output.
            // A dry run still answers "what would you do?" when the computer can't be
            // reached now: it says what is missing.
            let (route, unreachable) =
                match link::route(d.device, forced, port.as_deref(), &config, &probe) {
                    Ok(r) => (r, None),
                    Err(e) if dry_run => {
                        let first =
                            forced.or_else(|| link::links_for(d.device, &config).first().copied());
                        let r = match first {
                            Some(Link::Audio) => link::Route::Audio {
                                output: None,
                                name: "(not connected)".into(),
                            },
                            Some(Link::Emulator) => link::Route::Emulator {
                                socket: link::emulator_socket(d.device, &config)
                                    .unwrap_or_else(|| "(no socket)".into()),
                            },
                            _ => link::Route::Serial {
                                port: "(no port)".into(),
                                how: String::new(),
                            },
                        };
                        (r, Some(e))
                    }
                    Err(e) => return Err(e),
                };
            let s = Settings {
                config: &config,
                scope: Some(decide::computer_key(d.device)),
            };
            let pocket = match (d.device, &route) {
                (Device::Pc1600, link::Route::Emulator { .. }) => PocketDevice::Pc1600Emul,
                (_, link::Route::Emulator { .. }) => PocketDevice::Pc1500Emul,
                (Device::Pc1600, _) => PocketDevice::Pc1600,
                (_, _) if matches!(device, Some(DeviceArg::Pc1500a)) => PocketDevice::Pc1500a,
                _ => PocketDevice::Pc1500,
            };
            // A setting applies where the option would; typed, it must fit.
            let no_flow_control = no_flowcontrol
                || (pocket == PocketDevice::Pc1600 && s.flag(false, "no-flowcontrol"));
            let audio = route.link() == Link::Audio;
            let mut line = format!("{input}: {}", describe_kind(&kind, &data));
            if let Some((ext, _)) = &kind.ext_ignored {
                line.push_str(&format!(" (extension .{ext} ignored)"));
            }
            line.push_str(&format!(" → {} → {}", d.describe(), route.describe()));
            if pocket.uses_hardware_flow_control(no_flow_control) && route.link() == Link::Serial {
                line.push_str(" (RTS/CTS)");
            }
            eprintln!("{line}");
            if let Some(e) = &unreachable {
                eprintln!("WARNING: {e:#}");
            }
            for l in &d.detail {
                verbosity::narrate(verbosity, format!("  {l}"));
            }

            if audio {
                if no_flowcontrol || raw {
                    bail!("--no-flowcontrol and --raw do not apply to a tape");
                }
                wav_cmd::check_run_address_fits(d.device, run_address)?;
                // A PC-1403 or PC-1360 tape can't start its program: the hint names the
                // start, from a `.ce140f.bin` header or the source's `.entry`.
                let entry = d
                    .device
                    .is_sc61860()
                    .then(|| match sharpdx::pc1403::disk::parse(&data) {
                        Ok(sharpdx::pc1403::disk::DiskFile::Machine { entry, .. }) => {
                            entry.map(u32::from)
                        }
                        _ => None,
                    })
                    .flatten()
                    .or(start.entry.filter(|_| d.device.is_sc61860()));
                let o = wav_cmd::PlayOptions {
                    device: Some(d.device),
                    output: match &route {
                        link::Route::Audio { output, .. } => output.clone(),
                        _ => None,
                    },
                    start_address,
                    run_address,
                    tape: tape.options(&s),
                    hints: hints.resolve(&s),
                    entry,
                    usage: start.usage,
                    dry_run,
                    verbose: verbosity,
                };
                println!("{}", wav_cmd::run_play(&input, &o)?);
                return Ok(());
            }
            tape.for_format(None, &s)?;
            let port = match route {
                link::Route::Serial { port, .. } => port,
                link::Route::Emulator { socket } => socket,
                link::Route::Audio { .. } => unreachable!("handled above"),
            };
            let what = put_what(&kind, recording, format, raw, start_address);
            let show_hints = hints.resolve(&s);
            if show_hints {
                let (via, flow) = serial_link(pocket, no_flow_control);
                sde::hints::show(&sde::hints::put(d.device, via, what, flow));
                if !dry_run {
                    sde::hints::wait_for_enter();
                }
            }
            let opts = PutOptions {
                device: Some(pocket),
                port,
                format: host_format(format),
                start_address,
                run_address,
                raw,
                dry_run,
                verbose: verbosity,
                no_flow_control,
                input_file: input,
                content: (!recording).then_some(kind.content),
            };
            let msg = put_cmd::run_put(&opts)?;
            println!("{msg}");
            if show_hints {
                sde::hints::show(&sde::hints::after_put(
                    d.device,
                    what,
                    start.entry,
                    &start.usage,
                ));
            }
            Ok(())
        }

        Command::Dir { target, device } => {
            println!(
                "{}",
                disk_cmd::run_dir(&target, device.map(Device::from), &config)?
            );
            Ok(())
        }

        Command::Del {
            targets,
            device,
            force,
            dry_run,
            verbosity,
        } => {
            let verbosity = verbosity.resolve(&config);
            println!(
                "{}",
                disk_cmd::run_del(
                    &targets,
                    force,
                    dry_run,
                    verbosity,
                    device.map(Device::from),
                    &config
                )?
            );
            Ok(())
        }

        Command::Config {
            action: Some(action),
        } => run_config(action, config),
        Command::Config { action: None } => run_setup(config),
    }
}

/// The options of `sde convert`, as typed.
struct ConvertArgs {
    verbose: bool,
    typed: Option<Device>,
    eol: Option<EolArg>,
    format: Option<FormatArg>,
    tape: TapeArgs,
    start_address: Option<u32>,
    run_address: Option<u32>,
    include: Vec<String>,
    force: bool,
    raw: bool,
}

/// An input of `convert`, once its patterns are expanded.
enum ConvertInput {
    /// A file of your computer, or `tape.wav[:NAME]`.
    Host(String),
    /// A file off a floppy side or a host drive.
    Disk(disk_cmd::DiskFile),
}

/// `sde convert <input>... [<file or location>]`: every input to the location.
fn run_convert_command(args: Vec<String>, c: ConvertArgs, config: &Config) -> Result<()> {
    if args.is_empty() {
        if c.start_address.is_some() {
            bail!("--start-address needs an input file (stdin mode only tokenizes BASIC)");
        }
        if c.format.is_some() {
            bail!("-f needs an input file");
        }
        let scope = c.typed.unwrap_or_else(|| first_computer(config));
        let s = Settings {
            config,
            scope: Some(decide::computer_key(scope)),
        };
        return run_stdio(c.typed, s.eol(c.eol), config);
    }
    let (input_args, last) = match args.split_last() {
        Some((last, rest)) if !rest.is_empty() => (rest, Some(last.as_str())),
        _ => (&args[..], None),
    };
    let mut inputs = Vec::new();
    for a in input_args {
        match sde::location::parse(a)? {
            Some(addr) => {
                for f in disk_cmd::read_files(a, &addr, c.typed, config, c.verbose)? {
                    inputs.push(ConvertInput::Disk(f));
                }
            }
            None => {
                for p in sde::location::expand_pattern(a)? {
                    inputs.push(ConvertInput::Host(p));
                }
            }
        }
    }
    let several = inputs.len() > 1;
    if let Some(arg) = last {
        if let Some(addr) = sde::location::parse(arg)? {
            return convert_onto_drive(inputs, arg, &addr, &c, config);
        }
    }
    let dest = sde::paths::Dest::of(last)?;
    if let (true, sde::paths::Dest::File(f)) = (several, &dest) {
        bail!(
            "{}: not a folder; with several inputs the last argument must be a folder (an existing one, or a name ending in /), a floppy side or a host drive",
            f.display()
        );
    }
    if c.force {
        bail!("--force only applies onto a floppy side or a host drive");
    }
    for input in &inputs {
        let msg = match input {
            ConvertInput::Disk(f) => {
                if matches!(c.format, Some(FormatArg::Img | FormatArg::Tap)) {
                    bail!("-f img and -f tap don't apply to a file off a floppy side or a host drive");
                }
                let s = Settings {
                    config,
                    scope: c.typed.map(decide::computer_key),
                };
                let tape = c.tape.for_format(c.format, &s)?;
                let o = disk_cmd::DiskGetOptions {
                    device: c.typed,
                    format: host_format(c.format),
                    tape,
                    raw: c.raw,
                    eol: s.eol(c.eol),
                    verbose: c.verbose,
                };
                disk_cmd::write_off(f, &dest, &o)?
            }
            ConvertInput::Host(path) => convert_file(path, &dest, &c, config)?,
        };
        println!("{msg}");
    }
    Ok(())
}

/// `convert` onto a floppy side or a host drive: every input stored as its machine saves it.
fn convert_onto_drive(
    inputs: Vec<ConvertInput>,
    arg: &str,
    addr: &sde::location::DiskAddr,
    c: &ConvertArgs,
    config: &Config,
) -> Result<()> {
    if matches!(c.format, Some(FormatArg::Wav | FormatArg::Img | FormatArg::Tap)) {
        bail!("-f wav, -f img and -f tap write files of your computer, not a floppy side or a host drive");
    }
    if !c.include.is_empty() {
        bail!("-I only applies to assembling a source to a file of your computer; on a disk an .asm source is text");
    }
    let opts = disk_cmd::DiskPutOptions {
        device: c.typed,
        format: host_format(c.format),
        start_address: c.start_address,
        run_address: c.run_address,
        raw: c.raw,
        force: c.force,
        verbose: c.verbose,
    };
    let inputs = inputs
        .into_iter()
        .map(|i| match i {
            ConvertInput::Host(p) => disk_cmd::StoreInput::Host(p),
            ConvertInput::Disk(f) => disk_cmd::StoreInput::Disk(f),
        })
        .collect();
    println!("{}", disk_cmd::run_store(inputs, arg, addr, &opts, config)?);
    Ok(())
}

/// `convert` of one file of your computer to `dest`.
fn convert_file(
    input: &str,
    dest: &sde::paths::Dest,
    c: &ConvertArgs,
    config: &Config,
) -> Result<String> {
    let (verbose, typed, format, start_address) = (c.verbose, c.typed, c.format, c.start_address);
    if c.raw {
        bail!("--raw only applies onto and off a floppy side or a host drive");
    }
    // An assembly source: cuasm assembles it, sharpdx makes its loadable file.
    if sde::asm::is_source(input) {
        if typed.is_some() || format.is_some() || start_address.is_some() {
            bail!("{input}: -d, -f and --start-address do not apply to an assembly source (its .machine, .org and .entry decide)");
        }
        if c.tape.sample_rate.is_some() || c.tape.leader.is_some() {
            bail!("--sample-rate and --leader only apply with -f wav");
        }
        let o = sde::asm::AsmOptions {
            include_dirs: c.include.clone(),
            name: c.tape.name.clone(),
        };
        return sde::asm::run_convert(input, dest, &o);
    }
    if !c.include.is_empty() {
        bail!("-I only applies to an assembly source (.asm)");
    }
    // Steps ① and ② for an input file (a cassette WAV carries its own computer).
    let mut kind = None;
    let mut decided = None;
    let path = sde::paths::append_bas_if_missing(input);
    // A WAV is not read here: it can be long, and it names its own computer (as does a
    // tape image, once read).
    let data = if wav_cmd::is_wav_file(&path) {
        None
    } else {
        std::fs::read(&path)
            .ok()
            .filter(|d| !sharpdx::wav::is_recording(d))
    };
    if let Some(data) = data {
        if !data.is_empty() {
            let k = decide::kind_of(Some(&path), &data, config);
            let d = decide::decide_device(&k, &data, typed, &[], &decide::COMPUTERS, &[], config)?;
            verbosity::narrate(
                verbose,
                format!("{}: {} → {}", path.display(), k.describe(), d.describe()),
            );
            for line in &d.detail {
                verbosity::narrate(verbose, format!("  {line}"));
            }
            kind = Some(k);
            decided = Some(d.device);
        }
    }
    let device: Device = decided.or(typed).unwrap_or_else(|| first_computer(config));
    let s = Settings {
        config,
        scope: Some(decide::computer_key(device)),
    };
    let eol = s.eol(c.eol);
    let bare = format == Some(FormatArg::Img);
    if bare && start_address.is_some() {
        bail!("-f img tokenizes a listing file into bare program lines (no --start-address)");
    }
    let tape = c.tape.for_format(format.filter(|&f| f != FormatArg::Img), &s)?;
    if let Some(t) = tape {
        wav_cmd::check_run_address_fits(device, c.run_address)?;
        let run = if format == Some(FormatArg::Tap) {
            wav_cmd::run_convert_to_tap
        } else {
            wav_cmd::run_convert_to_wav
        };
        return run(input, dest, device, start_address, c.run_address, &t, verbose);
    }
    // A cassette WAV converts to the files on it (`tape.wav:NAME`: that one).
    if let Some(src) = wav_cmd::tape_source(input) {
        if start_address.is_some() {
            bail!("--start-address does not apply to a cassette WAV (its files carry their addresses)");
        }
        let o = WavGetOptions {
            machine_as_ce140f: true,
            device: typed,
            format: None,
            skip_header: false,
            eol,
            dry_run: false,
            verbose,
        };
        return wav_cmd::run_get_wav(&src, dest, &o);
    }
    let opts = sde::paths::ConvertOptions {
        device,
        eol,
        start_address,
        run_address: c.run_address,
        bare,
        text_or_bytes: host_format(format),
        verbose,
        kind,
    };
    sde::paths::run_convert(input, dest, &opts)
}

/// `sde config …`.
fn run_config(action: ConfigAction, mut config: Config) -> Result<()> {
    use sharpdx::config::{known_spec, ValueType};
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
                // One entry for the PC-1500 and PC-1500A, which are never told apart.
                (ValueType::List { of, .. }, "device") => (
                    of.iter()
                        .filter(|w| **w != "pc1500a")
                        .map(|w| {
                            (
                                w.to_string(),
                                if *w == "pc1500" {
                                    "PC-1500 / PC-1500A".into()
                                } else {
                                    String::new()
                                },
                            )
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
                    let ports = sde::serial::usb_serial_ports()?;
                    (
                        ports.into_iter().map(|p| (p, String::new())).collect(),
                        false,
                    )
                }
                (ValueType::Name, k) => {
                    let names = sde::audio_out::device_names(k == "audio.input")?;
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
    if !args.iter().any(|a| sde::location::is_disk_addr(a)) && !last_is_folder {
        return None;
    }
    let quoted: Vec<String> = args
        .iter()
        .map(|a| {
            if a.contains(['*', '?', ' ']) {
                format!("'{a}'")
            } else if last_is_folder && std::ptr::eq(a, &args[args.len() - 1]) {
                format!("host:{}:", a.trim_end_matches(['/', '\\']))
            } else {
                a.clone()
            }
        })
        .collect();
    Some(format!("sde convert {}", quoted.join(" ")))
}

/// Read a `put` input for steps ① and ②: the file, what it is, and the computer a
/// recording is for (`tape.wav[:NAME]`, a tape image).
fn put_input(arg: &str, config: &Config) -> Result<(decide::Kind, Vec<u8>, Vec<Device>)> {
    let src = wav_cmd::tape_source(arg);
    let path = src
        .as_ref()
        .map_or_else(|| std::path::PathBuf::from(arg), |s| s.path.clone());
    let data = sde::asm::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
    if data.is_empty() {
        bail!("{} is empty", path.display());
    }
    let kind = decide::kind_of(Some(&path), &data, config);
    let certain = if kind.recording {
        let want = src.and_then(|s| s.name);
        sharpdx::wav::recorded_files(&data)
            .ok()
            .and_then(|files| {
                files
                    .iter()
                    .find(|f| want.as_ref().is_none_or(|n| f.name.eq_ignore_ascii_case(n)))
                    .map(|f| f.devices().to_vec())
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok((kind, data, certain))
}

/// The link of a serial `get` or `put` for its hints, and whether it uses RTS/CTS.
fn serial_link(pocket: PocketDevice, no_flow_control: bool) -> (Link, bool) {
    let via = if pocket.is_emulator() {
        Link::Emulator
    } else {
        Link::Serial
    };
    (via, pocket.uses_hardware_flow_control(no_flow_control))
}

/// What a serial `put` sends, for the command that loads it.
fn put_what(
    kind: &decide::Kind,
    recording: bool,
    format: Option<FormatArg>,
    raw: bool,
    start_address: Option<u32>,
) -> sde::hints::What {
    use sde::hints::What;
    use sharpdx::detect::Content;
    if raw || recording {
        return What::Other;
    }
    if start_address.is_some() {
        return What::Machine;
    }
    if kind.bare_basic {
        return What::Basic;
    }
    match kind.content {
        Content::AsciiBasic if format == Some(FormatArg::Ascii) => What::AsciiListing,
        Content::AsciiBasic
        | Content::Ce158Basic
        | Content::Pc1600Basic
        | Content::Pc1403Basic
        | Content::Pc1360Basic => What::Basic,
        Content::Ce158Machine
        | Content::Pc1600Machine
        | Content::Pc1403Machine
        | Content::Pc1360Machine => What::Machine,
        Content::Ce158Reserve => What::Reserve,
        Content::Ce158Variables | Content::Pc1403Data => What::Data,
        _ => What::Other,
    }
}

/// For the decision line: what step ① found, a tape image named as one.
fn describe_kind(kind: &decide::Kind, data: &[u8]) -> String {
    match sharpdx::wav::tap_format(data) {
        Some(f) if kind.recording && !kind.wav => {
            format!("{} tape image", f.describe())
        }
        _ => kind.describe(),
    }
}

/// The first computer of the setting `device`.
fn first_computer(config: &Config) -> Device {
    config
        .device_order()
        .first()
        .and_then(|k| decide::computer_from_key(k))
        .unwrap_or(Device::Pc1500)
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
            if !matches!(d, DeviceArg::Pc1600emul | DeviceArg::Pc1500emul) {
                assert!(DeviceArg::from_scope(d.scope()).is_some());
            }
        }
    }
}
