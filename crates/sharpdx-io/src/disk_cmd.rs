//! `dir`, `del`, and `convert` onto and off a floppy side or a host drive: files as the
//! pocket computer saves them, on a Calc-U floppy image (`<image>.floppy.yaml:<side>:`) or in
//! a folder an emulator uses as a drive (`host:<folder>:`); addresses in [`crate::location`].
//!
//! Glue only: the container is [`sharpdx::floppy_image`], the filesystem [`sharpdx::diskfs`],
//! and every conversion [`sharpdx::transfer`] — the same rules serial `get`/`put` use.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::location::{self, DiskAddr, Drive};
use crate::paths::Dest;
use crate::monitor::Monitor;
use crate::plan::{Plan, Write};
use sharpdx::config::Config;
use sharpdx::detokenize::LineEnding;
use sharpdx::diskfs::{DirEntry, DiskError, DosTimestamp, FileName, Pattern, Volume};
use sharpdx::floppy_image::{self, FloppyImage, Side, FILE_SUFFIX};
use sharpdx::detect::Content;
use sharpdx::header;
use sharpdx::registry::Device;
use sharpdx::transfer::{self, DiskFileKind, Endpoint, Format, GetSpec, PutKind, PutSpec};

fn load(image: &Path) -> Result<FloppyImage> {
    floppy_image::read_path(image)
}

fn save(image: &Path, img: &FloppyImage) -> Result<()> {
    floppy_image::write_path_atomic(image, &floppy_image::format(img)?)
}

/// How a drive is named in messages: `floppy P.floppy.yaml:0:`, `host drive ~/s3:` (as
/// typed), `host drive host:` (the default one).
fn describe_drive(arg: &str, addr: &DiskAddr) -> String {
    match &addr.drive {
        Drive::Floppy { image, side } => match side {
            Some(s) => format!("floppy {}:{s}:", image.display()),
            None => format!("floppy {}", image.display()),
        },
        Drive::Host(Some(_)) => {
            let typed = arg.strip_prefix(location::HOST_PREFIX).unwrap_or(arg);
            let folder = typed.rsplit_once(':').map_or(typed, |(f, _)| f);
            format!("host drive {folder}:")
        }
        Drive::Host(None) => format!("host drive {}", location::HOST_PREFIX),
    }
}

// ── host drive folders ──────────────────────────────────────────────────

/// A file in a host drive folder that has an 8.3 name, as the emulator's drive sees it.
struct HostEntry {
    name: FileName,
    path: PathBuf,
    meta: std::fs::Metadata,
}

/// The files of a host drive folder with an 8.3 name, matching `pattern` (case is
/// ignored), sorted by name.
fn host_entries(dir: &Path, pattern: Option<&Pattern>) -> Result<Vec<HostEntry>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let entry = entry?;
        let Some(host) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(name) = FileName::parse(&host) else {
            continue;
        };
        let meta = entry.metadata()?;
        if meta.is_file() && pattern.is_none_or(|p| p.matches(&name)) {
            found.push(HostEntry {
                name,
                path: entry.path(),
                meta,
            });
        }
    }
    found.sort_by_key(|e| e.name.to_string());
    Ok(found)
}

/// The files of a host drive that `name` (a name or a pattern) names; an error if none.
fn host_matching(dir: &Path, name: &str) -> Result<Vec<HostEntry>> {
    let pattern = Pattern::parse(name)?;
    let found = host_entries(dir, Some(&pattern))?;
    if found.is_empty() {
        if Pattern::is_wildcard(name) {
            bail!("{}: no file matches {name}", dir.display());
        }
        return Err(anyhow::Error::from(DiskError::NotFound(name.to_ascii_uppercase()))
            .context(dir.display().to_string()));
    }
    Ok(found)
}

/// A time as a directory time stamp.
fn dos_timestamp(t: chrono::DateTime<chrono::Local>) -> DosTimestamp {
    use chrono::{Datelike, Timelike};
    DosTimestamp::new(
        t.month() as u8,
        t.day() as u8,
        t.hour() as u8,
        t.minute() as u8,
        t.second() as u8,
    )
}

// ── dir ─────────────────────────────────────────────────────────────────

/// A host drive, or a side of a floppy image, and its files.
#[derive(Clone, Debug)]
pub struct Directory {
    pub place: Place,
    /// `None`: a floppy side that is not formatted.
    pub files: Option<Vec<FileEntry>>,
}

