//! What can carry a file between this computer and a pocket computer or Calc-U-1600, which of it
//! is the usual one, and why the rest can't.

use sharpdx::config::Config;
use sharpdx::decide::computer_name;
use sharpdx::registry::Device;
use sharpdx::{msg, Message};

use crate::location::PocketDrive;
use crate::link::{emulator_socket, links_for, EmulatorApp, Link};
use crate::pairs::Emulator;
use crate::send_as::Offer;

/// A link, or the emulator's own way to open a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    Link(Link),
    /// Handed to Calc-U-1600, as if dropped on its window.
    Direct,
    /// The sde manager, onto and off the computer's own drives, whatever the file is.
    Manager,
}

impl Carry {
    pub fn key(self) -> &'static str {
        match self {
            Carry::Link(l) => l.key(),
            Carry::Direct => "direct",
            Carry::Manager => "manager",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Carrier {
    pub by: Carry,
    /// The one that is taken unless another is chosen.
    pub usual: bool,
    /// Why it can't carry this.
    pub refused: Option<Message>,
}

/// The usual one of `all`.
pub fn usual(all: &[Carrier]) -> Option<Carry> {
    all.iter().find(|c| c.usual).map(|c| c.by)
}

/// Between this computer and a real `d`, the links in a fixed order. `refused`: why a link that
/// `d` has can't carry this. The usual one is the first of the settings' that can; the disk drive
/// X: only while the Sharp Pocket Interface is plugged in.
fn over_links(d: Device, config: &Config, interface_there: bool, refused: impl Fn(Link) -> Option<Message>) -> Vec<Carrier> {
    let mut all: Vec<Carrier> = [Link::Serial, Link::Audio, Link::Interface]
        .into_iter()
        .map(|l| {
            let refused = if d.links().available.contains(&l) {
                refused(l)
            } else {
                let name = computer_name(d);
                Some(match l {
                    Link::Interface => msg::carrier_no_drive(name),
                    Link::Audio => msg::carrier_no_tape(name),
                    _ => msg::carrier_no_serial(name),
                })
            };
            Carrier { by: Carry::Link(l), usual: false, refused }
        })
        .collect();
    let can = |l: &Link| all.iter().any(|c| c.by == Carry::Link(*l) && c.refused.is_none());
    let there = |l: &Link| *l != Link::Interface || interface_there;
    let set = links_for(d, config);
    let first = set.iter().find(|l| can(l) && there(l)).or_else(|| set.iter().find(|l| can(l))).copied();
    let first = first.or_else(|| [Link::Serial, Link::Audio, Link::Interface].into_iter().find(|l| can(l)));
    for c in &mut all {
        c.usual = first.is_some_and(|l| c.by == Carry::Link(l));
    }
    all
}

/// The sde manager, on a computer it runs on. Never the usual one: it is another place there.
fn manager(d: Device, refused: Option<Message>) -> Option<Carrier> {
    (!PocketDrive::of(d).is_empty()).then_some(Carrier { by: Carry::Manager, usual: false, refused })
}

/// `all` with a floppy image on the other side: only the interface, which serves it, and the sde
/// manager go with one.
pub fn beside_floppy(mut all: Vec<Carrier>, sending: bool) -> Vec<Carrier> {
    for c in &mut all {
        let goes = c.by == Carry::Manager || (sending && c.by == Carry::Link(Link::Interface));
        if !goes {
            c.refused = Some(msg::pair_pocket_to_floppy());
        }
        c.usual = false;
    }
    if let Some(c) = all.iter_mut().find(|c| c.refused.is_none()) {
        c.usual = true;
    }
    all
}

/// To a real `d`. `forms`: what the file can be sent as over a link; without a file, `None`.
pub fn to_pocket(d: Device, forms: impl Fn(Link) -> Option<Vec<Offer>>, config: &Config, interface_there: bool) -> Vec<Carrier> {
    let mut all = over_links(d, config, interface_there, |l| no_form(forms(l)));
    all.extend(manager(d, None));
    all
}

/// From a real `d`. Its disk drive X: is served as a whole.
pub fn from_pocket(d: Device, config: &Config) -> Vec<Carrier> {
    let mut all = over_links(d, config, false, |l| (l == Link::Interface).then(msg::carrier_serve_instead));
    all.extend(manager(d, None));
    all
}

/// Why none of the forms is possible.
fn no_form(forms: Option<Vec<Offer>>) -> Option<Message> {
    let forms = forms?;
    let all = forms.iter().all(|f| f.refused.is_some());
    forms.into_iter().next().filter(|_| all).and_then(|f| f.refused)
}

/// To the `d` that Calc-U-1600 runs (`None`: which, it doesn't tell): directly, or through its
/// serial port.
pub fn to_emulator(d: Option<Device>, direct: Option<Vec<Offer>>, app: &EmulatorApp, emulator: &Emulator, config: &Config) -> Vec<Carrier> {
    let direct = no_form(direct).or_else(|| match app {
        EmulatorApp::Unsupported => Some(msg::carrier_not_from_here()),
        _ => None,
    });
    let port = port_problem(d, emulator, config);
    // One of them is always shown as chosen: what is wrong with it is said when it is tried.
    let first = direct.is_none() || port.is_some();
    let mut all = vec![
        Carrier { by: Carry::Direct, usual: first, refused: direct },
        Carrier { by: Carry::Link(Link::Emulator), usual: !first, refused: port.clone() },
    ];
    all.extend(d.and_then(|d| manager(d, port)));
    all
}

/// Into Calc-U-1600, whatever it runs, before a file is known.
pub fn to_any_emulator(app: &EmulatorApp, emulator: &Emulator, config: &Config) -> Vec<Carrier> {
    to_emulator(emulator.models.first().copied(), None, app, emulator, config)
}

/// From the `d` that Calc-U-1600 runs.
pub fn from_emulator(d: Device, emulator: &Emulator, config: &Config) -> Vec<Carrier> {
    let port = port_problem(Some(d), emulator, config);
    let mut all = vec![Carrier { by: Carry::Link(Link::Emulator), usual: true, refused: port.clone() }];
    all.extend(manager(d, port));
    all
}

fn port_problem(d: Option<Device>, emulator: &Emulator, config: &Config) -> Option<Message> {
    let Some(d) = d else { return Some(msg::pair_emulator_cannot_send()) };
    if emulator_socket(d, config).is_none() {
        return Some(msg::carrier_no_serial(computer_name(d)));
    }
    (!emulator.models.contains(&d)).then(|| msg::carrier_port_closed(computer_name(d)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;

    fn said(all: &[Carrier]) -> Vec<(&'static str, bool, Option<Code>)> {
        all.iter().map(|c| (c.by.key(), c.usual, c.refused.as_ref().map(|m| m.code()))).collect()
    }

    #[test]
    fn links_of_a_pocket_computer() {
        let none = |_| None;
        let c = Config::from_text("");
        assert_eq!(
            said(&to_pocket(Device::Pc1600, none, &c, true)),
            [("serial", true, None), ("audio", false, None), ("interface", false, Some(Code::CarrierNoDrive)), ("manager", false, None)]
        );
        assert_eq!(usual(&to_pocket(Device::Pc1403, none, &c, true)), Some(Carry::Link(Link::Interface)));
        assert_eq!(usual(&to_pocket(Device::Pc1403, none, &c, false)), Some(Carry::Link(Link::Audio)));
        // The settings decide, and the emulator is another place.
        let c = Config::from_text("pc1600.link = emulator, audio, serial\n");
        assert_eq!(usual(&to_pocket(Device::Pc1600, none, &c, false)), Some(Carry::Link(Link::Audio)));
        let c = Config::from_text("pc1600.link = emulator\n");
        assert_eq!(usual(&to_pocket(Device::Pc1600, none, &c, false)), Some(Carry::Link(Link::Serial)));
        assert_eq!(
            said(&from_pocket(Device::Pc1403, &Config::from_text(""))),
            [("serial", false, Some(Code::CarrierNoSerial)), ("audio", true, None), ("interface", false, Some(Code::CarrierServeInstead))]
        );
    }

    #[test]
    fn ways_into_the_emulator() {
        let c = Config::from_text("");
        let e = Emulator { running: true, models: vec![Device::Pc1600] };
        let app = EmulatorApp::Running(crate::link::Inbox::App);
        let to = |d, app: &EmulatorApp| said(&to_emulator(Some(d), None, app, &e, &c));
        assert_eq!(to(Device::Pc1600, &app), [("direct", true, None), ("emulator", false, None), ("manager", false, None)]);
        assert_eq!(to(Device::Pc1403, &app), [("direct", true, None), ("emulator", false, Some(Code::CarrierNoSerial))]);
        assert_eq!(
            to(Device::Pc1600, &EmulatorApp::Unsupported),
            [("direct", false, Some(Code::CarrierNotFromHere)), ("emulator", true, None), ("manager", false, None)]
        );
        assert_eq!(said(&from_emulator(Device::Pc1500, &e, &c)), [("emulator", true, Some(Code::CarrierPortClosed))]);
    }

    #[test]
    fn a_floppy_image_goes_by_the_interface_or_the_manager() {
        let c = Config::from_text("");
        let no = Some(Code::PairPocketToFloppy);
        let to = |d| said(&beside_floppy(to_pocket(d, |_| None, &c, true), true));
        assert_eq!(
            to(Device::Pc1600),
            [("serial", false, no), ("audio", false, no), ("interface", false, Some(Code::CarrierNoDrive)), ("manager", true, None)]
        );
        assert_eq!(to(Device::Pc1403)[2], ("interface", true, None));
        assert_eq!(usual(&beside_floppy(from_pocket(Device::Pc1600, &c), false)), Some(Carry::Manager));
        assert_eq!(usual(&beside_floppy(from_pocket(Device::Pc1403, &c), false)), None);
    }
}
