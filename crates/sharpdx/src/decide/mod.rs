//! The decision chain, as the manual's "How Sharp-Data-Exchange decides" specifies it:
//! ① what a file is, ② for which pocket computer, and (in `sde`'s `link` module) ③ over
//! which link and ④ to which port or output.
//!
//! Each step starts with every answer and rules answers out with evidence. One left: it
//! is used. Several left: a setting picks one, or sde stops and names the setting that
//! would decide. None left: the evidence contradicts itself, and sde stops.
//!
//! What counts, strongest first: what was typed (`-d`), certain evidence (a header, a
//! tape image, a tape signal), clues (extension, keywords, characters, line structure,
//! connected ports), the settings, the built-in defaults.

use crate::bail;
use crate::message::{Message, msg, Result};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;


use crate::config::Config;
use crate::detect::{self, Content};
use crate::pc1403::tape::Series;
use crate::registry::{Device, Registry};

/// Every pocket computer sde tells apart (the others are [aliases](crate::config::ALIASES)),
/// in the order the built-in setting `device` lists them. The PC-1421 comes last: it reads the
/// PC-1261's `CLS` and the PC-1460's `OPEN$` as words of its own (`BGNON`, `PV`), while its own
/// programs nearly always hold codes that the others lack.
/// The PC-1360K is a PC-1360 here: only `-d pc1360k` asks for its keywords.
pub const COMPUTERS: [Device; 16] = [
    Device::Pc1500,
    Device::Pc1600,
    Device::Pc1403,
    Device::Pc1360,
    Device::Pc1401,
    Device::Pc1460,
    Device::Pc1261,
    Device::Pc1450,
    Device::Pc1425,
    Device::Pc1350,
    Device::Pc2500,
    Device::Pc1475,
    Device::Pc1250,
    Device::Pc1245,
    Device::Pc1253,
    Device::Pc1421,
];

/// The name of a computer in messages: `PC-1500`, `PC-1360K`.
pub fn computer_name(d: Device) -> &'static str {
    match d {
        Device::Pc1500 => "PC-1500",
        Device::Pc1600 => "PC-1600",
        Device::Pc1403 => "PC-1403",
        Device::Pc1401 => "PC-1401",
        Device::Pc1421 => "PC-1421",
        Device::Pc1460 => "PC-1460",
        Device::Pc1261 => "PC-1261",
        Device::Pc1360 => "PC-1360",
        Device::Pc1360K => "PC-1360K",
        Device::Pc1450 => "PC-1450",
        Device::Pc1350 => "PC-1350",
        Device::Pc2500 => "PC-2500",
        Device::Pc1425 => "PC-1425",
        Device::Pc1475 => "PC-1475",
        Device::Pc1250 => "PC-1250",
        Device::Pc1245 => "PC-1245",
        Device::Pc1253 => "PC-1253",
    }
}

/// The computer of a settings name (`pc1600`) or of one of its
/// [aliases](crate::config::ALIASES) (`pc1500a`).
pub fn computer_from_key(key: &str) -> Option<Device> {
    match crate::config::alias_of(key).unwrap_or(key) {
        "pc1600emul" => Some(Device::Pc1600),
        name => COMPUTERS.into_iter().chain([Device::Pc1360K]).find(|d| computer_key(*d) == name),
    }
}

/// The settings name of a computer.
pub fn computer_key(d: Device) -> &'static str {
    match d {
        Device::Pc1500 => "pc1500",
        Device::Pc1600 => "pc1600",
        Device::Pc1403 => "pc1403",
        Device::Pc1401 => "pc1401",
        Device::Pc1421 => "pc1421",
        Device::Pc1460 => "pc1460",
        Device::Pc1261 => "pc1261",
        Device::Pc1360 => "pc1360",
        Device::Pc1360K => "pc1360k",
        Device::Pc1450 => "pc1450",
        Device::Pc1350 => "pc1350",
        Device::Pc2500 => "pc2500",
        Device::Pc1425 => "pc1425",
        Device::Pc1475 => "pc1475",
        Device::Pc1250 => "pc1250",
        Device::Pc1245 => "pc1245",
        Device::Pc1253 => "pc1253",
    }
}