#[derive(Clone, Debug)]
pub enum Place {
    /// `unreadable`: the files whose name is not 8.3, which the pocket computer can't see.
    Host {
        folder: PathBuf,
        unreadable: Vec<String>,
    },
    Floppy {
        image: PathBuf,
        disk_name: String,
        side: Side,
        free_bytes: u64,
    },
}

/// One file of a [`Directory`].
#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: FileName,
    pub size: u64,
    pub time: DosTimestamp,
    /// The attributes as the pocket computer's `FILES` shows them (`P--`: write-protected).
    pub attributes: String,
    /// What it is, from its bytes: `BASIC`, `machine, load 00C0C5`, or why it can't be read.
    pub kind: String,
}

/// `sde dir <image>[:<side>:[<pattern>]]` and `sde dir host:[<folder>:][<pattern>]`: the
/// host drive, or each side.
pub fn directories(target: &str, typed: Option<Device>, config: &Config) -> Result<Vec<Directory>> {
    let addr = location::parse(target)?.ok_or_else(|| {
        anyhow::anyhow!(
            "{target}: not a floppy image or a host drive (<file>{FILE_SUFFIX}[:<side>:] or host:<folder>:)"
        )
    })?;
    let pattern = addr.name.as_deref().map(Pattern::parse).transpose()?;
    match &addr.drive {
        Drive::Floppy { image, side } => floppy_directories(image, *side, pattern.as_ref()),
        Drive::Host(folder) => {
            let dir = location::host_to_read(folder, typed, config)?;
            Ok(vec![host_directory(&dir, pattern.as_ref())?])
        }
    }
}

fn host_directory(dir: &Path, pattern: Option<&Pattern>) -> Result<Directory> {
    let files = host_entries(dir, pattern)?
        .into_iter()
        .map(|e| FileEntry {
            size: e.meta.len(),
            time: e
                .meta
                .modified()
                .map_or_else(|_| DosTimestamp::default(), |t| dos_timestamp(t.into())),
            attributes: if e.meta.permissions().readonly() { "P--" } else { "---" }.into(),
            // The folder may hold anything: a huge file is none of a pocket computer's.
            kind: if e.meta.len() > crate::wav_cmd::MAX_IMAGE {
                "unknown".into()
            } else {
                kind_column(std::fs::read(&e.path))
            },
            name: e.name,
        })
        .collect();
    Ok(Directory {
        place: Place::Host {
            folder: dir.to_path_buf(),
            unreadable: unreadable_names(dir)?,
        },
        files: Some(files),
    })
}

/// The files of a host drive folder whose name is not 8.3, sorted; hidden ones left out.
fn unreadable_names(dir: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with('.') && FileName::parse(&name).is_err() && entry.path().is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// What a file is, from its bytes, or why it can't be read.
fn kind_column(bytes: Result<Vec<u8>, impl Display>) -> String {
    match bytes {
        Ok(b) => describe_kind(&b),
        Err(e) => format!("? ({e})"),
    }
}

fn floppy_directories(
    image: &Path,
    side: Option<Side>,
    pattern: Option<&Pattern>,
) -> Result<Vec<Directory>> {
    let img = load(image)?;
    let sides: Vec<Side> = match side {
        Some(s) => vec![s],
        None => Side::BOTH.to_vec(),
    };
    let mut out = Vec::new();
    for side in sides {
        let vol = match Volume::open_floppy_side(img.side(side)) {
            Ok(v) => Some(v),
            Err(DiskError::NotFormatted) => None,
            Err(e) => return Err(e.into()),
        };
        let files = vol.as_ref().map(|vol| {
            let entries: Vec<DirEntry> = match pattern {
                Some(p) => vol.glob(p),
                None => vol.list(),
            };
            entries
                .into_iter()
                .map(|e| FileEntry {
                    size: u64::from(e.size),
                    time: e.timestamp(),
                    attributes: e.attr_letters().to_string(),
                    kind: kind_column(vol.read(&e)),
                    name: e.name,
                })
                .collect()
        });
        out.push(Directory {
            place: Place::Floppy {
                image: image.to_path_buf(),
                disk_name: img.disk_name.to_string(),
                side,
                free_bytes: vol.map_or(0, |v| v.free_bytes() as u64),
            },
            files,
        });
    }
    Ok(out)
}

fn describe_kind(bytes: &[u8]) -> String {
    use sharpdx::pc1403::disk;
    match transfer::classify_disk_file(bytes) {
        DiskFileKind::Basic { .. } => "BASIC".into(),
        DiskFileKind::Machine { load, run, .. } => {
            // No run address: `0000` in a CE-140F header, `FFFF` in a PC-1600 one.
            if !transfer::is_autorun(run) || (run == 0 && disk::is_disk_file(bytes)) {
                format!("machine, load {load:06X}")
            } else {
                format!("machine, load {load:06X}, run {run:06X}")
            }
        }
        DiskFileKind::AsciiBasic => "BASIC (ASCII)".into(),
        DiskFileKind::Text => "text".into(),
        DiskFileKind::Unknown => "unknown".into(),
    }
}

// ── off a drive ─────────────────────────────────────────────────────────

/// A file on a floppy side or a host drive, as stored.
pub struct DiskFile {
    pub name: FileName,
    pub bytes: Vec<u8>,
}

/// The files an address names (a name, or every file a pattern matches), as stored.
pub fn read_files(
    arg: &str,
    addr: &DiskAddr,
    typed: Option<Device>,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Vec<DiskFile>> {
    let name = addr.require_name(arg, "file name or a pattern")?;
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(arg)?;
            let img = load(image)?;
            let vol = Volume::open_floppy_side(img.side(side))?;
            let mut files = Vec::new();
            for e in vol.matching(name)? {
                mon.note(format!("{}: {} bytes on disk", e.name, e.size));
                files.push(DiskFile {
                    bytes: vol.read(&e)?,
                    name: e.name,
                });
            }
            Ok(files)
        }
        Drive::Host(folder) => {
            let dir = location::host_to_read(folder, typed, config)?;
            let mut files = Vec::new();
            for e in host_matching(&dir, name)? {
                let bytes = std::fs::read(&e.path)
                    .with_context(|| format!("cannot read {}", e.path.display()))?;
                mon.note(format!("{}: {} bytes on the host drive", e.name, bytes.len()),
                );
                files.push(DiskFile {
                    name: e.name,
                    bytes,
                });
            }
            Ok(files)
        }
    }
}

