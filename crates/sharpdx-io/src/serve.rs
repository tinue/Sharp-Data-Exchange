//! The disks the Sharp Pocket Interface gives a pocket computer: host drives and floppy
//! sides, and the interface's requests for their files (Specification, §6.4, in
//! Sharp-Data-Exchange-Hardware). [`crate::interface::drive`] is the connection.
//!
//! Such a disk holds files as the pocket computer saves them, and every byte passes as it
//! is. `convert` brings files onto it and off it.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sharpdx::config::Config;
use sharpdx::diskfs::{DosTimestamp, FileName, Volume};
use sharpdx::floppy_image::Side;
use sharpdx::registry::Device;
use sharpdx::{bail, msg, Code, Error, Result};

use crate::disk_cmd;
use crate::location::{self, Drive};
use crate::monitor::{Event, Monitor};

const LIST: u8 = 0x20;
const OPEN: u8 = 0x21;
const READ: u8 = 0x22;
const CREATE: u8 = 0x23;
const WRITE: u8 = 0x24;
const COMMIT: u8 = 0x25;
const CLOSE: u8 = 0x26;
const DELETE: u8 = 0x27;
const RENAME: u8 = 0x28;
const PROTECT: u8 = 0x29;
const FREE: u8 = 0x2A;

// Status codes: the CE-140F's.
const NOT_FOUND: u8 = 0x10;
const EXISTS: u8 = 0x11;
const PROTECTED: u8 = 0x12;
const FULL: u8 = 0x13;
const NO_DISK: u8 = 0x15;
const BAD_NAME: u8 = 0x17;
const UNKNOWN: u8 = 0x19;
const FAILED: u8 = 0x1D;
const NOT_FORMATTED: u8 = 0x1F;

/// The end of a text file.
const EOF: u8 = 0x1A;
/// What `DSKF` can show at most; a folder has no size of its own.
const MOST_FREE: u32 = 0xFF_FFFF;
/// The longest file a drive command can speak of.
const MOST_BYTES: usize = 0xFF_FFFF;
const MOST_IN_REPLY: usize = 511;
const ENTRY: usize = 12;

/// What is in a drive.
#[derive(Debug)]
pub struct Disk {
    /// Where it is: the full path, for a floppy image with its side.
    pub label: String,
    place: Place,
}

#[derive(Debug)]
enum Place {
    Floppy { image: PathBuf, side: Side },
    Folder(PathBuf),
    /// The temporary disk of a `put` or `get`.
    Memory(RefCell<BTreeMap<[u8; 11], Stored>>),
}

#[derive(Debug, Default)]
struct Stored {
    bytes: Vec<u8>,
    protected: bool,
}

struct Entry {
    name: FileName,
    protected: bool,
}

impl Disk {
    /// `host:<folder>:`, `host:` (the setting `host.ce140f`) or `<image>.floppy.yaml:<side>:`.
    pub fn at(arg: &str, config: &Config) -> Result<Disk> {
        let addr = location::parse(arg)?.filter(|a| a.name.is_none()).ok_or_else(|| msg::drive_not_a_drive(arg))?;
        let place = match &addr.drive {
            Drive::Floppy { image, .. } => {
                let side = addr.require_side(arg)?;
                Volume::open_floppy_side(disk_cmd::load(image)?.side(side))?;
                Place::Floppy { image: image.clone(), side }
            }
            Drive::Host(folder) => Place::Folder(location::host_to_read(folder, Some(Device::Pc1403), config)?),
        };
        let label = match &place {
            Place::Floppy { image, side } => format!("{}:{side}:", full(image)),
            Place::Folder(dir) => full(dir),
            Place::Memory(_) => String::new(),
        };
        Ok(Disk { label, place })
    }

    /// A temporary disk with these files.
    pub(crate) fn temporary(files: &[(FileName, &[u8])]) -> Disk {
        let stored = |bytes: &[u8]| Stored { bytes: bytes.to_vec(), protected: false };
        let files = files.iter().map(|(name, bytes)| (name.raw(), stored(bytes))).collect();
        Disk { label: String::new(), place: Place::Memory(RefCell::new(files)) }
    }

