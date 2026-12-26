//! What a file is, the computers it fits, and what `convert` can make of it: for a user
//! interface that offers choices. Every conversion offered has been planned on the file, so
//! this module holds no table of what goes: [`crate::anywhere::plan`] decides.

use std::path::{Path, PathBuf};

use sharpdx::{msg, Message, Result};

use crate::anywhere::{self, AnyPlan, Target};
use crate::asm::{self, AsmOptions, StartInfo};
use crate::convert::Request;
use crate::disk_cmd::{self, StoreFile};
use crate::location::{parse_pocket, PocketAddr};
use crate::monitor::{Event, Monitor};
use crate::paths::{self, Dest};
use crate::plan::Write;
use crate::settings::{MachineFiles, Output, TapeRequest};
use crate::wav_cmd;
use sharpdx::config::Config;
use sharpdx::decide::{self, Kind};
use sharpdx::detect::Content;
use sharpdx::registry::Device;
use sharpdx::text::{text_form, TextForm};
use sharpdx::wav::TapeFile;

/// A conversion by what it does; the options it takes are in its [`Offer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    Tokenize,
    List,
    Assemble,
    AddHeader,
    StripHeader,
    /// A `CSAVE M` tape image as the file of a CE-140F drive.
    DriveHeader,
    Decode,
    ReEncode,
    Tape,
    TapeImage,
    BareLines,
    HostText,
    /// Off a drive, the bytes as they are under a name for your computer.
    Keep,
    /// Off a drive of a PC-1600: converted by what it turns out to be, or that without listing
    /// programs.
    Fetch,
    KeepTokenized,
    /// Onto a drive: a listing as `SAVE` and as `SAVE …,A` writes it, bytes as `SAVE M` or
    /// `BSAVE`, text, and any other file in the form the pocket computer loads.
    Save,
    SaveAscii,
    SaveMachine,
    SharpText,
    Store,
    Copy,
}

impl Conversion {
    /// The stable name.
    pub fn key(self) -> &'static str {
        match self {
            Conversion::Tokenize => "tokenize",
            Conversion::List => "list",
            Conversion::Assemble => "assemble",
            Conversion::AddHeader => "add-header",
            Conversion::StripHeader => "strip-header",
            Conversion::DriveHeader => "drive-header",
            Conversion::Decode => "decode",
            Conversion::ReEncode => "re-encode",
            Conversion::Tape => "tape",
            Conversion::TapeImage => "tape-image",
            Conversion::BareLines => "bare-lines",
            Conversion::HostText => "host-text",
            Conversion::Keep => "keep",
            Conversion::Fetch => "fetch",
            Conversion::KeepTokenized => "keep-tokenized",
            Conversion::Save => "save",
            Conversion::SaveAscii => "save-ascii",
            Conversion::SaveMachine => "save-machine",
            Conversion::SharpText => "sharp-text",
            Conversion::Store => "store",
            Conversion::Copy => "copy",
        }
    }

    /// What it is called.
    pub fn term(self) -> Message {
        match self {
            Conversion::Tokenize => msg::conversion_tokenize(),
            Conversion::List => msg::conversion_list(),
            Conversion::Assemble => msg::conversion_assemble(),
            Conversion::AddHeader => msg::conversion_add_header(),
            Conversion::StripHeader => msg::conversion_strip_header(),
            Conversion::DriveHeader => msg::conversion_drive_header(),
            Conversion::Decode => msg::conversion_decode(),
            Conversion::ReEncode => msg::conversion_re_encode(),
            Conversion::Tape => msg::conversion_tape(),
            Conversion::TapeImage => msg::conversion_tape_image(),
            Conversion::BareLines => msg::conversion_bare_lines(),
            Conversion::HostText => msg::conversion_host_text(),
            Conversion::Keep => msg::conversion_keep(),
            Conversion::Fetch => msg::conversion_fetch(),
            Conversion::KeepTokenized => msg::conversion_keep_tokenized(),
            Conversion::Save => msg::conversion_save(),
            Conversion::SaveAscii => msg::conversion_save_ascii(),
            Conversion::SaveMachine => msg::conversion_save_machine(),
            Conversion::SharpText => msg::conversion_sharp_text(),
            Conversion::Store => msg::conversion_store(),
            Conversion::Copy => msg::conversion_copy(),
        }
    }

    /// One line on what comes out.
    pub fn about(self) -> Message {
        match self {
            Conversion::Tokenize => msg::conversion_tokenize_about(),
            Conversion::List => msg::conversion_list_about(),
            Conversion::Assemble => msg::conversion_assemble_about(),
            Conversion::AddHeader => msg::conversion_add_header_about(),
            Conversion::StripHeader => msg::conversion_strip_header_about(),
            Conversion::DriveHeader => msg::conversion_drive_header_about(),
            Conversion::Decode => msg::conversion_decode_about(),
            Conversion::ReEncode => msg::conversion_re_encode_about(),
            Conversion::Tape => msg::conversion_tape_about(),
            Conversion::TapeImage => msg::conversion_tape_image_about(),
            Conversion::BareLines => msg::conversion_bare_lines_about(),
            Conversion::HostText => msg::conversion_host_text_about(),
            Conversion::Keep => msg::conversion_keep_about(),
            Conversion::Fetch => msg::conversion_fetch_about(),
            Conversion::KeepTokenized => msg::conversion_keep_tokenized_about(),
            Conversion::Save => msg::conversion_save_about(),
            Conversion::SaveAscii => msg::conversion_save_ascii_about(),
            Conversion::SaveMachine => msg::conversion_save_machine_about(),
            Conversion::SharpText => msg::conversion_sharp_text_about(),
            Conversion::Store => msg::conversion_store_about(),
            Conversion::Copy => msg::conversion_copy_about(),
        }
    }
}

