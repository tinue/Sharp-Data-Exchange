//! The sde manager: a program on a PC-1600 that keeps files on its drives, and the requests it is
//! asked with (`docs/formats.md`, "The protocol of the sde manager"). Its source, `manager.asm`, is
//! assembled when it has to be sent.

use std::time::{Duration, Instant};

use sharpdx::diskfs::{DirEntry, FileName, Pattern};
use sharpdx::{bail, msg, Error, Result};

use crate::frame::{Frame, Reader};
use crate::location::PocketDrive;
use crate::monitor::{Event, Monitor, Silent};
use crate::serial::Transport;

#[cfg(test)]
pub(crate) mod simulated;

/// As `VERSION` in `manager.asm`: a manager with another one is replaced.
pub const VERSION: u8 = 1;

const SOURCE: &str = include_str!("manager.asm");

const HELLO: u8 = 0x10;
const INFO: u8 = 0x11;
const FIND: u8 = 0x12;
const NEXT: u8 = 0x13;
const CREATE: u8 = 0x14;
const WRITE: u8 = 0x15;
const CLOSE: u8 = 0x16;
const ABORT: u8 = 0x17;
const OPEN: u8 = 0x18;
const READ: u8 = 0x19;
const DELETE: u8 = 0x1A;
const ATTRIB: u8 = 0x1B;
const BYE: u8 = 0x1F;
const READY: u8 = 0x60;
const END: u8 = 0x61;
/// Added to a request's type in its reply.
const REPLY: u8 = 0x80;

/// The status of a request that doesn't fit what the manager is doing: it has given up the file,
/// because nothing came for 10 s.
const OUT_OF_PLACE: u8 = 0xE0;

/// The PC-1600's error numbers that have a message of their own.
const NOT_FOUND: u8 = 152;
const NO_DRIVE: u8 = 155;
const PROTECTED: u8 = 159;
const NOT_READY: u8 = 160;
const FULL: u8 = 164;

const BLOCK: usize = 256;
const POLL: Duration = Duration::from_millis(50);
/// After so long without an answer a request is sent again. A floppy drive takes up to two
/// seconds for one that starts its motor.
const ANSWER_TIME: Duration = Duration::from_secs(3);
const TRIES: u32 = 5;
/// How often a manager that is watched is greeted.
const GREET_TIME: Duration = Duration::from_secs(2);
/// The attribute of a file that isn't protected.
const PLAIN: u8 = sharpdx::diskfs::NEW_FILE_ATTR;
const VOLUME_LABEL: u8 = 0x08;

/// The manager as a file for `BLOAD`, which starts it, and the length of the file's header.
pub fn program() -> (Vec<u8>, usize) {
    let mut resolver = cuasm::MemResolver::new();
    let options = cuasm::Options::default();
    resolver.add("manager.asm", SOURCE);
    let asm = cuasm::assemble("manager.asm", &mut resolver, &options);
    assert!(asm.ok(), "{}", asm.render_diagnostics());
    let out = &asm.outputs[0];
    let program = sharpdx::loadable::Program {
        machines: asm.machines.iter().map(String::as_str).collect(),
        cpu: asm.cpu.as_deref().expect("the source names its CPU"),
        entry: asm.entry.map(|(a, _)| a),
        entry_bank: asm.entry_bank,
        outputs: vec![sharpdx::loadable::Output { start: out.start, number: out.number, bytes: &out.bytes }],
    };
    let file = program.loadable(0, "MANAGER").expect("the source has a loadable form");
    (file.bytes, file.header_len)
}

/// The space on a drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub cluster: u64,
    pub free_clusters: u64,
}

impl Space {
    pub fn free_bytes(self) -> u64 {
        self.cluster * self.free_clusters
    }

    /// The clusters a file of `size` bytes takes.
    pub fn clusters(self, size: u64) -> u64 {
        size.div_ceil(self.cluster)
    }
}

/// What the manager refused, with the PC-1600's error number.
#[derive(Debug)]
struct Refused {
    status: u8,
    number: u8,
}

