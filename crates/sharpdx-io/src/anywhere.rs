//! `convert` between any two places: from a file of your computer or a file on a floppy side
//! or host drive, to a folder, a file or a drive. One input at a time, for a user interface;
//! the conversions are those of [`crate::convert`] and [`crate::disk_cmd`].

use sharpdx::config::Config;
use sharpdx::{bail, msg, Message, Result};

use crate::convert::{self, Request};
use crate::disk_cmd::{self, DiskFile, DiskGetOptions, DiskPutOptions, StoreFile, StoreInput, StorePlan};
use crate::location::{self, PocketDrive};
use crate::monitor::Monitor;
use crate::paths::Dest;
use crate::pocket_plan::{self, Listing, PocketStore};
use crate::plan::{Plan, Write};
use crate::settings::{Output, Settings};

/// Where the result goes.
#[derive(Clone, Debug)]
pub enum Target {
    Files(Dest),
    /// A drive's address: `<image>.floppy.yaml:<side>:[NAME]`, `host:<folder>:[NAME]`, or on a
    /// PC-1600 `S2:[NAME]`.
    Drive(String),
}

/// What a conversion writes.
pub enum AnyPlan {
    Files(Box<Plan>),
    Store(StorePlan),
    /// Onto a drive of a PC-1600; [`crate::pocket_drive`] sends it.
    Pocket(PocketStore),
    /// Off a drive of a PC-1600, which [`crate::pocket_drive`] does: what is expected.
    Later(Box<AnyPlan>),
}

impl AnyPlan {
    /// What will be written, and whether each replaces a file.
    pub fn writes(&self) -> Result<Vec<(Write, bool)>> {
        match self {
            AnyPlan::Files(p) => Ok(p.writes.iter().map(|w| (w.clone(), p.replaces(w))).collect()),
            AnyPlan::Store(p) => Ok(p.writes()?.into_iter().zip(p.replaces()?).collect()),
            AnyPlan::Pocket(p) => Ok(p.writes().into_iter().zip(p.replaces()).collect()),
            AnyPlan::Later(p) => p.writes(),
        }
    }

    /// Of a target with a limited space: the bytes free now, and how many fewer will be (negative if it
    /// replaces larger files). An error if the files don't fit.
    pub fn space(&self) -> Result<Option<(u64, i64)>> {
        match self {
            AnyPlan::Files(_) => Ok(None),
            AnyPlan::Store(p) => p.space(),
            AnyPlan::Pocket(p) => p.space().map(Some),
            AnyPlan::Later(p) => p.space(),
        }
    }

    /// Write it; without `replace` a file that is there is an error.
    pub fn run(self, replace: bool, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
        match self {
            AnyPlan::Files(p) => p.run(replace, mon),
            AnyPlan::Store(p) => {
                mon.check_cancelled()?;
                p.run(replace, false)
            }
            AnyPlan::Pocket(_) | AnyPlan::Later(_) => bail!(msg::pocket_needs_connection()),
        }
    }
}

/// The file on a drive that `input` names; `None` for a file of your computer.
pub fn read_from_drive(input: &str, r: &Request, config: &Config, mon: &mut dyn Monitor) -> Result<Option<DiskFile>> {
    let Some(addr) = location::parse(input)?.filter(|a| a.name.is_some()) else {
        return Ok(None);
    };
    let mut files = disk_cmd::read_files(input, &addr, r.device, config, mon)?;
    if files.len() != 1 {
        bail!(msg::drive_one_file(input));
    }
    Ok(files.pop())
}

/// `input` converted for a drive of a PC-1600, `arg`, to be sent by [`crate::pocket_drive::put`].
pub fn for_pocket(
    input: &str,
    arg: &str,
    r: &Request,
    copy: bool,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<(PocketDrive, Vec<StoreFile>)> {
    match plan(input, &Target::Drive(arg.into()), r, copy, config, None, mon)? {
        AnyPlan::Pocket(p) => Ok((p.drive, p.files)),
        _ => bail!(msg::drive_not_a_drive(arg)),
    }
}

/// What converting `input` to `target` writes; with `copy`, the same bytes, whatever they are.
/// `listing`: what is on the drive of the PC-1600 that is input or target; `None`: not known.
pub fn plan(
    input: &str,
    target: &Target,
    r: &Request,
    copy: bool,
    config: &Config,
    listing: Option<&Listing>,
    mon: &mut dyn Monitor,
) -> Result<AnyPlan> {
    mon.check_cancelled()?;
    if let Some(addr) = pocket_plan::file_on_drive(input) {
        return pocket_plan::plan_off(&addr, target, r, copy, config, listing);
    }
    let input = match read_from_drive(input, r, config, mon)? {
        Some(f) => StoreInput::Disk(f),
        None => StoreInput::Host(input.into()),
    };
    plan_input(input, target, r, copy, config, listing, mon)
}

/// The same for a file off a drive that has been read.
pub(crate) fn plan_input(
    input: StoreInput,
    target: &Target,
    r: &Request,
    copy: bool,
    config: &Config,
    listing: Option<&Listing>,
    mon: &mut dyn Monitor,
) -> Result<AnyPlan> {
    match (input, target) {
        (StoreInput::Host(input), Target::Files(dest)) if copy => convert::plan_copy(&input, dest, mon).map(files),
        (StoreInput::Host(input), Target::Files(dest)) => convert::plan(&input, dest, r, config, mon).map(files),
        (StoreInput::Disk(f), Target::Files(dest)) => off(&f, dest, r, copy, config, mon).map(files),
        (input, Target::Drive(arg)) => onto(input, arg, r, copy, config, listing, mon),
    }
}

fn files(p: Plan) -> AnyPlan {
    AnyPlan::Files(Box::new(p))
}

fn off(f: &DiskFile, dest: &Dest, r: &Request, raw: bool, config: &Config, mon: &mut dyn Monitor) -> Result<Plan> {
    if matches!(r.format, Some(Output::Img | Output::Tap)) {
        bail!(msg::convert_not_off_a_drive());
    }
    let s = Settings::for_typed(config, r.device);
    let o = DiskGetOptions {
        device: r.device,
        format: r.format.and_then(Output::file_format),
        tape: if raw { None } else { r.tape.for_format(r.format, &s)? },
        raw,
        eol: s.eol(r.eol),
    };
    disk_cmd::plan_off(f, dest, &o, mon)
}

fn onto(
    input: StoreInput,
    arg: &str,
    r: &Request,
    raw: bool,
    config: &Config,
    listing: Option<&Listing>,
    mon: &mut dyn Monitor,
) -> Result<AnyPlan> {
    if matches!(r.format, Some(Output::Wav | Output::Img | Output::Tap)) {
        bail!(msg::convert_not_onto_a_drive());
    }
    let o = DiskPutOptions {
        device: r.device,
        format: r.format.and_then(Output::file_format),
        start_address: r.start_address,
        run_address: r.run_address,
        include_dirs: r.include_dirs.clone(),
        raw,
        propose_name: r.propose_name,
    };
    if let Some(addr) = location::parse_pocket(arg) {
        return pocket_plan::plan_onto(input, arg, &addr, o, config, listing, mon);
    }
    let addr = location::parse(arg)?.ok_or_else(|| msg::drive_not_a_drive(arg))?;
    disk_cmd::plan_store(vec![input], arg, &addr, &o, config, mon).map(AnyPlan::Store)
}