/// The computer a source's `.machine` names ([`crate::loadable`]): the settings names
/// and their aliases, but no emulator.
pub fn computer_of_machine(name: &str) -> Option<Device> {
    match name {
        "pc1600emul" => None,
        _ => computer_from_key(name),
    }
}

/// The computer of [`COMPUTERS`] a device counts as: the PC-1360K is a PC-1360.
pub fn base_computer(d: Device) -> Device {
    match d {
        Device::Pc1360K => Device::Pc1360,
        d => d,
    }
}

/// The computers that read a tape file whose ID is the same on all of them: `CSAVE M`
/// (76) and `PRINT#` (74) files of the PC-1403 family and the PC-1360.
pub fn shared_tape() -> Vec<Device> {
    shared_tape_of(Series::New)
}

/// [`shared_tape`] for a file with an ID of `series`: the old series has its own (26 and 24).
pub fn shared_tape_of(series: Series) -> Vec<Device> {
    let old = series == Series::Old;
    COMPUTERS.into_iter().filter(|d| d.is_sc61860() && d.is_old_series() == old).collect()
}

/// The computers a binary file of a CE-140F drive is for: those with a drive whose header it
/// has, for a BASIC file those of them that have its tokens ([`basic_devices`]). The first is the one to take without another reason; none
/// for any other file.
pub fn ce140f_computers(data: &[u8]) -> Vec<Device> {
    use crate::pc1403::disk::{self, DiskFile};
    let Some(series) = disk::series(data) else {
        return Vec::new();
    };
    let mut fits = match disk::parse(data) {
        Ok(DiskFile::Basic(lines)) => basic_devices(series, &lines),
        _ => COMPUTERS.into_iter().filter(|d| d.tape_series() == Some(series)).collect(),
    };
    fits.retain(|d| d.has_ce140f());
    if fits.is_empty() {
        fits.push(series.device());
    }
    fits
}

/// [`basic_devices`] for a tape of the PC-1403 family (IDs 70, 71).
pub fn new_series_basic_devices(lines: &[u8]) -> Vec<Device> {
    basic_devices(Series::New, lines)
}

/// The computers whose BASIC stores these program lines of a tape or disk file of `series`:
/// those whose keywords and characters read them and give the same bytes back (lower case
/// outside a string is the PC-1421's `n` or `i`; the PC-1403 would have stored upper case).
/// Failing that, those that read them; failing that, the first computer of the series, whose
/// reading then says what is wrong.
pub fn basic_devices(series: Series, lines: &[u8]) -> Vec<Device> {
    use crate::convert::{detokenize_payload, tokenize_lines};
    let lines = lines.strip_prefix(&[0xFF]).unwrap_or(lines);
    let (mut read, mut same) = (Vec::new(), Vec::new());
    for d in COMPUTERS.into_iter().filter(|d| d.tape_series() == Some(series)) {
        let Ok(text) = detokenize_payload(lines, d, crate::LineEnding::Lf) else {
            continue;
        };
        read.push(d);
        if tokenize_lines(d, &text).is_ok_and(|b| b == lines) {
            same.push(d);
        }
    }
    match (same.is_empty(), read.is_empty()) {
        (false, _) => same,
        (true, false) => read,
        (true, true) => vec![series.device()],
    }
}

// ── ① What is the file? ───────────────────────────────────────────────────

/// What an extension says a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtKind {
    Basic,
    BasicTokenized,
    Machine,
    TapeImage,
    BareBasic,
    Wav,
    Reserve,
    Variables,
    Text,
}

impl ExtKind {
    fn from_word(w: &str) -> Option<ExtKind> {
        Some(match w {
            "basic" => ExtKind::Basic,
            "basic-tokenized" => ExtKind::BasicTokenized,
            "machine" => ExtKind::Machine,
            "tape-image" => ExtKind::TapeImage,
            "bare-basic" => ExtKind::BareBasic,
            "wav" => ExtKind::Wav,
            "reserve" => ExtKind::Reserve,
            "variables" => ExtKind::Variables,
            "text" => ExtKind::Text,
            _ => return None,
        })
    }