impl Refused {
    /// `about`: the file it was about.
    fn error(&self, drive: PocketDrive, about: Option<FileName>) -> Error {
        if self.status == OUT_OF_PLACE {
            return msg::pocket_interrupted().into();
        }
        match (self.number, about) {
            (NOT_FOUND, Some(name)) => msg::disk_not_found(name).into(),
            (PROTECTED, Some(name)) => msg::disk_protected(name).into(),
            (NO_DRIVE, _) => msg::pocket_no_drive(drive).into(),
            (NOT_READY, _) => msg::pocket_not_ready(drive).into(),
            (FULL, _) => msg::pocket_full(drive).into(),
            _ => msg::pocket_failed(drive, self.status, self.number).into(),
        }
    }
}

/// A running manager.
pub struct Manager<T> {
    transport: T,
    reader: Reader,
    next_id: u16,
    pub(crate) answer_time: Duration,
}

impl<T: Transport> Manager<T> {
    pub fn new(transport: T) -> Self {
        // The manager repeats its last answer to an id it knows: don't start with the last one of
        // an earlier command. `hello` deals with the rare case that it is the same.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let id = now.map_or(1, |t| (t.as_millis() % 0xFFFF) as u16 + 1);
        Manager { transport, reader: Reader::default(), next_id: id, answer_time: ANSWER_TIME }
    }

    #[cfg(test)]
    pub(crate) fn transport(&mut self) -> &mut T {
        &mut self.transport
    }

    /// The version of the manager that says it is ready within `patience`. Only listens: a `BLOAD`
    /// may be waiting there instead.
    pub fn listen(&mut self, patience: Duration, mon: &dyn Monitor) -> Result<Option<u8>> {
        let deadline = Instant::now() + patience;
        let mut version = None;
        loop {
            mon.check_cancelled()?;
            match self.reader.receive(&mut self.transport, POLL)? {
                Some(Frame { kind: READY, body, .. }) => version = body.first().copied(),
                Some(Frame { kind: END, .. }) => version = None,
                Some(_) => {}
                // What was still in the port from before is read: only the last word counts.
                None if version.is_some() => return Ok(version),
                None if Instant::now() >= deadline => return Ok(None),
                None => {}
            }
        }
    }

    /// Stay with a manager that has been found, until it ends, is silent for `patience` or `mon` cancels:
    /// always an error, which says what it was. It reports that it is ready, and every `GREET_TIME` it is
    /// greeted. One that is silent is sent nothing, as a `BLOAD` may be waiting there.
    pub fn watch(&mut self, patience: Duration, mon: &dyn Monitor) -> Result<std::convert::Infallible> {
        let mut heard = Instant::now();
        let mut greeted: Option<Instant> = None;
        let mut ready = false;
        loop {
            mon.check_cancelled()?;
            match self.reader.receive(&mut self.transport, POLL)? {
                Some(Frame { kind: END, .. }) => bail!(msg::pocket_ended()),
                Some(f) => {
                    ready = f.kind == READY;
                    heard = Instant::now();
                }
                // What was still in the port from before is read: only the last word counts.
                None if ready && greeted.is_none_or(|t| t.elapsed() >= GREET_TIME) => {
                    match self.ask_for(HELLO, &[], 1, mon) {
                        // Without an answer it is the silence that decides.
                        Err(e) if e.code() != msg::pocket_no_answer().code() => return Err(e),
                        _ => {}
                    }
                    ready = false;
                    heard = Instant::now();
                    greeted = Some(heard);
                }
                None if heard.elapsed() >= patience => bail!(msg::pocket_gone()),
                None => {}
            }
        }
    }

    /// Ask, and ask again with the same id until the answer comes.
    fn ask(&mut self, kind: u8, body: &[u8], mon: &dyn Monitor) -> Result<std::result::Result<Vec<u8>, Refused>> {
        self.ask_for(kind, body, TRIES, mon)
    }