/// The addresses a conversion takes (`--start-address`, `--run-address`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Addresses {
    /// None: the target holds none, the input already has them, or there are several.
    None,
    /// The load address; the target has no place for a run address.
    Load,
    LoadAndRun,
}

impl Addresses {
    pub fn key(self) -> &'static str {
        match self {
            Addresses::None => "none",
            Addresses::Load => "load",
            Addresses::LoadAndRun => "load-run",
        }
    }
}

/// One conversion that works on the file.
#[derive(Clone, Debug)]
pub struct Offer {
    pub conversion: Conversion,
    /// `-f`; `None` for the default.
    pub format: Option<Output>,
    /// `-d`, where the file does not name its computer to the conversion.
    pub device: Option<Device>,
    pub addresses: Addresses,
    /// Which of the input's own addresses ([`Examined::addresses`], not those of a source)
    /// the target still has.
    pub keeps: Addresses,
    /// The load address has to be given.
    pub needs_load: bool,
    /// The name written is a proposal: the file's own is none for the drive (not 8.3).
    pub proposed: bool,
    /// What it writes, by file name. Nothing for a copy into a folder.
    pub writes: Vec<Write>,
}

/// What a file is and what can be done with it.
#[derive(Debug, Default)]
pub struct Examined {
    /// `kind.listing`, `kind.assembly`, …; `None` if the file was not looked into.
    pub kind: Option<Message>,
    /// Every computer the file fits; one if the file names it.
    pub computers: Vec<Device>,
    /// The computer it is converted for, and how it was found.
    pub device: Option<Device>,
    pub device_why: Option<Message>,
    /// The addresses of an assembly source with one output, of machine code with a header
    /// or of a tape with one file: load, run (`None`: no auto-start, or no place for one).
    pub addresses: Option<(u32, Option<u32>)>,
    /// An assembly source that starts where it loads: a new load address may be meant for both.
    pub run_is_load: bool,
    /// Bytes without a header: they need a load address.
    pub bare_bytes: bool,
    /// What works, the default conversion first, the copy last.
    pub offers: Vec<Offer>,
    /// Why the default conversion doesn't work, or no computer was found.
    pub problem: Option<Message>,
}

/// Passes on the question whether to stop, and nothing else.
struct Quiet<'a>(&'a dyn Monitor);

impl Monitor for Quiet<'_> {
    fn event(&mut self, _: Event) {}

    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }
}

/// Examine `input`, a file of your computer or on a drive, for converting it into a folder,
/// or with `drive` (an address) onto that drive. Of `r` the computer, the include folders and
/// the tape options count. With `brief`, only what it is and its computers, without the offers.
pub fn examine(
    input: &str,
    drive: Option<&str>,
    r: &Request,
    config: &Config,
    brief: bool,
    mon: &mut dyn Monitor,
) -> Result<Examined> {
    mon.check_cancelled()?;
    if let Some(addr) = crate::pocket_plan::file_on_drive(input) {
        return on_pocket(input, &addr, drive, config, mon);
    }
    let path = Path::new(input);
    let to = match drive {
        None => Onto::Folder,
        Some(d) if parse_pocket(d).is_some() => Onto::Pocket,
        Some(_) => Onto::Drive,
    };
    let onto = to != Onto::Folder;
    let disk = anywhere::read_from_drive(input, r, config, mon)?;
    let (mut x, tries) = if let Some(f) = &disk {
        let name = f.name.to_string();
        let (x, _, kind) = file(Path::new(&name), &f.bytes, to, r, config)?;
        let tries = if onto { Vec::new() } else { off_drive(&kind) };
        (x, tries)
    } else if asm::is_source(input) {
        source(input, onto, r, config, mon)?
    } else if is_too_large(path)? {
        (Examined::default(), Vec::new())
    } else {
        let data = paths::read_input(path)?;
        let kind = decide::kind_of(Some(path), &data, config);
        if kind.recording {
            recording(input, &data, &kind, onto, r, mon)?
        } else {
            let (x, tries, _) = file(path, &data, to, r, config)?;
            (x, tries)
        }
    };
    if !brief {
        let to = Places { drive, from_disk: disk.is_some() };
        offers(input, &to, r, config, &mut x, tries, mon)?;
    }
    Ok(x)
}

/// A file on a drive of a PC-1600: what is in it shows only once it has been fetched.
fn on_pocket(input: &str, addr: &PocketAddr, drive: Option<&str>, config: &Config, mon: &mut dyn Monitor) -> Result<Examined> {
    let mut x = Examined {
        kind: Some(msg::kind_on_drive(addr.drive)),
        computers: vec![Device::Pc1600],
        device: Some(Device::Pc1600),
        ..Examined::default()
    };
    let target = match drive {
        Some(d) => Target::Drive(d.into()),
        None => Target::Files(Dest::Dir(PathBuf::new())),
    };
    let tries: &[(Conversion, Option<Output>)] = match drive {
        Some(_) => &[(Conversion::Copy, None)],
        None => &[(Conversion::Fetch, None), (Conversion::KeepTokenized, Some(Output::Binary)), (Conversion::Copy, None)],
    };
    for &(conversion, format) in tries {
        let r = Request { format, ..Request::default() };
        let (writes, proposed) = planned(input, &target, &r, conversion == Conversion::Copy, config, mon)?;
        x.offers.push(Offer {
            conversion,
            format,
            device: None,
            addresses: Addresses::None,
            keeps: Addresses::None,
            needs_load: false,
            proposed,
            writes,
        });
    }
    Ok(x)
}