pub struct DiskGetOptions {
    /// `-d`: whose characters a text file is in (the PC-1403's differ above 7F); a binary
    /// file's header says it anyway.
    pub device: Option<Device>,
    pub format: Option<Format>,
    /// `-f wav`: write each file as a cassette WAV for its computer.
    pub tape: Option<crate::wav_cmd::TapeOptions>,
    pub raw: bool,
    pub eol: LineEnding,
}

/// The computer a disk file is for, when its bytes say so.
fn disk_file_device(stored: &[u8]) -> Option<Device> {
    sharpdx::pc1403::disk::series(stored)
        .map(|s| s.device())
        .or_else(|| header::find(stored).filter(|h| h.offset == 0).map(|h| h.device))
}

/// One file taken off a drive, to write to `dest` as a listing, text or machine code of
/// your computer (or unchanged).
pub fn plan_off(
    file: &DiskFile,
    dest: &Dest,
    o: &DiskGetOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    let name = &file.name;
    let stored = &file.bytes[..];
    let stored_device = disk_file_device(stored);
    let device = stored_device.or(o.device);
    if let Some(tape) = &o.tape {
        let device = device.unwrap_or(Device::Pc1600);
        let files = crate::wav_cmd::tape_files_from(stored, &name.stem(), device, None, None, tape)
            .with_context(|| name.to_string())?;
        let path = dest.path(&format!("{}.wav", name.stem()), "wav");
        return crate::wav_cmd::plan_tape(&files, &path, tape, mon);
    }
    let (bytes, host_name, what) = if o.raw {
        (stored.to_vec(), name.to_string(), "unchanged".to_string())
    } else if let Some(d) = o.device.filter(|d| stored_device.is_none() && d.has_ce140f()) {
        pc1403_text(name, stored, o, d)?
    } else {
        let spec = GetSpec {
            format: o.format,
            skip_header: false,
            eol: o.eol,
        };
        let x = transfer::extract(stored, &spec).with_context(|| name.to_string())?;
        for note in &x.notes {
            mon.warn(format!("{name}: {note}"));
        }
        let host = host_name_for(name, &x);
        (x.bytes, host, x.content.describe().to_string())
    };
    let path = dest.path(&host_name, "");
    let summary = format!("{name} -> {} ({what}, {} bytes)", path.display(), bytes.len());
    Ok(Plan {
        writes: vec![Write::new(path, bytes, what, device)],
        summary,
        ..Plan::default()
    })
}

