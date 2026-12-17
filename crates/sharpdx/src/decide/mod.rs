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

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use anyhow::{bail, Result};

use crate::config::Config;
use crate::detect::{self, Content};
use crate::registry::{Device, Registry};

/// Every pocket computer sde tells apart (the PC-1500A is a PC-1500, the PC-1365 a
/// PC-1360, the PC-1402 a PC-1401), in the order the built-in setting `device` lists them.
/// The PC-1360K is a PC-1360 here: only `-d pc1360k` asks for its keywords.
pub const COMPUTERS: [Device; 6] = [
    Device::Pc1500,
    Device::Pc1600,
    Device::Pc1403,
    Device::Pc1360,
    Device::Pc1401,
    Device::Pc1421,
];

/// `PC-1500`, `PC-1600`, `PC-1403`, `PC-1401`, `PC-1360`, `PC-1360K`.
pub fn computer_name(d: Device) -> &'static str {
    match d {
        Device::Pc1500 => "PC-1500",
        Device::Pc1600 => "PC-1600",
        Device::Pc1403 => "PC-1403",
        Device::Pc1401 => "PC-1401",
        Device::Pc1421 => "PC-1421",
        Device::Pc1360 => "PC-1360",
        Device::Pc1360K => "PC-1360K",
    }
}