/// What [`offers`] has to know of source and target.
struct Places<'a> {
    drive: Option<&'a str>,
    from_disk: bool,
}

/// What the target asks of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Onto {
    Folder,
    /// A floppy side or a host drive.
    Drive,
    /// A drive of a PC-1600.
    Pocket,
}

/// A file off a drive into a folder.
fn off_drive(kind: &Kind) -> Vec<Try> {
    let none = Addresses::None;
    let first = match kind.content {
        Content::AsciiBasic | Content::Text => Conversion::HostText,
        c if c.is_basic() => Conversion::List,
        _ => Conversion::Keep,
    };
    let mut tries = vec![(first, None, none)];
    if first == Conversion::List {
        tries.push((Conversion::Keep, Some(Output::Binary), none));
    }
    if kind.content != Content::Text && kind.content != Content::Unknown {
        tries.push((Conversion::Tape, Some(Output::Wav), none));
    }
    tries
}

/// A conversion to try, and the addresses it takes when it works.
type Try = (Conversion, Option<Output>, Addresses);

/// No file of a pocket computer, and not worth reading.
fn is_too_large(path: &Path) -> Result<bool> {
    let size = std::fs::metadata(path).map_err(|e| msg::file_read(path, e))?.len();
    Ok(size > wav_cmd::MAX_IMAGE && !wav_cmd::is_wav_file(path))
}

fn source(input: &str, onto: bool, r: &Request, config: &Config, mon: &mut dyn Monitor) -> Result<(Examined, Vec<Try>)> {
    let mut x = Examined { kind: Some(msg::kind_assembly()), ..Examined::default() };
    let o = AsmOptions { include_dirs: r.include_dirs.clone(), ..AsmOptions::default() };
    let start: StartInfo = match asm::assemble(input, &o, msg::asm_nothing_written(), mon) {
        Ok((_, start)) => start,
        Err(e) => {
            mon.check_cancelled()?;
            x.problem = Some(e.message().clone());
            // On a drive a source is text, whatever is in it.
            let text = (Conversion::SharpText, None, Addresses::None);
            return Ok((x, if onto { vec![text] } else { Vec::new() }));
        }
    };
    x.addresses = start.addresses;
    x.run_is_load = matches!(start.addresses, Some((load, Some(run))) if run == load);
    // The tape is for the first computer, the file may be for another.
    let device = start.file_device();
    if let Some(d) = device {
        x.computers = vec![d];
        x.device = Some(d);
        x.device_why = Some(msg::device_from_source(decide::computer_name(d)));
    }
    let takes = |held| if start.addresses.is_some() { held } else { Addresses::None };
    let files = MachineFiles { config, format: None };
    let file = takes(device.map_or(Addresses::None, |d| held_by_file(d, files)));
    let tape = takes(start.device().map_or(Addresses::None, held_by_tape));
    if onto {
        let tries = vec![
            (Conversion::Assemble, Some(Output::Binary), file),
            (Conversion::SharpText, None, Addresses::None),
        ];
        return Ok((x, tries));
    }
    let mut tries = vec![(Conversion::Assemble, None, file)];
    tries.extend(device.and_then(|d| drive_file(d, files, takes(Addresses::LoadAndRun))));
    tries.push((Conversion::Tape, Some(Output::Wav), tape));
    // Where the tape image is the default, it is not planned (and assembled) again.
    if !device.is_some_and(|d| files.is_tap(d)) {
        tries.push((Conversion::TapeImage, Some(Output::Tap), tape));
    }
    Ok((x, tries))
}

/// The addresses in the file with a header of `d`, which may be the tape image.
fn held_by_file(d: Device, files: MachineFiles) -> Addresses {
    if files.is_tap(d) { Addresses::Load } else { Addresses::LoadAndRun }
}

/// The CE-140F file beside the tape image, where that is the default.
fn drive_file(d: Device, files: MachineFiles, held: Addresses) -> Option<Try> {
    files.is_tap(d).then_some((Conversion::DriveHeader, Some(Output::Binary), held))
}

fn held_by_tape(d: Device) -> Addresses {
    if d.is_sc61860() {
        Addresses::Load
    } else {
        Addresses::LoadAndRun
    }
}