/// A PC-1403 or PC-1360 text file (`SAVE …,A`, `PRINT#`) in host characters; `-f binary`
/// keeps it.
fn pc1403_text(
    name: &FileName,
    stored: &[u8],
    o: &DiskGetOptions,
    device: Device,
) -> Result<(Vec<u8>, String, String)> {
    let computer = sharpdx::decide::computer_name(sharpdx::decide::base_computer(device));
    if o.format == Some(Format::Binary) {
        return Ok((
            stored.to_vec(),
            name.to_string(),
            format!("{computer} text, unchanged"),
        ));
    }
    let text = sharpdx::pc1403::disk::text_to_host(stored, o.eol.as_str())
        .with_context(|| name.to_string())?;
    let listing = sharpdx::detect::detect(text.as_bytes()) == Content::AsciiBasic;
    let host = if listing && name.ext() == "BAS" {
        format!("{}.bas", name.stem())
    } else {
        name.to_string()
    };
    Ok((
        text.into_bytes(),
        host,
        if listing {
            format!("{computer} listing")
        } else {
            format!("{computer} text")
        },
    ))
}

/// Host file name for a file got from the disk: the stored stem, and for BASIC the host
/// extension of what is written (`.bas` listing, `.bbas` tokenized; on the disk both are
/// `.BAS`), `.bin` for machine code without an extension; otherwise the stored name
/// unchanged.
fn host_name_for(name: &FileName, x: &transfer::Extracted) -> String {
    let written = x.content.is_basic()
        || x.content == Content::AsciiBasic
        || (x.content.is_machine() && name.ext().is_empty());
    let ext = if written { x.ext.to_string() } else { name.ext() };
    if ext.is_empty() {
        name.stem()
    } else {
        format!("{}.{ext}", name.stem())
    }
}

// ── onto a drive ────────────────────────────────────────────────────────

/// An input of `convert` onto a drive: a file of your computer (or `tape.wav[:NAME]`), or
/// a file off another drive, which is copied as stored.
pub enum StoreInput {
    Host(String),
    Disk(DiskFile),
}

pub struct DiskPutOptions {
    /// `-d`: the computer every file is stored for (else step ② per file).
    pub device: Option<Device>,
    pub format: Option<Format>,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    /// `-I`, for an assembly source with `-f binary`.
    pub include_dirs: Vec<String>,
    pub raw: bool,
}

/// What [`plan_store`] found to store, and where.
pub struct StorePlan {
    pub files: Vec<StoreFile>,
    target: Target,
}

enum Target {
    Floppy { image: PathBuf, side: Side },
    /// The folder of each file.
    Host(Vec<PathBuf>),
}

/// `sde convert <input>... <image>:<side>:[NAME]` or `… host:[<folder>:][NAME]`: every
/// input converted; nothing is written yet.
pub fn plan_store(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &DiskAddr,
    o: &DiskPutOptions,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<StorePlan> {
    if addr.name.is_some() && inputs.len() > 1 {
        bail!("{arg}: a file name on the drive can only be given for a single input file");
    }
    if let Some(n) = &addr.name {
        if Pattern::is_wildcard(n) {
            bail!("{arg}: a name to write to takes no pattern");
        }
    }
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(arg)?;
            Ok(StorePlan {
                files: prepare_store(inputs, arg, addr, o, config, mon)?,
                target: Target::Floppy {
                    image: image.clone(),
                    side,
                },
            })
        }
        Drive::Host(folder) => {
            let files = prepare_store(inputs, arg, addr, o, config, mon)?;
            // Every folder first, so that a missing one writes nothing.
            let dirs = files
                .iter()
                .map(|p| location::host_to_read(folder, p.device.or(o.device), config))
                .collect::<Result<Vec<_>>>()?;
            Ok(StorePlan {
                files,
                target: Target::Host(dirs),
            })
        }
    }
}

impl StorePlan {
    /// Which of the files are on the drive already, in the order of `files`.
    pub fn replaces(&self) -> Result<Vec<bool>> {
        match &self.target {
            Target::Floppy { image, side } => {
                let img = load(image)?;
                let vol = Volume::open_floppy_side(img.side(*side))?;
                let there = vol.list();
                Ok(self.files.iter().map(|f| there.iter().any(|e| e.name == f.name)).collect())
            }
            Target::Host(dirs) => self
                .files
                .iter()
                .zip(dirs)
                .map(|(f, dir)| Ok(host_entries(dir, None)?.iter().any(|e| e.name == f.name)))
                .collect(),
        }
    }

    /// Store every file; `force` replaces files that are there already, protected ones too.
    /// On a floppy image all are stored or none. Returns the text to report.
    /// A dry run checks the same (the names there, the space) and stores nothing.
    pub fn run(&self, force: bool, dry_run: bool) -> Result<String> {
        match &self.target {
            Target::Floppy { image, side } => store_floppy(&self.files, image, *side, force, dry_run),
            Target::Host(dirs) => store_host(&self.files, dirs, force, dry_run),
        }
    }
}