    fn list(&self) -> Result<Vec<Entry>> {
        let mut files: Vec<Entry> = match &self.place {
            Place::Floppy { image, side } => {
                let img = disk_cmd::load(image)?;
                let vol = Volume::open_floppy_side(img.side(*side))?;
                vol.list().iter().map(|e| Entry { name: e.name, protected: e.is_protected() }).collect()
            }
            Place::Folder(dir) => disk_cmd::host_entries(dir, None)?
                .iter()
                .map(|e| Entry { name: e.name, protected: e.meta.permissions().readonly() })
                .collect(),
            Place::Memory(files) => files
                .borrow()
                .iter()
                .map(|(raw, f)| Entry { name: FileName::from_raw(raw), protected: f.protected })
                .collect(),
        };
        files.sort_by_key(|e| e.name.raw());
        // hello.bas and HELLO.BAS are one name to the pocket computer.
        files.dedup_by_key(|e| e.name);
        Ok(files)
    }

    fn find(&self, name: &FileName) -> Result<Entry> {
        let found = self.list()?.into_iter().find(|e| e.name == *name);
        found.ok_or_else(|| msg::disk_not_found(name).into())
    }

    pub(crate) fn read(&self, name: &FileName) -> Result<Vec<u8>> {
        match &self.place {
            Place::Memory(files) => {
                let files = files.borrow();
                Ok(files.get(&name.raw()).ok_or_else(|| msg::disk_not_found(name))?.bytes.clone())
            }
            Place::Floppy { image, side } => {
                let img = disk_cmd::load(image)?;
                let vol = Volume::open_floppy_side(img.side(*side))?;
                let entry = vol.find(name).ok_or_else(|| msg::disk_not_found(name))?;
                vol.read(&entry)
            }
            Place::Folder(dir) => {
                self.find(name)?;
                let path = disk_cmd::host_disk_path(dir, name, true)?;
                std::fs::read(&path).map_err(|e| msg::file_read(&path, e).into())
            }
        }
    }

    /// Put a complete file in place, over an old one that isn't protected.
    fn write(&self, name: &FileName, bytes: &[u8]) -> Result<()> {
        self.check_writable(name)?;
        match &self.place {
            // The CE-140F has no clock.
            Place::Floppy { .. } => {
                self.change_floppy(|vol| vol.write(name, bytes, DosTimestamp::default(), true).map(drop))
            }
            Place::Memory(files) => {
                files.borrow_mut().insert(name.raw(), Stored { bytes: bytes.to_vec(), protected: false });
                Ok(())
            }
            Place::Folder(dir) => replace_file(&disk_cmd::host_disk_path(dir, name, true)?, bytes),
        }
    }

    fn check_writable(&self, name: &FileName) -> Result<()> {
        if self.list()?.iter().any(|e| e.name == *name && e.protected) {
            bail!(msg::disk_protected(name));
        }
        Ok(())
    }

    fn delete(&self, name: &FileName) -> Result<()> {
        self.find(name)?;
        self.check_writable(name)?;
        match &self.place {
            Place::Floppy { .. } => self.change_floppy(|vol| {
                let entry = vol.find(name).ok_or_else(|| msg::disk_not_found(name))?;
                vol.delete(&entry, false)
            }),
            Place::Folder(dir) => {
                let path = disk_cmd::host_disk_path(dir, name, true)?;
                std::fs::remove_file(&path).map_err(|e| msg::file_write(&path, e).into())
            }
            Place::Memory(files) => {
                files.borrow_mut().remove(&name.raw());
                Ok(())
            }
        }
    }

    fn rename(&self, from: &FileName, to: &FileName) -> Result<()> {
        self.find(from)?;
        self.check_writable(from)?;
        if from == to {
            return Ok(());
        }
        if self.list()?.iter().any(|e| e.name == *to) {
            bail!(msg::disk_exists(to));
        }
        match &self.place {
            Place::Floppy { .. } => self.change_floppy(|vol| {
                let entry = vol.find(from).ok_or_else(|| msg::disk_not_found(from))?;
                vol.rename(&entry, to).map(drop)
            }),
            Place::Folder(dir) => {
                let (old, new) = (disk_cmd::host_disk_path(dir, from, true)?, dir.join(to.to_string()));
                std::fs::rename(&old, &new).map_err(|e| msg::file_rename(&old, &new, e).into())
            }
            Place::Memory(files) => {
                let mut files = files.borrow_mut();
                let file = files.remove(&from.raw()).unwrap_or_default();
                files.insert(to.raw(), file);
                Ok(())
            }
        }
    }