fn file(path: &Path, data: &[u8], onto: Onto, r: &Request, config: &Config) -> Result<(Examined, Vec<Try>, Kind)> {
    let kind = decide::kind_of(Some(path), data, config);
    let mut x = Examined { kind: Some(term(&kind, data)), ..Examined::default() };
    match decide::computers_that_fit(&kind, data, config) {
        Ok(c) => x.computers = c,
        Err(e) => x.problem = Some(e.message().clone()),
    }
    // A drive rules out the computers without one.
    let allowed = match onto {
        Onto::Folder => decide::COMPUTERS.to_vec(),
        Onto::Drive => disk_cmd::disk_computers(),
        Onto::Pocket => vec![Device::Pc1600],
    };
    let onto = onto != Onto::Folder;
    match decide::decide_device(&kind, data, r.device, &[], &allowed, &[], config) {
        Ok(d) => {
            x.device = Some(d.device);
            x.device_why = Some(d.term());
            x.problem = None;
        }
        Err(e) => x.problem = Some(e.message().clone()),
    }
    if kind.content.is_machine() {
        x.addresses = own_addresses(data);
    }
    let mut tries = Vec::new();
    if let Some(d) = x.device {
        x.bare_bytes = kind.content == Content::Unknown && !kind.bare_basic;
        if onto {
            match kind.content {
                _ if x.bare_bytes => tries.push((Conversion::SaveMachine, None, Addresses::LoadAndRun)),
                Content::AsciiBasic => {
                    tries.push((Conversion::Save, None, Addresses::None));
                    tries.push((Conversion::SaveAscii, Some(Output::Ascii), Addresses::None));
                }
                Content::Text => tries.push((Conversion::SharpText, None, Addresses::None)),
                _ => tries.push((Conversion::Store, None, Addresses::None)),
            }
            return Ok((x, tries, kind));
        }
        let files = MachineFiles { config, format: None };
        let (held, tape) = if x.bare_bytes {
            (held_by_file(d, files), held_by_tape(d))
        } else {
            (Addresses::None, Addresses::None)
        };
        // Text that could also be bytes is text here: the bytes have the copy.
        let either = kind.content == Content::Text && text_form(data) == TextForm::Either;
        tries.push((default_conversion(&kind, data), either.then_some(Output::Ascii), held));
        if x.bare_bytes {
            tries.extend(drive_file(d, files, Addresses::LoadAndRun));
        }
        tries.push((Conversion::Tape, Some(Output::Wav), tape));
        if !(x.bare_bytes && files.is_tap(d)) {
            tries.push((Conversion::TapeImage, Some(Output::Tap), tape));
        }
        if kind.content == Content::AsciiBasic {
            tries.push((Conversion::BareLines, Some(Output::Img), Addresses::None));
        }
    }
    Ok((x, tries, kind))
}

/// The load and run address in the header of a machine code file (not a WAV).
pub(crate) fn own_addresses(data: &[u8]) -> Option<(u32, Option<u32>)> {
    use sharpdx::info::FileKind;
    let s = sharpdx::info::classify(data);
    matches!(s.kind, FileKind::MlLh5801 | FileKind::MlZ80 | FileKind::MlSc61860)
        .then(|| (s.load_addr, s.autorun.then_some(s.run_addr)))
}

/// Which of `x`'s own addresses are still in what a conversion writes.
fn kept(x: &Examined, conversion: Conversion, format: Option<Output>, writes: &[Write]) -> Addresses {
    let Some((_, run)) = x.addresses else { return Addresses::None };
    let held = match (conversion, writes) {
        (Conversion::Copy, _) => Addresses::LoadAndRun,
        (Conversion::StripHeader, _) => Addresses::None,
        _ if matches!(format, Some(Output::Wav | Output::Tap)) => x.device.map_or(Addresses::None, held_by_tape),
        (_, [w]) => match own_addresses(&w.bytes) {
            Some((_, Some(_))) => Addresses::LoadAndRun,
            Some(_) => Addresses::Load,
            None => Addresses::None,
        },
        _ => Addresses::None,
    };
    if held == Addresses::LoadAndRun && run.is_none() { Addresses::Load } else { held }
}

/// What the file is, more exactly than the decision line needs it.
fn term(kind: &Kind, data: &[u8]) -> Message {
    if kind.content == Content::Text && !kind.bare_basic && text_form(data) == TextForm::Sharp {
        return msg::kind_sharp_text();
    }
    // A file of the CE-140F, not a tape image of the same program.
    if let Some(series) = sharpdx::pc1403::disk::series(data) {
        let computer = decide::computer_name(series.device());
        if kind.content.is_machine() {
            return msg::kind_machine_ce140f(computer);
        }
        if kind.content.is_basic() {
            return msg::kind_basic_ce140f(computer);
        }
    }
    kind.term()
}

/// What `convert` without `-f` does.
fn default_conversion(kind: &Kind, data: &[u8]) -> Conversion {
    match kind.content {
        _ if kind.bare_basic => Conversion::List,
        Content::AsciiBasic => Conversion::Tokenize,
        c if c.is_basic() => Conversion::List,
        Content::Pc1403Machine if sharpdx::pc1403::tape::looks_like_tape(data) => Conversion::DriveHeader,
        c if c.is_machine() => Conversion::StripHeader,
        Content::Unknown => Conversion::AddHeader,
        _ => Conversion::HostText,
    }
}