/// The settings name of a computer (`pc1600`); `pc1500a` is a PC-1500, `pc1365` a
/// PC-1360, `pc1365k` a PC-1360K.
pub fn computer_from_key(key: &str) -> Option<Device> {
    match key {
        "pc1500" | "pc1500a" => Some(Device::Pc1500),
        "pc1600" | "pc1600emul" => Some(Device::Pc1600),
        "pc1403" => Some(Device::Pc1403),
        "pc1401" | "pc1402" => Some(Device::Pc1401),
        "pc1421" => Some(Device::Pc1421),
        "pc1360" | "pc1365" => Some(Device::Pc1360),
        "pc1360k" | "pc1365k" => Some(Device::Pc1360K),
        _ => None,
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
        Device::Pc1360 => "pc1360",
        Device::Pc1360K => "pc1360k",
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
/// (76) and `PRINT#` (74) files of the PC-1403, the PC-1360, the PC-1401 and the PC-1421.
pub const SHARED_TAPE: [Device; 4] = [Device::Pc1403, Device::Pc1360, Device::Pc1401, Device::Pc1421];

/// The computers whose BASIC stores these program lines of a PC-1403-format tape (IDs 70,
/// 71): of the PC-1403, the PC-1401 and the PC-1421, those whose keywords and characters
/// read them and give the same bytes back (lower case outside a string is the PC-1421's
/// `n` or `i`; the PC-1403 would have stored upper case). Failing that, those that read
/// them; failing that, the PC-1403, whose reading then says what is wrong.
pub fn new_series_basic_devices(lines: &[u8]) -> Vec<Device> {
    use crate::pc1403::basic::{detokenize_to_text_as, tokenize_as, Dialect};
    const ALL: [(Device, Dialect); 3] = [
        (Device::Pc1403, Dialect::Pc1403),
        (Device::Pc1401, Dialect::Pc1401),
        (Device::Pc1421, Dialect::Pc1421),
    ];
    let read: Vec<(Device, String)> = ALL
        .iter()
        .filter_map(|&(d, dialect)| {
            detokenize_to_text_as(dialect, lines, crate::LineEnding::Lf)
                .ok()
                .map(|t| (d, t))
        })
        .collect();
    let same: Vec<Device> = read
        .iter()
        .filter(|(d, text)| {
            let dialect = crate::pc1403::basic::Dialect::of(*d).expect("a PC-1403-format computer");
            tokenize_as(dialect, text).is_ok_and(|b| b == lines)
        })
        .map(|(d, _)| *d)
        .collect();
    match (same.is_empty(), read.is_empty()) {
        (false, _) => same,
        (true, false) => read.into_iter().map(|(d, _)| d).collect(),
        (true, true) => vec![Device::Pc1403],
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

    pub fn describe(self) -> &'static str {
        match self {
            ExtKind::Basic => "BASIC",
            ExtKind::BasicTokenized => "tokenized BASIC",
            ExtKind::Machine => "machine code",
            ExtKind::TapeImage => "a PC-1403 tape image",
            ExtKind::BareBasic => "bare BASIC lines",
            ExtKind::Wav => "a cassette recording",
            ExtKind::Reserve => "a Reserve Area",
            ExtKind::Variables => "Variables",
            ExtKind::Text => "text",
        }
    }
}

/// The built-in extension table.
fn builtin_ext(ext: &str) -> Option<ExtKind> {
    Some(match ext {
        "bas" => ExtKind::Basic,
        "bbas" => ExtKind::BasicTokenized,
        "bin" => ExtKind::Machine,
        "tap" => ExtKind::TapeImage,
        "img" => ExtKind::BareBasic,
        "wav" => ExtKind::Wav,
        "sdar" | "bsdar" => ExtKind::Reserve,
        "sdav" | "bsdav" => ExtKind::Variables,
        "txt" => ExtKind::Text,
        _ => return None,
    })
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
    pub fn describe(&self) -> String {
        if self.wav {
            return "cassette WAV".into();
        }
        if self.bare_basic {
            return "BASIC program lines, no header".into();
        }
        match self.content {
            Content::AsciiBasic => "BASIC listing",
            Content::Ce158Basic => "tokenized BASIC, CE-158 header",
            Content::Pc1600Basic => "tokenized BASIC, PC-1600 header",
            Content::Ce158Machine => "machine code, CE-158 header",
            Content::Pc1600Machine => "machine code, PC-1600 header",
            Content::Ce158Reserve => "Reserve Area",
            Content::Ce158Variables => "Variables",
            Content::Pc1403Basic => "PC-1403 BASIC",
            Content::Pc1403Machine => "PC-1403 machine code",
            Content::Pc1403Data => "PC-1403 tape image, PRINT# data",
            Content::Pc1360Basic => "PC-1360 BASIC",
            Content::Pc1360Machine => "PC-1360 machine code",
            Content::Text => "text",
            Content::Unknown => "binary data, no header",
        }
        .into()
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
            _ => None,
        }
    }

    /// The computers a header or tape image of `data` names: one, or for a `CSAVE M` or
    /// `PRINT#` tape image (IDs 76, 74) the four that write the same, for a PC-1403 BASIC
    /// tape image those whose tokens it has ([`new_series_basic_devices`]).
    pub fn certain_devices(&self, data: &[u8]) -> Vec<Device> {
        let tape = || crate::pc1403::tape::looks_like_tape(data);
        match self.content {
            Content::Pc1403Machine | Content::Pc1403Data if tape() => SHARED_TAPE.to_vec(),
            // A `.ce140f.bin` of the PC-1403 plays as the `CSAVE M` tape of the PC-1401 and
            // PC-1421 too.
            Content::Pc1403Machine => vec![Device::Pc1403, Device::Pc1401, Device::Pc1421],
            Content::Pc1403Basic if tape() => match crate::pc1403::tape::read(data) {
                Ok(f) => new_series_basic_devices(&f.payload),
                Err(_) => vec![Device::Pc1403],
            },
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
        && crate::pc1403::basic::is_bare_program(data);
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
    let header_basic = matches!(
        content,
        Content::Ce158Basic | Content::Pc1600Basic | Content::Pc1403Basic | Content::Pc1360Basic
    );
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
                && matches!(
                    content,
                    Content::Ce158Machine
                        | Content::Pc1600Machine
                        | Content::Pc1403Machine
                        | Content::Pc1360Machine
                        | Content::Unknown
                ) =>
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
    if data
        .iter()
        .any(|&b| b < 0x20 && !matches!(b, 0x09 | 0x0A | 0x0D | 0x1A))
    {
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
    pub label: String,
    /// The computers it keeps; the others are ruled out.
    pub keeps: Vec<Device>,
    /// Why, for `-v`.
    pub why: String,
}

/// How the computer was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// `-d`.
    Typed,
    /// A header, tape image or tape signal.
    Certain,
    /// Clues left one computer: their labels (`keywords: PSET`).
    Clues(Vec<String>),
    /// The setting `device` picked among several.
    Setting,
}

/// Step ②.
#[derive(Clone, Debug)]
pub struct DeviceDecision {
    pub device: Device,
    pub how: How,
    /// What each clue ruled out, for `-v`.
    pub detail: Vec<String>,
}

impl DeviceDecision {
    /// `PC-1600 (keywords: PSET)` for the decision line.
    pub fn describe(&self) -> String {
        let name = computer_name(self.device);
        match &self.how {
            How::Typed => format!("{name} (-d)"),
            How::Certain => name.to_string(),
            How::Clues(l) => format!("{name} ({})", l.join("; ")),
            How::Setting => format!("{name} (setting device)"),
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
        let names = || {
            certain
                .iter()
                .map(|d| computer_name(*d))
                .collect::<Vec<_>>()
                .join(" or ")
        };
        if let Some(t) = typed {
            if !certain.contains(&base_computer(t)) {
                bail!(
                    "the file is for the {} ({}), but -d says {}",
                    names(),
                    kind.describe(),
                    computer_name(t)
                );
            }
        }
        let fits: Vec<Device> = certain
            .iter()
            .copied()
            .filter(|d| allowed.contains(d))
            .collect();
        if fits.is_empty() {
            bail!(
                "the file is for the {}, which this target doesn't take",
                names()
            );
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
        return by_setting(fits, Vec::new(), config);
    }
    if let Some(t) = typed {
        if !allowed.contains(&base_computer(t)) {
            bail!(
                "-d {}: this target doesn't take files for the {}",
                computer_key(t),
                computer_name(t)
            );
        }
        return Ok(DeviceDecision {
            device: t,
            how: How::Typed,
            detail: Vec::new(),
        });
    }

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
            detail.push(format!(
                "{} would rule out every computer left ({}); not used",
                clue.label, clue.why
            ));
            continue;
        }
        let names: Vec<&str> = out.iter().map(|d| computer_name(*d)).collect();
        detail.push(format!(
            "{} rules out {} ({})",
            clue.label,
            names.join(", "),
            clue.why
        ));
        let before = left.clone();
        left.retain(|d| clue.keeps.contains(d));
        if left.is_empty() {
            let all: Vec<&str> = before.iter().map(|d| computer_name(*d)).collect();
            bail!(
                "no pocket computer fits: {} left {}, and {} rules them out ({}). -d decides",
                if labels.is_empty() {
                    "the target".to_string()
                } else {
                    labels.join("; ")
                },
                all.join(", "),
                clue.label,
                clue.why
            );
        }
        labels.push(clue.label.clone());
    }
    if let [d] = left[..] {
        return Ok(DeviceDecision {
            device: d,
            how: How::Clues(labels),
            detail,
        });
    }
    by_setting(left, detail, config)
}

/// The first computer of the setting `device` among `left`, or an error naming them.
fn by_setting(
    left: Vec<Device>,
    mut detail: Vec<String>,
    config: &Config,
) -> Result<DeviceDecision> {
    let order = config.device_order();
    if let Some(d) = order
        .iter()
        .filter_map(|k| computer_from_key(k))
        .find(|d| left.contains(d))
    {
        let names: Vec<&str> = left.iter().map(|d| computer_name(*d)).collect();
        detail.push(format!(
            "{} fit; the setting device ({}) picks {}",
            names.join(", "),
            order.join(", "),
            computer_name(d)
        ));
        return Ok(DeviceDecision {
            device: d,
            how: How::Setting,
            detail,
        });
    }
    let names: Vec<&str> = left.iter().map(|d| computer_key(*d)).collect();
    bail!(
        "several pocket computers fit ({}), and the setting device ({}) names none of them. \
         -d decides for this command, `sde config set device …` for good",
        names.join(", "),
        order.join(", ")
    )
}

/// The keyword names each computer knows.
fn keyword_names(d: Device) -> &'static HashSet<&'static str> {
    use std::sync::OnceLock;
    static SETS: OnceLock<[HashSet<&'static str>; 6]> = OnceLock::new();
    let sets = SETS.get_or_init(|| {
        let names = |set: &'static [crate::keywords::Keyword]| set.iter().map(|k| k.name).collect();
        [
            names(crate::keywords::PC1500_SET),
            names(crate::keywords::PC1600_SET),
            names(crate::keywords::PC1403_SET),
            names(crate::keywords::PC1401_SET),
            names(crate::keywords::PC1360_SET),
            names(crate::keywords::PC1421_SET),
        ]
    });
    &sets[match d {
        Device::Pc1500 => 0,
        Device::Pc1600 => 1,
        Device::Pc1403 => 2,
        Device::Pc1401 => 3,
        Device::Pc1360 | Device::Pc1360K => 4,
        Device::Pc1421 => 5,
    }]
}

/// The keywords a listing uses, in the order they first appear: upper-case words outside
/// strings, up to `REM` or `DATA` (whose rest is not code), matched longest first as the
/// ROMs match them.
pub fn listing_keywords(text: &str) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = COMPUTERS
        .iter()
        .flat_map(|d| keyword_names(*d).iter().copied())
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
            .filter(|d| keyword_names(*d).contains(k))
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
    let shown: Vec<&str> = deciding.iter().take(3).copied().collect();
    Some(Clue {
        detector: "keywords",
        label: format!("keywords: {}", shown.join(", ")),
        keeps,
        why: format!("the listing uses {}", deciding.join(", ")),
    })
}

/// The characters only the PC-1403 (its codes F5–FC) and the PC-1360 (π, √) show.
const PC1403_ONLY_CHARS: [char; 8] = ['♠', '♥', '♦', '♣', '■', '□', 'π', '√'];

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
                    !PC1403_ONLY_CHARS.contains(&c) && crate::cp437::to_byte(c).is_some()
                }
                Device::Pc1403 => crate::pc1403::basic::char_to_byte(c).is_some(),
                Device::Pc1401 => crate::pc1403::basic::Dialect::Pc1401
                    .char_to_byte(c)
                    .is_some(),
                Device::Pc1421 => crate::pc1403::basic::Dialect::Pc1421
                    .char_to_byte(c)
                    .is_some(),
                Device::Pc1360 | Device::Pc1360K => crate::pc1360::basic::char_to_byte(c).is_some(),
            })
        })
        .collect();
    let shown: String = odd.iter().take(3).collect();
    Some(Clue {
        detector: "characters",
        label: format!("characters: {shown}"),
        keeps,
        why: format!("the listing uses {}", odd.iter().collect::<String>()),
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
        label: "structure".into(),
        keeps,
        why: "the token format of the program lines".into(),
    })
}

/// Whether bare program lines follow `d`'s token format: one-byte tokens (PC-1403),
/// `FE xx` tokens and compiled line numbers (PC-1360), or two-byte tokens (PC-1500,
/// PC-1600), everything else printable.
pub fn bare_lines_fit(data: &[u8], d: Device) -> bool {
    match d {
        Device::Pc1403 => return crate::pc1403::basic::detokenize(data).is_ok(),
        Device::Pc1360 | Device::Pc1360K => return crate::pc1360::basic::detokenize(data).is_ok(),
        _ => {}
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
        label: format!("cpu: {cpu}"),
        keeps,
        why: format!("the code looks like {cpu} code"),
    })
}

#[cfg(test)]
mod tests;
