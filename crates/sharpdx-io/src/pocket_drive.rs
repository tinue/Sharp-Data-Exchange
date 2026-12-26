//! `put`, `get`, `dir` and `del` on the drives of a PC-1600 (`S2:`), through the sde manager
//! ([`crate::manager`]), which is sent first when it isn't running there.

use std::time::Duration;

use sharpdx::config::Config;
use sharpdx::diskfs::{DirEntry, Pattern};
use sharpdx::registry::{Device, Link};
use sharpdx::{bail, msg, Message, Result};

use crate::disk_cmd::{self, Directory, DiskFile, DiskGetOptions, DiskPutOptions, FileEntry, Place, StoreFile, StoreInput, StoreTo};
use crate::hints::{self, What};
use crate::link::{self, Probe};
use crate::location::{parse_pocket, PocketAddr, PocketDrive};
use crate::manager::{self, Manager, VERSION};
use crate::monitor::{Event, Monitor};
use crate::paths::Dest;
use crate::pocket_device::{no_flow_control, pocket_device, serial_link};
use crate::serial::{self, Transport};
use crate::settings::Settings;

const COMPUTER: Device = Device::Pc1600;
/// A running manager says that it is ready every half second.
const LISTEN_TIME: Duration = Duration::from_millis(1500);
/// From the last byte sent until the manager says so.
const START_TIME: Duration = Duration::from_secs(8);

/// How to reach the PC-1600; `None`: as the settings and what is connected say.
#[derive(Clone, Debug, Default)]
pub struct Reach {
    /// `-d`: only a PC-1600 has these drives.
    pub device: Option<Device>,
    pub emulator: bool,
    pub port: Option<String>,
    pub no_flow_control: Option<bool>,
    pub hints: Option<bool>,
}

impl Reach {
    fn check(&self) -> Result<()> {
        match self.device {
            Some(d) if d != COMPUTER => bail!(msg::pocket_only_pc1600(sharpdx::decide::computer_name(d))),
            _ => Ok(()),
        }
    }
}

