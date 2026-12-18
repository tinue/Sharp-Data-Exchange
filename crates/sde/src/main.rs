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
//! over serial, the emulator's socket or the sound of a tape; `sde convert` also moves files
//! onto and off a floppy image or a host drive, where `sde dir`/`sde del` list and delete them.
//!
//! Cassette WAV files (PC-1500 + CE-150, PC-1600 + CE-1600P, PC-1403 / PC-1360 + CE-126P) are read wherever a file is
//! (recognized by content), and written only with `-f wav`: `get -f wav` / `convert -f
//! wav` write a WAV file, `put -f wav` plays the tape through the audio output.

use std::io::{Read, Write};

use anyhow::{bail, Result};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

use sde::disk_cmd::{self, StoreInput};
use sde::get_cmd::{self, GetOptions};
use sde::link::{self, Link};
use sde::pocket_device::PocketDevice;
use sde::put_cmd::{self, PutOptions};
use sde::verbosity::{self, VerbosityFlag};
use sde::wav_cmd::{self, Source, TapeOptions, WavGetOptions};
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

    /// Receive one file from the Pocket Computer over serial or, for the PC-1403 and PC-1360
    /// (`-d pc1403`), through the audio input (the tape is decoded while it plays), and
    /// write it. To take files off a floppy image, a host drive or a cassette WAV, use
    /// `convert`.
    Get(GetArgs),

    /// Send one file to the Pocket Computer (over serial, to the emulator, or as a tape
    /// through the audio output: whichever link the computer has). sde decides the computer
    /// from the file and prints its decision. A cassette WAV (`<tape.wav>[:NAME]`) or a tape
    /// image is decoded first; an `.asm` source is assembled (cuasm) and its loadable file
    /// sent. To store files on a floppy image or a host drive, use `convert`.
    Put(PutArgs),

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
}

// No doc comment: clap would take it for the help of `get`.
#[derive(Args)]
struct GetArgs {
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

    /// In the emulator: a link, not a computer.
    fn is_emulator(self) -> bool {
        matches!(self, DeviceArg::Pc1600emul | DeviceArg::Pc1500emul)
    }