    fn ask_for(
        &mut self,
        kind: u8,
        body: &[u8],
        tries: u32,
        mon: &dyn Monitor,
    ) -> Result<std::result::Result<Vec<u8>, Refused>> {
        let id = self.next_id;
        self.next_id = if id == u16::MAX { 1 } else { id + 1 };
        let wire = Frame { kind, id, body: body.to_vec() }.encode();
        for _ in 0..tries {
            let deadline = Instant::now() + self.answer_time;
            let mut sent = 0;
            while Instant::now() < deadline {
                mon.check_cancelled()?;
                if sent < wire.len() {
                    sent += self.transport.write(&wire[sent..])?;
                    continue;
                }
                let Some(f) = self.reader.receive(&mut self.transport, POLL)? else { continue };
                match f.kind {
                    END => bail!(msg::pocket_ended()),
                    k if k == kind | REPLY && f.id == id => {
                        if let [status, number, data @ ..] = &f.body[..] {
                            let (status, number) = (*status, *number);
                            return Ok(if status == 0 { Ok(data.to_vec()) } else { Err(Refused { status, number }) });
                        }
                    }
                    _ => {}
                }
            }
        }
        bail!(msg::pocket_no_answer())
    }

    /// The first request of a command.
    pub fn hello(&mut self, mon: &dyn Monitor) -> Result<()> {
        // With an id that happens to be the last one of an earlier command, the answer to that
        // comes, and none to this: the next id is new.
        for _ in 0..2 {
            match self.ask_for(HELLO, &[], 2, mon) {
                Ok(_) => return Ok(()),
                Err(e) if e.code() == msg::pocket_no_answer().code() => {}
                Err(e) => return Err(e),
            }
        }
        bail!(msg::pocket_no_answer())
    }

    /// End the manager: the PC-1600 is back in BASIC.
    pub fn bye(&mut self, mon: &dyn Monitor) -> Result<()> {
        self.ask(BYE, &[], mon).map(drop)
    }

    pub fn space(&mut self, drive: PocketDrive, mon: &dyn Monitor) -> Result<Space> {
        let answer = self.ask(INFO, &on(drive), mon)?.map_err(|r| r.error(drive, None))?;
        let &[s0, s1, sectors, c0, c1, ..] = &answer[..] else { bail!(msg::pocket_no_answer()) };
        let sector = u64::from(u16::from_le_bytes([s0, s1]));
        Ok(Space {
            cluster: (sector * u64::from(sectors)).max(1),
            free_clusters: u16::from_le_bytes([c0, c1]).into(),
        })
    }

    /// The files that match, in the order of the directory; none is no error.
    pub fn list(&mut self, drive: PocketDrive, pattern: &Pattern, mon: &dyn Monitor) -> Result<Vec<DirEntry>> {
        let mut found = Vec::new();
        let mut answer = self.ask(FIND, &named(drive, pattern.raw()), mon)?;
        loop {
            match answer {
                Ok(e) if e.len() < 32 => bail!(msg::pocket_no_answer()),
                Ok(e) => {
                    let e = DirEntry::from_raw(found.len(), &e);
                    if e.attr & VOLUME_LABEL == 0 && pattern.matches(&e.name) {
                        found.push(e);
                    }
                }
                Err(Refused { number: NOT_FOUND, .. }) => return Ok(found),
                Err(r) => return Err(r.error(drive, None)),
            }
            answer = self.ask(NEXT, &[], mon)?;
        }
    }

    /// Write a file, in place of one of that name. If that fails in the middle there is none.
    pub fn store(&mut self, drive: PocketDrive, name: FileName, bytes: &[u8], mon: &mut dyn Monitor) -> Result<()> {
        let stored = self.write_file(drive, name, bytes, mon);
        self.give_up_unless(stored)
    }

    fn write_file(&mut self, drive: PocketDrive, name: FileName, bytes: &[u8], mon: &mut dyn Monitor) -> Result<()> {
        let refused = |r: Refused| r.error(drive, Some(name));
        self.ask(CREATE, &named(drive, name.raw()), mon)?.map_err(refused)?;
        for (i, block) in bytes.chunks(BLOCK).enumerate() {
            let mut body = number(i)?.to_vec();
            body.extend(block);
            self.ask(WRITE, &body, mon)?.map_err(refused)?;
            mon.event(Event::Sent { done: i * BLOCK + block.len(), total: bytes.len() });
        }
        let size = u32::try_from(bytes.len()).expect("the block numbers have been checked");
        self.ask(CLOSE, &size.to_le_bytes(), mon)?.map_err(refused)?;
        Ok(())
    }

