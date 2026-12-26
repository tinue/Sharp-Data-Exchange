//! `dir`, `del`, and `convert` onto and off a floppy side or a host drive: files as the
//! pocket computer saves them, on a Calc-U floppy image (`<image>.floppy.yaml:<side>:`) or in
//! a folder an emulator uses as a drive (`host:<folder>:`); addresses in [`crate::location`].
//!
//! Glue only: the container is [`sharpdx::floppy_image`], the filesystem [`sharpdx::diskfs`],
//! and every conversion [`sharpdx::transfer`] — the same rules serial `get`/`put` use.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sharpdx::message::Context as _;
use sharpdx::{bail, msg, Code, Message, Result};

use crate::location::{self, DiskAddr, Drive};
use crate::paths::Dest;
use crate::monitor::Monitor;
use crate::plan::{Plan, Write};
use sharpdx::config::Config;
use sharpdx::detokenize::LineEnding;
use sharpdx::diskfs::{DirEntry, DosTimestamp, FileName, Pattern, Volume};
use sharpdx::floppy_image::{self, FloppyImage, Side};
use sharpdx::detect::Content;
use sharpdx::header;
use sharpdx::registry::Device;
use sharpdx::transfer::{self, DiskFileKind, Endpoint, Format, GetSpec, PutKind, PutSpec};

pub(crate) fn load(image: &Path) -> Result<FloppyImage> {
    floppy_image::read_path(image)
}

pub(crate) fn save(image: &Path, img: &FloppyImage) -> Result<()> {
    floppy_image::write_path_atomic(image, floppy_image::format(img)?.as_bytes())
}

/// How a drive is named in messages: `floppy P.floppy.yaml:0:`, `host drive ~/s3:` (as
/// typed), `host drive host:` (the default one).
fn describe_drive(arg: &str, addr: &DiskAddr) -> Message {
    match &addr.drive {
        Drive::Floppy { image, side } => match side {
            Some(s) => msg::drive_floppy_side(image, s),
            None => msg::drive_floppy(image),
        },
        Drive::Host(Some(_)) => {
            let typed = arg.strip_prefix(location::HOST_PREFIX).unwrap_or(arg);
            let folder = typed.rsplit_once(':').map_or(typed, |(f, _)| f);
            msg::drive_host(folder)
        }
        Drive::Host(None) => msg::drive_host_default(),
    }
}

// ── host drive folders ──────────────────────────────────────────────────

/// A file in a host drive folder that has an 8.3 name, as the emulator's drive sees it.
pub(crate) struct HostEntry {
    pub(crate) name: FileName,
    path: PathBuf,
    pub(crate) meta: std::fs::Metadata,
}

/// The files of a host drive folder with an 8.3 name, matching `pattern` (case is
/// ignored), sorted by name.
pub(crate) fn host_entries(dir: &Path, pattern: Option<&Pattern>) -> Result<Vec<HostEntry>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| msg::file_read(dir, e))? {
        let entry = entry.map_err(|e| msg::file_read(dir, e))?;
        let Some(host) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(name) = FileName::parse(&host) else {
            continue;
        };
        let meta = entry.metadata().map_err(|e| msg::file_read(entry.path(), e))?;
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
            bail!(msg::drive_no_match(dir, name));
        }
        bail!(msg::file_in(dir).because(msg::disk_not_found(name.to_ascii_uppercase())));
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
    /// A drive of a PC-1600, by its name: `S2:`.
    Pocket { drive: String, free_bytes: u64 },
}

/// One file of a [`Directory`].
#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: FileName,
    pub size: u64,
    pub time: DosTimestamp,
    /// The attributes as the pocket computer's `FILES` shows them (`P--`: write-protected).
    pub attributes: String,
    /// What it is, from its bytes: `dir.basic`, `dir.machine`, or why it can't be read.
    /// `None` for a file on a drive of a PC-1600: its bytes would have to be fetched.
    pub kind: Option<Message>,
}

