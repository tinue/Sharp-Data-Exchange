//! What a transfer onto or off a drive of a PC-1600 (`S2:`) would write, planned without a
//! connection: what is on the drive is in a [`Listing`] that was read before. The transfer itself is
//! [`crate::pocket_drive`]'s, which checks everything again.

use sharpdx::diskfs::FileName;
use sharpdx::registry::Device;
use sharpdx::{bail, msg, Message, Result};

use crate::anywhere::{self, AnyPlan, Target};
use crate::convert::Request;
use crate::disk_cmd::{self, DiskFile, DiskPutOptions, ListedFile, StoreFile, StoreInput, StoreTo};
use crate::location::{parse_pocket, PocketAddr, PocketDrive};
use crate::monitor::{Monitor, Silent};
use crate::plan::{Plan, Write};
use crate::settings::Output;
use sharpdx::config::Config;

const COMPUTER: Device = Device::Pc1600;

/// What was on a drive when it was last read.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub files: Vec<ListedFile>,
    pub free: u64,
    /// The bytes that files take at once; 0: not known.
    pub cluster: u64,
}

impl Listing {
    fn find(&self, name: &FileName) -> Option<&ListedFile> {
        self.files.iter().find(|f| f.name == name.to_string())
    }

    fn takes(&self, size: u64) -> i64 {
        let one = self.cluster.max(1);
        (size.div_ceil(one) * one) as i64
    }
}

/// Files for a drive, converted.
pub struct PocketStore {
    pub files: Vec<StoreFile>,
    pub drive: PocketDrive,
    listing: Listing,
}

impl PocketStore {
    pub(crate) fn writes(&self) -> Vec<Write> {
        let path = |f: &StoreFile| format!("{}{}", self.drive, f.name).into();
        self.files.iter().map(|f| Write::new(path(f), f.bytes.clone(), f.what.clone(), f.device)).collect()
    }

    pub(crate) fn replaces(&self) -> Vec<bool> {
        self.files.iter().map(|f| self.listing.find(&f.name).is_some()).collect()
    }

    /// The bytes free, and how many fewer will be; an error if the files don't fit.
    pub(crate) fn space(&self) -> Result<(u64, i64)> {
        let l = &self.listing;
        let one = |f: &StoreFile| l.takes(f.bytes.len() as u64) - l.find(&f.name).map_or(0, |old| l.takes(old.size));
        let takes: i64 = self.files.iter().map(one).sum();
        if takes > l.free as i64 {
            let needed: i64 = self.files.iter().map(|f| l.takes(f.bytes.len() as u64)).sum();
            bail!(msg::pocket_no_room(self.drive, needed as u64, l.free));
        }
        Ok((l.free, takes))
    }
}