fn store_floppy(
    puts: &[StoreFile],
    image: &Path,
    side: Side,
    force: bool,
    dry_run: bool,
) -> Result<String> {
    let mut img = load(image)?;
    let mut side_bytes = img.side(side).to_vec();
    let mut vol = Volume::open_floppy_side(&mut side_bytes[..])?;
    let now = dos_timestamp(chrono::Local::now());
    let mut msgs = Vec::new();
    for p in puts {
        // The CE-140F has no clock: the PC-1403's and PC-1360's files carry no time stamp.
        let ts = if p.device.is_some_and(Device::has_ce140f) { DosTimestamp::default() } else { now };
        let there = vol.list().iter().any(|e| e.name == p.name);
        vol.write(&p.name, &p.bytes, ts, force)?;
        msgs.push(if dry_run { p.dry_report(there) } else { p.report() });
    }
    let free = vol.free_bytes();
    if dry_run {
        msgs.push(format!("{} side {side}: {free} bytes would be free", image.display()));
        return Ok(msgs.join("\n"));
    }
    *img.side_mut(side) = side_bytes;
    save(image, &img)?;
    msgs.push(format!("{} side {side}: {free} bytes free", image.display()));
    Ok(msgs.join("\n"))
}

/// Files into host drive folders, such as Calc-U-1600's `S3:`: new names are created
/// upper-case, an existing file keeps its host spelling.
fn store_host(puts: &[StoreFile], dirs: &[PathBuf], force: bool, dry_run: bool) -> Result<String> {
    let mut msgs = Vec::new();
    for (p, dir) in puts.iter().zip(dirs) {
        let path = host_disk_path(dir, &p.name, force)?;
        if dry_run {
            msgs.push(p.dry_report(path.exists()));
            continue;
        }
        if path.exists() {
            // --force replaces a write-protected file too, as on a floppy.
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot replace {}", path.display()))?;
        }
        std::fs::write(&path, &p.bytes)
            .with_context(|| format!("cannot write {}", path.display()))?;
        msgs.push(p.report());
    }
    Ok(msgs.join("\n"))
}

/// Where `name` goes in `dir`: an existing file whose name matches it ignoring case (an
/// error without `force`), else `dir/NAME.EXT`.
fn host_disk_path(dir: &Path, name: &FileName, force: bool) -> Result<PathBuf> {
    let wanted = name.to_string();
    let mut found = host_entries(dir, None)?;
    found.retain(|e| e.name == *name);
    // The exact upper-case spelling wins, as on Calc-U-1600's host drive.
    let exact = found.iter().position(|e| e.path.file_name().is_some_and(|n| n == wanted.as_str()));
    if found.is_empty() {
        return Ok(dir.join(wanted));
    }
    let e = found.swap_remove(exact.unwrap_or(0));
    if !force {
        let error = if e.meta.permissions().readonly() {
            DiskError::Protected(wanted)
        } else {
            DiskError::Exists(wanted)
        };
        return Err(anyhow::Error::from(error).context(e.path.display().to_string()));
    }
    Ok(e.path)
}

/// The computers with a disk drive.
const DISK_COMPUTERS: [Device; 3] = [Device::Pc1600, Device::Pc1403, Device::Pc1360];

/// One input file, converted for a drive.
pub struct StoreFile {
    pub input: String,
    pub name: FileName,
    pub bytes: Vec<u8>,
    /// How it is stored: `tokenized BASIC`, `text`, `stored as-is`.
    pub what: &'static str,
    /// The computer it is stored for (`None` with `--raw`, or for a copy of a file the
    /// bytes don't name the computer of).
    pub device: Option<Device>,
}

impl StoreFile {
    fn dry_report(&self, replaces: bool) -> String {
        let replaces = if replaces { ", replacing the file there" } else { "" };
        format!("Dry run: would store {}{replaces}", self.report())
    }

    fn report(&self) -> String {
        format!(
            "{} -> {} ({}, {} bytes)",
            self.input,
            self.name,
            self.what,
            self.bytes.len()
        )
    }
}

