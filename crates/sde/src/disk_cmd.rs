//! `dir`, `del`, and `convert` onto and off a floppy side or a host drive: files as the
//! pocket computer saves them, on a Calc-U floppy image (`<image>.floppy.yaml:<side>:`) or in
//! a folder an emulator uses as a drive (`host:<folder>:`); addresses in [`crate::location`].
//!
//! Glue only: the container is [`sharpdx::floppy_image`], the filesystem [`sharpdx::diskfs`],
//! and every conversion [`sharpdx::transfer`] — the same rules serial `get`/`put` use.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::location::{self, DiskAddr, Drive};
use crate::paths::Dest;
use crate::verbosity::narrate;
use sharpdx::config::Config;
use sharpdx::detokenize::LineEnding;
use sharpdx::diskfs::{DirEntry, DiskError, DosTimestamp, FileName, Pattern, Volume};
use sharpdx::floppy_image::{self, FloppyImage, Side, FILE_SUFFIX};
use sharpdx::header::{self, FileType};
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

/// A file's modification time as a directory time stamp (local time).
fn host_timestamp(meta: &std::fs::Metadata) -> DosTimestamp {
    use chrono::{Datelike, Timelike};
    match meta.modified() {
        Ok(t) => {
            let t: chrono::DateTime<chrono::Local> = t.into();
            DosTimestamp::new(
                t.month() as u8,
                t.day() as u8,
                t.hour() as u8,
                t.minute() as u8,
                t.second() as u8,
            )
        }
        Err(_) => DosTimestamp::default(),
    }
}

// ── dir ─────────────────────────────────────────────────────────────────

/// `sde dir <image>[:<side>:[<pattern>]]` and `sde dir host:[<folder>:][<pattern>]`.
pub fn run_dir(target: &str, typed: Option<Device>, config: &Config) -> Result<String> {
    let addr = location::parse(target)?.ok_or_else(|| {
        anyhow::anyhow!(
            "{target}: not a floppy image or a host drive (<file>{FILE_SUFFIX}[:<side>:] or host:<folder>:)"
        )
    })?;
    let pattern = addr.name.as_deref().map(Pattern::parse).transpose()?;
    match &addr.drive {
        Drive::Floppy { image, side } => dir_floppy(image, *side, pattern.as_ref()),
        Drive::Host(folder) => {
            let dir = location::host_to_read(folder, typed, config)?;
            let entries = host_entries(&dir, pattern.as_ref())?;
            let mut out = format!("Host drive {}\n", dir.display());
            for e in &entries {
                let kind = match std::fs::read(&e.path) {
                    Ok(bytes) => describe_kind(transfer::classify_disk_file(&bytes)),
                    Err(err) => format!("? ({err})"),
                };
                let protected = if e.meta.permissions().readonly() { 'P' } else { '-' };
                out.push_str(&format!(
                    "  {:<12} {:>6}  {}  {protected}--  {kind}\n",
                    e.name.to_string(),
                    e.meta.len(),
                    host_timestamp(&e.meta),
                ));
            }
            out.push_str(&format!(
                "  {} file{}",
                entries.len(),
                if entries.len() == 1 { "" } else { "s" }
            ));
            Ok(out)
        }
    }
}

fn dir_floppy(image: &Path, side: Option<Side>, pattern: Option<&Pattern>) -> Result<String> {
    let img = load(image)?;
    let sides: Vec<Side> = match side {
        Some(s) => vec![s],
        None => Side::BOTH.to_vec(),
    };
    let mut out = String::new();
    for (i, side) in sides.into_iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "Disk \"{}\" ({}), side {side}\n",
            img.disk_name,
            image.display()
        ));
        let vol = match Volume::open_floppy_side(img.side(side)) {
            Ok(v) => v,
            Err(DiskError::NotFormatted) => {
                out.push_str("  not formatted\n");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let entries: Vec<DirEntry> = match pattern {
            Some(p) => vol.glob(p),
            None => vol.list(),
        };
        for e in &entries {
            let kind = match vol.read(e) {
                Ok(bytes) => describe_kind(transfer::classify_disk_file(&bytes)),
                Err(err) => format!("? ({err})"),
            };
            out.push_str(&format!(
                "  {:<12} {:>6}  {}  {}  {}\n",
                e.name.to_string(),
                e.size,
                e.timestamp(),
                e.attr_letters(),
                kind
            ));
        }
        out.push_str(&format!(
            "  {} file{}, {} bytes free\n",
            entries.len(),
            if entries.len() == 1 { "" } else { "s" },
            vol.free_bytes()
        ));
    }
    Ok(out.trim_end().to_string())
}