/// Every input converted for the drive `addr`, as `arg` names it; nothing is sent.
pub fn store(
    inputs: Vec<StoreInput>,
    arg: &str,
    addr: &PocketAddr,
    mut o: DiskPutOptions,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Vec<StoreFile>> {
    only_pc1600(o.device)?;
    o.device = Some(COMPUTER);
    let to = StoreTo {
        arg,
        name: addr.name.as_deref(),
        label: msg::pocket_drive(addr.drive),
        name_hint: msg::drive_rename_first(),
    };
    disk_cmd::prepare_store(inputs, &to, &o, config, mon)
}

/// `-d`: only a PC-1600 has these drives.
pub(crate) fn only_pc1600(typed: Option<Device>) -> Result<()> {
    match typed {
        Some(d) if d != COMPUTER => bail!(msg::pocket_only_pc1600(sharpdx::decide::computer_name(d))),
        _ => Ok(()),
    }
}

pub(crate) fn plan_onto(
    input: StoreInput,
    arg: &str,
    addr: &PocketAddr,
    o: DiskPutOptions,
    config: &Config,
    listing: Option<&Listing>,
    mon: &mut dyn Monitor,
) -> Result<AnyPlan> {
    let files = store(vec![input], arg, addr, o, config, mon)?;
    Ok(AnyPlan::Pocket(PocketStore { files, drive: addr.drive, listing: listing.cloned().unwrap_or_default() }))
}

/// A file that stays on its drive until the transfer: of what will be written only the names and
/// sizes are known, and they are the best guess, as the name may depend on what is in the file.
pub(crate) fn plan_off(
    addr: &PocketAddr,
    target: &Target,
    r: &Request,
    copy: bool,
    config: &Config,
    listing: Option<&Listing>,
) -> Result<AnyPlan> {
    let name = FileName::parse(addr.name.as_deref().unwrap_or_default())?;
    let size = match listing {
        Some(l) => l.find(&name).ok_or_else(|| msg::disk_not_found(name))?.size,
        None => 0,
    };
    let bytes = vec![0; size as usize];
    let inside = match target {
        Target::Files(dest) => {
            let path = dest.path(&expected_name(&name, r.format, copy), "");
            let writes = vec![Write::new(path, bytes, expected_form(r.format, copy), Some(COMPUTER))];
            AnyPlan::Files(Box::new(Plan { writes, ..Plan::default() }))
        }
        Target::Drive(_) => {
            let file = StoreInput::Disk(DiskFile { name, bytes });
            anywhere::plan_input(file, target, r, copy, config, None, &mut Silent)?
        }
    };
    Ok(AnyPlan::Later(Box::new(inside)))
}

/// As `disk_cmd::plan_off` names what it finds in a file of that name.
fn expected_name(name: &FileName, format: Option<Output>, copy: bool) -> String {
    if copy || name.ext() != "BAS" {
        return name.to_string();
    }
    format!("{}.{}", name.stem(), if format == Some(Output::Binary) { "bbas" } else { "bas" })
}

fn expected_form(format: Option<Output>, copy: bool) -> Message {
    match format {
        _ if copy => msg::form_unchanged(),
        Some(Output::Binary) => msg::pocket_form_kept(),
        _ => msg::pocket_form_converted(),
    }
}

/// The address of one file on a drive of a PC-1600.
pub(crate) fn file_on_drive(input: &str) -> Option<PocketAddr> {
    parse_pocket(input).filter(|a| a.name.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examine::{self, Conversion};
    use sharpdx::Code;

    fn listing(free: u64) -> Listing {
        let file = |name: &str, size| ListedFile { name: name.into(), size, protected: false };
        Listing { files: vec![file("A.BAS", 600), file("B.DAT", 10)], free, cluster: 512 }
    }

    fn plan(input: &str, target: &Target, r: &Request, copy: bool, l: &Listing) -> Result<AnyPlan> {
        anywhere::plan(input, target, r, copy, &Config::from_text(""), Some(l), &mut Silent)
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sde_pocket_plan_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn onto_a_drive_the_listing_tells_what_is_replaced_and_the_space() {
        let d = scratch("onto");
        let f = d.join("a.bas");
        std::fs::write(&f, "10 PRINT 1\n").unwrap();
        let input = f.to_string_lossy();
        let onto = |to: &str, l: &Listing| plan(&input, &Target::Drive(to.into()), &Request::default(), false, l).unwrap();
        let p = onto("S2:", &listing(1024));
        let writes = p.writes().unwrap();
        assert_eq!((writes[0].0.path.to_str(), writes[0].1), (Some("S2:A.BAS"), true));
        assert_eq!(p.space().unwrap(), Some((1024, -512)), "one cluster for two");
        let p = onto("S2:NEW.BAS", &listing(100));
        assert!(!p.writes().unwrap()[0].1);
        assert_eq!(p.space().unwrap_err().code(), Code::PocketNoRoom);
        assert_eq!(p.run(true, &mut Silent).unwrap_err().code(), Code::PocketNeedsConnection);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn off_a_drive_the_names_are_foreseen() {
        let d = scratch("off");
        std::fs::write(d.join("A.BAS"), "").unwrap();
        let folder = Target::Files(crate::paths::Dest::Dir(d.clone()));
        let name = |input: &str, format, copy| {
            let r = Request { format, ..Request::default() };
            let p = plan(input, &folder, &r, copy, &listing(0)).unwrap();
            let (w, replaces) = p.writes().unwrap().remove(0);
            (w.path.file_name().unwrap().to_string_lossy().into_owned(), w.bytes.len(), replaces)
        };
        assert_eq!(name("S2:A.BAS", None, true), ("A.BAS".into(), 600, true));
        assert_eq!(name("S2:A.BAS", Some(Output::Binary), false).0, "A.bbas");
        assert_eq!(name("S2:A.BAS", None, false).0, "A.bas");
        assert_eq!(name("S2:B.DAT", None, false), ("B.DAT".into(), 10, false));
        let gone = plan("S2:C.DAT", &folder, &Request::default(), true, &listing(0));
        assert_eq!(gone.err().unwrap().code(), Code::DiskNotFound);

        let image = d.join("P.floppy.yaml");
        disk_cmd::create(&image).unwrap();
        let side = Target::Drive(format!("{}:0:", image.to_string_lossy()));
        let p = plan("S2:A.BAS", &side, &Request::default(), true, &listing(0)).unwrap();
        assert!(p.space().unwrap().unwrap().1 >= 600);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_on_a_drive_is_not_looked_into() {
        let offers = |drive: Option<&str>| {
            let r = Request::default();
            let x = examine::examine("S2:A.BAS", drive, &r, &Config::from_text(""), false, &mut Silent).unwrap();
            assert_eq!((x.device, x.problem.is_none()), (Some(COMPUTER), true));
            x.offers.iter().map(|o| o.conversion).collect::<Vec<_>>()
        };
        assert_eq!(offers(None), [Conversion::Fetch, Conversion::KeepTokenized, Conversion::Copy]);
        assert_eq!(offers(Some("host:/tmp:")), [Conversion::Copy]);
    }
}