    /// The bytes of a file.
    pub fn fetch(&mut self, drive: PocketDrive, file: &DirEntry, mon: &mut dyn Monitor) -> Result<Vec<u8>> {
        let fetched = self.read_file(drive, file, mon);
        self.give_up_unless(fetched)
    }

    fn read_file(&mut self, drive: PocketDrive, file: &DirEntry, mon: &mut dyn Monitor) -> Result<Vec<u8>> {
        let refused = |r: Refused| r.error(drive, Some(file.name));
        let size = file.size as usize;
        self.ask(OPEN, &named(drive, file.name.raw()), mon)?.map_err(refused)?;
        let mut bytes = Vec::new();
        while bytes.len() < size {
            let block = self.ask(READ, &number(bytes.len() / BLOCK)?, mon)?.map_err(refused)?;
            if block.len() != BLOCK {
                bail!(msg::pocket_no_answer());
            }
            bytes.extend(block);
            bytes.truncate(size);
            mon.event(Event::Received { done: bytes.len(), total: Some(size) });
        }
        self.ask(CLOSE, &[0; 4], mon)?.map_err(refused)?;
        Ok(bytes)
    }

    pub fn delete(&mut self, drive: PocketDrive, name: FileName, mon: &dyn Monitor) -> Result<()> {
        self.ask(DELETE, &named(drive, name.raw()), mon)?.map(drop).map_err(|r| r.error(drive, Some(name)))
    }

    /// Take the write protection off a file.
    pub fn unprotect(&mut self, drive: PocketDrive, name: FileName, mon: &dyn Monitor) -> Result<()> {
        let mut body = named(drive, name.raw());
        body.push(PLAIN);
        self.ask(ATTRIB, &body, mon)?.map(drop).map_err(|r| r.error(drive, Some(name)))
    }

    /// After an error the manager closes the file, and deletes it if it is half written.
    fn give_up_unless<R>(&mut self, result: Result<R>) -> Result<R> {
        if let Err(e) = &result {
            let gone = [msg::pocket_ended().code(), msg::pocket_no_answer().code()];
            if !gone.contains(&e.code()) {
                // Whatever comes of it: the first error is the one to report.
                let _ = self.ask_for(ABORT, &[], 2, &Silent);
            }
        }
        result
    }
}

/// The 4 bytes of a drive.
fn on(drive: PocketDrive) -> Vec<u8> {
    let mut out = drive.name().as_bytes().to_vec();
    out.resize(4, 0);
    out
}

fn named(drive: PocketDrive, name: [u8; 11]) -> Vec<u8> {
    let mut out = on(drive);
    out.extend(name);
    out
}

fn number(block: usize) -> Result<[u8; 2]> {
    match u16::try_from(block) {
        Ok(n) => Ok(n.to_le_bytes()),
        Err(_) => bail!(msg::pocket_too_long()),
    }
}

#[cfg(test)]
mod tests {
    use super::simulated::{Fault, Simulated};
    use super::*;
    use sharpdx::Code;

    fn name(s: &str) -> FileName {
        FileName::parse(s).unwrap()
    }

    fn all() -> Pattern {
        Pattern::parse("*.*").unwrap()
    }

    fn manager(s: Simulated) -> Manager<Simulated> {
        let mut m = Manager::new(s);
        m.answer_time = Duration::from_millis(5);
        m
    }