    /// The computer a settings name stands for.
    fn from_scope(name: &str) -> Option<DeviceArg> {
        DeviceArg::value_variants()
            .iter()
            .copied()
            .find(|d| !d.is_emulator() && d.scope() == name)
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

impl<'a> Settings<'a> {
    /// The settings for `device`.
    fn of(config: &'a Config, device: Device) -> Self {
        Settings {
            config,
            scope: Some(decide::computer_key(device)),
        }
    }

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
        if format == Some(FormatArg::Tap) && (self.sample_rate.is_some() || self.leader.is_some()) {
            bail!("--sample-rate and --leader only apply with -f wav");
        }
        if matches!(format, Some(FormatArg::Wav | FormatArg::Tap)) {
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
        Command::Convert(a) => run_convert_command(a, &config),

        Command::Info { file, verbosity } => {
            let verbose = verbosity.resolve(&config);
            let data = sde::paths::read_input(std::path::Path::new(&file))?;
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

        Command::Get(a) => run_get_command(a, &config),
        Command::Put(a) => run_put_command(a, &config),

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

/// The options of `sde convert`, its computer and verbosity resolved.
struct ConvertOptions {
    args: ConvertArgs,
    typed: Option<Device>,
    verbose: bool,
}

/// The options of `get` whose settings depend on the computer.
struct GetSettings {
    format: Option<FormatArg>,
    eol: LineEnding,
    dry_run: bool,
    skip_header: bool,
    tape: Option<TapeOptions>,
}

impl GetArgs {
    fn settle(&self, s: &Settings) -> Result<GetSettings> {
        let format = s.format(self.format);
        Ok(GetSettings {
            format,
            eol: s.eol(self.eol),
            dry_run: s.flag(self.dry_run, "dry-run"),
            // The setting only counts where --skip-header would apply.
            skip_header: self.skip_header
                || (s.flag(false, "skip-header") && format == Some(FormatArg::Binary)),
            tape: self.tape.for_format(format, s)?,
        })
    }
}

/// `sde get`.
fn run_get_command(a: GetArgs, config: &Config) -> Result<()> {
    reject_convert_only(a.format)?;
    // Without -d, the first computer of the setting `device` that has a serial port.
    let expected = a.device.unwrap_or_else(|| {
        config
            .device_order()
            .iter()
            .filter_map(|d| DeviceArg::from_scope(d))
            .find(|d| !Device::from(*d).is_sc61860())
            .unwrap_or(DeviceArg::Pc1500)
    });
    let g = a.settle(&Settings {
        config,
        scope: Some(expected.scope()),
    })?;
    if g.tape.is_some() && (a.skip_header || a.raw) {
        bail!("--skip-header and --raw do not apply with -f wav");
    }
    if let Some(cmd) = disk_command_for(&a.args, false) {
        bail!("floppy images and host drives are written with convert: {cmd}");
    }
    if let Some(first) = a.args.first() {
        // A cassette WAV is converted, not got. With -f wav the
        // first argument is the output file, never a source.
        if g.tape.is_none() && wav_cmd::tape_source(first).is_some() {
            let out = a.args.get(1).map(|o| format!(" {o}")).unwrap_or_default();
            bail!("{first} is a tape recording: `get` moves files from the pocket computer. To take the files off the tape: sde convert {first}{out}");
        }
    }
    if a.args.len() > 1 {
        bail!("get takes one file or folder to write to; {} were given", a.args.len());
    }
    // -d for a computer whose first link is audio (the PC-1403; the PC-1600 with
    // `pc1600.link = audio`): record the tape from the audio input. Never without -d.
    let typed = a.device.filter(|d| !d.is_emulator()).map(Device::from);
    if let Some(d) = typed {
        link::check_links(d, config)?;
    }
    let audio = typed.filter(|d| link::links_for(*d, config).first() == Some(&Link::Audio));
    match audio {
        Some(d) => get_by_audio(d, a, g, config),
        None => get_by_serial(a, g, config),
    }
}

/// `get` from the audio input.
fn get_by_audio(d: Device, a: GetArgs, g: GetSettings, config: &Config) -> Result<()> {
    if a.raw || a.no_flowcontrol {
        bail!("--raw and --no-flowcontrol do not apply to the audio input");
    }
    let input = link::audio_device(d, a.port.as_deref(), config, &link::RealProbe::default(), true)?;
    let o = wav_cmd::AudioGetOptions {
        hints: if a.hints.resolve(&Settings::of(config, d)) {
            sde::hints::get(d, Link::Audio, false)
        } else {
            Vec::new()
        },
        device: d,
        input: input.id,
        output: a.args.into_iter().next(),
        get: WavGetOptions {
            machine_as_ce140f: false,
            device: Some(d),
            format: host_format(g.format),
            skip_header: g.skip_header,
            eol: g.eol,
            dry_run: g.dry_run,
            verbose: a.verbosity.resolve(config),
        },
        tape: g.tape,
    };
    println!("{}", wav_cmd::run_get_audio(&o)?);
    Ok(())
}

/// `get` over serial or from the emulator: the port first, then the computer.
fn get_by_serial(a: GetArgs, g: GetSettings, config: &Config) -> Result<()> {
    let typed: Option<Device> = a.device.map(Into::into);
    let (pocket, port) = if let Some(dev) = typed.filter(|_| a.device.is_some_and(DeviceArg::is_emulator)) {
        let socket = match a.port.clone() {
            Some(p) => p,
            None => link::emulator_socket(dev, config).expect("PC-1500 and PC-1600 have a socket"),
        };
        eprintln!(
            "Waiting on {socket} ({} in Calc-U-1600) …",
            decide::computer_name(dev)
        );
        (pocket_device(dev, Link::Emulator, a.device), socket)
    } else {
        let (port, dev, how) =
            link::get_route(a.port.as_deref(), typed, config, &link::RealProbe::default())?;
        let pocket = pocket_device(dev, Link::Serial, a.device);
        eprintln!(
            "Waiting on {} ({} ({how}), {} baud) …",
            link::port_basename(&port),
            decide::computer_name(dev),
            pocket.baud_rate()
        );
        (pocket, port)
    };
    let dev = pocket.to_registry_device();
    let s = Settings::of(config, dev);
    // Without -d the port named the computer: its settings count, not the expected one's.
    let g = if a.device.is_none() { a.settle(&s)? } else { g };
    let no_flow_control = no_flow_control(a.no_flowcontrol, pocket, &s);
    if a.hints.resolve(&s) {
        let (via, flow) = serial_link(pocket, no_flow_control);
        sde::hints::show(&sde::hints::get(dev, via, flow));
    }
    let opts = GetOptions {
        device: pocket,
        port,
        format: host_format(g.format),
        tape: g.tape,
        skip_header: g.skip_header,
        eol: s.eol(a.eol),
        raw: a.raw,
        dry_run: g.dry_run,
        verbose: a.verbosity.resolve(config),
        no_flow_control,
        output_file: a.args.into_iter().next(),
    };
    println!("{}", get_cmd::run_get(&opts)?);
    Ok(())
}

/// The transport target of `d` on a serial line or the emulator's socket; `typed` tells a
/// PC-1500A from a PC-1500.
fn pocket_device(d: Device, link: Link, typed: Option<DeviceArg>) -> PocketDevice {
    match (d, link) {
        (Device::Pc1600, Link::Emulator) => PocketDevice::Pc1600Emul,
        (_, Link::Emulator) => PocketDevice::Pc1500Emul,
        (Device::Pc1600, _) => PocketDevice::Pc1600,
        _ if matches!(typed, Some(DeviceArg::Pc1500a)) => PocketDevice::Pc1500a,
        _ => PocketDevice::Pc1500,
    }
}

/// `--no-flowcontrol`. The setting applies where the option would; typed, it must fit.
fn no_flow_control(typed: bool, pocket: PocketDevice, s: &Settings) -> bool {
    typed || (pocket == PocketDevice::Pc1600 && s.flag(false, "no-flowcontrol"))
}

/// `sde put`.
fn run_put_command(mut a: PutArgs, config: &Config) -> Result<()> {
    reject_convert_only(a.format)?;
    if a.yes {
        bail!("-y/--yes is gone: --no-hints sends at once, without hints or waiting for Enter (for good: sde config set hints false)");
    }
    let verbose = a.verbosity.resolve(config);
    if let Some(cmd) = disk_command_for(&a.inputs, true) {
        bail!("floppy images and host drives are written with convert: {cmd}");
    }
    if a.inputs.len() > 1 {
        bail!("put takes one file; {} were given", a.inputs.len());
    }
    let (source, start) = put_source(&mut a, verbose)?;

    // ① and ②: the file, and its computer.
    let kind = decide::kind_of(Some(&source.path), &source.bytes, config);
    // The computers that could have written a recording's file.
    let certain = source.files.as_ref().map(|f| f[0].devices()).unwrap_or_default();
    let typed: Option<Device> = a.device.map(Into::into);
    let forced = if a.format == Some(FormatArg::Wav) {
        Some(Link::Audio)
    } else if a.device.is_some_and(DeviceArg::is_emulator) {
        Some(Link::Emulator)
    } else {
        None
    };
    let probe = link::RealProbe::default();
    let clues: Vec<decide::Clue> = match (forced, typed, certain.is_empty()) {
        (None, None, true) => link::ports_clue(a.port.as_deref(), config, &probe)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    let d = decide::decide_device(
        &kind,
        &source.bytes,
        typed,
        &certain,
        &decide::COMPUTERS,
        &clues,
        config,
    )?;
    let s = Settings {
        config,
        scope: Some(a.device.map_or(decide::computer_key(d.device), DeviceArg::scope)),
    };
    let format = s.format(a.format);
    let dry_run = s.flag(a.dry_run, "dry-run");
    // ③ and ④: the link, and its port or output.
    if forced.is_none() {
        link::check_links(d.device, config)?;
    }
    let (route, unreachable) = match link::route(d.device, forced, a.port.as_deref(), config, &probe) {
        Ok(r) => (r, None),
        Err(e) if dry_run => (unreachable_route(d.device, forced, config), Some(e)),
        Err(e) => return Err(e),
    };
    let s = Settings::of(config, d.device);
    let pocket = pocket_device(d.device, route.link(), a.device);
    let no_flow_control = no_flow_control(a.no_flowcontrol, pocket, &s);
    let mut line = format!("{}: {}", source.name, describe_kind(&kind, &source.bytes));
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
        verbosity::narrate(verbose, format!("  {l}"));
    }

    let port = match route {
        link::Route::Serial { port, .. } => port,
        link::Route::Emulator { socket } => socket,
        link::Route::Audio { output, .. } => {
            if a.no_flowcontrol || a.raw {
                bail!("--no-flowcontrol and --raw do not apply to a tape");
            }
            wav_cmd::check_run_address_fits(d.device, a.run_address)?;
            let o = wav_cmd::PlayOptions {
                device: d.device,
                output,
                start_address: a.start_address,
                run_address: a.run_address,
                tape: a.tape.options(&s),
                hints: a.hints.resolve(&s),
                entry: tape_entry(d.device, &source.bytes, start.entry),
                usage: start.usage,
                dry_run,
                verbose,
            };
            println!("{}", wav_cmd::run_play(source, &o)?);
            return Ok(());
        }
    };
    a.tape.for_format(None, &s)?;
    let what = put_what(&kind, kind.recording, format, a.raw, a.start_address);
    let show_hints = a.hints.resolve(&s);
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
        start_address: a.start_address,
        run_address: a.run_address,
        raw: a.raw,
        dry_run,
        verbose,
        no_flow_control,
        input_file: source.name.clone(),
        content: (!kind.recording).then_some(kind.content),
    };
    println!("{}", put_cmd::run_put(source, &opts)?);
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

/// The input of `put`, read. An assembly source is sent as its loadable file, assembled in
/// memory (on an error nothing is sent); `--raw` sends the text.
fn put_source(a: &mut PutArgs, verbose: bool) -> Result<(Source, sde::asm::StartInfo)> {
    let input = &a.inputs[0];
    let assemble = sde::asm::is_source(input) && !a.raw;
    if !a.include.is_empty() && !assemble {
        bail!("-I only applies to sending one assembly source (.asm)");
    }
    if assemble && std::path::Path::new(input).is_file() {
        if a.start_address.is_some() {
            bail!("--start-address does not apply to an assembly source (its .org and .entry decide)");
        }
        let o = sde::asm::AsmOptions {
            include_dirs: std::mem::take(&mut a.include),
            name: a.tape.name.take(),
        };
        let (file, start) = sde::asm::stand_in(input, &o)?;
        let source = Source {
            path: file.path.clone().into(),
            name: file.path,
            bytes: file.bytes,
            files: None,
        };
        return Ok((source, start));
    }
    let source = Source::read(input, verbose)?;
    if source.bytes.is_empty() {
        bail!("{} is empty", source.path.display());
    }
    Ok((source, sde::asm::StartInfo::default()))
}

/// For a dry run, which still answers "what would you do?" when the computer can't be
/// reached now: the route it would take, saying what is missing.
fn unreachable_route(d: Device, forced: Option<Link>, config: &Config) -> link::Route {
    match forced.or_else(|| link::links_for(d, config).first().copied()) {
        Some(Link::Audio) => link::Route::Audio {
            output: None,
            name: "(not connected)".into(),
        },
        Some(Link::Emulator) => link::Route::Emulator {
            socket: link::emulator_socket(d, config).unwrap_or_else(|| "(no socket)".into()),
        },
        _ => link::Route::Serial {
            port: "(no port)".into(),
            how: String::new(),
        },
    }
}

/// Where the program on a PC-1403 or PC-1360 tape starts, for the hint (the tape can't start
/// it): from a `.ce140f.bin` header, else the source's `.entry`.
fn tape_entry(d: Device, data: &[u8], entry: Option<u32>) -> Option<u32> {
    use sharpdx::pc1403::disk::{parse, DiskFile};
    if !d.is_sc61860() {
        return None;
    }
    match parse(data) {
        Ok(DiskFile::Machine { entry: Some(e), .. }) => Some(e.into()),
        _ => entry,
    }
}

/// `sde convert <input>... [<file or location>]`: every input to the location.
fn run_convert_command(mut c: ConvertArgs, config: &Config) -> Result<()> {
    let args = std::mem::take(&mut c.args);
    let c = ConvertOptions {
        typed: c.device.map(Into::into),
        verbose: c.verbosity.resolve(config),
        args: c,
    };
    if args.is_empty() {
        if c.args.start_address.is_some() {
            bail!("--start-address needs an input file (stdin mode only tokenizes BASIC)");
        }
        if c.args.format.is_some() {
            bail!("-f needs an input file");
        }
        let scope = c.typed.unwrap_or_else(|| first_computer(config));
        return run_stdio(c.typed, Settings::of(config, scope).eol(c.args.eol), config);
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
                    inputs.push(StoreInput::Disk(f));
                }
            }
            None => {
                for p in sde::location::expand_pattern(a)? {
                    inputs.push(StoreInput::Host(p));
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
    if c.args.force {
        bail!("--force only applies onto a floppy side or a host drive");
    }
    for input in &inputs {
        let msg = match input {
            StoreInput::Disk(f) => {
                if matches!(c.args.format, Some(FormatArg::Img | FormatArg::Tap)) {
                    bail!("-f img and -f tap don't apply to a file off a floppy side or a host drive");
                }
                let s = Settings {
                    config,
                    scope: c.typed.map(decide::computer_key),
                };
                let tape = c.args.tape.for_format(c.args.format, &s)?;
                let o = disk_cmd::DiskGetOptions {
                    device: c.typed,
                    format: host_format(c.args.format),
                    tape,
                    raw: c.args.raw,
                    eol: s.eol(c.args.eol),
                    verbose: c.verbose,
                };
                disk_cmd::write_off(f, &dest, &o)?
            }
            StoreInput::Host(path) => convert_file(path, &dest, &c, config)?,
        };
        println!("{msg}");
    }
    Ok(())
}

/// `convert` onto a floppy side or a host drive: every input stored as its machine saves it.
fn convert_onto_drive(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &sde::location::DiskAddr,
    c: &ConvertOptions,
    config: &Config,
) -> Result<()> {
    if matches!(c.args.format, Some(FormatArg::Wav | FormatArg::Img | FormatArg::Tap)) {
        bail!("-f wav, -f img and -f tap write files of your computer, not a floppy side or a host drive");
    }
    if !c.args.include.is_empty() {
        bail!("-I only applies to assembling a source to a file of your computer; on a disk an .asm source is text");
    }
    let opts = disk_cmd::DiskPutOptions {
        device: c.typed,
        format: host_format(c.args.format),
        start_address: c.args.start_address,
        run_address: c.args.run_address,
        raw: c.args.raw,
        force: c.args.force,
        verbose: c.verbose,
    };
    println!("{}", disk_cmd::run_store(inputs, arg, addr, &opts, config)?);
    Ok(())
}

/// `convert` of one file of your computer to `dest`.
fn convert_file(
    input: &str,
    dest: &sde::paths::Dest,
    c: &ConvertOptions,
    config: &Config,
) -> Result<String> {
    let (verbose, typed, format, start_address) = (c.verbose, c.typed, c.args.format, c.args.start_address);
    if c.args.raw {
        bail!("--raw only applies onto and off a floppy side or a host drive");
    }
    // An assembly source: cuasm assembles it, sharpdx makes its loadable file.
    if sde::asm::is_source(input) {
        if typed.is_some() || format.is_some() || start_address.is_some() {
            bail!("{input}: -d, -f and --start-address do not apply to an assembly source (its .machine, .org and .entry decide)");
        }
        if c.args.tape.sample_rate.is_some() || c.args.tape.leader.is_some() {
            bail!("--sample-rate and --leader only apply with -f wav");
        }
        let o = sde::asm::AsmOptions {
            include_dirs: c.args.include.clone(),
            name: c.args.tape.name.clone(),
        };
        return sde::asm::run_convert(input, dest, &o);
    }
    if !c.args.include.is_empty() {
        bail!("-I only applies to an assembly source (.asm)");
    }
    // Steps ① and ② for an input file (a cassette WAV carries its own computer).
    let mut kind = None;
    let mut decided = None;
    let path = std::path::PathBuf::from(input);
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
    let s = Settings::of(config, device);
    let eol = s.eol(c.args.eol);
    let bare = format == Some(FormatArg::Img);
    if bare && start_address.is_some() {
        bail!("-f img tokenizes a listing file into bare program lines (no --start-address)");
    }
    let tape = c.args.tape.for_format(format, &s)?;
    if let Some(t) = tape {
        wav_cmd::check_run_address_fits(device, c.args.run_address)?;
        let run = if format == Some(FormatArg::Tap) {
            wav_cmd::run_convert_to_tap
        } else {
            wav_cmd::run_convert_to_wav
        };
        return run(&wav_cmd::ToTape {
            infile: input,
            dest,
            device,
            start_address,
            run_address: c.args.run_address,
            tape: &t,
            verbose,
        });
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
        run_address: c.args.run_address,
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
        .enumerate()
        .map(|(i, a)| {
            if a.contains(['*', '?', ' ']) {
                format!("'{a}'")
            } else if last_is_folder && i == args.len() - 1 {
                format!("host:{}:", a.trim_end_matches(['/', '\\']))
            } else {
                a.clone()
            }
        })
        .collect();
    Some(format!("sde convert {}", quoted.join(" ")))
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
        Content::AsciiBasic => What::Basic,
        c if c.is_basic() => What::Basic,
        c if c.is_machine() => What::Machine,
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
            if !d.is_emulator() {
                assert!(DeviceArg::from_scope(d.scope()).is_some());
            }
        }
    }
}