fn recording(
    input: &str,
    data: &[u8],
    kind: &Kind,
    onto: bool,
    r: &Request,
    mon: &mut dyn Monitor,
) -> Result<(Examined, Vec<Try>)> {
    let mut x = Examined {
        kind: Some(if kind.wav { kind.term() } else { msg::kind_tape_image() }),
        ..Examined::default()
    };
    let src = wav_cmd::TapeSource { path: input.into(), name: None };
    let files: Vec<TapeFile> = match wav_cmd::decode_files(&src, data, mon) {
        Ok(f) => f,
        Err(e) => {
            mon.check_cancelled()?;
            x.problem = Some(e.message().clone());
            return Ok((x, Vec::new()));
        }
    };
    // One computer for all files, or each file's own.
    let fits: Vec<Vec<Device>> = files.iter().map(TapeFile::devices).collect();
    x.computers = decide::COMPUTERS
        .into_iter()
        .filter(|d| fits.iter().all(|c| c.contains(d)))
        .collect();
    if x.computers.is_empty() {
        for d in fits.iter().map(|c| c[0]) {
            if !x.computers.contains(&d) {
                x.computers.push(d);
            }
        }
    } else {
        let d = files[0].device_for(r.device);
        let name = decide::computer_name(d);
        x.device = Some(d);
        x.device_why = Some(if r.device == Some(d) { msg::device_typed(name) } else { msg::device_tape(name) });
    }
    if let ([f], Some(d)) = (files.as_slice(), x.device) {
        if f.kind == sharpdx::wav::TapeKind::Machine {
            x.addresses = Some((f.load, (f.autorun() && !d.is_sc61860()).then_some(f.entry)));
        }
    }
    if onto {
        return Ok((x, vec![(Conversion::Decode, None, Addresses::None)]));
    }
    let (wav, tap) = if kind.wav {
        (Conversion::ReEncode, Conversion::TapeImage)
    } else {
        (Conversion::Tape, Conversion::ReEncode)
    };
    let tries = vec![
        (Conversion::Decode, None, Addresses::None),
        (wav, Some(Output::Wav), Addresses::None),
        (tap, Some(Output::Tap), Addresses::None),
    ];
    Ok((x, tries))
}

/// Plan each of `tries` and keep what works and gives something new, then the copy.
fn offers(
    input: &str,
    to: &Places,
    r: &Request,
    config: &Config,
    x: &mut Examined,
    tries: Vec<Try>,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let target = match to.drive {
        Some(d) => Target::Drive(d.into()),
        // A folder that can't exist: no file there is in the way.
        None => Target::Files(Dest::Dir(Path::new(input).join("examine"))),
    };
    let is_source = asm::is_source(input) && !to.from_disk;
    // Between two folders a copy is told by its bytes alone, and needs no plan.
    let by_name = to.drive.is_some() || to.from_disk;
    let copy = if by_name {
        let r = Request { include_dirs: Vec::new(), ..Request::default() };
        // A recording has no place on a drive.
        let wav = to.drive.is_some() && !to.from_disk && wav_cmd::is_wav_file(Path::new(input));
        if wav { None } else { planned(input, &target, &r, true, config, mon).ok() }
    } else if tries.is_empty() {
        Some((Vec::new(), false))
    } else {
        let bytes = std::fs::read(input).unwrap_or_default();
        Some((vec![Write::new(PathBuf::new(), bytes, msg::form_unchanged(), None)], false))
    };
    for (i, (conversion, format, addresses)) in tries.into_iter().enumerate() {
        mon.check_cancelled()?;
        // Only a recording has a rate and a leader.
        let tape = if format == Some(Output::Wav) { r.tape.clone() } else { TapeRequest::default() };
        // A source names its computer, but as text on a drive nothing reads it.
        let device = match conversion {
            Conversion::SharpText if is_source => x.device.filter(|d| d.has_disk_drive()),
            _ => r.device.filter(|_| !is_source),
        };
        let r = Request {
            format,
            tape,
            device,
            // Any address will do to see whether it works.
            start_address: x.bare_bytes.then_some(0),
            run_address: None,
            ..r.clone()
        };
        let (writes, proposed) = match planned(input, &target, &r, false, config, mon) {
            Ok(w) => w,
            Err(e) => {
                if i == 0 && x.problem.is_none() {
                    x.problem = Some(e.message().clone());
                }
                continue;
            }
        };
        let same = |w: &[Write], v: &[Write]| {
            w.len() == v.len() && w.iter().zip(v).all(|(a, b)| a.path == b.path && a.bytes == b.bytes)
        };
        let is_copy = match (writes.as_slice(), copy.as_ref().map(|c| c.0.as_slice())) {
            ([w], Some([c])) => w.bytes == c.bytes && (!by_name || w.path == c.path),
            _ => false,
        };
        if is_copy || x.offers.iter().any(|o| same(&o.writes, &writes)) {
            continue;
        }
        let keeps = if is_source { Addresses::None } else { kept(x, conversion, format, &writes) };
        x.offers.push(Offer {
            conversion,
            format,
            device: device.filter(|_| is_source),
            addresses,
            keeps,
            needs_load: x.bare_bytes,
            proposed,
            writes,
        });
    }
    mon.check_cancelled()?;
    let Some((writes, proposed)) = copy else { return Ok(()) };
    let keeps = if is_source { Addresses::None } else { kept(x, Conversion::Copy, None, &[]) };
    x.offers.push(Offer {
        conversion: Conversion::Copy,
        format: None,
        device: None,
        addresses: Addresses::None,
        keeps,
        needs_load: false,
        proposed,
        writes: if by_name { writes } else { Vec::new() },
    });
    Ok(())
}