    fn bytes(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 7 + i / 256) as u8).collect()
    }

    #[test]
    fn the_source_assembles_to_a_program_that_starts_itself() {
        let (file, header) = program();
        let h = sharpdx::header::find(&file).unwrap();
        assert_eq!((h.header_len, h.start_addr, h.run_addr), (header, 0xD000, 0xD000));
        assert!(file.len() < 0x800 + header, "the manual says that it loads into D000 to D7FF");
        let version = format!("VERSION         = {VERSION} ");
        assert!(SOURCE.contains(&version), "VERSION here and in manager.asm");
    }

    #[test]
    fn files_of_every_size_come_back_as_they_were() {
        let mut m = manager(Simulated::default());
        assert_eq!(m.listen(Duration::from_millis(50), &Silent).unwrap(), Some(VERSION));
        m.hello(&Silent).unwrap();
        for n in [0, 1, 255, 256, 257, 512, 70_000] {
            m.store(PocketDrive::S2, name("A.DAT"), &bytes(n), &mut Silent).unwrap();
            let found = m.list(PocketDrive::S2, &all(), &Silent).unwrap();
            assert_eq!((found.len(), found[0].size as usize), (1, n));
            assert_eq!(m.fetch(PocketDrive::S2, &found[0], &mut Silent).unwrap(), bytes(n), "{n}");
        }
    }

    #[test]
    fn a_watched_manager_is_greeted_only_while_it_is_ready() {
        /// Plays what it is given, and keeps what is sent.
        struct Line(Vec<u8>, Vec<u8>);
        impl Transport for Line {
            fn write(&mut self, bytes: &[u8]) -> Result<usize> {
                self.1.extend(bytes);
                Ok(bytes.len())
            }
            fn read(&mut self, _: Duration) -> Result<Vec<u8>> {
                Ok(std::mem::take(&mut self.0))
            }
            fn queued(&mut self) -> usize {
                0
            }
            fn drain(&mut self, _: Duration, _: &dyn Fn() -> bool) -> usize {
                0
            }
        }
        let watch = |kinds: &[u8]| {
            let wire = kinds.iter().flat_map(|&kind| Frame { kind, id: 0, body: vec![VERSION, 0] }.encode()).collect();
            let mut m = Manager::new(Line(wire, Vec::new()));
            m.answer_time = Duration::from_millis(1);
            let r = m.watch(Duration::from_millis(5), &Silent);
            (r.err().map(|e| e.code()), !m.transport.1.is_empty())
        };
        assert_eq!(watch(&[]), (Some(Code::PocketGone), false));
        // Only the last word counts.
        assert_eq!(watch(&[READY, END]), (Some(Code::PocketEnded), false));
        assert_eq!(watch(&[READY]), (Some(Code::PocketGone), true));
    }

    #[test]
    fn watching_goes_on_until_it_is_cancelled() {
        struct Until(Instant);
        impl Monitor for Until {
            fn event(&mut self, _: Event) {}
            fn cancelled(&self) -> bool {
                Instant::now() >= self.0
            }
        }
        /// Says all the time that it is ready, with a pause after each time.
        struct Steady(Simulated, bool);
        impl Transport for Steady {
            fn write(&mut self, bytes: &[u8]) -> Result<usize> {
                self.0.write(bytes)
            }
            fn read(&mut self, _: Duration) -> Result<Vec<u8>> {
                std::thread::sleep(Duration::from_millis(5));
                self.1 = !self.1;
                if self.1 && self.0.out.is_empty() {
                    return Ok(Frame { kind: READY, id: 0, body: vec![VERSION, 1] }.encode());
                }
                Ok(std::mem::take(&mut self.0.out))
            }
            fn queued(&mut self) -> usize {
                0
            }
            fn drain(&mut self, _: Duration, _: &dyn Fn() -> bool) -> usize {
                0
            }
        }
        let mut m = Manager::new(Steady(Simulated::default(), false));
        let e = m.watch(Duration::from_millis(100), &Until(Instant::now() + Duration::from_millis(400))).unwrap_err();
        assert_eq!((e.code(), &m.transport.0.asked[..]), (Code::RunCancelled, &[HELLO][..]));
    }

    #[test]
    fn lost_and_damaged_frames_are_repaired_and_nothing_is_done_twice() {
        for fault in [Fault::RequestLost, Fault::RequestDamaged, Fault::ReplyLost, Fault::ReplyDamaged, Fault::ReplyTwice] {
            let mut m = manager(Simulated { faults: vec![fault; 3], ..Default::default() });
            m.store(PocketDrive::S2, name("A.DAT"), &bytes(1000), &mut Silent).unwrap();
            let found = m.list(PocketDrive::S2, &all(), &Silent).unwrap();
            assert_eq!(m.fetch(PocketDrive::S2, &found[0], &mut Silent).unwrap(), bytes(1000), "{fault:?}");
            m.delete(PocketDrive::S2, name("A.DAT"), &Silent).unwrap();
            assert!(m.transport().faults.is_empty());
        }
    }

    #[test]
    fn an_id_of_an_earlier_command_is_no_answer() {
        let mut m = manager(Simulated::default());
        m.space(PocketDrive::S2, &Silent).unwrap();
        m.next_id -= 1;
        m.hello(&Silent).unwrap();
        assert!(m.space(PocketDrive::S2, &Silent).is_ok());
    }

    #[test]
    fn a_full_disk_leaves_no_half_file() {
        let mut m = manager(Simulated { clusters: 3, ..Default::default() });
        let e = m.store(PocketDrive::S2, name("A.DAT"), &bytes(5000), &mut Silent).unwrap_err();
        assert_eq!(e.code(), Code::PocketFull);
        assert!(m.transport().files.is_empty());
        assert_eq!(m.space(PocketDrive::S2, &Silent).unwrap().free_clusters, 3);
    }

    #[test]
    fn a_cancelled_file_is_deleted() {
        struct After(std::cell::Cell<u32>);
        impl Monitor for After {
            fn event(&mut self, _: Event) {}
            fn cancelled(&self) -> bool {
                self.0.set(self.0.get().saturating_sub(1));
                self.0.get() == 0
            }
        }
        let mut m = manager(Simulated::default());
        let e = m.store(PocketDrive::S2, name("A.DAT"), &bytes(9000), &mut After(20.into())).unwrap_err();
        assert_eq!(e.code(), Code::RunCancelled);
        assert!(m.transport().files.is_empty() && m.transport().asked.contains(&CREATE));
    }

    #[test]
    fn break_and_silence_end_the_command() {
        let mut m = manager(Simulated { ends_after: Some(3), ..Default::default() });
        let store = |m: &mut Manager<_>| m.store(PocketDrive::S2, name("A.DAT"), &bytes(9000), &mut Silent).unwrap_err().code();
        assert_eq!(store(&mut m), Code::PocketEnded);
        assert_eq!(store(&mut m), Code::PocketNoAnswer);
        assert_eq!(m.listen(Duration::from_millis(5), &Silent).unwrap(), None);
    }

    #[test]
    fn an_old_ready_doesnt_count_after_the_end() {
        let ready = Frame { kind: READY, id: 0, body: vec![VERSION, 1] }.encode();
        let end = Frame { kind: END, id: 0, body: vec![] }.encode();
        let mut m = manager(Simulated { ends_after: Some(0), out: [ready, end].concat(), ..Default::default() });
        assert_eq!(m.listen(Duration::from_millis(5), &Silent).unwrap(), None);
    }

    #[test]
    fn a_file_the_manager_gave_up_is_an_interruption() {
        let mut m = manager(Simulated::default());
        m.ask(CREATE, &named(PocketDrive::S2, name("A.DAT").raw()), &Silent).unwrap().ok().unwrap();
        m.ask(ABORT, &[], &Silent).unwrap().ok().unwrap();
        let refused = m.ask(WRITE, &[0, 0, 1], &Silent).unwrap().unwrap_err();
        assert_eq!(refused.error(PocketDrive::S2, None).code(), Code::PocketInterrupted);
    }

    #[test]
    fn errors_name_what_is_wrong() {
        let mut m = manager(Simulated::default());
        let missing = m.delete(PocketDrive::S2, name("NO.BAS"), &Silent).unwrap_err();
        assert_eq!(missing.code(), Code::DiskNotFound);
        m.store(PocketDrive::S2, name("A.DAT"), &bytes(3), &mut Silent).unwrap();
        m.transport().files[0].attr |= sharpdx::diskfs::ATTR_PROTECTED;
        assert_eq!(m.delete(PocketDrive::S2, name("A.DAT"), &Silent).unwrap_err().code(), Code::DiskProtected);
        m.unprotect(PocketDrive::S2, name("A.DAT"), &Silent).unwrap();
        m.delete(PocketDrive::S2, name("A.DAT"), &Silent).unwrap();
        assert_eq!(m.space(PocketDrive::X, &Silent).unwrap_err().code(), Code::PocketNotReady);
    }
}
