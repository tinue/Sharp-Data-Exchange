//! From where to where files can go: the pairs of places a user interface offers, and why the
//! others don't work.

use crate::location::PocketDrive;
use sharpdx::decide::computer_name;
use sharpdx::registry::Device;
use sharpdx::{msg, Message};

/// Where files are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A folder of this computer, also one used as a host drive.
    Folder,
    /// One side of a floppy image.
    Floppy,
    /// A pocket computer, over a link.
    Pocket,
    /// The pocket computer that Calc-U-1600 runs.
    Emulator,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Folder, Place::Floppy, Place::Pocket, Place::Emulator];

    pub fn key(self) -> &'static str {
        match self {
            Place::Folder => "folder",
            Place::Floppy => "floppy",
            Place::Pocket => "pocket",
            Place::Emulator => "emulator",
        }
    }

    pub fn from_key(key: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|p| p.key() == key)
    }

    fn is_device(self) -> bool {
        matches!(self, Place::Pocket | Place::Emulator)
    }
}

/// What a pair does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Convert,
    /// To a pocket computer.
    Send,
    /// To the emulator.
    Load,
    /// From either.
    Receive,
}

impl Way {
    pub fn key(self) -> &'static str {
        match self {
            Way::Convert => "convert",
            Way::Send => "send",
            Way::Load => "load",
            Way::Receive => "receive",
        }
    }
}

/// Calc-U-1600, as far as it can be seen from outside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Emulator {
    pub running: bool,
    /// The models whose serial port is there: the one it runs, a PC-1600 with a CE-158 also as a
    /// PC-1500. Empty while it runs a model without one: which, it doesn't tell.
    pub models: Vec<Device>,
}

/// Why Calc-U-1600 doesn't take a file that fits `fits` (empty: not known) now.
pub fn emulator_problem(fits: &[Device], emulator: &Emulator) -> Option<Message> {
    if !emulator.running {
        return Some(msg::pair_emulator_not_running());
    }
    let wanted = *fits.first()?;
    if !fits.iter().any(|d| d.is_emulated()) {
        return Some(msg::pair_not_emulated(computer_name(wanted)));
    }
    let running = *emulator.models.first()?;
    if fits.iter().any(|d| emulator.models.contains(d)) {
        return None;
    }
    let wanted = fits.iter().copied().find(|d| d.is_emulated()).unwrap_or(wanted);
    Some(msg::pair_other_model(computer_name(running), computer_name(wanted)))
}

/// Why files can't be stored as a disk drive has them; `files`: the computers each fits.
pub fn drive_problem(files: &[Vec<Device>]) -> Option<Message> {
    let none = files.iter().find(|f| !f.is_empty() && !f.iter().any(|d| d.has_disk_drive()))?;
    Some(msg::pair_no_drive(computer_name(none[0])))
}

/// Why Calc-U-1600 has no drive for a floppy side's files now: only the sde manager takes them there.
fn own_drives(emulator: &Emulator) -> Option<Message> {
    if !emulator.running {
        return Some(msg::pair_emulator_not_running());
    }
    let has = emulator.models.iter().any(|d| !PocketDrive::of(*d).is_empty());
    (!has).then(msg::pair_floppy_and_emulator)
}