    /// What it names, as a message.
    pub fn term(self) -> Message {
        match self {
            ExtKind::Basic => msg::extension_basic(),
            ExtKind::BasicTokenized => msg::extension_basic_tokenized(),
            ExtKind::Machine => msg::extension_machine(),
            ExtKind::TapeImage => msg::extension_tape_image(),
            ExtKind::BareBasic => msg::extension_bare_basic(),
            ExtKind::Wav => msg::extension_wav(),
            ExtKind::Reserve => msg::extension_reserve(),
            ExtKind::Variables => msg::extension_variables(),
            ExtKind::Text => msg::extension_text(),
        }
    }
}

/// The built-in extension table.
const BUILTIN_EXT: [(&str, ExtKind); 11] = [
    ("bas", ExtKind::Basic),
    ("bbas", ExtKind::BasicTokenized),
    ("bin", ExtKind::Machine),
    ("tap", ExtKind::TapeImage),
    ("img", ExtKind::BareBasic),
    ("wav", ExtKind::Wav),
    ("sdar", ExtKind::Reserve),
    ("bsdar", ExtKind::Reserve),
    ("sdav", ExtKind::Variables),
    ("bsdav", ExtKind::Variables),
    ("txt", ExtKind::Text),
];

fn builtin_ext(ext: &str) -> Option<ExtKind> {
    BUILTIN_EXT.iter().find(|(e, _)| *e == ext).map(|(_, k)| *k)
}

/// The extensions of files for pocket computers, in lower case without the dot: the built-in
/// table, `asm`, and those of the settings `ext.<extension>`. For a list of files; what a file
/// holds is decided by [`ext_kind`] and its content.
pub fn known_extensions(config: &Config) -> Vec<String> {
    let mut all: Vec<String> = BUILTIN_EXT.iter().map(|(e, _)| e.to_string()).collect();
    all.push("asm".into());
    for (key, _, _) in config.list() {
        if let Some(e) = key.strip_prefix("ext.").map(str::to_ascii_lowercase) {
            if !all.contains(&e) {
                all.push(e);
            }
        }
    }
    all
}

/// The kind the extension of `path` names, after the settings `detect.extension` and
/// `ext.<extension>`; with it, the extension as written.
pub fn ext_kind(path: &Path, config: &Config) -> Option<(ExtKind, String)> {
    if config.get("detect.extension") == Some("off") {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match config.get(&format!("ext.{ext}")) {
        Some(w) => ExtKind::from_word(w)?, // `none`: no assumption
        None => builtin_ext(&ext)?,
    };
    Some((kind, ext))
}

/// Step ①: what a file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The content as the rest of sde handles it.
    pub content: Content,
    /// Tokenized program lines without a header (`.img`).
    pub bare_basic: bool,
    /// A RIFF/WAVE file (a cassette recording).
    pub wav: bool,
    /// A recording: a WAV, or a PC-1500 or PC-1600 tape image ([`crate::wav::is_recording`]).
    pub recording: bool,
    /// The extension, when the content didn't fit the kind it names.
    pub ext_ignored: Option<(String, ExtKind)>,
    /// The extension, when it fit (for `info`).
    pub ext_used: Option<(String, ExtKind)>,
}

impl Kind {
    /// For the decision line: `BASIC listing`, `machine code, CE-158 header`, …
    pub fn term(&self) -> Message {
        if self.wav {
            return msg::kind_wav();
        }
        if self.bare_basic {
            return msg::kind_bare_basic();
        }
        match self.content {
            Content::AsciiBasic => msg::kind_listing(),
            Content::Ce158Basic => msg::kind_basic_ce158(),
            Content::Pc1600Basic => msg::kind_basic_pc1600(),
            Content::Ce158Machine => msg::kind_machine_ce158(),
            Content::Pc1600Machine => msg::kind_machine_pc1600(),
            Content::Ce158Reserve => msg::kind_reserve(),
            Content::Ce158Variables => msg::kind_variables(),
            Content::Pc1403Basic => msg::kind_basic_pc1403(),
            Content::Pc1403Machine => msg::kind_machine_pc1403(),
            Content::Pc1403Data => msg::kind_data_pc1403(),
            Content::Pc1360Basic => msg::kind_basic_pc1360(),
            Content::Pc1360Machine => msg::kind_machine_pc1360(),
            Content::Pc1250Basic => msg::kind_basic_pc1250(),
            Content::Pc1250Machine => msg::kind_machine_pc1250(),
            Content::Pc1250Data => msg::kind_data_pc1250(),
            Content::Text => msg::kind_text(),
            Content::Unknown => msg::kind_unknown(),
        }
    }