    fn protect(&self, name: &FileName, on: bool) -> Result<()> {
        self.find(name)?;
        match &self.place {
            Place::Floppy { .. } => self.change_floppy(|vol| {
                let entry = vol.find(name).ok_or_else(|| msg::disk_not_found(name))?;
                vol.set_attr(&entry, u8::from(on), 1);
                Ok(())
            }),
            Place::Folder(dir) => {
                let path = disk_cmd::host_disk_path(dir, name, true)?;
                set_readonly(&path, on).map_err(|e| msg::file_write(&path, e).into())
            }
            Place::Memory(files) => {
                files.borrow_mut().entry(name.raw()).or_default().protected = on;
                Ok(())
            }
        }
    }

    fn free(&self) -> Result<u32> {
        match &self.place {
            Place::Floppy { image, side } => {
                let img = disk_cmd::load(image)?;
                Ok(Volume::open_floppy_side(img.side(*side))?.free_bytes() as u32)
            }
            Place::Folder(_) | Place::Memory(_) => Ok(MOST_FREE),
        }
    }

    fn change_floppy(&self, change: impl FnOnce(&mut Volume<&mut [u8]>) -> Result<()>) -> Result<()> {
        let Place::Floppy { image, side } = &self.place else { unreachable!("only for a floppy") };
        let mut img = disk_cmd::load(image)?;
        change(&mut Volume::open_floppy_side(&mut img.side_mut(*side)[..])?)?;
        disk_cmd::save(image, &img)
    }
}

/// Only the owner gets the right to write back, as a file has it that is made here.
fn set_readonly(path: &Path, on: bool) -> std::io::Result<()> {
    let mut p = std::fs::metadata(path)?.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.set_mode(if on { p.mode() & !0o222 } else { p.mode() | 0o200 });
    }
    #[cfg(not(unix))]
    p.set_readonly(on);
    std::fs::set_permissions(path, p)
}

/// The old file stays until the new one is complete.
fn replace_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let new = path.with_file_name(format!(".{file}.sde-{}.tmp", std::process::id()));
    let written = std::fs::write(&new, bytes).and_then(|()| std::fs::rename(&new, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&new);
        msg::file_write(path, e).into()
    })
}

enum File {
    /// As it was when it was opened; `far`: how much of it has been read.
    Read { name: FileName, bytes: Vec<u8>, far: usize },
    New { disk: Rc<Disk>, name: FileName, data: bool, bytes: Vec<u8> },
}

/// Answers the interface's requests.
pub(crate) struct Server {
    pub(crate) disks: [Option<Rc<Disk>>; 2],
    listed: [Vec<Entry>; 2],
    files: HashMap<u16, File>,
    /// For a `put` or `get`.
    pub(crate) transfer: Option<Transfer>,
}

/// Follows the one file of a `put` or `get`.
pub(crate) struct Transfer {
    direction: Direction,
    /// The file that came through.
    done: Option<FileName>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// To the pocket computer; `whole`: a program, loaded only once it is read to its end. A
    /// data file is done when it is closed.
    Put { whole: bool },
    Get,
}

/// The parts of a request's body, taken in order.
struct Body<'a>(&'a [u8]);

impl Body<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], u8> {
        let (first, rest) = self.0.split_first_chunk::<N>().ok_or(UNKNOWN)?;
        self.0 = rest;
        Ok(*first)
    }
    fn byte(&mut self) -> Result<u8, u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn handle(&mut self) -> Result<u16, u8> {
        self.take().map(u16::from_le_bytes)
    }
    fn number(&mut self) -> Result<usize, u8> {
        self.take().map(|b| u32::from_le_bytes(b) as usize)
    }
    /// Checked: it becomes part of a path.
    fn name(&mut self) -> Result<FileName, u8> {
        let raw = self.take::<11>()?;
        let name = FileName::parse(&FileName::from_raw(&raw).to_string()).map_err(|_| BAD_NAME)?;
        if name.raw() == raw { Ok(name) } else { Err(BAD_NAME) }
    }
    fn end(&self) -> Result<(), u8> {
        if self.0.is_empty() { Ok(()) } else { Err(UNKNOWN) }
    }
}

fn status_of(e: &Error) -> u8 {
    [
        (Code::DiskNotFound, NOT_FOUND),
        (Code::DiskExists, EXISTS),
        (Code::DiskProtected, PROTECTED),
        (Code::DiskFull, FULL),
        (Code::DiskDirectoryFull, FULL),
        (Code::DiskNotFormatted, NOT_FORMATTED),
    ]
    .iter()
    .find(|(code, _)| e.has(*code))
    .map_or(FAILED, |&(_, status)| status)
}