/// What going from `from` to `to` does, or why that is not possible. `files`: for each file
/// selected, the computers it fits.
pub fn way(from: Place, to: Place, files: &[Vec<Device>], emulator: &Emulator) -> Result<Way, Message> {
    use Place::*;
    if from.is_device() && to.is_device() {
        return Err(msg::pair_two_devices());
    }
    match (from, to) {
        (Folder, Folder) | (Floppy, Folder) => Ok(Way::Convert),
        // Only through the sde manager, off the pocket computer's own drives.
        (Pocket, Floppy) => Ok(Way::Receive),
        (Emulator, Floppy) => own_drives(emulator).map_or(Ok(Way::Receive), Err),
        (_, Floppy) => drive_problem(files).map_or(Ok(Way::Convert), Err),
        // A floppy side as the disk drive X:, whole, or its files onto the pocket computer's own drives.
        (_, Pocket) => Ok(Way::Send),
        (Floppy, Emulator) => own_drives(emulator).map_or(Ok(Way::Load), Err),
        (_, Emulator) => emulator_problem(files.first().map_or(&[], Vec::as_slice), emulator).map_or(Ok(Way::Load), Err),
        (Pocket, _) => Ok(Way::Receive),
        (Emulator, _) if !emulator.running => Err(msg::pair_emulator_not_running()),
        (Emulator, _) if emulator.models.is_empty() => Err(msg::pair_emulator_cannot_send()),
        (Emulator, _) => Ok(Way::Receive),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;
    use Place::*;

    fn runs(models: &[Device]) -> super::Emulator {
        super::Emulator { running: true, models: models.to_vec() }
    }

    #[test]
    fn every_pair() {
        let e = runs(&[Device::Pc1600]);
        let ok = |from, to| way(from, to, &[], &e).map_err(|m| m.code());
        assert_eq!(ok(Folder, Folder), Ok(Way::Convert));
        assert_eq!(ok(Folder, Floppy), Ok(Way::Convert));
        assert_eq!(ok(Folder, Pocket), Ok(Way::Send));
        assert_eq!(ok(Folder, Emulator), Ok(Way::Load));
        assert_eq!(ok(Floppy, Folder), Ok(Way::Convert));
        assert_eq!(ok(Floppy, Floppy), Ok(Way::Convert));
        assert_eq!(ok(Floppy, Pocket), Ok(Way::Send));
        assert_eq!(ok(Floppy, Emulator), Ok(Way::Load));
        assert_eq!(ok(Pocket, Folder), Ok(Way::Receive));
        assert_eq!(ok(Pocket, Floppy), Ok(Way::Receive));
        assert_eq!(ok(Emulator, Folder), Ok(Way::Receive));
        assert_eq!(ok(Emulator, Floppy), Ok(Way::Receive));
        let other = runs(&[Device::Pc1500]);
        for (a, b) in [(Emulator, Floppy), (Floppy, Emulator)] {
            assert_eq!(way(a, b, &[], &other).unwrap_err().code(), Code::PairFloppyAndEmulator);
        }
        for (a, b) in [(Pocket, Pocket), (Pocket, Emulator), (Emulator, Pocket), (Emulator, Emulator)] {
            assert_eq!(ok(a, b), Err(Code::PairTwoDevices));
        }
    }

    #[test]
    fn what_the_emulator_runs() {
        let to = |files: &[Vec<Device>], e: &super::Emulator| way(Folder, Emulator, files, e).map_err(|m| m.code());
        let off = super::Emulator::default();
        assert_eq!(to(&[], &off), Err(Code::PairEmulatorNotRunning));
        assert_eq!(way(Emulator, Folder, &[], &off).unwrap_err().code(), Code::PairEmulatorNotRunning);
        // A model without a serial port: nothing is known of it, and it can't send.
        assert_eq!(way(Emulator, Folder, &[], &runs(&[])).unwrap_err().code(), Code::PairEmulatorCannotSend);
        assert_eq!(to(&[vec![Device::Pc1403]], &runs(&[])), Ok(Way::Load));
        assert_eq!(to(&[vec![Device::Pc1403]], &runs(&[Device::Pc1600])), Err(Code::PairOtherModel));
        assert_eq!(to(&[vec![Device::Pc1403, Device::Pc1600]], &runs(&[Device::Pc1600])), Ok(Way::Load));
        assert_eq!(to(&[vec![Device::Pc1421]], &runs(&[])), Err(Code::PairNotEmulated));
    }

    #[test]
    fn a_computer_without_a_drive() {
        let to = |f: &[Vec<Device>]| way(Folder, Floppy, f, &super::Emulator::default()).map_err(|m| m.code());
        assert_eq!(to(&[vec![Device::Pc1600], vec![Device::Pc1500]]), Err(Code::PairNoDrive));
        assert_eq!(to(&[vec![Device::Pc1500, Device::Pc1600], vec![]]), Ok(Way::Convert));
    }
}