/// Convert every input for a disk (floppy side or host drive) and pick its name there:
/// the address's if given (one input only), else the host name per [`transfer::disk_ext_for`].
/// Each file is stored for its own computer (step ②: `-d`, its header, clues, the setting
/// `device`); only the PC-1600, the PC-1403 and the PC-1360 have a disk drive. The decision
/// line of each is reported. A file off another drive is copied as stored.
fn prepare_store(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &DiskAddr,
    o: &DiskPutOptions,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Vec<StoreFile>> {
    if let Some(d) = o.device {
        location::require_drive(d)?;
    }
    let name = addr.name.as_deref();
    let target = describe_drive(arg, addr);
    // How to fix a host name that isn't 8.3.
    let name_hint = match addr.drive {
        Drive::Floppy { .. } => "give it a name on the disk after the side, e.g. <image>:0:NAME.EXT",
        Drive::Host(_) => "rename it to an 8.3 name (NAME.EXT) first",
    };
    let mut puts: Vec<StoreFile> = Vec::new();
    for input in inputs {
        let put = match input {
            StoreInput::Disk(f) => {
                let label = f.name.to_string();
                let name = match name {
                    Some(n) => FileName::parse(n)?,
                    None => f.name,
                };
                StoreFile {
                    input: label,
                    name,
                    device: disk_file_device(&f.bytes),
                    what: describe_put(PutKind::AsIs),
                    bytes: f.bytes,
                }
            }
            StoreInput::Host(input) => convert_for_disk(&input, name, name_hint, o, config, &target, mon)?,
        };
        if puts.iter().any(|p| p.name == put.name) {
            bail!("{}: {} is the target of more than one input file", put.input, put.name);
        }
        puts.push(put);
    }
    Ok(puts)
}

fn convert_for_disk(
    input: &str,
    name: Option<&str>,
    name_hint: &str,
    o: &DiskPutOptions,
    config: &Config,
    target: &str,
    mon: &mut dyn Monitor,
) -> Result<StoreFile> {
    if crate::asm::is_source(input) && !o.raw {
        if o.format == Some(Format::Binary) {
            return assemble_for_disk(input, name, name_hint, o, target, mon);
        }
        if o.start_address.is_some() || o.run_address.is_some() {
            bail!("{input}: an assembly source is stored as text; add -f binary to assemble it");
        }
    }
    crate::convert::check_addresses(o.start_address, o.run_address)?;
    let (raw, tape_name) = crate::wav_cmd::Source::read(input, mon)?.into_image(mon)?;
    let from_tape = tape_name.is_some();
    let input = tape_name.unwrap_or_else(|| input.to_string());
    let h = header::find(&raw);
    let kind = sharpdx::decide::kind_of((!from_tape).then(|| Path::new(&input)), &raw, config);
    let decision = if o.raw {
        None
    } else {
        let d = sharpdx::decide::decide_device(&kind, &raw, o.device, &[], &DISK_COMPUTERS, &[], config)
            .map_err(|e| {
                if kind.certain_device() == Some(Device::Pc1500) {
                    anyhow::anyhow!("{input}: a PC-1500 file; the PC-1500 has no disk drive")
                } else {
                    e.context(input.clone())
                }
            })?;
        mon.status(format!("{input}: {} → {} → {target}", kind.describe(), d.describe()));
        for line in &d.detail {
            mon.note(format!("  {line}"));
        }
        Some(d.device)
    };
    let spec = PutSpec {
        source_name: &input,
        device: decision.unwrap_or(Device::Pc1600),
        format: o.format,
        start_address: o.start_address,
        run_address: o.run_address,
        raw: o.raw,
        endpoint: Endpoint::Disk,
    };
    let out = transfer::build_put(&raw, h.as_ref(), kind.content, &spec)
        .with_context(|| input.clone())?;
    let name = match name {
        Some(n) => FileName::parse(n)?,
        None => default_disk_name(&input, out.kind, &out.bytes, name_hint)?,
    };
    let tokenized_basic = match out.kind {
        PutKind::TokenizedBasic => true,
        PutKind::AsIs => matches!(
            transfer::classify_disk_file(&out.bytes),
            DiskFileKind::Basic { .. }
        ),
        _ => false,
    };
    if tokenized_basic {
        mon.note(format!("{name} holds tokenized BASIC; BASIC is .BAS in both forms"),
        );
    }
    Ok(StoreFile {
        input,
        name,
        what: describe_put(out.kind),
        bytes: out.bytes,
        device: decision,
    })
}

/// An assembly source with `-f binary`: its program as the ROM saves it (`SAVE M`, `BSAVE`).
fn assemble_for_disk(
    input: &str,
    name: Option<&str>,
    name_hint: &str,
    o: &DiskPutOptions,
    target: &str,
    mon: &mut dyn Monitor,
) -> Result<StoreFile> {
    let options = crate::asm::AsmOptions {
        include_dirs: o.include_dirs.clone(),
        name: None,
        start_address: o.start_address,
        run_address: o.run_address,
    };
    let (bytes, device) = crate::asm::for_drive(input, &options, o.device, mon)?;
    let computer = sharpdx::decide::computer_name(device);
    mon.status(format!("{input}: assembly source → {computer} (.machine) → {target}"));
    let name = match name {
        Some(n) => FileName::parse(n)?,
        None => {
            let program = Path::new(input).with_extension(sharpdx::filename::MACHINE_EXT);
            default_disk_name(&program.to_string_lossy(), PutKind::AsIs, &bytes, name_hint)?
        }
    };
    Ok(StoreFile {
        input: input.to_string(),
        name,
        bytes,
        what: "assembled, header added",
        device: Some(device),
    })
}

fn describe_put(kind: PutKind) -> &'static str {
    match kind {
        PutKind::AsIs => "stored as-is",
        PutKind::TokenizedBasic => "tokenized BASIC",
        PutKind::AsciiListing => "BASIC as ASCII",
        PutKind::MachineWrapped => "machine language, header added",
        PutKind::Text => "text",
        PutKind::Raw => "raw",
        PutKind::Reserve | PutKind::Variables => "PC-1500 data",
    }
}