/// The status for an error. The pocket computer shows ERROR 8 for all of them, so what the
/// user can't guess is told here.
fn refuse(name: &str, e: Error, mon: &mut dyn Monitor) -> u8 {
    let status = status_of(&e);
    match status {
        FAILED => mon.warn(msg::file_about(name, e)),
        NOT_FOUND => mon.status(msg::interface_not_found(name)),
        _ => {}
    }
    status
}

/// The full path, without `.` and a `/` at its end.
fn full(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    path.components().collect::<PathBuf>().display().to_string()
}

impl Server {
    pub(crate) fn new(disks: [Option<Rc<Disk>>; 2]) -> Self {
        Server { disks, listed: Default::default(), files: HashMap::new(), transfer: None }
    }

    pub(crate) fn follow(&mut self, direction: Direction) {
        self.transfer = Some(Transfer { direction, done: None });
    }

    /// The file that came through, with nothing else under way. A file that is read to its end
    /// may still be open: the interface closes a loaded program only at the next command.
    pub(crate) fn transferred(&self) -> Option<FileName> {
        let over = |f: &File| matches!(f, File::Read { bytes, far, .. } if *far == bytes.len());
        self.transfer.as_ref().and_then(|t| t.done).filter(|_| self.files.values().all(over))
    }

    /// The body of the reply.
    pub(crate) fn answer(&mut self, kind: u8, body: &[u8], mon: &mut dyn Monitor) -> Vec<u8> {
        match self.carry_out(kind, Body(body), mon) {
            Ok(mut data) => {
                data.insert(0, 0);
                data
            }
            Err(status) => vec![status],
        }
    }

    fn disk(&self, drive: u8) -> Result<Rc<Disk>, u8> {
        self.disks.get(usize::from(drive)).ok_or(UNKNOWN)?.clone().ok_or(NO_DISK)
    }