    /// The computer a header, tape image or the text form of a PC-1500 file names, when
    /// it names one alone (see [`Kind::certain_devices`]).
    pub fn certain_device(&self) -> Option<Device> {
        match self.content {
            Content::Ce158Basic
            | Content::Ce158Machine
            | Content::Ce158Reserve
            | Content::Ce158Variables => Some(Device::Pc1500),
            Content::Pc1600Basic | Content::Pc1600Machine => Some(Device::Pc1600),
            Content::Pc1403Basic | Content::Pc1403Machine | Content::Pc1403Data => {
                Some(Device::Pc1403)
            }
            Content::Pc1360Basic | Content::Pc1360Machine => Some(Device::Pc1360),
            Content::Pc1250Basic | Content::Pc1250Machine | Content::Pc1250Data => Some(Device::Pc1250),
            _ => None,
        }
    }

    /// The computers a header or tape image of `data` names: one, or for a `CSAVE M` or
    /// `PRINT#` tape image (IDs 76, 74) [`shared_tape`], for a BASIC tape image those whose
    /// tokens it has ([`basic_devices`]), for a disk file those of them with a drive.
    pub fn certain_devices(&self, data: &[u8]) -> Vec<Device> {
        use crate::pc1403::tape;
        let on_tape = || tape::looks_like_tape(data);
        match self.content {
            Content::Pc1403Machine | Content::Pc1403Data if on_tape() => shared_tape(),
            Content::Pc1250Machine | Content::Pc1250Data => shared_tape_of(Series::Old),
            // A `.ce140f.bin` of the PC-1403 plays as the `CSAVE M` tape of its whole family,
            // and as the old series' own.
            Content::Pc1403Machine => COMPUTERS
                .into_iter()
                .filter(|d| matches!(d.tape_series(), Some(Series::New | Series::Old)))
                .collect(),
            Content::Pc1403Basic | Content::Pc1360Basic | Content::Pc1250Basic if on_tape() => tape::read(data)
                .map(|f| basic_devices(f.series, &f.payload))
                .unwrap_or_else(|_| self.certain_device().into_iter().collect()),
            Content::Pc1403Basic | Content::Pc1360Basic | Content::Pc1360Machine => ce140f_computers(data),
            _ => self.certain_device().into_iter().collect(),
        }
    }
}