/// Host stem upper-cased, plus [`transfer::disk_ext_for`].
fn default_disk_name(input: &str, kind: PutKind, bytes: &[u8], hint: &str) -> Result<FileName> {
    let p = Path::new(input);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let host_ext = p.extension().and_then(|s| s.to_str());
    let ext = transfer::disk_ext_for(kind, bytes, host_ext);
    let name = if ext.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}.{ext}")
    };
    FileName::parse(&name).map_err(|e| anyhow::anyhow!("{input}: {e}; {hint}"))
}

// ── del ─────────────────────────────────────────────────────────────────

/// `sde del <image>:<side>:<name|pattern>...` and `sde del host:[<folder>:]<name|pattern>...`
/// — several targets, several drives.
pub fn run_del(
    targets: &[String],
    force: bool,
    dry_run: bool,
    mon: &mut dyn Monitor,
    typed: Option<Device>,
    config: &Config,
) -> Result<String> {
    // Group by image so that each image is read and written once.
    let mut by_image: BTreeMap<PathBuf, Vec<(String, Side, String)>> = BTreeMap::new();
    let mut msgs = Vec::new();
    let verb = if dry_run { "Would delete" } else { "Deleted" };
    for t in targets {
        let addr = location::parse(t)?.ok_or_else(|| {
            anyhow::anyhow!("{t}: not a floppy image or host drive address (<file>{FILE_SUFFIX}:0:NAME, host:<folder>:NAME)")
        })?;
        let name = addr.require_name(t, "file or files to delete")?.to_string();
        match &addr.drive {
            Drive::Floppy { image, .. } => {
                let side = addr.require_side(t)?;
                by_image
                    .entry(image.clone())
                    .or_default()
                    .push((t.clone(), side, name));
            }
            Drive::Host(folder) => {
                let dir = location::host_to_read(folder, typed, config)?;
                for e in host_matching(&dir, &name)? {
                    let protected = e.meta.permissions().readonly();
                    if protected && !force {
                        return Err(anyhow::Error::from(DiskError::Protected(e.name.to_string()))
                            .context(e.path.display().to_string()));
                    }
                    if !dry_run {
                        std::fs::remove_file(&e.path)
                            .with_context(|| format!("cannot delete {}", e.path.display()))?;
                    }
                    mon.note(format!("{}: freed {} bytes", e.name, e.meta.len()));
                    msgs.push(format!("{verb} {} from {}", e.name, dir.display()));
                }
            }
        }
    }

    for (image, items) in by_image {
        let mut img = load(&image)?;
        for (arg, side, name) in items {
            let mut bytes = img.side(side).to_vec();
            let mut vol = Volume::open_floppy_side(&mut bytes[..])?;
            let entries = match vol.matching(&name) {
                Err(e @ DiskError::NotFound(_)) => bail!("{arg}: {e}"),
                r => r?,
            };
            for e in &entries {
                vol.delete(e, force)?;
                mon.note(format!("{}: freed {} bytes", e.name, e.size));
                msgs.push(format!(
                    "{verb} {} from {} side {side}",
                    e.name,
                    image.display()
                ));
            }
            *img.side_mut(side) = bytes;
        }
        if !dry_run {
            save(&image, &img)?;
        }
    }
    if dry_run {
        msgs.push("Dry run: nothing deleted".into());
    }
    Ok(msgs.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;

    fn run_store(
        inputs: Vec<StoreInput>,
        arg: &str,
        addr: &DiskAddr,
        o: &DiskPutOptions,
        force: bool,
        config: &Config,
    ) -> Result<String> {
        plan_store(inputs, arg, addr, o, config, &mut Silent)?.run(force, false)
    }

    #[test]
    fn host_names() {
        let n = |s| FileName::parse(s).unwrap();
        let x = |bytes: &[u8], format| {
            transfer::extract(
                bytes,
                &GetSpec {
                    format,
                    skip_header: false,
                    eol: LineEnding::Lf,
                },
            )
            .unwrap()
        };
        let mut basic = header::build(Device::Pc1600, None, 4);
        basic.extend_from_slice(&[0x00, 0x0A, 0x01, 0x0D]);
        assert_eq!(
            host_name_for(&n("GLOBUS.BAS"), &x(&basic, None)),
            "GLOBUS.bas"
        );
        assert_eq!(
            host_name_for(&n("GLOBUS.BAS"), &x(&basic, Some(Format::Binary))),
            "GLOBUS.bbas"
        );
        assert_eq!(
            host_name_for(&n("SYS.CFG"), &x(b"A=1\r\n\x1A", None)),
            "SYS.CFG"
        );
        assert_eq!(
            host_name_for(&n("README"), &x(b"hello\r\n\x1A", None)),
            "README"
        );
        assert_eq!(
            host_name_for(&n("OLD"), &x(b"10 PRINT\r\n\x1A", None)),
            "OLD.bas"
        );
        assert_eq!(
            host_name_for(&n("OLD"), &x(b"10 PRINT\r\n\x1A", Some(Format::Binary))),
            "OLD.bas"
        );
    }

    #[test]
    fn convert_onto_a_host_drive() {
        let d = std::env::temp_dir().join(format!("sde-put-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s3 = d.join("s3");
        std::fs::create_dir_all(&s3).unwrap();
        let src = d.join("prog.bas");
        std::fs::write(&src, "10 PRINT \"HI\"\n").unwrap();
        let input = || vec![StoreInput::Host(src.to_string_lossy().to_string())];
        let arg = format!("host:{}:", s3.display());
        let addr = location::parse(&arg).unwrap().unwrap();
        let o = |format| DiskPutOptions {
            device: None,
            format,
            start_address: None,
            run_address: None,
            include_dirs: Vec::new(),
            raw: false,
        };
        let config = Config::from_text("");

        // A new file is tokenized, upper-case.
        run_store(input(), &arg, &addr, &o(None), false, &config).unwrap();
        let stored = std::fs::read(s3.join("PROG.BAS")).unwrap();
        assert!(matches!(
            transfer::classify_disk_file(&stored),
            DiskFileKind::Basic { .. }
        ));

        // Asked for before storing: which files are there, and which names can't be read.
        std::fs::write(s3.join("too long a name.bas"), "x").unwrap();
        let p = plan_store(input(), &arg, &addr, &o(None), &config, &mut Silent).unwrap();
        assert_eq!(p.replaces().unwrap(), [true]);
        let Place::Host { unreadable, .. } = &directories(&arg, None, &config).unwrap()[0].place else {
            panic!("a host drive");
        };
        assert_eq!(unreadable, &["too long a name.bas"]);
        std::fs::remove_file(s3.join("too long a name.bas")).unwrap();

        // An existing file (any case) needs --force and keeps its host spelling.
        std::fs::rename(s3.join("PROG.BAS"), s3.join("prog.bas")).unwrap();
        let e = run_store(input(), &arg, &addr, &o(None), false, &config).unwrap_err();
        assert!(
            matches!(e.downcast_ref::<DiskError>(), Some(DiskError::Exists(_))),
            "{e:#}"
        );
        run_store(input(), &arg, &addr, &o(Some(Format::Ascii)), true, &config).unwrap();
        let names: Vec<_> = std::fs::read_dir(&s3)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["prog.bas"]);
        // -f ascii stores the listing (CP437, CRLF, 1A).
        assert_eq!(
            std::fs::read(s3.join("prog.bas")).unwrap(),
            b"10 PRINT \"HI\"\r\n\x1A"
        );

        // dir and del see it under its 8.3 name.
        let listing = directories(&arg, None, &config).unwrap();
        let files = listing[0].files.as_ref().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].name.to_string(), files[0].kind.as_str()), ("PROG.BAS".into(), "BASIC (ASCII)"));
        run_del(&[format!("{arg}*.BAS")], false, false, &mut Silent, None, &config).unwrap();
        assert_eq!(std::fs::read_dir(&s3).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
