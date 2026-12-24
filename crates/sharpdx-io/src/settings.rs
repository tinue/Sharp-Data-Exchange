//! The options of a command, filled in from the settings of the computer it works for.

use sharpdx::{bail, msg, Result};

use crate::wav_cmd::{self, TapeOptions};
use sharpdx::config::{Config, KEY_MACHINE_FILE};
use sharpdx::decide;
use sharpdx::detokenize::LineEnding;
use sharpdx::registry::Device;
use sharpdx::transfer::Format;
use sharpdx::wav::Leader;

/// `-f`: the form of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// A listing, or text.
    Ascii,
    /// Tokenized, or as stored.
    Binary,
    /// A cassette tape as a WAV file.
    Wav,
    /// Tokenized program lines without a header.
    Img,
    /// A tape image.
    Tap,
}

impl Output {
    pub const ALL: [Output; 5] = [Output::Ascii, Output::Binary, Output::Wav, Output::Img, Output::Tap];

    /// The word for `-f`.
    pub fn key(self) -> &'static str {
        match self {
            Output::Ascii => "ascii",
            Output::Binary => "binary",
            Output::Wav => "wav",
            Output::Img => "img",
            Output::Tap => "tap",
        }
    }

    pub fn from_key(key: &str) -> Option<Output> {
        Output::ALL.into_iter().find(|o| o.key() == key)
    }

    /// The format of a file; `None` for tapes and bare lines, which are made separately.
    pub fn file_format(self) -> Option<Format> {
        match self {
            Output::Ascii => Some(Format::Ascii),
            Output::Binary => Some(Format::Binary),
            Output::Wav | Output::Img | Output::Tap => None,
        }
    }
}

/// The settings as seen by one command for one computer: an option that is given comes
/// first, then `--set`, the computer's key, the key, the built-in default.
pub struct Settings<'a> {
    config: &'a Config,
    scope: Option<&'static str>,
}

impl<'a> Settings<'a> {
    /// The settings for `device`.
    pub fn of(config: &'a Config, device: Device) -> Self {
        Self::for_typed(config, Some(device))
    }

    /// The settings for `device`, or those of no particular computer.
    pub fn for_typed(config: &'a Config, device: Option<Device>) -> Self {
        Settings {
            config,
            scope: device.map(decide::computer_key),
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.config.get_for(key, self.scope)
    }

    /// A true/false option: on if given, else the setting.
    pub fn flag(&self, given: bool, key: &str) -> bool {
        given || self.config.flag(key, self.scope)
    }

    /// Whether to say what to do on the pocket computer.
    pub fn hints(&self, given: Option<bool>) -> bool {
        given.unwrap_or_else(|| self.flag(false, "hints"))
    }

    pub fn eol(&self, given: Option<LineEnding>) -> LineEnding {
        given.unwrap_or(match self.get("eol") {
            Some("lf") => LineEnding::Lf,
            Some("crlf") => LineEnding::CrLf,
            Some("cr") => LineEnding::Cr,
            _ => LineEnding::Platform,
        })
    }

    /// `-f`, else the setting `format` (`ascii` / `binary`).
    pub fn format(&self, given: Option<Output>) -> Option<Output> {
        given.or(match self.get("format") {
            Some("ascii") => Some(Output::Ascii),
            Some("binary") => Some(Output::Binary),
            _ => None,
        })
    }
}

/// Which file `convert` writes for machine code of an SC61860 computer: the `CSAVE M` tape
/// image, all that a computer without a drive loads, or the CE-140F disk file of `SAVE M`,
/// which keeps the run address. `-f binary` asks for the disk file, else the setting
/// `machine-file` decides, else what the computer itself can load. (`-f tap` makes a tape of
/// any input and never asks.)
#[derive(Clone, Copy)]
pub struct MachineFiles<'a> {
    pub config: &'a Config,
    pub format: Option<Output>,
}

impl MachineFiles<'_> {
    /// Whether `device`'s machine code becomes the tape image; false for a computer that is
    /// not an SC61860 one.
    pub fn is_tap(&self, device: Device) -> bool {
        device.is_sc61860()
            && self.format != Some(Output::Binary)
            && match Settings::of(self.config, device).get(KEY_MACHINE_FILE) {
                Some("tap") => true,
                Some("ce140f") => false,
                _ => !device.has_ce140f(),
            }
    }
}

/// `--name`, `--sample-rate`, `--leader`, as far as given: how a tape is written.
#[derive(Clone, Debug, Default)]
pub struct TapeRequest {
    pub name: Option<String>,
    pub sample_rate: Option<u32>,
    pub leader: Option<Leader>,
}

impl TapeRequest {
    /// The options, the settings `sample-rate` and `leader` filling in what isn't given.
    pub fn options(&self, s: &Settings) -> TapeOptions {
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
    pub fn for_format(&self, format: Option<Output>, s: &Settings) -> Result<Option<TapeOptions>> {
        if format == Some(Output::Tap) && (self.sample_rate.is_some() || self.leader.is_some()) {
            bail!(msg::tape_rate_and_leader_only_wav());
        }
        if matches!(format, Some(Output::Wav | Output::Tap)) {
            return Ok(Some(self.options(s)));
        }
        if self.name.is_some() || self.sample_rate.is_some() || self.leader.is_some() {
            bail!(msg::tape_options_only_wav());
        }
        Ok(None)
    }
}

/// The first computer of the setting `device`.
pub fn first_computer(config: &Config) -> Device {
    config
        .device_order()
        .first()
        .and_then(|k| decide::computer_from_key(k))
        .unwrap_or(Device::Pc1500)
}