/// Step ①: trust the extension of `path` first, check the content, and decide from the
/// content alone if it doesn't fit.
pub fn kind_of(path: Option<&Path>, data: &[u8], config: &Config) -> Kind {
    let content = detect::detect(data);
    let wav = crate::wav::is_wav(data);
    // A WAV or a PC-1500 / PC-1600 tape image: the files on the tape are the input.
    let recording = crate::wav::is_recording(data);
    let bare = !recording
        && matches!(content, Content::Unknown | Content::Text)
        && (crate::pc1403::basic::is_bare_program(data) || crate::pc1250::basic::is_bare_program(data));
    let from_content = |ext_ignored| Kind {
        content,
        bare_basic: bare,
        wav,
        recording,
        ext_ignored,
        ext_used: None,
    };
    let Some((ext_kind, ext)) = path.and_then(|p| ext_kind(p, config)) else {
        return from_content(None);
    };
    let header_basic = content.is_basic();
    let fit = |content: Content, bare_basic: bool| Kind {
        content,
        bare_basic,
        wav,
        recording,
        ext_ignored: None,
        ext_used: Some((ext.clone(), ext_kind)),
    };
    let fitted = match ext_kind {
        ExtKind::Basic if content == Content::AsciiBasic || header_basic => {
            Some(fit(content, false))
        }
        ExtKind::Basic | ExtKind::BasicTokenized if bare => Some(fit(content, true)),
        ExtKind::Basic if matches!(content, Content::Text) && looks_like_listing_relaxed(data) => {
            Some(fit(Content::AsciiBasic, false))
        }
        ExtKind::BasicTokenized if header_basic => Some(fit(content, false)),
        ExtKind::Machine
            if !recording
                && (content.is_machine() || content == Content::Unknown) =>
        {
            Some(fit(content, false))
        }
        ExtKind::TapeImage
            if (recording && !wav)
                || matches!(
                    content,
                    Content::Pc1403Basic
                        | Content::Pc1403Machine
                        | Content::Pc1403Data
                        | Content::Pc1360Basic
                        | Content::Pc1250Basic
                        | Content::Pc1250Machine
                        | Content::Pc1250Data
                ) =>
        {
            Some(fit(content, false))
        }
        ExtKind::BareBasic if bare => Some(fit(content, true)),
        ExtKind::Wav if wav => Some(fit(content, false)),
        ExtKind::Reserve if content == Content::Ce158Reserve => Some(fit(content, false)),
        ExtKind::Variables if content == Content::Ce158Variables => Some(fit(content, false)),
        // A `.txt` file stays text, even when it looks like a listing.
        ExtKind::Text if matches!(content, Content::Text | Content::AsciiBasic) => {
            Some(fit(Content::Text, false))
        }
        _ => None,
    };
    fitted.unwrap_or_else(|| from_content(Some((ext, ext_kind))))
}

/// A listing as `.bas` promises it: the first non-blank lines (up to five, at least
/// three of them or all) start with a line number. Looser than the check without an
/// extension.
pub fn looks_like_listing_relaxed(data: &[u8]) -> bool {
    if detect::has_binary_controls(data) {
        return false;
    }
    let text = crate::text::decode_bas_listing(data);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(5)
        .collect();
    let numbered = lines
        .iter()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
        .count();
    !lines.is_empty() && numbered >= lines.len().min(3)
}

// ── ② For which pocket computer? ──────────────────────────────────────────

/// A clue that rules computers out, found outside the file (the `ports` clue).
#[derive(Clone, Debug)]
pub struct Clue {
    /// The detector's name in `detect.device` (`ports`).
    pub detector: &'static str,
    /// How the decision line names it (`port`).
    pub label: Message,
    /// The computers it keeps; the others are ruled out.
    pub keeps: Vec<Device>,
    /// Why, for `-v`.
    pub why: Message,
}

/// How the computer was found.
#[derive(Clone, Debug, PartialEq)]
pub enum How {
    /// `-d`.
    Typed,
    /// A header, tape image or tape signal.
    Certain,
    /// Clues left one computer: their labels (`keywords: PSET`).
    Clues(Vec<Message>),
    /// The setting `device` picked among several.
    Setting,
}

/// Step ②.
#[derive(Clone, Debug)]
pub struct DeviceDecision {
    pub device: Device,
    pub how: How,
    /// What each clue ruled out, for `-v`.
    pub detail: Vec<Message>,
}

impl DeviceDecision {
    /// `PC-1600 (keywords: PSET)` for the decision line.
    pub fn term(&self) -> Message {
        let name = computer_name(self.device);
        match &self.how {
            How::Typed => msg::device_typed(name),
            How::Certain => msg::device_certain(name),
            How::Clues(l) => msg::device_clues(name, l.clone()),
            How::Setting => msg::device_setting(name),
        }
    }
}