/// What a conversion writes, under the file names alone, and whether the name is a proposal.
fn planned(
    input: &str,
    target: &Target,
    r: &Request,
    copy: bool,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<(Vec<Write>, bool)> {
    let r = Request { propose_name: true, ..r.clone() };
    let mut plan = anywhere::plan(input, target, &r, copy, config, None, &mut Quiet(mon))?;
    if let AnyPlan::Later(p) = plan {
        plan = *p;
    }
    let stored = |files: Vec<StoreFile>| {
        let proposed = files.iter().any(|f| f.proposed);
        let write = |f: StoreFile| Write::new(f.name.to_string().into(), f.bytes, f.what, f.device);
        (files.into_iter().map(write).collect(), proposed)
    };
    Ok(match plan {
        AnyPlan::Files(p) => {
            let mut writes = p.writes;
            for w in &mut writes {
                w.path = w.path.file_name().map(Into::into).unwrap_or_default();
            }
            (writes, false)
        }
        AnyPlan::Store(p) => stored(p.files),
        AnyPlan::Pocket(p) => stored(p.files),
        AnyPlan::Later(_) => unreachable!("taken apart above"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert;
    use crate::monitor::Silent;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("sde_examine_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }

        fn file(&self, name: &str, data: impl AsRef<[u8]>) -> String {
            let p = self.0.join(name);
            std::fs::write(&p, data).unwrap();
            p.to_string_lossy().into_owned()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn look(input: &str, device: Option<Device>) -> Examined {
        look_to(input, None, device)
    }

    fn look_to(input: &str, drive: Option<&str>, device: Option<Device>) -> Examined {
        let r = Request { device, ..Request::default() };
        examine(input, drive, &r, &Config::from_text(""), false, &mut Silent).unwrap()
    }

    /// The offers: name, addresses and the files written.
    fn offered(x: &Examined) -> Vec<String> {
        x.offers
            .iter()
            .map(|o| {
                let names: Vec<_> = o.writes.iter().map(|w| w.path.to_string_lossy().into_owned()).collect();
                format!("{} {} {}", o.conversion.key(), o.addresses.key(), names.join("+"))
            })
            .collect()
    }

    #[test]
    fn a_listing() {
        let d = Scratch::new("listing");
        let x = look(&d.file("p.bas", "10 PRINT \"HI\"\n"), None);
        assert_eq!(x.kind, Some(msg::kind_listing()));
        assert_eq!(x.computers, decide::COMPUTERS);
        assert_eq!(x.device, Some(Device::Pc1500));
        assert_eq!(
            offered(&x),
            ["tokenize none p.bbas", "tape none p.wav", "tape-image none p.tap", "bare-lines none p.img", "copy none "]
        );
        // The PC-1403's program file is the tape image: it is offered once.
        let x = look(&d.file("p.bas", "10 PRINT \"HI\"\n"), Some(Device::Pc1403));
        assert_eq!(x.computers, decide::COMPUTERS);
        assert_eq!(
            offered(&x),
            ["tokenize none p.tap", "tape none p.wav", "bare-lines none p.img", "copy none "]
        );
        // A keyword not every computer has.
        let x = look(&d.file("q.bas", "10 PSET (1,1)\n"), None);
        assert_eq!(x.computers, [Device::Pc1600, Device::Pc1360, Device::Pc1350, Device::Pc2500]);
    }

    #[test]
    fn bytes_take_the_addresses_their_target_holds() {
        let d = Scratch::new("bytes");
        let f = d.file("m.bin", [0x48, 0x76, 0x4A, 0x00, 0x05, 0xBD, 0xFF, 0x41, 0x9A]);
        let x = look(&f, Some(Device::Pc1500));
        assert!(x.bare_bytes && x.offers[0].needs_load);
        assert_eq!(
            offered(&x),
            ["add-header load-run m.ce158.bin", "tape load-run m.wav", "tape-image load-run m.tap", "copy none "]
        );
        let f = d.file("n.bin", [0x02, 0x01, 0x03, 0x00, 0x37]);
        assert_eq!(
            offered(&look(&f, Some(Device::Pc1403))),
            ["add-header load-run n.ce140f.bin", "tape load n.wav", "tape-image load n.tap", "copy none "]
        );
        assert_eq!(
            offered(&look(&f, Some(Device::Pc1401))),
            ["add-header load n.tap", "drive-header load-run n.ce140f.bin", "tape load n.wav", "copy none "]
        );
    }

    #[test]
    fn a_source_names_computer_and_addresses() {
        let d = Scratch::new("source");
        let f = d.file("a.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\n.entry go\ngo: rtn\n");
        // The computer comes from the source, whatever was chosen for other files.
        let x = look(&f, Some(Device::Pc1500));
        assert_eq!(x.device, Some(Device::Pc1403));
        assert_eq!(x.addresses, Some((0x8030, Some(0x8030))));
        assert_eq!(
            offered(&x),
            ["assemble load-run a.ce140f.bin", "tape load a.wav", "tape-image load a.tap", "copy none "]
        );
        // Without a drive the tape image comes first, and the file with the run address after it.
        let x = look(&d.file("c.asm", ".cpu sc61860\n.machine pc1401\n.org 0x4030\n.entry go\ngo: rtn\n"), None);
        assert_eq!(
            offered(&x),
            ["assemble load c.tap", "drive-header load-run c.ce140f.bin", "tape load c.wav", "copy none "]
        );
        let x = look(&d.file("b.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\nnonsense Y\n"), None);
        assert_eq!(offered(&x), ["copy none "]);
        assert_eq!(x.problem.unwrap().code().name(), "asm.failed");
    }

    #[test]
    fn tapes_and_files_with_headers() {
        let d = Scratch::new("tapes");
        let listing = d.file("p.bas", "10 PRINT \"HI\"\n");
        for (device, format) in [(Device::Pc1500, Output::Wav), (Device::Pc1500, Output::Tap), (Device::Pc1600, Output::Binary)] {
            let r = Request { device: Some(device), format: Some(format), ..Request::default() };
            let dest = Dest::Dir(d.0.clone());
            convert::plan(&listing, &dest, &r, &Config::from_text(""), &mut Silent).unwrap().run(true, &mut Silent).unwrap();
        }
        let path = |n: &str| d.0.join(n).to_string_lossy().into_owned();
        let x = look(&path("p.wav"), None);
        assert_eq!(x.device, Some(Device::Pc1500));
        assert_eq!(x.device_why, Some(msg::device_tape("PC-1500")));
        assert_eq!(offered(&x), ["decode none P.bas", "tape-image none p.tap", "copy none "]);
        // A copy made at another rate is not the same recording.
        let r = Request {
            tape: TapeRequest { sample_rate: Some(44_100), ..Default::default() },
            ..Request::default()
        };
        let x = examine(&path("p.wav"), None, &r, &Config::from_text(""), false, &mut Silent).unwrap();
        assert_eq!(offered(&x)[1], "re-encode none p-clean.wav");
        let x = look(&path("p.tap"), None);
        assert_eq!(x.kind, Some(msg::kind_tape_image()));
        assert_eq!(offered(&x), ["decode none P.bas", "tape none p.wav", "copy none "]);
        let x = look(&path("p.bbas"), None);
        assert_eq!(x.computers, [Device::Pc1600]);
        assert_eq!(offered(&x), ["list none p.bas", "tape none p.wav", "tape-image none p.tap", "copy none "]);
    }

    #[test]
    fn a_floppy_file_names_its_header() {
        use sharpdx::pc1403::{disk, tape::Series};
        let d = Scratch::new("floppy");
        for (series, name) in [(Series::New, "PC-1403"), (Series::Pc1360, "PC-1360")] {
            let code = disk::build_machine_for(series, &[0x02, 0x01, 0x37], 0x8030, Some(0x8030)).unwrap();
            let x = look(&d.file("M.BIN", code), None);
            assert_eq!(x.kind, Some(msg::kind_machine_ce140f(name)));
            assert_eq!(offered(&x)[0], "strip-header none M.pure.bin");
        }
        // PRINT 1, as tokenized by the library; its tape image has no such header.
        let r = Request { device: Some(Device::Pc1403), ..Request::default() };
        let listing = d.file("l.bas", "10 PRINT 1\n");
        let p = convert::plan(&listing, &Dest::Dir(d.0.clone()), &r, &Config::from_text(""), &mut Silent).unwrap();
        let tap = p.writes[0].bytes.clone();
        assert_eq!(look(&d.file("p.tap", &tap), None).kind, Some(msg::kind_basic_pc1403()));
        let saved = disk::from_tap(&tap, Series::New).unwrap();
        assert_eq!(look(&d.file("P.BAS", saved), None).kind, Some(msg::kind_basic_ce140f("PC-1403")));
    }

    #[test]
    fn a_header_s_addresses_and_what_keeps_them() {
        use sharpdx::convert::add_machine_header;
        use sharpdx::pc1403::{disk, tape::Series};
        let d = Scratch::new("own");
        let code = [0x02, 0x01, 0x37];
        let keeps = |x: &Examined| -> Vec<String> {
            x.offers.iter().map(|o| format!("{} {}", o.conversion.key(), o.keeps.key())).collect()
        };
        // SAVE M with and without an entry address: a tape has no place for it.
        let saved = disk::build_machine_for(Series::Pc1360, &code, 0x8030, Some(0x8031)).unwrap();
        let x = look(&d.file("M.BIN", &saved), None);
        assert_eq!(x.addresses, Some((0x8030, Some(0x8031))));
        assert_eq!(keeps(&x), ["strip-header none", "tape load", "tape-image load", "copy load-run"]);
        let x = look(&d.file("N.BIN", disk::build_machine_for(Series::New, &code, 0x8030, None).unwrap()), None);
        assert_eq!(x.addresses, Some((0x8030, None)));
        assert_eq!(keeps(&x), ["strip-header none", "tape load", "tape-image load", "copy load"]);
        // CSAVE M, as a file for the drive and as a recording.
        let (tap, _) = disk::to_tap(&disk::parse(&saved).unwrap(), "M", Series::New).unwrap();
        let x = look(&d.file("m.tap", tap), Some(Device::Pc1403));
        assert_eq!(x.addresses, Some((0x8030, None)));
        assert_eq!(keeps(&x), ["drive-header load", "tape load", "copy load"]);
        // CE-158 and PC-1600 headers, and their tapes, hold both.
        for (device, run) in [(Device::Pc1500, Some(0x40C6)), (Device::Pc1600, None)] {
            let f = d.file("c.bin", add_machine_header(&code, device, Some("C"), 0x40C5, run).unwrap());
            let x = look(&f, None);
            assert_eq!(x.addresses, Some((0x40C5, run)), "{device:?}");
            let all = if run.is_some() { "load-run" } else { "load" };
            assert_eq!(
                keeps(&x),
                ["strip-header none".into(), format!("tape {all}"), format!("tape-image {all}"), format!("copy {all}")]
            );
            let r = Request { format: Some(Output::Wav), ..Request::default() };
            let p = convert::plan(&f, &Dest::Dir(d.0.clone()), &r, &Config::from_text(""), &mut Silent).unwrap();
            let x = look(&d.file("t.wav", &p.writes[0].bytes), None);
            assert_eq!(x.addresses, Some((0x40C5, run)), "{device:?} tape");
            assert_eq!(keeps(&x)[0], format!("decode {all}"));
        }
        // The addresses of a source are not those of a file; BASIC has none.
        let x = look(&d.file("a.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\nrtn\n"), None);
        assert!(x.offers.iter().all(|o| o.keeps == Addresses::None));
        assert_eq!(look(&d.file("p.bas", "10 PRINT 1\n"), None).addresses, None);
    }

    #[test]
    fn onto_and_off_a_drive() {
        let d = Scratch::new("drive");
        let image = d.0.join("P.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        let side = format!("{}:0:", image.display());
        let host = format!("host:{}:", d.0.display());
        let onto = |f: &str, device| offered(&look_to(f, Some(&side), device));

        // A listing fits the PC-1500 first, but that has no drive.
        let bas = d.file("p.bas", "10 PRINT \"HI\"\n");
        assert_eq!(look_to(&bas, Some(&side), None).device, Some(Device::Pc1600));
        assert_eq!(onto(&bas, None), ["save none P.BAS", "save-ascii none P.BAS", "copy none P.BAS"]);
        assert_eq!(offered(&look_to(&bas, Some(&host), None)), onto(&bas, None));
        // Without a name for it the plan is an error: one is proposed.
        let long = d.file("much-too-long.bas", "10 PRINT 1\n");
        assert_eq!(onto(&long, None), ["save none MUCH-TOO.BAS", "save-ascii none MUCH-TOO.BAS", "copy none MUCH-TOO.BAS"]);
        assert!(look_to(&long, Some(&side), None).offers.iter().all(|o| o.proposed));
        assert!(look_to(&bas, Some(&side), None).offers.iter().all(|o| !o.proposed));
        assert_eq!(onto(&d.file("n.txt", "Hello\n"), None), ["sharp-text none N.TXT", "copy none N.TXT"]);
        let bytes = d.file("m.bin", [0x02, 0x01, 0x03, 0x00, 0x37]);
        assert_eq!(onto(&bytes, Some(Device::Pc1403)), ["save-machine load-run M.BIN", "copy none M.BIN"]);

        let asm = d.file("a.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\n.entry go\ngo: rtn\n");
        let x = look_to(&asm, Some(&side), None);
        assert_eq!(offered(&x), ["assemble load-run A.BIN", "sharp-text none A.ASM", "copy none A.ASM"]);
        assert_eq!((x.offers[0].device, x.offers[1].device), (None, Some(Device::Pc1403)));
        assert_eq!(onto(&d.file("b.asm", "nonsense Y\n"), None), ["sharp-text none B.ASM", "copy none B.ASM"]);
        // A program of the PC-1500 can't go there as one.
        let r = Request { device: Some(Device::Pc1500), ..Request::default() };
        let p = convert::plan(&bas, &Dest::Dir(d.0.clone()), &r, &Config::from_text(""), &mut Silent).unwrap();
        let x = look_to(&d.file("o.bbas", &p.writes[0].bytes), Some(&side), None);
        assert_eq!(x.computers, [Device::Pc1500]);
        assert!(x.problem.is_some() && x.offers.iter().all(|o| o.conversion == Conversion::Copy));

        // Onto the side, and what can be done with the files there.
        let store = |f: &str, r: &Request, copy| {
            anywhere::plan(f, &Target::Drive(side.clone()), r, copy, &Config::from_text(""), None, &mut Silent)
                .unwrap()
                .run(false, &mut Silent)
                .unwrap()
        };
        store(&bas, &Request::default(), false);
        store(&asm, &Request { format: Some(Output::Binary), ..Request::default() }, false);
        store(&d.file("n.txt", "Hello\n"), &Request::default(), false);
        let on = |n: &str| format!("{side}{n}");
        let x = look(&on("P.BAS"), None);
        assert_eq!(x.computers, [Device::Pc1600]);
        assert_eq!(offered(&x), ["list none P.bas", "keep none P.bbas", "tape none P.wav", "copy none P.BAS"]);
        let x = look(&on("A.BIN"), None);
        assert_eq!(x.addresses, Some((0x8030, Some(0x8030))));
        assert_eq!(offered(&x), ["tape none A.wav", "copy none A.BIN"]);
        assert_eq!(x.offers[0].keeps, Addresses::Load);
        assert_eq!(offered(&look(&on("N.TXT"), None)), ["host-text none N.TXT", "copy none N.TXT"]);
        // Between drives a file is copied as stored.
        assert_eq!(offered(&look_to(&on("P.BAS"), Some(&host), None)), ["copy none P.BAS"]);
        assert!(examine(&on("NONE.BAS"), None, &Request::default(), &Config::from_text(""), true, &mut Silent).is_err());
    }

    #[test]
    fn text_and_what_is_no_file_of_a_pocket_computer() {
        let d = Scratch::new("text");
        let x = look(&d.file("n.txt", "Hello\n"), None);
        assert_eq!(offered(&x), ["copy none "]);
        let x = look(&d.file("s.txt", "Hello\r\n\x1a"), None);
        assert_eq!(x.kind, Some(msg::kind_sharp_text()));
        assert_eq!(offered(&x), ["host-text none s.txt", "copy none "]);
        let x = look(&d.file("big.iso", vec![0u8; (wav_cmd::MAX_IMAGE + 1) as usize]), None);
        assert!(x.kind.is_none() && x.computers.is_empty());
        assert_eq!(offered(&x), ["copy none "]);
        assert!(examine(&d.file("e", ""), None, &Request::default(), &Config::from_text(""), false, &mut Silent).is_err());
    }
}