/// A connection to the manager, which is sent first if it isn't running.
pub fn connect(
    r: &Reach,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<Manager<Box<dyn Transport>>> {
    r.check()?;
    let route = link::route_both_ways(COMPUTER, r.emulator.then_some(Link::Emulator), r.port.as_deref(), config, probe)?;
    let pocket = pocket_device(COMPUTER, route.link());
    let s = Settings::of(config, COMPUTER);
    let no_flow = no_flow_control(r.no_flow_control, pocket, &s);
    pocket.check_no_flow_control(no_flow)?;
    let port = route.address().unwrap_or_default().to_string();
    mon.note(msg::port_using(&port));
    // The manager uses neither RTS nor CTS, so that a cable without them will do.
    let is_real = !pocket.is_emulator();
    let open = || serial::open_transport(&port, pocket, is_real).map(Manager::new);

    let mut manager = open()?;
    let found = manager.listen(LISTEN_TIME, mon)?;
    if found == Some(VERSION) {
        manager.hello(mon)?;
        return Ok(manager);
    }
    let hints = s.hints(r.hints);
    match found {
        Some(v) => {
            manager.hello(mon)?;
            manager.bye(mon)?;
            if !hints {
                // No BLOAD is waiting: the PC-1600 has only just come back to BASIC.
                bail!(msg::pocket_other_version(v, VERSION));
            }
            mon.status(msg::pocket_replacing(v, VERSION));
        }
        None => mon.status(msg::pocket_no_manager()),
    }
    drop(manager);

    if hints {
        let (via, flow) = serial_link(pocket, no_flow);
        mon.event(Event::Hints(hints::put(COMPUTER, via, What::Machine, flow).lines()));
        mon.ready();
        mon.check_cancelled()?;
    }
    let (program, header) = manager::program();
    mon.status(msg::pocket_sending(program.len()));
    {
        let mut transport = serial::open_transport(&port, pocket, no_flow)?;
        crate::sender::send_data(&mut transport, pocket, header, &program, no_flow, mon)?;
    }
    let mut manager = open()?;
    if manager.listen(START_TIME, mon)?.is_none() {
        bail!(msg::pocket_no_start());
    }
    manager.hello(mon)?;
    Ok(manager)
}

// ── put ─────────────────────────────────────────────────────────────────

/// Every input converted for the drive `addr`, as `arg` names it; nothing is sent.
pub fn plan_put(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &PocketAddr,
    mut o: DiskPutOptions,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Vec<StoreFile>> {
    Reach { device: o.device, ..Reach::default() }.check()?;
    o.device = Some(COMPUTER);
    let to = StoreTo {
        arg,
        name: addr.name.as_deref(),
        label: msg::pocket_drive(addr.drive),
        name_hint: msg::drive_rename_first(),
    };
    disk_cmd::prepare_store(inputs, &to, &o, config, mon)
}

/// What a dry run says about `files`: it doesn't connect.
pub fn describe_put(files: &[StoreFile], drive: PocketDrive) -> Vec<Message> {
    let mut lines: Vec<Message> = files.iter().map(|f| f.dry_report(false)).collect();
    lines.push(msg::pocket_unchecked(drive));
    lines
}

/// Store the files; each one is reported once it is there. A name that is taken without
/// `force`, or too little space, is found before anything is written.
pub fn put(
    manager: &mut Manager<impl Transport>,
    drive: PocketDrive,
    files: &[StoreFile],
    force: bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let space = manager.space(drive, mon)?;
    let mut free = space.free_clusters;
    let mut there = Vec::new();
    for f in files {
        let old = manager.list(drive, &Pattern::exactly(&f.name), mon)?.pop();
        if let Some(e) = old.as_ref().filter(|_| !force) {
            bail!(if e.is_protected() { msg::disk_protected(f.name) } else { msg::disk_exists(f.name) });
        }
        // One after the other, as they are written: the old file goes first.
        free += old.as_ref().map_or(0, |e| space.clusters(e.size.into()));
        let needs = space.clusters(f.bytes.len() as u64);
        if needs > free {
            let needed: u64 = files.iter().map(|f| space.clusters(f.bytes.len() as u64)).sum();
            bail!(msg::pocket_no_room(drive, needed * space.cluster, space.free_bytes()));
        }
        free -= needs;
        there.push(old);
    }
    for (f, old) in files.iter().zip(there) {
        if old.is_some_and(|e| e.is_protected()) {
            manager.unprotect(drive, f.name, mon)?;
        }
        manager.store(drive, f.name, &f.bytes, mon)?;
        mon.event(Event::Result(f.report()));
    }
    let left = manager.space(drive, mon)?.free_bytes();
    mon.event(Event::Result(msg::pocket_free(drive, left)));
    Ok(())
}

// ── get, dir and del ────────────────────────────────────────────────────

/// The files that `name`, a name or a pattern, stands for; an error if there is none.
fn matching(
    manager: &mut Manager<impl Transport>,
    drive: PocketDrive,
    name: &str,
    mon: &mut dyn Monitor,
) -> Result<Vec<DirEntry>> {
    let found = manager.list(drive, &Pattern::parse(name)?, mon)?;
    if found.is_empty() {
        if Pattern::is_wildcard(name) {
            bail!(msg::pocket_no_match(drive, name.to_ascii_uppercase()));
        }
        bail!(msg::disk_not_found(name.to_ascii_uppercase()));
    }
    Ok(found)
}

/// Fetch the files that `name` stands for and write each to `dest`, or only name them.
pub fn get(
    manager: &mut Manager<impl Transport>,
    (drive, name): (PocketDrive, &str),
    dest: &Dest,
    o: &DiskGetOptions,
    dry_run: bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let files = matching(manager, drive, name, mon)?;
    if let (true, Dest::File(f)) = (files.len() > 1, dest) {
        bail!(msg::pocket_needs_folder(f, files.len()));
    }
    for f in &files {
        if dry_run {
            mon.event(Event::Result(msg::pocket_would_get(f.name, f.size)));
            continue;
        }
        let file = DiskFile { name: f.name, bytes: manager.fetch(drive, f, mon)? };
        for line in disk_cmd::plan_off(&file, dest, o, mon)?.run(true, mon)? {
            mon.event(Event::Result(line));
        }
    }
    Ok(())
}

/// The files of a drive, all or those that match.
pub fn directory(manager: &mut Manager<impl Transport>, addr: &PocketAddr, mon: &mut dyn Monitor) -> Result<Directory> {
    let pattern = Pattern::parse(addr.name.as_deref().unwrap_or("*"))?;
    let free_bytes = manager.space(addr.drive, mon)?.free_bytes();
    let files = manager.list(addr.drive, &pattern, mon)?;
    let entry = |e: DirEntry| FileEntry {
        name: e.name,
        size: e.size.into(),
        time: e.timestamp(),
        attributes: e.attr_letters(),
        kind: None,
    };
    Ok(Directory {
        place: Place::Pocket { drive: addr.drive.to_string(), free_bytes },
        files: Some(files.into_iter().map(entry).collect()),
    })
}

/// The files that `del` is to delete if they are on drives of a PC-1600; `None` if none is.
pub fn targets(args: &[String]) -> Result<Option<Vec<(PocketDrive, String)>>> {
    let found: Vec<_> = args.iter().filter_map(|a| Some((a, parse_pocket(a)?))).collect();
    if found.is_empty() {
        return Ok(None);
    }
    if found.len() < args.len() {
        bail!(msg::pocket_mixed());
    }
    let named = |(arg, a): (&String, PocketAddr)| match a.name {
        Some(name) => Ok((a.drive, name)),
        None => bail!(msg::drive_no_name(arg, msg::drive_files_to_delete())),
    };
    found.into_iter().map(named).collect::<Result<_>>().map(Some)
}

/// Delete what the addresses name, or only say so. A file that isn't there, or is protected
/// without `force`, is found before anything is deleted.
pub fn delete(
    manager: &mut Manager<impl Transport>,
    targets: &[(PocketDrive, String)],
    force: bool,
    dry_run: bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let mut files: Vec<(PocketDrive, DirEntry)> = Vec::new();
    for (drive, name) in targets {
        for e in matching(manager, *drive, name, mon)? {
            if e.is_protected() && !force {
                bail!(msg::disk_protected(e.name));
            }
            if !files.iter().any(|(d, f)| (d, f.name) == (drive, e.name)) {
                files.push((*drive, e));
            }
        }
    }
    for (drive, e) in files {
        if dry_run {
            mon.event(Event::Result(msg::pocket_would_delete(e.name, drive)));
            continue;
        }
        if e.is_protected() {
            manager.unprotect(drive, e.name, mon)?;
        }
        manager.delete(drive, e.name, mon)?;
        mon.event(Event::Result(msg::pocket_deleted(e.name, drive)));
    }
    if dry_run {
        mon.event(Event::Result(msg::drive_nothing_deleted()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::simulated::Simulated;
    use sharpdx::diskfs::FileName;
    use sharpdx::Code;

    #[derive(Default)]
    struct Told(Vec<Code>);
    impl Monitor for Told {
        fn event(&mut self, e: Event) {
            if let Event::Result(m) = e {
                self.0.push(m.code());
            }
        }
    }

    fn file(name: &str, size: usize) -> StoreFile {
        StoreFile {
            input: name.to_lowercase(),
            name: FileName::parse(name).unwrap(),
            proposed: false,
            bytes: vec![b'x'; size],
            what: msg::form_as_is(),
            device: None,
        }
    }

    fn names(m: &mut Manager<Simulated>) -> Vec<String> {
        let d = directory(m, &parse_pocket("s2:").unwrap(), &mut Told::default()).unwrap();
        d.files.unwrap().iter().map(|f| format!("{} {}", f.name, f.size)).collect()
    }

    fn manager(clusters: usize) -> Manager<Simulated> {
        let mut m = Manager::new(Simulated { clusters, ..Simulated::default() });
        m.answer_time = Duration::from_millis(5);
        m
    }

    #[test]
    fn nothing_is_written_if_a_name_is_taken_or_the_space_is_short() {
        let mut m = manager(4);
        let mut told = Told::default();
        let mut put = |m: &mut Manager<Simulated>, files: &[StoreFile], force| {
            put(m, PocketDrive::S2, files, force, &mut told).map_err(|e| e.code())
        };
        put(&mut m, &[file("A.DAT", 600), file("B.DAT", 0)], false).unwrap();
        assert_eq!(put(&mut m, &[file("C.DAT", 1), file("A.DAT", 1)], false), Err(Code::DiskExists));
        assert_eq!(put(&mut m, &[file("C.DAT", 512), file("D.DAT", 513)], false), Err(Code::PocketNoRoom));
        assert_eq!(names(&mut m), ["A.DAT 600", "B.DAT 0"]);
        // The old file's space counts, and protection doesn't stop --force.
        m.transport().files[0].attr |= sharpdx::diskfs::ATTR_PROTECTED;
        assert_eq!(put(&mut m, &[file("A.DAT", 1)], false), Err(Code::DiskProtected));
        put(&mut m, &[file("A.DAT", 2048)], true).unwrap();
        assert_eq!(names(&mut m), ["A.DAT 2048", "B.DAT 0"]);
        assert_eq!(told.0.last(), Some(&Code::PocketFree));
    }

    #[test]
    fn deletes_all_or_nothing() {
        let mut m = manager(50);
        let mut told = Told::default();
        put(&mut m, PocketDrive::S2, &[file("A.BAS", 1), file("B.BAS", 2), file("C.TXT", 3)], false, &mut told).unwrap();
        let mut del = |m: &mut Manager<Simulated>, names: &[&str], force, dry| {
            let targets: Vec<_> = names.iter().map(|n| (PocketDrive::S2, n.to_string())).collect();
            delete(m, &targets, force, dry, &mut told).map_err(|e| e.code())
        };
        assert_eq!(del(&mut m, &["*.BAS", "D.TXT"], false, false), Err(Code::DiskNotFound));
        assert_eq!(del(&mut m, &["*.BAK"], false, false), Err(Code::PocketNoMatch));
        m.transport().files[1].attr |= sharpdx::diskfs::ATTR_PROTECTED;
        assert_eq!(del(&mut m, &["*.BAS"], false, false), Err(Code::DiskProtected));
        del(&mut m, &["*.BAS"], true, true).unwrap();
        assert_eq!(names(&mut m).len(), 3);
        del(&mut m, &["*.bas", "a.bas"], true, false).unwrap();
        assert_eq!(names(&mut m), ["C.TXT 3"]);
    }

    #[test]
    fn del_takes_addresses_of_one_kind() {
        let of = |args: &[&str]| targets(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["host:a.bas"]).unwrap(), None);
        assert_eq!(of(&["x:A.BAS"]).unwrap(), Some(vec![(PocketDrive::X, "A.BAS".to_string())]));
        assert_eq!(of(&["S2:A.BAS", "host:a.bas"]).unwrap_err().code(), Code::PocketMixed);
        assert_eq!(of(&["S2:"]).unwrap_err().code(), Code::DriveNoName);
    }

    #[test]
    fn only_a_pc1600_has_these_drives() {
        let o = |device| DiskPutOptions {
            device,
            format: None,
            start_address: None,
            run_address: None,
            include_dirs: Vec::new(),
            raw: true,
            propose_name: false,
        };
        let config = Config::from_text("");
        let addr = parse_pocket("S2:").unwrap();
        let plan = |d| plan_put(Vec::new(), "S2:", &addr, o(d), &config, &mut Told::default()).map(|f| f.len());
        assert_eq!(plan(Some(Device::Pc1403)).unwrap_err().code(), Code::PocketOnlyPc1600);
        assert_eq!(plan(Some(Device::Pc1600)).unwrap(), 0);
    }
}