/// Step ②: the computer for a file of `kind`. `typed` is `-d`; `certain` the computers
/// the caller knows the file is for (a tape's format; empty if it knows none); `allowed`
/// the computers the target permits (a floppy image rules out the PC-1500); `clues` the
/// clues found outside the file.
pub fn decide_device(
    kind: &Kind,
    data: &[u8],
    typed: Option<Device>,
    certain: &[Device],
    allowed: &[Device],
    clues: &[Clue],
    config: &Config,
) -> Result<DeviceDecision> {
    let certain = if certain.is_empty() {
        kind.certain_devices(data)
    } else {
        certain.to_vec()
    };
    if !certain.is_empty() {
        let names = || certain.iter().map(|d| computer_name(*d));
        if let Some(t) = typed {
            if !certain.contains(&base_computer(t)) {
                bail!(msg::device_mismatch(names(), kind.term(), computer_name(t)));
            }
        }
        let fits: Vec<Device> = certain
            .iter()
            .copied()
            .filter(|d| allowed.contains(d))
            .collect();
        if fits.is_empty() {
            bail!(msg::device_not_taken(names()));
        }
        if let Some(t) = typed {
            return Ok(DeviceDecision {
                device: t,
                how: How::Typed,
                detail: Vec::new(),
            });
        }
        if let [d] = fits[..] {
            return Ok(DeviceDecision {
                device: d,
                how: How::Certain,
                detail: Vec::new(),
            });
        }
        return by_setting(fits, Vec::new(), config, How::Certain);
    }
    if let Some(t) = typed {
        if !allowed.contains(&base_computer(t)) {
            bail!(msg::device_not_for_target(computer_key(t), computer_name(t)));
        }
        return Ok(DeviceDecision {
            device: t,
            how: How::Typed,
            detail: Vec::new(),
        });
    }

    let Candidates { left, labels, detail } = by_clues(kind, data, allowed, clues, config)?;
    if let [d] = left[..] {
        return Ok(DeviceDecision {
            device: d,
            how: How::Clues(labels),
            detail,
        });
    }
    by_setting(left, detail, config, How::Clues(labels))
}

/// The computers the clues leave, and what they said.
struct Candidates {
    left: Vec<Device>,
    /// The clues that ruled a computer out.
    labels: Vec<Message>,
    detail: Vec<Message>,
}

/// Step ② without `-d`, certain evidence or the settings' order: what the clues leave of
/// `allowed`, at least one computer.
fn by_clues(
    kind: &Kind,
    data: &[u8],
    allowed: &[Device],
    clues: &[Clue],
    config: &Config,
) -> Result<Candidates> {
    let enabled = config
        .get("detect.device")
        .unwrap_or(crate::config::spec_default("detect.device"));
    let enabled: HashSet<&str> = enabled.split(", ").filter(|s| !s.is_empty()).collect();
    let mut left: Vec<Device> = COMPUTERS
        .iter()
        .copied()
        .filter(|d| allowed.contains(d))
        .collect();
    let mut labels = Vec::new();
    let mut detail = Vec::new();
    let mut found: Vec<Clue> = Vec::new();
    if kind.content == Content::AsciiBasic && !kind.bare_basic {
        let text = crate::text::decode_bas_listing(data);
        found.extend(
            enabled
                .contains("keywords")
                .then(|| keyword_clue(&text))
                .flatten(),
        );
        found.extend(
            enabled
                .contains("characters")
                .then(|| character_clue(&text))
                .flatten(),
        );
    }
    if kind.bare_basic && enabled.contains("structure") {
        found.extend(structure_clue(data));
    }
    if kind.content == Content::Unknown
        && !kind.bare_basic
        && !kind.recording
        && enabled.contains("cpu")
    {
        found.extend(cpu_clue(data));
    }
    found.extend(
        clues
            .iter()
            .filter(|c| enabled.contains(c.detector))
            .cloned(),
    );
    for clue in &found {
        let out: Vec<Device> = left
            .iter()
            .copied()
            .filter(|d| !clue.keeps.contains(d))
            .collect();
        if out.is_empty() {
            continue;
        }
        if clue.detector == "ports" && out.len() == left.len() {
            // Nothing that fits can be reached: the link step says what is missing.
            detail.push(msg::decision_not_used(clue.label.clone(), clue.why.clone()));
            continue;
        }
        let names = out.iter().map(|d| computer_name(*d));
        detail.push(msg::decision_ruled_out(clue.label.clone(), names, clue.why.clone()));
        let before = left.clone();
        left.retain(|d| clue.keeps.contains(d));
        if left.is_empty() {
            let all = before.iter().map(|d| computer_name(*d));
            if labels.is_empty() {
                labels.push(msg::device_the_target());
            }
            bail!(msg::device_none_fits(labels, all, clue.label.clone(), clue.why.clone()));
        }
        labels.push(clue.label.clone());
    }
    Ok(Candidates { left, labels, detail })
}

