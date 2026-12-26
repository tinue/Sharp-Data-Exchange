//! `put`, `get`, `dir` and `del` on the drives of a PC-1600 (`S2:`), through the sde manager
//! ([`crate::manager`]), which is sent first when it isn't running there.

use std::time::Duration;

use sharpdx::config::Config;
use sharpdx::diskfs::{DirEntry, FileName, Pattern};
use sharpdx::registry::{Device, Link};
use sharpdx::{bail, msg, Code, Message, Result};

use crate::anywhere::{self, Target};
use crate::convert::Request;
use crate::disk_cmd::{self, Directory, DiskFile, DiskGetOptions, FileEntry, ListedFile, Place, StoreFile, StoreInput};
use crate::hints::{self, Steps, What};
use crate::link::{self, Probe};
use crate::location::{parse_pocket, PocketAddr, PocketDrive};
use crate::manager::{self, Manager, VERSION};
use crate::monitor::{Event, Monitor};
use crate::paths::Dest;
use crate::pocket_device::{no_flow_control, pocket_device, serial_link, PocketDevice};
use crate::pocket_plan::{self, Listing};
use crate::put::Same;
use crate::serial::{self, Transport};
use crate::settings::Settings;

const COMPUTER: Device = PocketDrive::COMPUTER;
/// A running manager says that it is ready every half second.
const LISTEN_TIME: Duration = Duration::from_millis(1500);
/// From the last byte sent until the manager says so.
const START_TIME: Duration = Duration::from_secs(8);

/// How to reach the PC-1600; `None`: as the settings and what is connected say.
#[derive(Clone, Debug, Default)]
pub struct Reach {
    /// `-d`: only a PC-1600 has these drives.
    pub device: Option<Device>,
    /// Serial or the emulator; `None`: as the settings say.
    pub link: Option<Link>,
    pub port: Option<String>,
    pub no_flow_control: Option<bool>,
    pub hints: Option<bool>,
}

/// The way to the PC-1600, decided. The port is open only while something is asked.
pub struct Way {
    port: String,
    pocket: PocketDevice,
    no_flow: bool,
    hints: bool,
    pub steps: Steps,
}

/// What is running on the PC-1600.
pub enum Found {
    Manager(Manager<Box<dyn Transport>>),
    /// A manager of another version.
    Other(u8, Manager<Box<dyn Transport>>),
    Nothing,
}

impl Way {
    /// What to do on the PC-1600 before the manager is sent over `link`; with or without RTS/CTS.
    pub fn steps_for(r: &Reach, link: Link, config: &Config) -> Steps {
        let pocket = pocket_device(COMPUTER, link);
        let no_flow = no_flow_control(r.no_flow_control, pocket, &Settings::of(config, COMPUTER));
        let (via, flow) = serial_link(pocket, no_flow);
        hints::put(COMPUTER, via, What::Machine, flow)
    }

    /// What `sde` has to be told to go the same way.
    pub fn same(link: Link, config: &Config) -> Same {
        let by_itself = link::links_both_ways(COMPUTER, config)[0];
        Same::of(None, COMPUTER, link, Some(by_itself), false)
    }

    pub fn to(r: &Reach, config: &Config, probe: &dyn Probe) -> Result<Way> {
        pocket_plan::only_pc1600(r.device)?;
        let route = link::route_both_ways(COMPUTER, r.link, r.port.as_deref(), config, probe)?;
        let pocket = pocket_device(COMPUTER, route.link());
        let s = Settings::of(config, COMPUTER);
        let no_flow = no_flow_control(r.no_flow_control, pocket, &s);
        pocket.check_no_flow_control(no_flow)?;
        let port = route.address().unwrap_or_default().to_string();
        let steps = Way::steps_for(r, route.link(), config);
        Ok(Way { port, pocket, no_flow, hints: s.hints(r.hints), steps })
    }

    pub fn port(&self) -> &str {
        &self.port
    }

    /// The manager uses neither RTS nor CTS, so that a cable without them will do.
    fn open(&self) -> Result<Manager<Box<dyn Transport>>> {
        serial::open_alone(&self.port, self.pocket).map(Manager::new)
    }