    fn carry_out(&mut self, kind: u8, mut b: Body, mon: &mut dyn Monitor) -> Result<Vec<u8>, u8> {
        let none = Vec::new();
        match kind {
            LIST => {
                let (drive, first) = (b.byte()?, usize::from(b.handle()?));
                b.end()?;
                let disk = self.disk(drive)?;
                let listed = &mut self.listed[usize::from(drive)];
                if first == 0 {
                    *listed = disk.list().map_err(|e| refuse(&disk.label, e, mon))?;
                }
                let total = u16::try_from(listed.len()).unwrap_or(u16::MAX);
                let mut out = total.to_le_bytes().to_vec();
                for e in listed.iter().skip(first).take((MOST_IN_REPLY - 2) / ENTRY) {
                    out.extend(e.name.raw());
                    out.push(u8::from(e.protected));
                }
                Ok(out)
            }
            OPEN => {
                let (handle, drive, name) = (b.handle()?, b.byte()?, b.name()?);
                b.end()?;
                let disk = self.disk(drive)?;
                let found = disk.find(&name).and_then(|e| Ok((e, disk.read(&name)?)));
                let (entry, bytes) = found.map_err(|e| refuse(&name.to_string(), e, mon))?;
                mon.note(msg::interface_read(name, bytes.len()));
                let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
                out.push(u8::from(entry.protected));
                self.files.insert(handle, File::Read { name, bytes, far: 0 });
                Ok(out)
            }
            READ => {
                let (handle, offset, length) = (b.handle()?, b.number()?, usize::from(b.handle()?));
                b.end()?;
                let Some(File::Read { name, bytes, far }) = self.files.get_mut(&handle) else { return Err(FAILED) };
                let rest = bytes.get(offset..).unwrap_or_default();
                let part = rest[..rest.len().min(length).min(MOST_IN_REPLY)].to_vec();
                *far = (*far).max(offset + part.len());
                if let Some(t) = &mut self.transfer {
                    mon.event(Event::Sent { done: *far, total: bytes.len() });
                    if t.direction == (Direction::Put { whole: true }) && *far == bytes.len() {
                        t.done = Some(*name);
                    }
                }
                Ok(part)
            }
            CREATE => {
                let (handle, drive, name) = (b.handle()?, b.byte()?, b.name()?);
                let (data, keep) = (b.byte()? != 0, b.number()?);
                b.end()?;
                let disk = self.disk(drive)?;
                let old = disk.check_writable(&name).and_then(|()| if keep == 0 { Ok(none) } else { disk.read(&name) });
                let mut bytes = old.map_err(|e| refuse(&name.to_string(), e, mon))?;
                // It became shorter since the interface has seen it.
                if bytes.len() < keep {
                    return Err(FAILED);
                }
                bytes.truncate(keep);
                self.files.insert(handle, File::New { disk, name, data, bytes });
                Ok(Vec::new())
            }
            WRITE => {
                let (handle, offset) = (b.handle()?, b.number()?);
                let Some(File::New { bytes, .. }) = self.files.get_mut(&handle) else { return Err(FAILED) };
                if offset != bytes.len() {
                    return Err(FAILED);
                }
                if offset + b.0.len() > MOST_BYTES {
                    return Err(FULL);
                }
                bytes.extend(b.0);
                if self.transfer.is_some() {
                    mon.event(Event::Received { done: bytes.len(), total: None });
                }
                Ok(none)
            }
            COMMIT => {
                let handle = b.handle()?;
                b.end()?;
                let Some(File::New { disk, name, bytes, .. }) = self.files.remove(&handle) else { return Err(FAILED) };
                disk.write(&name, &bytes).map_err(|e| refuse(&name.to_string(), e, mon))?;
                mon.note(msg::interface_written(name, bytes.len()));
                if let Some(t) = self.transfer.as_mut().filter(|t| t.direction == Direction::Get) {
                    t.done = Some(name);
                }
                Ok(none)
            }
            CLOSE => {
                let file = self.files.remove(&b.handle()?);
                if let (Some(File::Read { name, bytes, far }), Some(t)) = (file, &mut self.transfer) {
                    if t.direction == (Direction::Put { whole: false }) && far > 0 || far == bytes.len() && t.direction != Direction::Get {
                        t.done = Some(name);
                    }
                }
                Ok(none)
            }
            DELETE => {
                let (drive, name) = (b.byte()?, b.name()?);
                b.end()?;
                self.disk(drive)?.delete(&name).map_err(|e| refuse(&name.to_string(), e, mon))?;
                mon.note(msg::disk_deleted(name));
                Ok(none)
            }
            RENAME => {
                let (drive, from, to) = (b.byte()?, b.name()?, b.name()?);
                b.end()?;
                self.disk(drive)?.rename(&from, &to).map_err(|e| refuse(&from.to_string(), e, mon))?;
                mon.note(msg::drive_renamed(from, to));
                Ok(none)
            }
            PROTECT => {
                let (drive, name, on) = (b.byte()?, b.name()?, b.byte()? != 0);
                b.end()?;
                self.disk(drive)?.protect(&name, on).map_err(|e| refuse(&name.to_string(), e, mon))?;
                Ok(none)
            }
            FREE => {
                let drive = b.byte()?;
                b.end()?;
                let disk = self.disk(drive)?;
                let free = disk.free().map_err(|e| refuse(&disk.label, e, mon))?;
                Ok(free.to_le_bytes().to_vec())
            }
            _ => Err(UNKNOWN),
        }
    }