fn describe_kind(kind: DiskFileKind) -> String {
    match kind {
        DiskFileKind::Basic { .. } => "BASIC".into(),
        DiskFileKind::Machine { load, run, .. } => {
            if !transfer::is_autorun(run) {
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
    verbose: bool,
) -> Result<Vec<DiskFile>> {
    let name = addr.require_name(arg, "file name or a pattern")?;
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(arg)?;
            let img = load(image)?;
            let vol = Volume::open_floppy_side(img.side(side))?;
            let mut files = Vec::new();
            for e in vol.matching(name)? {
                narrate(verbose, format!("{}: {} bytes on disk", e.name, e.size));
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
                narrate(
                    verbose,
                    format!("{}: {} bytes on the host drive", e.name, bytes.len()),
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
    pub verbose: bool,
}

/// The computer a disk file is for, when its bytes say so.
fn disk_file_device(stored: &[u8]) -> Option<Device> {
    sharpdx::pc1403::disk::series(stored)
        .map(|s| s.device())
        .or_else(|| header::find(stored).filter(|h| h.offset == 0).map(|h| h.device))
}

/// One file taken off a drive, written to `dest` as `get` writes a received file.
pub fn write_off(file: &DiskFile, dest: &Dest, o: &DiskGetOptions) -> Result<String> {
    let name = &file.name;
    let stored = &file.bytes[..];
    let stored_device = disk_file_device(stored);
    let device = stored_device.or(o.device);
    if let Some(tape) = &o.tape {
        let device = device.unwrap_or(Device::Pc1600);
        let data = sharpdx::pc1403::disk::tape_form(stored);
        let files = crate::wav_cmd::tape_files_from(&data, &name.stem(), device, None, None, tape)
            .with_context(|| name.to_string())?;
        let path = dest.path(&format!("{}.wav", name.stem()), "wav");
        return crate::wav_cmd::write_tape(&files, &path, tape, false, o.verbose);
    }
    let (bytes, host_name, what) = if o.raw {
        (stored.to_vec(), name.to_string(), "unchanged".to_string())
    } else if matches!(
        device,
        Some(Device::Pc1403 | Device::Pc1360 | Device::Pc1360K)
    ) && stored_device.is_none()
    {
        pc1403_text(name, stored, o, device.expect("checked"))?
    } else {
        let spec = GetSpec {
            format: o.format,
            skip_header: false,
            eol: o.eol,
        };
        let x = transfer::extract(stored, &spec).with_context(|| name.to_string())?;
        for note in &x.notes {
            eprintln!("WARNING: {name}: {note}");
        }
        let host = host_name_for(name, &x);
        (x.bytes, host, x.content.describe().to_string())
    };
    let path = dest.path(&host_name, "");
    crate::paths::write_got_file(&name.to_string(), &path, &bytes, &what, false)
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
    let listing = sharpdx::detect::detect(text.as_bytes()) == sharpdx::detect::Content::AsciiBasic;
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
    let file_type = x.header.as_ref().map(|h| h.file_type);
    let ext = match file_type {
        _ if matches!(
            x.content,
            sharpdx::detect::Content::Pc1403Basic | sharpdx::detect::Content::Pc1360Basic
        ) =>
        {
            x.ext.to_string()
        }
        _ if matches!(
            x.content,
            sharpdx::detect::Content::Pc1403Machine | sharpdx::detect::Content::Pc1360Machine
        ) && name.ext().is_empty() =>
        {
            x.ext.to_string()
        }
        Some(FileType::Basic) => x.ext.to_string(),
        None if x.content == sharpdx::detect::Content::AsciiBasic => x.ext.to_string(),
        Some(FileType::Machine) if name.ext().is_empty() => {
            sharpdx::filename::MACHINE_EXT.to_string()
        }
        _ => name.ext(),
    };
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
    pub raw: bool,
    pub force: bool,
    pub verbose: bool,
}

/// `sde convert <input>... <image>:<side>:[NAME]` or `… host:[<folder>:][NAME]`.
pub fn run_store(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &DiskAddr,
    o: &DiskPutOptions,
    config: &Config,
) -> Result<String> {
    if addr.name.is_some() && inputs.len() > 1 {
        bail!("{arg}: a file name on the drive can only be given for a single input file");
    }
    if let Some(n) = &addr.name {
        if Pattern::is_wildcard(n) {
            bail!("{arg}: a name to write to takes no pattern");
        }
    }
    let target = describe_drive(arg, addr);
    match &addr.drive {
        Drive::Floppy { image, .. } => {
            let side = addr.require_side(arg)?;
            let hint = "give it a name on the disk after the side, e.g. <image>:0:NAME.EXT";
            let puts = prepare_disk_puts(inputs, addr.name.as_deref(), hint, o, config, &target)?;
            store_floppy(&puts, image, side, o.force)
        }
        Drive::Host(folder) => {
            let hint = "rename it to an 8.3 name (NAME.EXT) first";
            let puts = prepare_disk_puts(inputs, addr.name.as_deref(), hint, o, config, &target)?;
            // Every folder first, so that a missing one writes nothing.
            let mut dirs = Vec::new();
            for p in &puts {
                dirs.push(match folder {
                    Some(f) if f.is_dir() => f.clone(),
                    Some(f) => bail!("{}: no such folder", f.display()),
                    None => match p.device.or(o.device) {
                        Some(d) => location::default_host_for(d, config)?,
                        None => location::default_host_to_read(None, config)?,
                    },
                });
            }
            store_host(&puts, &dirs, o.force)
        }
    }
}

fn store_floppy(puts: &[DiskPut], image: &Path, side: Side, force: bool) -> Result<String> {
    let mut img = load(image)?;
    let mut side_bytes = img.side(side).to_vec();
    let mut vol = Volume::open_floppy_side(&mut side_bytes[..])?;
    let ts = now_timestamp();
    let mut msgs = Vec::new();
    for p in puts {
        // The CE-140F has no clock: the PC-1403's and PC-1360's files carry no time stamp.
        let ts = if matches!(
            p.device,
            Some(Device::Pc1403 | Device::Pc1360 | Device::Pc1360K)
        ) {
            DosTimestamp::default()
        } else {
            ts
        };
        vol.write(&p.name, &p.out.bytes, ts, force)?;
        msgs.push(p.report());
    }
    let free = vol.free_bytes();
    *img.side_mut(side) = side_bytes;
    save(image, &img)?;
    msgs.push(format!("{} side {side}: {free} bytes free", image.display()));
    Ok(msgs.join("\n"))
}

/// Files into host drive folders, such as Calc-U-1600's `S3:`: new names are created
/// upper-case, an existing file keeps its host spelling.
fn store_host(puts: &[DiskPut], dirs: &[PathBuf], force: bool) -> Result<String> {
    let mut msgs = Vec::new();
    for (p, dir) in puts.iter().zip(dirs) {
        let path = host_disk_path(dir, &p.name, force)?;
        if path.exists() {
            // --force replaces a write-protected file too, as on a floppy.
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot replace {}", path.display()))?;
        }
        std::fs::write(&path, &p.out.bytes)
            .with_context(|| format!("cannot write {}", path.display()))?;
        msgs.push(p.report());
    }
    Ok(msgs.join("\n"))
}

/// Where `name` goes in `dir`: an existing file whose name matches it ignoring case (an
/// error without `force`), else `dir/NAME.EXT`.
fn host_disk_path(dir: &Path, name: &FileName, force: bool) -> Result<PathBuf> {
    let wanted = name.to_string();
    let mut existing: Option<PathBuf> = None;
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(n) = file_name.to_str() else {
            continue;
        };
        if n.eq_ignore_ascii_case(&wanted) && entry.file_type()?.is_file() {
            // The exact upper-case spelling wins, as on Calc-U-1600's host drive.
            if existing.is_none() || n == wanted {
                existing = Some(entry.path());
            }
        }
    }
    let Some(path) = existing else {
        return Ok(dir.join(wanted));
    };
    if !force {
        let protected = std::fs::metadata(&path)?.permissions().readonly();
        let e = if protected {
            DiskError::Protected(wanted)
        } else {
            DiskError::Exists(wanted)
        };
        return Err(anyhow::Error::from(e).context(path.display().to_string()));
    }
    Ok(path)
}

/// One input file, converted for a disk.
struct DiskPut {
    input: String,
    name: FileName,
    out: transfer::PutBytes,
    /// The computer it was stored for (`None` with `--raw`, or for a copy of a file the
    /// bytes don't name the computer of).
    device: Option<Device>,
}

impl DiskPut {
    fn report(&self) -> String {
        format!(
            "{} -> {} ({}, {} bytes)",
            self.input,
            self.name,
            describe_put(self.out.kind),
            self.out.bytes.len()
        )
    }
}

/// Convert every input for a disk (floppy side or host drive) and pick its name there:
/// `name` if given (one input only), else the host name per [`transfer::disk_ext_for`].
/// Each file is stored for its own computer (step ②: `-d`, its header, clues, the setting
/// `device`); only the PC-1600, the PC-1403 and the PC-1360 have a disk drive. The decision
/// line of each goes to stderr. A file off another drive is copied as stored. `name_hint`
/// says how to fix a host name that isn't 8.3.
fn prepare_disk_puts(
    inputs: Vec<StoreInput>,
    name: Option<&str>,
    name_hint: &str,
    o: &DiskPutOptions,
    config: &Config,
    target: &str,
) -> Result<Vec<DiskPut>> {
    const DISK_COMPUTERS: [Device; 3] = [Device::Pc1600, Device::Pc1403, Device::Pc1360];
    if let Some(d) = o.device.filter(|d| location::host_key(*d).is_none()) {
        bail!(
            "the {} has no disk drive: floppy images and host drives are for the PC-1600, the PC-1403 and the PC-1360",
            sharpdx::decide::computer_name(d)
        );
    }
    let mut puts: Vec<DiskPut> = Vec::new();
    for input in inputs {
        let put = match input {
            StoreInput::Disk(f) => {
                let label = f.name.to_string();
                let name = match name {
                    Some(n) => FileName::parse(n)?,
                    None => f.name,
                };
                DiskPut {
                    input: label,
                    name,
                    device: disk_file_device(&f.bytes),
                    out: transfer::PutBytes {
                        kind: PutKind::AsIs,
                        header_len: 0,
                        bytes: f.bytes,
                    },
                }
            }
            StoreInput::Host(input) => convert_for_disk(&input, name, name_hint, o, config, target, &DISK_COMPUTERS)?,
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
    computers: &[Device],
) -> Result<DiskPut> {
    let (raw, tape_name) = crate::wav_cmd::read_put_input(input, o.verbose)?;
    let from_tape = tape_name.is_some();
    let input = tape_name.unwrap_or_else(|| input.to_string());
    let h = header::find(&raw);
    let kind = sharpdx::decide::kind_of((!from_tape).then(|| Path::new(&input)), &raw, config);
    let decision = if o.raw {
        None
    } else {
        let d = sharpdx::decide::decide_device(&kind, &raw, o.device, &[], computers, &[], config)
            .map_err(|e| {
                if kind.certain_device() == Some(Device::Pc1500) {
                    anyhow::anyhow!("{input}: a PC-1500 file; the PC-1500 has no disk drive")
                } else {
                    e.context(input.clone())
                }
            })?;
        eprintln!("{input}: {} → {} → {target}", kind.describe(), d.describe());
        for line in &d.detail {
            narrate(o.verbose, format!("  {line}"));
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
        narrate(
            o.verbose,
            format!("{name} holds tokenized BASIC; BASIC is .BAS in both forms"),
        );
    }
    Ok(DiskPut {
        input,
        name,
        out,
        device: decision,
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

fn now_timestamp() -> DosTimestamp {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    DosTimestamp::new(
        now.month() as u8,
        now.day() as u8,
        now.hour() as u8,
        now.minute() as u8,
        now.second() as u8,
    )
}

// ── del ─────────────────────────────────────────────────────────────────

/// `sde del <image>:<side>:<name|pattern>...` and `sde del host:[<folder>:]<name|pattern>...`
/// — several targets, several drives.
pub fn run_del(
    targets: &[String],
    force: bool,
    dry_run: bool,
    verbose: bool,
    typed: Option<Device>,
    config: &Config,
) -> Result<String> {
    // Group by image (keeping order) so each image is read and written once.
    let mut by_image: BTreeMap<PathBuf, Vec<(String, Side, String)>> = BTreeMap::new();
    let mut msgs = Vec::new();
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
                    narrate(verbose, format!("{}: freed {} bytes", e.name, e.meta.len()));
                    let verb = if dry_run { "Would delete" } else { "Deleted" };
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
                narrate(verbose, format!("{}: freed {} bytes", e.name, e.size));
                msgs.push(format!(
                    "{} {} from {} side {side}",
                    if dry_run { "Would delete" } else { "Deleted" },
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
        let o = |format, force| DiskPutOptions {
            device: None,
            format,
            start_address: None,
            run_address: None,
            raw: false,
            force,
            verbose: false,
        };
        let config = Config::from_text("");

        // A new file is tokenized, upper-case.
        run_store(input(), &arg, &addr, &o(None, false), &config).unwrap();
        let stored = std::fs::read(s3.join("PROG.BAS")).unwrap();
        assert!(matches!(
            transfer::classify_disk_file(&stored),
            DiskFileKind::Basic { .. }
        ));

        // An existing file (any case) needs --force and keeps its host spelling.
        std::fs::rename(s3.join("PROG.BAS"), s3.join("prog.bas")).unwrap();
        let e = run_store(input(), &arg, &addr, &o(None, false), &config).unwrap_err();
        assert!(
            matches!(e.downcast_ref::<DiskError>(), Some(DiskError::Exists(_))),
            "{e:#}"
        );
        run_store(input(), &arg, &addr, &o(Some(Format::Ascii), true), &config).unwrap();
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
        let listing = run_dir(&arg, None, &config).unwrap();
        assert!(listing.contains("PROG.BAS") && listing.contains("1 file"), "{listing}");
        run_del(&[format!("{arg}*.BAS")], false, false, false, None, &config).unwrap();
        assert_eq!(std::fs::read_dir(&s3).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