    /// Only listens, and greets a manager that can be used.
    pub fn find(&self, mon: &mut dyn Monitor) -> Result<Found> {
        mon.note(msg::port_using(&self.port));
        let mut manager = self.open()?;
        Ok(match manager.listen(LISTEN_TIME, mon)? {
            None => Found::Nothing,
            Some(v) => {
                manager.hello(mon)?;
                if v == VERSION { Found::Manager(manager) } else { Found::Other(v, manager) }
            }
        })
    }

    /// Send the manager to a waiting `BLOAD`, and wait until it runs.
    pub fn start(&self, mon: &mut dyn Monitor) -> Result<Manager<Box<dyn Transport>>> {
        let (program, header) = manager::program();
        mon.status(msg::pocket_sending(program.len()));
        {
            let mut transport = serial::open_transport(&self.port, self.pocket, self.no_flow)?;
            crate::sender::send_data(&mut transport, self.pocket, header, &program, self.no_flow, mon)?;
        }
        let mut manager = self.open()?;
        if manager.listen(START_TIME, mon)?.is_none() {
            bail!(msg::pocket_no_start());
        }
        manager.hello(mon)?;
        Ok(manager)
    }

    /// The manager, which is sent first if it isn't running. One of another version is ended: only
    /// then can the new one be loaded.
    pub fn connect(&self, mon: &mut dyn Monitor) -> Result<Manager<Box<dyn Transport>>> {
        match self.find(mon)? {
            Found::Manager(m) => return Ok(m),
            Found::Other(v, mut m) => {
                m.bye(mon)?;
                if !self.hints {
                    // No BLOAD is waiting: the PC-1600 has only just come back to BASIC.
                    bail!(msg::pocket_other_version(v, VERSION));
                }
                mon.status(msg::pocket_replacing(v, VERSION));
            }
            Found::Nothing => mon.status(msg::pocket_no_manager()),
        }
        if self.hints {
            mon.event(Event::Hints(self.steps.lines()));
            mon.ready();
            mon.check_cancelled()?;
        }
        self.start(mon)
    }

    /// Keep the port and stay with the running manager, until it is gone or `mon` cancels.
    pub fn watch(&self, mon: &mut dyn Monitor) -> Result<std::convert::Infallible> {
        self.open()?.watch(LISTEN_TIME, mon)
    }