/// Every computer a file of `kind` fits, before the settings pick one: those a header or
/// tape image names, else those the clues in the file leave.
pub fn computers_that_fit(kind: &Kind, data: &[u8], config: &Config) -> Result<Vec<Device>> {
    let certain = kind.certain_devices(data);
    if !certain.is_empty() {
        return Ok(certain);
    }
    Ok(by_clues(kind, data, &COMPUTERS, &[], config)?.left)
}

/// The first computer of the setting `device` among `left`. If it names none of them: the first
/// one, found as `otherwise` says, where they are the few that share the PC-1360's or the
/// PC-1250's formats; else an error naming them.
fn by_setting(
    left: Vec<Device>,
    mut detail: Vec<Message>,
    config: &Config,
    otherwise: How,
) -> Result<DeviceDecision> {
    let order = config.device_order();
    if let Some(d) = order
        .iter()
        .filter_map(|k| computer_from_key(k))
        .find(|d| left.contains(d))
    {
        let names = left.iter().map(|d| computer_name(*d));
        detail.push(msg::decision_setting(names, &order, computer_name(d)));
        return Ok(DeviceDecision {
            device: d,
            how: How::Setting,
            detail,
        });
    }
    let series = left[0].tape_series();
    if matches!(series, Some(Series::Pc1360 | Series::Old)) && left.iter().all(|d| d.tape_series() == series) {
        return Ok(DeviceDecision { device: left[0], how: otherwise, detail });
    }
    let names = left.iter().map(|d| computer_key(*d));
    bail!(msg::device_several(names, &order))
}

/// Whether `d`'s BASIC has the keyword `name`.
fn knows_keyword(d: Device, name: &str) -> bool {
    d.keyword_set().iter().any(|k| k.name == name)
}

/// The keywords a listing uses, in the order they first appear: upper-case words outside
/// strings, up to `REM` or `DATA` (whose rest is not code), matched longest first as the
/// ROMs match them.
pub fn listing_keywords(text: &str) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = COMPUTERS
        .iter()
        .flat_map(|d| d.keyword_set().iter().map(|k| k.name))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    all.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let mut found = Vec::new();
    for line in text.lines() {
        let body = line
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit());
        let chars: Vec<char> = body.chars().collect();
        let mut i = 0;
        let mut in_string = false;
        'line: while i < chars.len() {
            let c = chars[i];
            if c == '"' {
                in_string = !in_string;
                i += 1;
                continue;
            }
            if in_string || !c.is_ascii_uppercase() {
                i += 1;
                continue;
            }
            let rest: String = chars[i..].iter().take(8).collect();
            match all.iter().find(|k| rest.starts_with(**k)) {
                Some(k) => {
                    if !found.contains(k) {
                        found.push(*k);
                    }
                    if *k == "REM" || *k == "DATA" {
                        break 'line;
                    }
                    i += k.chars().count();
                }
                None => i += 1,
            }
        }
    }
    found
}

/// keywords: every computer that doesn't know a keyword the listing uses is ruled out.
fn keyword_clue(text: &str) -> Option<Clue> {
    let used = listing_keywords(text);
    let mut keeps: Vec<Device> = COMPUTERS.to_vec();
    // Every keyword some computer lacks is evidence.
    let mut deciding = Vec::new();
    for k in &used {
        let knows: Vec<Device> = COMPUTERS
            .iter()
            .copied()
            .filter(|d| knows_keyword(*d, k))
            .collect();
        // A word of two letters is also a variable name on the machines that lack it
        // (the PC-1421's PV, FV, MU, NI): no evidence.
        if knows.len() < COMPUTERS.len() && k.len() > 2 {
            deciding.push(*k);
            keeps.retain(|d| knows.contains(d));
        }
    }
    if deciding.is_empty() {
        return None;
    }
        Some(Clue {
        detector: "keywords",
        label: msg::clue_keywords(deciding.iter().take(3)),
        keeps,
        why: msg::clue_uses_keywords(&deciding),
    })
}