    /// The interface is gone. What `PRINT#` has written is kept, an unfinished `SAVE` isn't.
    pub(crate) fn finish(&mut self, mon: &mut dyn Monitor) {
        for (_, file) in self.files.drain().collect::<Vec<_>>() {
            let File::New { disk, name, data: true, mut bytes } = file else { continue };
            if bytes.last() != Some(&EOF) {
                bytes.push(EOF);
            }
            match disk.write(&name, &bytes) {
                Ok(()) => mon.warn(msg::interface_unfinished(name)),
                Err(e) => mon.warn(msg::file_about(name.to_string(), e)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;

    struct Folder(PathBuf);
    impl Folder {
        fn new(what: &str) -> Folder {
            let d = std::env::temp_dir().join(format!("sde_serve_{what}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Folder(d)
        }
        fn put(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.0.join(name), bytes).unwrap();
        }
        fn get(&self, name: &str) -> Vec<u8> {
            std::fs::read(self.0.join(name)).unwrap()
        }
        fn names(&self) -> Vec<String> {
            let mut n: Vec<_> = std::fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            n.sort();
            n
        }
        fn host(&self) -> String {
            format!("host:{}:", self.0.display())
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn raw(name: &str) -> [u8; 11] {
        FileName::parse(name).unwrap().raw()
    }

    /// The interface's side.
    struct Sharp(Server);
    impl Sharp {
        fn new(x: &str) -> Self {
            Sharp(Server::new([Some(Rc::new(disk(x).unwrap())), None]))
        }
        fn ask(&mut self, kind: u8, parts: &[&[u8]]) -> (u8, Vec<u8>) {
            let r = self.0.answer(kind, &parts.concat(), &mut Silent);
            assert!(r.len() <= 512);
            (r[0], r[1..].to_vec())
        }
        fn read(&mut self, name: &str) -> Result<Vec<u8>, u8> {
            let (status, r) = self.ask(OPEN, &[&[7, 0, 0], &raw(name)]);
            if status != 0 {
                return Err(status);
            }
            let size = u32::from_le_bytes(r[..4].try_into().unwrap()) as usize;
            let mut all = Vec::new();
            while all.len() < size {
                let part = (size - all.len()).min(300) as u16;
                let (status, b) = self.ask(READ, &[&[7, 0], &(all.len() as u32).to_le_bytes(), &part.to_le_bytes()]);
                assert_eq!((status, b.len()), (0, part.into()));
                all.extend(b);
            }
            assert_eq!(self.ask(CLOSE, &[&[7, 0]]).0, 0);
            Ok(all)
        }
        fn begin(&mut self, name: &str, data: bool, keep: u32, bytes: &[u8]) -> u8 {
            let (status, _) = self.ask(CREATE, &[&[9, 0, 0], &raw(name), &[data.into()], &keep.to_le_bytes()]);
            let mut at = keep;
            for part in bytes.chunks(506) {
                if status == 0 {
                    assert_eq!(self.ask(WRITE, &[&[9, 0], &at.to_le_bytes(), part]).0, 0);
                    at += part.len() as u32;
                }
            }
            status
        }
        fn write(&mut self, name: &str, data: bool, keep: u32, bytes: &[u8]) -> u8 {
            match self.begin(name, data, keep, bytes) {
                0 => {
                    let status = self.ask(COMMIT, &[&[9, 0]]).0;
                    assert_eq!(self.ask(CLOSE, &[&[9, 0]]).0, 0);
                    status
                }
                status => status,
            }
        }
        fn names(&mut self) -> Vec<(String, u8)> {
            let mut all = Vec::new();
            loop {
                let (status, r) = self.ask(LIST, &[&[0], &(all.len() as u16).to_le_bytes()]);
                assert_eq!(status, 0);
                let total = u16::from_le_bytes([r[0], r[1]]) as usize;
                all.extend(r[2..].chunks(12).map(|e| (FileName::from_raw(&e[..11]).to_string(), e[11])));
                if all.len() >= total {
                    return all;
                }
            }
        }
    }

    fn disk(at: &str) -> Result<Disk> {
        Disk::at(at, &Config::from_text(""))
    }

    #[test]
    fn a_host_drive_passes_every_byte() {
        let d = Folder::new("host");
        d.put("T.BAS", b"10 CLS\n");
        let mut x = Sharp::new(&d.host());
        assert_eq!(x.read("T.BAS").unwrap(), b"10 CLS\n");
        let all: Vec<u8> = (0..2000u32).map(|i| i as u8).collect();
        assert_eq!(x.write("ALL.DAT", false, 0, &all), 0);
        assert_eq!(d.get("ALL.DAT"), all);
        assert_eq!(x.read("ALL.DAT").unwrap(), all);
        assert_eq!(x.ask(FREE, &[&[0]]), (0, vec![0xFF, 0xFF, 0xFF, 0]));
    }

    #[test]
    fn the_label_is_the_full_path() {
        let d = Folder::new("label");
        let place = d.0.display().to_string();
        assert_eq!(disk(&format!("host:{place}/./:")).unwrap().label, place);
        let image = d.0.join("D.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        let side = format!("{}:1:", image.display());
        assert_eq!(disk(&side).unwrap().label, side);
        assert_eq!(disk("host:.:").unwrap().label, std::env::current_dir().unwrap().display().to_string());
    }

    #[test]
    fn names_protection_and_errors() {
        let d = Folder::new("names");
        d.put("a.txt", b"1\n");
        d.put("B.TXT", b"2\n");
        let image = d.0.join("D.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        let floppy = format!("{}:1:", image.display());
        for place in [d.host(), floppy] {
            let mut x = Sharp::new(&place);
            if place.contains("floppy") {
                assert_eq!(x.write("A.TXT", false, 0, b"1\n"), 0);
                assert_eq!(x.write("B.TXT", false, 0, b"2\n"), 0);
            }
            let rename = |x: &mut Sharp, a, b| x.ask(RENAME, &[&[0], &raw(a), &raw(b)]).0;
            let delete = |x: &mut Sharp, a| x.ask(DELETE, &[&[0], &raw(a)]).0;
            let protect = |x: &mut Sharp, a, on| x.ask(PROTECT, &[&[0], &raw(a), &[on]]).0;
            assert_eq!(rename(&mut x, "A.TXT", "B.TXT"), EXISTS);
            assert_eq!(rename(&mut x, "Z.TXT", "Y.TXT"), NOT_FOUND);
            assert_eq!(rename(&mut x, "A.TXT", "C.TXT"), 0);
            assert_eq!(protect(&mut x, "C.TXT", 1), 0);
            assert_eq!(x.names(), [("B.TXT".into(), 0), ("C.TXT".into(), 1)]);
            assert_eq!(rename(&mut x, "C.TXT", "D.TXT"), PROTECTED);
            assert_eq!(delete(&mut x, "C.TXT"), PROTECTED);
            assert_eq!(x.begin("C.TXT", false, 0, b""), PROTECTED);
            assert_eq!(x.read("C.TXT").unwrap(), b"1\n");
            assert_eq!(protect(&mut x, "C.TXT", 0), 0);
            assert_eq!(delete(&mut x, "C.TXT"), 0);
            assert_eq!(delete(&mut x, "C.TXT"), NOT_FOUND);
            assert_eq!(x.read("C.TXT"), Err(NOT_FOUND));

            // Nothing that leads out of the folder, and nothing cut short.
            assert_eq!(x.ask(DELETE, &[&[0], b"../X    TXT"]).0, BAD_NAME);
            assert_eq!(x.ask(DELETE, &[&[0], b"A B     TXT"]).0, BAD_NAME);
            assert_eq!(x.ask(DELETE, &[&[0], b"B"]).0, UNKNOWN);
            assert_eq!(x.ask(FREE, &[&[0, 0]]).0, UNKNOWN);
            assert_eq!(x.ask(FREE, &[&[1]]).0, NO_DISK);
            assert_eq!(x.ask(FREE, &[&[2]]).0, UNKNOWN);
            assert_eq!(x.ask(0x2B, &[]).0, UNKNOWN);
            assert_eq!(x.ask(READ, &[&[99, 0], &[0; 6]]).0, FAILED);
            assert_eq!(x.ask(CLOSE, &[&[99, 0]]).0, 0);
            assert_eq!(x.begin("B.TXT", true, 50, b""), FAILED);
        }
    }

    #[test]
    fn a_temporary_disk() {
        let name = |n| FileName::parse(n).unwrap();
        let new = |direction| {
            let mut x = Sharp(Server::new([Some(Rc::new(Disk::temporary(&[(name("SUM.BAS"), &[7; 700])]))), None]));
            x.0.follow(direction);
            x
        };
        let mut x = new(Direction::Put { whole: true });
        assert_eq!(x.names(), [("SUM.BAS".into(), 0)]);
        // Broken off: it isn't loaded.
        assert_eq!(x.ask(OPEN, &[&[1, 0, 0], &raw("SUM.BAS")]).0, 0);
        assert_eq!(x.ask(READ, &[&[1, 0], &[0; 4], &[100, 0]]).0, 0);
        assert_eq!(x.ask(CLOSE, &[&[1, 0]]).0, 0);
        assert_eq!(x.0.transferred(), None);
        // Read to its end: loaded, though the interface closes it only at the next command.
        assert_eq!(x.ask(OPEN, &[&[2, 0, 0], &raw("SUM.BAS")]).0, 0);
        assert_eq!(x.ask(READ, &[&[2, 0], &[0; 4], &[0xFF, 1]]).0, 0);
        assert_eq!(x.0.transferred(), None);
        assert_eq!(x.ask(READ, &[&[2, 0], &[0xFF, 1, 0, 0], &[189, 0]]).0, 0);
        assert_eq!(x.0.transferred(), Some(name("SUM.BAS")));
        // A second LOAD has begun.
        assert_eq!(x.ask(CLOSE, &[&[2, 0]]).0, 0);
        assert_eq!(x.ask(OPEN, &[&[3, 0, 0], &raw("SUM.BAS")]).0, 0);
        assert_eq!(x.0.transferred(), None);
        // Data is done when its program closes it.
        let mut x = new(Direction::Put { whole: false });
        assert_eq!(x.ask(OPEN, &[&[1, 0, 0], &raw("SUM.BAS")]).0, 0);
        assert_eq!(x.ask(READ, &[&[1, 0], &[0; 4], &[100, 0]]).0, 0);
        assert_eq!(x.0.transferred(), None);
        assert_eq!(x.ask(CLOSE, &[&[1, 0]]).0, 0);
        assert_eq!(x.0.transferred(), Some(name("SUM.BAS")));
        // What is read counts for nothing in a get.
        let mut x = new(Direction::Get);
        x.read("SUM.BAS").unwrap();
        assert_eq!(x.0.transferred(), None);
        assert_eq!(x.begin("A.BAS", false, 0, b"1"), 0);
        assert_eq!(x.0.transferred(), None);
        assert_eq!(x.ask(COMMIT, &[&[9, 0]]).0, 0);
        assert_eq!(x.0.transferred(), Some(name("A.BAS")));
        assert_eq!(x.read("A.BAS").unwrap(), b"1");
        assert_eq!(x.ask(RENAME, &[&[0], &raw("A.BAS"), &raw("B.BAS")]).0, 0);
        assert_eq!(x.ask(DELETE, &[&[0], &raw("SUM.BAS")]).0, 0);
        assert_eq!(x.ask(PROTECT, &[&[0], &raw("B.BAS"), &[1]]).0, 0);
        assert_eq!(x.names(), [("B.BAS".into(), 1)]);
    }

    #[test]
    fn a_full_floppy_stays_as_it_is() {
        let d = Folder::new("full");
        let image = d.0.join("D.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        let mut x = Sharp::new(&format!("{}:0:", image.display()));
        assert_eq!(x.write("A.DAT", false, 0, b"old"), 0);
        assert_eq!(x.write("A.DAT", false, 0, &vec![1; 200_000]), FULL);
        assert_eq!(x.read("A.DAT").unwrap(), b"old");
    }

    #[test]
    fn many_files_and_one_name_in_two_spellings() {
        let d = Folder::new("many");
        (0..100).for_each(|i| d.put(&format!("F{i}.TXT"), b""));
        let mut x = Sharp::new(&d.host());
        let names = x.names();
        assert_eq!(names.len(), 100);
        assert!(names.windows(2).all(|w| raw(&w[0].0) < raw(&w[1].0)));
    }

    #[test]
    fn what_stays_when_the_interface_is_gone() {
        let d = Folder::new("gone");
        let mut x = Sharp::new(&d.host());
        assert_eq!(x.begin("DATA.TXT", true, 0, b"1\r\n2\r\n"), 0);
        x.0.finish(&mut Silent);
        assert_eq!(x.begin("PROG.BAS", false, 0, b"half"), 0);
        x.0.finish(&mut Silent);
        assert_eq!(d.names(), ["DATA.TXT"]);
        assert_eq!(d.get("DATA.TXT"), b"1\r\n2\r\n\x1A");
    }

    #[test]
    fn a_changed_disk() {
        let (a, b) = (Folder::new("one"), Folder::new("two"));
        a.put("S.DAT", b"source");
        let mut x = Sharp::new(&a.host());
        assert_eq!(x.ask(OPEN, &[&[1, 0, 0], &raw("S.DAT")]).0, 0);
        x.0.disks[0] = Some(Rc::new(disk(&b.host()).unwrap()));
        assert_eq!(x.ask(READ, &[&[1, 0], &[0; 4], &[6, 0]]), (0, b"source".to_vec()));
        assert_eq!(x.write("S.DAT", false, 0, b"source"), 0);
        assert_eq!(b.get("S.DAT"), b"source");
    }

    #[test]
    fn what_can_be_a_disk() {
        let d = Folder::new("at");
        let code = |arg: &str| disk(arg).unwrap_err().code();
        assert_eq!(code(&format!("host:{}:", d.0.join("none").display())), Code::DriveNoSuchFolder);
        assert_eq!(code(&format!("{}X.TXT", d.host())), Code::DriveNotADrive);
        assert_eq!(code(&d.0.display().to_string()), Code::DriveNotADrive);
        let image = d.0.join("D.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        assert_eq!(code(&image.display().to_string()), Code::DriveNoSide);
    }
}