    /// The manager that has been running.
    pub fn again(&self, mon: &mut dyn Monitor) -> Result<Manager<Box<dyn Transport>>> {
        match self.find(mon)? {
            Found::Manager(m) => Ok(m),
            _ => bail!(msg::pocket_gone()),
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
    Way::to(r, config, probe)?.connect(mon)
}

// ── put ─────────────────────────────────────────────────────────────────

/// What a dry run says about `files`: it doesn't connect.
pub fn describe_put(files: &[StoreFile], drive: PocketDrive) -> Vec<Message> {
    let mut lines: Vec<Message> = files.iter().map(|f| f.dry_report(false)).collect();
    lines.push(msg::pocket_unchecked(drive));
    lines
}

/// Store the files; each one is reported once it is there. A name that is taken without
/// `force`, or too little space, is found before anything is written. Files that take no more than those
/// they replace go first: then all fit if they do together.
pub fn put(
    manager: &mut Manager<impl Transport>,
    drive: PocketDrive,
    files: &[StoreFile],
    force: bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    for (i, f) in files.iter().enumerate() {
        if files[..i].iter().any(|g| g.name == f.name) {
            bail!(msg::drive_same_target(&f.input, f.name));
        }
    }
    let space = manager.space(drive, mon)?;
    let clusters = |f: &StoreFile| space.clusters(f.bytes.len() as u64);
    let mut there = Vec::new();
    for f in files {
        let old = manager.list(drive, &Pattern::exactly(&f.name), mon)?.pop();
        if let Some(e) = old.as_ref().filter(|_| !force) {
            bail!(if e.is_protected() { msg::disk_protected(f.name) } else { msg::disk_exists(f.name) });
        }
        there.push((f, old));
    }
    let freed = |old: &Option<DirEntry>| old.as_ref().map_or(0, |e| space.clusters(e.size.into()));
    let needed: u64 = files.iter().map(clusters).sum();
    if needed > space.free_clusters + there.iter().map(|(_, old)| freed(old)).sum::<u64>() {
        bail!(msg::pocket_no_room(drive, needed * space.cluster, space.free_bytes()));
    }
    there.sort_by_key(|(f, old)| old.is_none() || clusters(f) > freed(old));
    for (f, old) in there {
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

/// One file off a drive, and what becomes of it.
pub struct Fetch {
    pub drive: PocketDrive,
    pub name: FileName,
    pub target: Target,
    pub request: Request,
    /// As it is stored.
    pub copy: bool,
}

/// Fetch each file and write it. One that can't be written, or whose name is taken without `replace`,
/// is reported in the answer and doesn't stop the others; an error of the connection does.
pub fn take(
    manager: &mut Manager<impl Transport>,
    files: Vec<Fetch>,
    replace: bool,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Vec<(FileName, Message)>> {
    let mut failed = Vec::new();
    for f in files {
        let found = match matching(manager, f.drive, &f.name.to_string(), mon) {
            Err(e) if e.code() == Code::DiskNotFound => {
                failed.push((f.name, e.message().clone()));
                continue;
            }
            found => found?,
        };
        let file = StoreInput::Disk(DiskFile { name: f.name, bytes: manager.fetch(f.drive, &found[0], mon)? });
        let r = Request { device: Some(COMPUTER), ..f.request };
        let written = anywhere::plan_input(file, &f.target, &r, f.copy, config, None, mon).and_then(|p| p.run(replace, mon));
        match written {
            Ok(lines) => lines.into_iter().for_each(|line| mon.event(Event::Result(line))),
            Err(e) if e.code() == Code::RunCancelled => return Err(e),
            Err(e) => failed.push((f.name, e.message().clone())),
        }
    }
    Ok(failed)
}

/// What is on a drive, or why it can't be used.
pub type Surveyed = (PocketDrive, std::result::Result<Listing, Message>);

/// Whether an error says that the manager can't be asked any more.
pub fn is_gone(e: Code) -> bool {
    matches!(e, Code::PocketEnded | Code::PocketNoAnswer | Code::PocketGone) || e.name().starts_with("port.")
}

/// Every drive of the PC-1600.
pub fn survey(manager: &mut Manager<impl Transport>, mon: &mut dyn Monitor) -> Result<Vec<Surveyed>> {
    let mut all = Vec::new();
    for &drive in PocketDrive::of(COMPUTER) {
        let there = match listing(manager, drive, mon) {
            Ok(l) => Ok(l),
            Err(e) if is_gone(e.code()) || e.code() == Code::RunCancelled => return Err(e),
            Err(e) => Err(e.message().clone()),
        };
        all.push((drive, there));
    }
    Ok(all)
}

/// The files of a drive and its space, for a plan.
pub fn listing(manager: &mut Manager<impl Transport>, drive: PocketDrive, mon: &mut dyn Monitor) -> Result<Listing> {
    let space = manager.space(drive, mon)?;
    let files = manager.list(drive, &Pattern::parse("*")?, mon)?;
    Ok(Listing { files: files.iter().map(ListedFile::from).collect(), free: space.free_bytes(), cluster: space.cluster })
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
    let named = |(arg, a): (&String, PocketAddr)| {
        Ok((a.drive, a.require_name(arg, msg::drive_files_to_delete())?.to_string()))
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
    use crate::convert::tests::scratch;
    use crate::disk_cmd::DiskPutOptions;
    use crate::manager::simulated::Simulated;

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
    fn files_that_fit_together_are_stored_in_whatever_order_they_are_given() {
        let mut m = manager(5);
        let mut told = Told::default();
        put(&mut m, PocketDrive::S2, &[file("B.DAT", 2048)], false, &mut told).unwrap();
        // One cluster is free, and three more once B.DAT is smaller.
        put(&mut m, PocketDrive::S2, &[file("A.DAT", 2048), file("B.DAT", 1)], true, &mut told).unwrap();
        assert_eq!(names(&mut m), ["B.DAT 1", "A.DAT 2048"]);
        let e = put(&mut m, PocketDrive::S2, &[file("C.DAT", 1), file("B.DAT", 1)], true, &mut told).unwrap_err();
        assert_eq!(e.code(), Code::PocketNoRoom);
        assert_eq!(names(&mut m), ["B.DAT 1", "A.DAT 2048"]);
    }

    #[test]
    fn the_survey_says_why_a_drive_is_no_place_for_files() {
        let mut m = manager(4);
        let mut told = Told::default();
        put(&mut m, PocketDrive::S2, &[file("A.DAT", 600)], false, &mut told).unwrap();
        let all = survey(&mut m, &mut told).unwrap();
        let what = |d| all.iter().find(|s| s.0 == d).unwrap().1.as_ref();
        assert_eq!(all.len(), 4);
        let s2 = what(PocketDrive::S2).unwrap();
        assert_eq!((s2.files[0].name.as_str(), s2.files[0].size, s2.free, s2.cluster), ("A.DAT", 600, 1024, 512));
        assert_eq!(what(PocketDrive::X).unwrap_err().code(), Code::PocketNotReady);
        m.transport().ends_after = Some(0);
        assert!(is_gone(survey(&mut m, &mut told).unwrap_err().code()));
    }

    #[test]
    fn files_are_taken_into_a_folder_and_onto_a_floppy_side() {
        let d = scratch("take");
        let image = d.join("P.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        let side = format!("{}:0:", image.to_string_lossy());
        let config = Config::from_text("");
        let mut told = Told::default();
        let mut m = manager(50);
        let mut listing = file("A.BAS", 0);
        listing.bytes = b"10 PRINT 1\r\n\x1A".to_vec();
        put(&mut m, PocketDrive::S2, &[listing, file("B.DAT", 700)], false, &mut told).unwrap();

        let fetch = |name: &str, target: &Target, copy| Fetch {
            drive: PocketDrive::S2,
            name: FileName::parse(name).unwrap(),
            target: target.clone(),
            request: Request::default(),
            copy,
        };
        let folder = Target::Files(Dest::Dir(d.clone()));
        let mut run = |m: &mut Manager<Simulated>, files, replace| {
            take(m, files, replace, &config, &mut told).unwrap().iter().map(|f| f.1.code()).collect::<Vec<_>>()
        };
        let there = std::fs::read(d.join("A.BAS"));
        assert!(there.is_err());
        assert!(run(&mut m, vec![fetch("A.BAS", &folder, true)], false).is_empty());
        assert_eq!(std::fs::read(d.join("A.BAS")).unwrap(), b"10 PRINT 1\r\n\x1A");
        // A name that is taken, and a file that has gone, don't stop the others.
        let three = |copy| vec![fetch("A.BAS", &folder, copy), fetch("NO.DAT", &folder, copy), fetch("B.DAT", &folder, copy)];
        assert_eq!(run(&mut m, three(true), false).len(), 2);
        assert_eq!(std::fs::read(d.join("B.DAT")).unwrap(), vec![b'x'; 700]);
        assert_eq!(run(&mut m, three(true), true), [Code::DiskNotFound]);

        let onto = Target::Drive(side.clone());
        assert!(run(&mut m, vec![fetch("B.DAT", &onto, true)], false).is_empty());
        assert_eq!(run(&mut m, vec![fetch("B.DAT", &onto, true)], false).len(), 1);
        assert_eq!(disk_cmd::list(&side, &config).unwrap().files[0].size, 700);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sde_is_told_the_link_only_if_it_would_take_another() {
        let told = |link, settings: &str| {
            let s = Way::same(link, &Config::from_text(settings));
            (s.device, s.emulator, s.setting)
        };
        let d = Some(COMPUTER);
        assert_eq!(told(Link::Serial, ""), (None, false, None));
        assert_eq!(told(Link::Emulator, ""), (d, true, None));
        let first = "pc1600.link = emulator, serial";
        assert_eq!(told(Link::Serial, first), (d, false, Some("pc1600.link=serial".into())));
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
        let plan = |d| pocket_plan::store(Vec::new(), "S2:", &addr, o(d), &config, &mut Told::default()).map(|f| f.len());
        assert_eq!(plan(Some(Device::Pc1403)).unwrap_err().code(), Code::PocketOnlyPc1600);
        assert_eq!(plan(Some(Device::Pc1600)).unwrap(), 0);
    }
}