/// `sde dir <image>[:<side>:[<pattern>]]` and `sde dir host:[<folder>:][<pattern>]`: the
/// host drive, or each side.
pub fn directories(target: &str, typed: Option<Device>, config: &Config) -> Result<Vec<Directory>> {
    let addr = location::parse(target)?.ok_or_else(|| {
        msg::drive_not_a_drive(target)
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
            kind: Some(if e.meta.len() > crate::wav_cmd::MAX_IMAGE {
                msg::dir_unknown()
            } else {
                kind_column(std::fs::read(&e.path).map_err(msg::system_error))
            }),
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
    for entry in std::fs::read_dir(dir).map_err(|e| msg::file_read(dir, e))? {
        let entry = entry.map_err(|e| msg::file_read(dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with('.') && FileName::parse(&name).is_err() && entry.path().is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// What a file is, from its bytes, or why it can't be read.
fn kind_column(bytes: Result<Vec<u8>, impl Into<Message>>) -> Message {
    match bytes {
        Ok(b) => describe_kind(&b),
        Err(e) => msg::dir_unreadable(e),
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
            Err(e) if e.code() == Code::DiskNotFormatted => None,
            Err(e) => return Err(e),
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
                    kind: Some(kind_column(vol.read(&e))),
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

fn describe_kind(bytes: &[u8]) -> Message {
    use sharpdx::pc1403::disk;
    match transfer::classify_disk_file(bytes) {
        DiskFileKind::Basic { .. } => msg::dir_basic(),
        DiskFileKind::Machine { load, run, .. } => {
            // No run address: `0000` in a CE-140F header, `FFFF` in a PC-1600 one.
            if !transfer::is_autorun(run) || (run == 0 && disk::is_disk_file(bytes)) {
                msg::dir_machine(load)
            } else {
                msg::dir_machine_run(load, run)
            }
        }
        DiskFileKind::AsciiBasic => msg::dir_listing(),
        DiskFileKind::Text => msg::dir_text(),
        DiskFileKind::Unknown => msg::dir_unknown(),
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
    let name = addr.require_name(arg, msg::drive_name_or_pattern())?;
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(arg)?;
            let img = load(image)?;
            let vol = Volume::open_floppy_side(img.side(side))?;
            let mut files = Vec::new();
            for e in vol.matching(name)? {
                mon.note(msg::drive_file_on_disk(e.name, e.size));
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
                let bytes = std::fs::read(&e.path).map_err(|why| msg::file_read(&e.path, why))?;
                mon.note(msg::drive_file_on_host(e.name, bytes.len()));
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

/// The computer a disk file is for, when its bytes say so; of several (the PC-1403 and the
/// PC-1460 write the same files) the `wanted` one.
fn disk_file_device(stored: &[u8], wanted: Option<Device>) -> Option<Device> {
    let fits = sharpdx::decide::ce140f_computers(stored);
    wanted
        .filter(|d| fits.contains(d))
        .or(fits.first().copied())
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
    let stored_device = disk_file_device(stored, o.device);
    let device = stored_device.or(o.device);
    if let Some(tape) = &o.tape {
        let device = device.unwrap_or(Device::Pc1600);
        let files = crate::wav_cmd::tape_files_from(stored, &name.stem(), device, None, None, tape)
            .with_context(|| msg::file_in(name.to_string()))?;
        let path = dest.path(&format!("{}.wav", name.stem()), "wav");
        return crate::wav_cmd::plan_tape(&files, &path, tape, mon);
    }
    let (bytes, host_name, what) = if o.raw {
        (stored.to_vec(), name.to_string(), msg::form_unchanged())
    } else if let Some(d) = o.device.filter(|d| stored_device.is_none() && d.has_ce140f()) {
        pc1403_text(name, stored, o, d)?
    } else {
        let spec = GetSpec {
            format: o.format,
            skip_header: false,
            eol: o.eol,
        };
        let x = transfer::extract_for(stored, &spec, stored_device).with_context(|| msg::file_in(name.to_string()))?;
        for note in &x.notes {
            mon.warn(msg::file_about(name.to_string(), note.clone()));
        }
        let host = host_name_for(name, &x);
        (x.bytes, host, x.content.term())
    };
    let path = dest.path(&host_name, "");
    let summary = vec![msg::drive_taken(name, &path, what.clone(), bytes.len())];
    Ok(Plan {
        writes: vec![Write::new(path, bytes, what, device)],
        summary,
        ..Plan::default()
    })
}

/// A PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 text file (`SAVE …,A`, `PRINT#`) in host characters; `-f binary`
/// keeps it.
fn pc1403_text(
    name: &FileName,
    stored: &[u8],
    o: &DiskGetOptions,
    device: Device,
) -> Result<(Vec<u8>, String, Message)> {
    let computer = sharpdx::decide::computer_name(sharpdx::decide::base_computer(device));
    if o.format == Some(Format::Binary) {
        return Ok((
            stored.to_vec(),
            name.to_string(),
            msg::form_computer_text_as_is(computer),
        ));
    }
    let text = sharpdx::pc1403::disk::text_to_host(stored, o.eol.as_str())
        .with_context(|| msg::file_in(name.to_string()))?;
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
            msg::form_computer_listing(computer)
        } else {
            msg::form_computer_text(computer)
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
    /// A host name that isn't 8.3 gets a proposed one instead of an error.
    pub propose_name: bool,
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
    let to = StoreTo {
        arg,
        name: addr.name.as_deref(),
        label: describe_drive(arg, addr),
        name_hint: match addr.drive {
            Drive::Floppy { .. } => msg::drive_name_on_the_disk(),
            Drive::Host(_) => msg::drive_rename_first(),
        },
    };
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(arg)?;
            Ok(StorePlan {
                files: prepare_store(inputs, &to, o, config, mon)?,
                target: Target::Floppy {
                    image: image.clone(),
                    side,
                },
            })
        }
        Drive::Host(folder) => {
            let files = prepare_store(inputs, &to, o, config, mon)?;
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
    /// The files as they will be named: an existing file of a host drive keeps its spelling.
    pub fn writes(&self) -> Result<Vec<Write>> {
        let path = |i: usize, f: &StoreFile| match &self.target {
            Target::Floppy { image, side } => Ok(PathBuf::from(format!("{}:{side}:{}", image.display(), f.name))),
            Target::Host(dirs) => host_disk_path(&dirs[i], &f.name, true),
        };
        let write = |(i, f): (usize, &StoreFile)| Ok(Write::new(path(i, f)?, f.bytes.clone(), f.what.clone(), f.device));
        self.files.iter().enumerate().map(write).collect()
    }

    /// Of a floppy side: the bytes free now, and how many fewer will be once every file is
    /// stored (negative if it replaces larger ones). An error if they don't fit.
    pub fn space(&self) -> Result<Option<(u64, i64)>> {
        let Target::Floppy { image, side } = &self.target else { return Ok(None) };
        let mut bytes = load(image)?.side(*side).to_vec();
        let mut vol = Volume::open_floppy_side(&mut bytes[..])?;
        let free = vol.free_bytes();
        for f in &self.files {
            vol.write(&f.name, &f.bytes, DosTimestamp::default(), true)?;
        }
        Ok(Some((free as u64, free as i64 - vol.free_bytes() as i64)))
    }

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
    /// On a floppy image all are stored or none. Returns the report, a line each.
    /// A dry run checks the same (the names there, the space) and stores nothing.
    pub fn run(&self, force: bool, dry_run: bool) -> Result<Vec<Message>> {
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
) -> Result<Vec<Message>> {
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
        msgs.push(msg::drive_would_be_free(image, side, free));
        return Ok(msgs);
    }
    *img.side_mut(side) = side_bytes;
    save(image, &img)?;
    msgs.push(msg::drive_free(image, side, free));
    Ok(msgs)
}

/// Files into host drive folders, such as Calc-U-1600's `S3:`: new names are created
/// upper-case, an existing file keeps its host spelling.
fn store_host(puts: &[StoreFile], dirs: &[PathBuf], force: bool, dry_run: bool) -> Result<Vec<Message>> {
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
                .map_err(|e| msg::file_replace(&path, e))?;
        }
        std::fs::write(&path, &p.bytes)
            .map_err(|e| msg::file_write(&path, e))?;
        msgs.push(p.report());
    }
    Ok(msgs)
}

/// Where `name` goes in `dir`: an existing file whose name matches it ignoring case (an
/// error without `force`), else `dir/NAME.EXT`.
pub(crate) fn host_disk_path(dir: &Path, name: &FileName, force: bool) -> Result<PathBuf> {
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
            msg::disk_protected(wanted)
        } else {
            msg::disk_exists(wanted)
        };
        bail!(msg::file_in(&e.path).because(error));
    }
    Ok(e.path)
}

/// The computers with a disk drive.
pub fn disk_computers() -> Vec<Device> {
    sharpdx::decide::COMPUTERS.into_iter().filter(|d| d.has_disk_drive()).collect()
}

/// One input file, converted for a drive.
pub struct StoreFile {
    pub input: String,
    pub name: FileName,
    /// The name is a proposal ([`DiskPutOptions::propose_name`]).
    pub proposed: bool,
    pub bytes: Vec<u8>,
    /// How it is stored: `form.tokenized`, `form.text`, `form.as-is`.
    pub what: Message,
    /// The computer it is stored for (`None` with `--raw`, or for a copy of a file the
    /// bytes don't name the computer of).
    pub device: Option<Device>,
}

impl StoreFile {
    pub(crate) fn dry_report(&self, replaces: bool) -> Message {
        let would = msg::drive_would_store(self.report());
        if replaces {
            msg::plan_replacing(would)
        } else {
            would
        }
    }

    pub(crate) fn report(&self) -> Message {
        msg::drive_stored(&self.input, self.name, self.what.clone(), self.bytes.len())
    }
}

/// Where [`prepare_store`]'s files will go.
pub(crate) struct StoreTo<'a> {
    /// The address as typed.
    pub arg: &'a str,
    /// The name for the only file.
    pub name: Option<&'a str>,
    pub label: Message,
    /// How to fix a host name that isn't 8.3.
    pub name_hint: Message,
}

/// Convert every input for a disk (floppy side or host drive) and pick its name there:
/// the address's if given (one input only), else the host name per [`transfer::disk_ext_for`].
/// Each file is stored for its own computer (step ②: `-d`, its header, clues, the setting
/// `device`); only the [`disk_computers`] have a disk drive. The decision
/// line of each is reported. A file off another drive is copied as stored.
pub(crate) fn prepare_store(
    inputs: Vec<StoreInput>,
    to: &StoreTo,
    o: &DiskPutOptions,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Vec<StoreFile>> {
    let name = to.name;
    if name.is_some() && inputs.len() > 1 {
        bail!(msg::drive_name_for_one_only(to.arg));
    }
    if name.is_some_and(Pattern::is_wildcard) {
        bail!(msg::drive_no_pattern(to.arg));
    }
    if let Some(d) = o.device {
        location::require_drive(d)?;
    }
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
                    proposed: false,
                    device: disk_file_device(&f.bytes, o.device),
                    what: describe_put(PutKind::AsIs),
                    bytes: f.bytes,
                }
            }
            StoreInput::Host(input) => convert_for_disk(&input, name, &to.name_hint, o, config, &to.label, mon)?,
        };
        if puts.iter().any(|p| p.name == put.name) {
            bail!(msg::drive_same_target(&put.input, put.name));
        }
        puts.push(put);
    }
    Ok(puts)
}

fn convert_for_disk(
    input: &str,
    name: Option<&str>,
    name_hint: &Message,
    o: &DiskPutOptions,
    config: &Config,
    target: &Message,
    mon: &mut dyn Monitor,
) -> Result<StoreFile> {
    if crate::asm::is_source(input) && !o.raw {
        if o.format == Some(Format::Binary) {
            return assemble_for_disk(input, name, name_hint, o, target, mon);
        }
        if o.start_address.is_some() || o.run_address.is_some() {
            bail!(msg::drive_source_as_text(input));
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
        let d = sharpdx::decide::decide_device(&kind, &raw, o.device, &[], &disk_computers(), &[], config)
            .map_err(|e| {
                if kind.certain_device() == Some(Device::Pc1500) {
                    msg::drive_pc1500_file(&input)
                } else {
                    msg::file_in(&input).because(e)
                }
            })?;
        mon.status(msg::decision_route(&input, kind.term(), d.term(), target.clone()));
        for line in &d.detail {
            mon.detail(line.clone());
        }
        mon.listing_warnings(kind.content, &raw, d.device);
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
        .with_context(|| msg::file_in(&input))?;
    let (name, proposed) = match name {
        Some(n) => (FileName::parse(n)?, false),
        None => default_disk_name(&input, out.kind, &out.bytes, name_hint, o.propose_name)?,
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
        mon.note(msg::drive_basic_extension(name));
    }
    Ok(StoreFile {
        input,
        name,
        proposed,
        what: describe_put(out.kind),
        bytes: out.bytes,
        device: decision,
    })
}

/// An assembly source with `-f binary`: its program as the ROM saves it (`SAVE M`, `BSAVE`).
fn assemble_for_disk(
    input: &str,
    name: Option<&str>,
    name_hint: &Message,
    o: &DiskPutOptions,
    target: &Message,
    mon: &mut dyn Monitor,
) -> Result<StoreFile> {
    let options = crate::asm::AsmOptions {
        include_dirs: o.include_dirs.clone(),
        name: None,
        start_address: o.start_address,
        run_address: o.run_address,
        target: o.device,
    };
    let (bytes, device) = crate::asm::for_drive(input, &options, mon)?;
    let computer = sharpdx::decide::computer_name(device);
    let device_why = msg::device_from_source(computer);
    mon.status(msg::decision_route(input, msg::kind_assembly(), device_why, target.clone()));
    let (name, proposed) = match name {
        Some(n) => (FileName::parse(n)?, false),
        None => {
            let program = Path::new(input).with_extension(sharpdx::filename::MACHINE_EXT);
            default_disk_name(&program.to_string_lossy(), PutKind::AsIs, &bytes, name_hint, o.propose_name)?
        }
    };
    Ok(StoreFile {
        input: input.to_string(),
        name,
        proposed,
        bytes,
        what: msg::form_assembled(),
        device: Some(device),
    })
}

pub(crate) fn describe_put(kind: PutKind) -> Message {
    match kind {
        PutKind::AsIs => msg::form_as_is(),
        PutKind::TokenizedBasic => msg::form_tokenized(),
        PutKind::AsciiListing => msg::form_ascii_listing(),
        PutKind::MachineWrapped => msg::form_machine_wrapped(),
        PutKind::Text => msg::form_text(),
        PutKind::Raw => msg::form_raw(),
        PutKind::Reserve | PutKind::Variables => msg::form_pc1500_data(),
    }
}

/// Host stem upper-cased, plus [`transfer::disk_ext_for`].
/// Whether it is a proposal, because that isn't 8.3, comes with it.
pub(crate) fn default_disk_name(input: &str, kind: PutKind, bytes: &[u8], hint: &Message, propose: bool) -> Result<(FileName, bool)> {
    let p = Path::new(input);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let host_ext = p.extension().and_then(|s| s.to_str());
    let ext = transfer::disk_ext_for(kind, bytes, host_ext);
    let name = if ext.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}.{ext}")
    };
    match FileName::parse(&name) {
        Ok(n) => Ok((n, false)),
        Err(_) if propose => Ok((FileName::propose(&name), true)),
        Err(e) => Err(msg::drive_name_unusable(input, e, hint.clone()).into()),
    }
}

// ── for a file manager ──────────────────────────────────────────────────

/// What a list of a drive's files shows before any of them is read.
#[derive(Debug, Default)]
pub struct Listing {
    pub files: Vec<ListedFile>,
    /// Of a host drive: the files whose name is not 8.3, which the pocket computer can't see.
    pub unreadable: Vec<String>,
    /// Of a floppy side: its free bytes and the name of the disk.
    pub free_bytes: Option<u64>,
    pub disk_name: Option<String>,
    /// `false`: a floppy side the pocket computer has to format first.
    pub formatted: bool,
}

#[derive(Clone, Debug)]
pub struct ListedFile {
    pub name: String,
    pub size: u64,
    pub protected: bool,
}

impl From<&DirEntry> for ListedFile {
    fn from(e: &DirEntry) -> ListedFile {
        ListedFile { name: e.name.to_string(), size: e.size.into(), protected: e.is_protected() }
    }
}

/// The files on a floppy side (`<image>:<side>:`) or a host drive.
pub fn list(target: &str, config: &Config) -> Result<Listing> {
    let addr = location::parse(target)?.ok_or_else(|| msg::drive_not_a_drive(target))?;
    let mut l = Listing { formatted: true, ..Listing::default() };
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(target)?;
            let img = load(image)?;
            l.disk_name = Some(img.disk_name.clone());
            match Volume::open_floppy_side(img.side(side)) {
                Ok(vol) => {
                    l.free_bytes = Some(vol.free_bytes() as u64);
                    l.files = vol
                        .list()
                        .iter()
                        .map(ListedFile::from)
                        .collect();
                }
                Err(e) if e.code() == Code::DiskNotFormatted => l.formatted = false,
                Err(e) => return Err(e),
            }
        }
        Drive::Host(folder) => {
            let dir = location::host_to_read(folder, None, config)?;
            l.unreadable = unreadable_names(&dir)?;
            for e in host_entries(&dir, None)? {
                l.files.push(ListedFile {
                    name: e.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    size: e.meta.len(),
                    protected: e.meta.permissions().readonly(),
                });
            }
        }
    }
    Ok(l)
}

/// Rename a file on a floppy side (`<image>:<side>:NAME`).
pub fn rename(target: &str, to: &str) -> Result<Message> {
    let addr = location::parse(target)?.ok_or_else(|| msg::drive_not_a_file(target))?;
    let Drive::Floppy { image, .. } = &addr.drive else {
        bail!(msg::drive_not_a_file(target));
    };
    let side = addr.require_side(target)?;
    let from = FileName::parse(addr.require_name(target, msg::drive_name_or_pattern())?)?;
    let to = FileName::parse(to)?;
    let mut img = load(image)?;
    let mut bytes = img.side(side).to_vec();
    let mut vol = Volume::open_floppy_side(&mut bytes[..])?;
    let entry = vol.find(&from).ok_or_else(|| msg::disk_not_found(from))?;
    vol.rename(&entry, &to)?;
    *img.side_mut(side) = bytes;
    save(image, &img)?;
    Ok(msg::drive_renamed(from, to))
}

/// A new floppy image with both sides formatted; never over a file that is there.
pub fn create(image: &Path) -> Result<Message> {
    let file = image.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let stem = file.len().saturating_sub(floppy_image::FILE_SUFFIX.len());
    let name = match file.get(stem..) {
        Some(end) if stem > 0 && end.eq_ignore_ascii_case(floppy_image::FILE_SUFFIX) => &file[..stem],
        _ => bail!(msg::drive_not_an_image_name(image)),
    };
    if image.exists() {
        bail!(msg::file_exists(image));
    }
    let mut side = vec![0; floppy_image::SIDE_SIZE];
    sharpdx::diskfs::format_floppy_side(&mut side)?;
    let img = FloppyImage {
        disk_name: name.to_string(),
        description: String::new(),
        insert_notice: String::new(),
        is_template: false,
        saved: None,
        sides: [side.clone(), side],
    };
    save(image, &img)?;
    Ok(msg::drive_created(image))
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
) -> Result<Vec<Message>> {
    // Group by image so that each image is read and written once.
    let mut by_image: BTreeMap<PathBuf, Vec<(String, Side, String)>> = BTreeMap::new();
    let mut msgs = Vec::new();
    for t in targets {
        let addr = location::parse(t)?.ok_or_else(|| {
            msg::drive_not_a_file(t)
        })?;
        let name = addr.require_name(t, msg::drive_files_to_delete())?.to_string();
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
                        bail!(msg::file_in(&e.path).because(msg::disk_protected(e.name)));
                    }
                    if !dry_run {
                        std::fs::remove_file(&e.path).map_err(|why| msg::file_delete(&e.path, why))?;
                    }
                    mon.note(msg::drive_freed(e.name, e.meta.len()));
                    msgs.push(if dry_run {
                        msg::drive_would_delete(e.name, &dir)
                    } else {
                        msg::drive_deleted(e.name, &dir)
                    });
                }
            }
        }
    }

    for (image, items) in by_image {
        let mut img = load(&image)?;
        for (arg, side, name) in items {
            let mut bytes = img.side(side).to_vec();
            let mut vol = Volume::open_floppy_side(&mut bytes[..])?;
            let entries = vol.matching(&name).with_context(|| msg::file_in(&arg))?;
            for e in &entries {
                vol.delete(e, force)?;
                mon.note(msg::drive_freed(e.name, e.size));
                msgs.push(if dry_run {
                    msg::drive_would_delete_side(e.name, &image, side)
                } else {
                    msg::drive_deleted_side(e.name, &image, side)
                });
            }
            *img.side_mut(side) = bytes;
        }
        if !dry_run {
            save(&image, &img)?;
        }
    }
    if dry_run {
        msgs.push(msg::drive_nothing_deleted());
    }
    Ok(msgs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;

    #[test]
    fn a_new_image_is_listed_filled_and_renamed() {
        let d = std::env::temp_dir().join(format!("sde_filer_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let image = d.join("New.floppy.yaml");
        let none = Config::from_text("");
        create(&image).unwrap();
        assert_eq!(create(&image).unwrap_err().code(), Code::FileExists);
        assert_eq!(create(&d.join("x.yaml")).unwrap_err().code(), Code::DriveNotAnImageName);
        let side = format!("{}:1:", image.display());
        let l = list(&side, &none).unwrap();
        assert!(l.formatted && l.files.is_empty());
        assert_eq!(l.disk_name.as_deref(), Some("New"));
        let before = l.free_bytes.unwrap();

        std::fs::write(d.join("hi.bas"), "10 PRINT 1\n").unwrap();
        let addr = location::parse(&side).unwrap().unwrap();
        let o = DiskPutOptions {
            device: None, format: None, start_address: None, run_address: None, include_dirs: vec![], raw: false,
            propose_name: false,
        };
        let input = || vec![StoreInput::Host(d.join("hi.bas").to_string_lossy().into_owned())];
        let p = plan_store(input(), &side, &addr, &o, &none, &mut Silent).unwrap();
        let (free, takes) = p.space().unwrap().unwrap();
        assert_eq!(free, before);
        p.run(false, false).unwrap();
        assert_eq!(list(&side, &none).unwrap().free_bytes, Some((before as i64 - takes) as u64));
        // Replaced by itself it takes nothing more.
        let p = plan_store(input(), &side, &addr, &o, &none, &mut Silent).unwrap();
        assert_eq!(p.space().unwrap().unwrap().1, 0);

        rename(&format!("{side}HI.BAS"), "ho.bas").unwrap();
        let names: Vec<_> = list(&side, &none).unwrap().files.into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["HO.BAS"]);
        assert_eq!(rename(&format!("{side}HI.BAS"), "X").unwrap_err().code(), Code::DiskNotFound);
        assert!(rename(&format!("{side}HO.BAS"), "much-too-long.bas").is_err());

        // A host drive: what the pocket computer can't see.
        std::fs::write(d.join("long-name.bas"), "10 CLS\n").unwrap();
        let l = list(&format!("host:{}:", d.display()), &none).unwrap();
        assert_eq!(l.unreadable, ["New.floppy.yaml", "long-name.bas"]);
        assert_eq!(l.files.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn run_store(
        inputs: Vec<StoreInput>,
        arg: &str,
        addr: &DiskAddr,
        o: &DiskPutOptions,
        force: bool,
        config: &Config,
    ) -> Result<Vec<Message>> {
        plan_store(inputs, arg, addr, o, config, &mut Silent)?.run(force, false)
    }

    /// A CE-140F file is the PC-1403's or the PC-1460's: `-d` says whose, unless its words do.
    #[test]
    fn whose_disk_file() {
        use sharpdx::pc1403::{disk::build_basic_for, tape::Series};
        let file = |token: u8| build_basic_for(Series::New, &[0, 10, 2, token, 13]);
        let common = file(0xD8);
        assert_eq!(disk_file_device(&common, None), Some(Device::Pc1403));
        assert_eq!(disk_file_device(&common, Some(Device::Pc1460)), Some(Device::Pc1460));
        assert_eq!(disk_file_device(&common, Some(Device::Pc1600)), Some(Device::Pc1403));
        // TEXT is a word of the PC-1460 alone.
        assert_eq!(disk_file_device(&file(0xED), Some(Device::Pc1403)), Some(Device::Pc1460));
        assert_eq!(disk_file_device(b"text", Some(Device::Pc1460)), None);

        let plan = |device| {
            let f = DiskFile { name: FileName::parse("P.BAS").unwrap(), bytes: common.clone() };
            let o = DiskGetOptions { device, format: None, tape: None, raw: false, eol: LineEnding::Lf };
            plan_off(&f, &Dest::Dir("out".into()), &o, &mut Silent).unwrap().writes[0].device
        };
        assert_eq!(plan(None), Some(Device::Pc1403));
        assert_eq!(plan(Some(Device::Pc1460)), Some(Device::Pc1460));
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
            propose_name: false,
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
        assert!(e.has(Code::DiskExists), "{e}");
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
        assert_eq!((files[0].name.to_string(), &files[0].kind), ("PROG.BAS".into(), &Some(msg::dir_listing())));
        run_del(&[format!("{arg}*.BAS")], false, false, &mut Silent, None, &config).unwrap();
        assert_eq!(std::fs::read_dir(&s3).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