/// CP437 characters of the SC61860 computers (F5–FC) that the PC-1600 doesn't show.
const SC61860_ONLY_CHARS: [char; 8] = ['♠', '♥', '♦', '♣', '■', '□', 'π', '√'];

/// characters: a computer that can't show a character of the listing is ruled out.
fn character_clue(text: &str) -> Option<Clue> {
    let odd: BTreeSet<char> = text.chars().filter(|c| !c.is_ascii()).collect();
    if odd.is_empty() {
        return None;
    }
    let keeps: Vec<Device> = COMPUTERS
        .iter()
        .copied()
        .filter(|d| {
            odd.iter().all(|&c| match d {
                Device::Pc1500 => false,
                Device::Pc1600 => {
                    !SC61860_ONLY_CHARS.contains(&c) && crate::cp437::to_byte(c).is_some()
                }
                _ => crate::convert::sc61860_char(*d, c).is_some(),
            })
        })
        .collect();
    let shown: String = odd.iter().take(3).collect();
    Some(Clue {
        detector: "characters",
        label: msg::clue_characters(shown),
        keeps,
        why: msg::clue_uses_characters(odd.iter().collect::<String>()),
    })
}

/// structure: bare program lines keep the dialects whose tokens they follow.
fn structure_clue(data: &[u8]) -> Option<Clue> {
    let keeps: Vec<Device> = COMPUTERS
        .iter()
        .copied()
        .filter(|d| bare_lines_fit(data, *d))
        .collect();
    Some(Clue {
        detector: "structure",
        label: msg::clue_structure(),
        keeps,
        why: msg::clue_token_format(),
    })
}

/// Whether bare program lines follow `d`'s token format: one-byte tokens (PC-1403 family),
/// `FE xx` tokens and compiled line numbers (PC-1360, PC-1475), or two-byte tokens (PC-1500,
/// PC-1600), everything else printable. The PC-1245 and PC-125x have a line format of their own.
pub fn bare_lines_fit(data: &[u8], d: Device) -> bool {
    if d.is_sc61860() {
        return crate::convert::detokenize_payload(data, d, crate::LineEnding::Lf).is_ok();
    }
    let reg = Registry::for_device(d);
    let mut pos = 0;
    while pos + 3 <= data.len() && data[pos] != 0xFF {
        let len = data[pos + 2] as usize;
        let end = pos + 3 + len;
        if len == 0 || end > data.len() || data[end - 1] != 0x0D {
            return false;
        }
        let body = &data[pos + 3..end - 1];
        let mut i = 0;
        while i < body.len() {
            let b = body[i];
            if reg.is_two_byte_token_high_byte(b) {
                let Some(&lo) = body.get(i + 1) else {
                    return false;
                };
                let code = u16::from_be_bytes([b, lo]);
                if reg.lookup_code(code).is_none() {
                    return false;
                }
                if code == crate::registry::REM_CODE {
                    break; // the rest is text as typed
                }
                i += 2;
            } else if (0x20..=0x7E).contains(&b) {
                i += 1;
            } else {
                return false;
            }
        }
        pos = end;
    }
    pos > 0
}

/// cpu: Z80 code rules out the PC-1500 (and the PC-1403); LH5801 code the PC-1403.
fn cpu_clue(data: &[u8]) -> Option<Clue> {
    use crate::cpu_guess::{guess_cpu, Cpu};
    let (keeps, cpu) = match guess_cpu(data).cpu? {
        Cpu::Z80 => (vec![Device::Pc1600], "Z80"),
        Cpu::Lh5801 => (vec![Device::Pc1500, Device::Pc1600], "LH5801"),
    };
    Some(Clue {
        detector: "cpu",
        label: msg::clue_cpu(cpu),
        keeps,
        why: msg::clue_looks_like_cpu(cpu),
    })
}

#[cfg(test)]
mod tests;
