//! `get` from start to end: the link, the port or audio input and the computer ([`plan`]),
//! then receiving and writing the file ([`GetPlan::run`]).

use sharpdx::{bail, msg, Error, Message, Result};

use crate::carriers::{self, Carrier, Carry};
use crate::disk_cmd::{self, DiskFile, DiskGetOptions};
use crate::get_cmd::{self, GetOptions};
use crate::hints::{self, Steps};
use crate::link::{self, Link, Probe, Route};
use crate::monitor::{Event, Monitor};
use crate::pairs::Place;
use crate::pocket_device::{no_flow_control, pocket_device, serial_link};
use crate::put::Same;
use crate::settings::{Output, Settings, TapeRequest};
use crate::wav_cmd::{self, AudioGetOptions, TapeOptions, WavGetOptions};
use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::detokenize::LineEnding;
use sharpdx::registry::Device;

/// What is asked for; `None`, `false` and empty: decided from the settings and, once it is
/// received, the file.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub device: Option<Device>,
    /// Over this link only; `None`: serial, or the link the settings put first for `device`.
    pub link: Option<Link>,
    /// The serial port, the emulator's socket, or the audio input.
    pub port: Option<String>,
    pub format: Option<Output>,
    pub tape: TapeRequest,
    pub eol: Option<LineEnding>,
    pub skip_header: bool,
    pub raw: bool,
    pub dry_run: bool,
    /// Without RTS/CTS (`Some(false)`: with it); `None`: as the settings say.
    pub no_flow_control: Option<bool>,
    /// Say what to do on the pocket computer.
    pub hints: Option<bool>,
    /// The file or folder to write to; `None`: the current folder.
    pub output: Option<String>,
    /// From a real pocket computer or the emulator: without a link, over the usual one of
    /// [`carriers`]; without a computer, the first of the setting `device` or the one the
    /// emulator runs. `None`: as `link` and the settings say.
    pub place: Option<Place>,
}

/// The options whose settings depend on the computer.
struct Settled {
    format: Option<Output>,
    eol: LineEnding,
    dry_run: bool,
    skip_header: bool,
    tape: Option<TapeOptions>,
}

impl Request {
    fn settle(&self, s: &Settings) -> Result<Settled> {
        let format = s.format(self.format);
        Ok(Settled {
            format,
            eol: s.eol(self.eol),
            dry_run: s.flag(self.dry_run, "dry-run"),
            // The setting only counts where --skip-header would apply.
            skip_header: self.skip_header
                || (s.flag(false, "skip-header") && format == Some(Output::Binary)),
            tape: self.tape.for_format(format, s)?,
        })
    }

    /// The options for the computer asked for; without one, for the first computer of the
    /// setting `device` that has a serial port.
    fn settle_expected(&self, config: &Config) -> Result<Settled> {
        let expected = self.device.unwrap_or_else(|| {
            let link = self.link.unwrap_or(Link::Serial);
            link::first_in_order(config, |d| d.links().available.contains(&link))
        });
        let g = self.settle(&Settings::of(config, expected))?;
        if g.tape.is_some() && (self.skip_header || self.raw) {
            bail!(msg::get_not_for_tape());
        }
        Ok(g)
    }

    /// Check the options that don't need the computer. Returns whether a tape is written
    /// (`-f wav`).
    pub fn check(&self, config: &Config) -> Result<bool> {
        Ok(self.settle_expected(config)?.tape.is_some())
    }
}

/// How a file will be received.
pub struct GetPlan {
    pub device: Device,
    /// What a program is written as: a listing, tokenized, or a tape.
    pub format: Output,
    /// How the computer was found.
    pub how: Message,
    pub route: Route,
    /// What could carry the file, if a place was asked for.
    pub carriers: Vec<Carrier>,
    /// The options with which `sde` does the same.
    pub same: Same,
    /// What to do on the pocket computer; `None` without hints.
    pub steps: Option<Steps>,
    /// Why the computer can't be reached now: the error of [`GetPlan::run`].
    pub unreachable: Option<Error>,
    receive: Receive,
}

enum Receive {
    Serial(GetOptions),
    Audio(AudioGetOptions),
    Drive(DiskGetOptions, Option<String>, bool),
}

fn written_as(g: &Settled) -> Output {
    g.format.unwrap_or(Output::Ascii)
}

/// Decide everything about a `get`; nothing is opened yet.
pub fn plan(
    mut r: Request,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<GetPlan> {
    let (chosen, port) = (r.device, r.port.is_some());
    let (mut how, mut carriers) = (None, Vec::new());
    if let Some(place) = r.place {
        let (emulator, _) = link::emulator(config, probe);
        let from_emulator = place == Place::Emulator;
        let device = *r.device.get_or_insert_with(|| {
            let running = emulator.models.first().filter(|_| from_emulator);
            how = Some(match running {
                Some(_) => msg::clue_emulator(),
                None => msg::link_setting("device"),
            });
            running.copied().unwrap_or_else(|| {
                link::first_in_order(config, |d| !from_emulator || link::emulator_socket(d, config).is_some())
            })
        });
        carriers = match from_emulator {
            true => carriers::from_emulator(device, &emulator, config),
            false => carriers::from_pocket(device, config),
        };
        if let (None, Some(Carry::Link(l))) = (r.link, carriers::usual(&carriers)) {
            r.link = Some(l);
        }
    }
    let asked = r.link;
    let mut p = decide_all(r, config, probe, mon)?;
    p.how = how.unwrap_or(p.how);
    p.carriers = carriers;
    let link = p.route.link();
    // What sde would do with the computer alone.
    let by_itself = match (asked, chosen, p.carriers.is_empty()) {
        (None, ..) => Some(link),
        (_, None, true) => Some(Link::Serial),
        _ => link::first_link(p.device, None, config, probe),
    };
    p.same = Same::of(chosen, p.device, link, by_itself, false);
    // Without a computer sde goes by the port; what is shown here stays the same.
    if !p.carriers.is_empty() || port {
        p.same.device = Some(p.device);
    }
    Ok(p)
}

fn decide_all(
    r: Request,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<GetPlan> {
    let g = r.settle_expected(config)?;
    let expected = |link| {
        let d = link::first_in_order(config, |d| d.links().available.contains(&link));
        (d, msg::link_setting("device"))
    };
    let device = r.device.map(|d| (d, msg::link_computer_given()));
    match (r.link, r.device) {
        (Some(l), Some(d)) => link::check_link(d, l)?,
        (None, Some(d)) => link::check_links(d, config)?,
        _ => {}
    }
    // A computer whose first link is audio (the PC-1403; the PC-1600 with
    // `pc1600.link = audio`): record the tape from the audio input. Only when asked for.
    let typed = r.port.as_deref();
    let first = r.device.and_then(|d| link::first_link(d, typed, config, probe));
    // Without a computer the port may name the interface, or only the interface is there.
    let only_interface = r.device.is_none()
        && link::has_interface(typed, probe)
        && (typed.is_some() || probe.serial_ports().is_empty());
    match (r.link, first) {
        (Some(Link::Interface), _) | (None, Some(Link::Interface)) => {
            let (d, how) = device.unwrap_or_else(|| expected(Link::Interface));
            plan_drive(d, how, r, g, config, probe)
        }
        (None, None) if only_interface => {
            let (d, how) = expected(Link::Interface);
            plan_drive(d, how, r, g, config, probe)
        }
        (Some(Link::Audio), _) | (None, Some(Link::Audio)) => {
            let (d, how) = device.unwrap_or_else(|| expected(Link::Audio));
            plan_audio(d, how, r, g, config, probe)
        }
        (Some(Link::Emulator), _) => {
            let (d, how) = device.unwrap_or_else(|| expected(Link::Emulator));
            let socket = match r.port.clone() {
                Some(p) => p,
                None => link::emulator_socket(d, config).expect("checked: it has this link"),
            };
            mon.status(msg::get_waiting_emulator(&socket, decide::computer_name(d)));
            plan_serial(d, how, Route::Emulator { socket }, None, r, g, config)
        }
        _ => match link::get_route(r.port.as_deref(), r.device, config, probe) {
            Ok((port, d, how)) => {
                let baud = pocket_device(d, Link::Serial).baud_rate();
                mon.status(msg::get_waiting(link::port_basename(&port), decide::computer_name(d), how.clone(), baud));
                let route = Route::Serial { port, how: how.clone() };
                plan_serial(d, how, route, None, r, g, config)
            }
            Err(e) => {
                let (d, how) = device.unwrap_or_else(|| expected(Link::Serial));
                plan_serial(d, how, Route::Missing(Link::Serial), Some(e), r, g, config)
            }
        },
    }
}

/// From the interface's drive, lent for this file.
fn plan_drive(
    d: Device,
    how: Message,
    r: Request,
    g: Settled,
    config: &Config,
    probe: &dyn Probe,
) -> Result<GetPlan> {
    if r.skip_header || r.no_flow_control == Some(true) {
        bail!(msg::get_not_for_drive());
    }
    let s = Settings::of(config, d);
    let g = if r.device.is_none() { r.settle(&s)? } else { g };
    let (route, unreachable) = match link::interface_port(r.port.as_deref(), &probe.interfaces()) {
        Ok(port) => (Route::Interface { port }, None),
        Err(e) => (Route::Missing(Link::Interface), Some(e)),
    };
    let options = DiskGetOptions {
        device: Some(d),
        format: g.format.and_then(Output::file_format),
        raw: r.raw,
        eol: g.eol,
        tape: g.tape.clone(),
    };
    Ok(GetPlan {
        device: d,
        format: written_as(&g),
        carriers: Vec::new(),
        same: Same::default(),
        how,
        route,
        steps: s.hints(r.hints).then(|| hints::get_from_drive(d)),
        unreachable,
        receive: Receive::Drive(options, r.output, g.dry_run),
    })
}

/// From the audio input.
fn plan_audio(
    d: Device,
    how: Message,
    r: Request,
    g: Settled,
    config: &Config,
    probe: &dyn Probe,
) -> Result<GetPlan> {
    if r.raw || r.no_flow_control == Some(true) {
        bail!(msg::get_not_for_audio());
    }
    let (route, unreachable) = match link::audio_device(d, r.port.as_deref(), config, probe, true) {
        Ok(a) => (Route::Audio { output: a.id, name: a.name }, None),
        Err(e) => (Route::Missing(Link::Audio), Some(e)),
    };
    let steps = Settings::of(config, d).hints(r.hints).then(|| hints::get(d, Link::Audio, false));
    Ok(GetPlan {
        device: d,
        format: written_as(&g),
        carriers: Vec::new(),
        same: Same::default(),
        how,
        unreachable,
        receive: Receive::Audio(AudioGetOptions {
            hints: steps.as_ref().map(Steps::lines).unwrap_or_default(),
            device: d,
            input: route.address().map(str::to_string),
            output: r.output,
            get: WavGetOptions {
                machine_files: None,
                device: Some(d),
                format: g.format.and_then(Output::file_format),
                skip_header: g.skip_header,
                eol: g.eol,
            },
            dry_run: g.dry_run,
            tape: g.tape,
        }),
        route,
        steps,
    })
}

/// Over serial or from the emulator.
fn plan_serial(
    d: Device,
    how: Message,
    route: Route,
    unreachable: Option<Error>,
    r: Request,
    g: Settled,
    config: &Config,
) -> Result<GetPlan> {
    let pocket = pocket_device(d, route.link());
    let s = Settings::of(config, d);
    // Not asked for, the port named the computer: its settings count, not the expected one's.
    let g = if r.device.is_none() { r.settle(&s)? } else { g };
    let no_flow_control = no_flow_control(r.no_flow_control, pocket, &s);
    let (link, flow) = serial_link(pocket, no_flow_control);
    Ok(GetPlan {
        device: d,
        format: written_as(&g),
        carriers: Vec::new(),
        same: Same::default(),
        how,
        steps: s.hints(r.hints).then(|| hints::get(d, link, flow)),
        unreachable,
        receive: Receive::Serial(GetOptions {
            device: pocket,
            port: route.address().unwrap_or_default().to_string(),
            format: g.format.and_then(Output::file_format),
            tape: g.tape,
            skip_header: g.skip_header,
            eol: s.eol(r.eol),
            raw: r.raw,
            dry_run: g.dry_run,
            no_flow_control,
            output_file: r.output,
        }),
        route,
    })
}

impl GetPlan {
    /// Wait for the file and write it. Returns the report. Cancelled, it writes
    /// nothing.
    pub fn run(self, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
        if let Some(e) = self.unreachable {
            return Err(e);
        }
        match self.receive {
            Receive::Audio(o) => wav_cmd::run_get_audio(&o, mon),
            Receive::Drive(o, output, dry_run) => {
                // A name that can't be written to is better known before than after.
                let dest = crate::paths::Dest::of(output.as_deref())?;
                mon.event(Event::Hints(self.steps.as_ref().map(Steps::lines).unwrap_or_default()));
                mon.status(msg::get_waiting_drive(decide::computer_name(self.device)));
                let port = self.route.address().unwrap_or_default();
                let (name, bytes) = crate::interface::collect(port, mon)?;
                mon.note(msg::get_received(bytes.len()));
                disk_cmd::plan_off(&DiskFile { name, bytes }, &dest, &o, mon)?.run_or_say(dry_run, mon)
            }
            Receive::Serial(o) => {
                mon.event(Event::Hints(self.steps.as_ref().map(Steps::lines).unwrap_or_default()));
                get_cmd::run_get(&o, mon)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;
    use sharpdx::Code;

    struct Fake(&'static [&'static str]);

    impl Probe for Fake {
        fn serial_ports(&self) -> Vec<String> {
            self.0.iter().map(|p| p.to_string()).collect()
        }
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
            Ok(vec![("Line".into(), true)])
        }
    }

    fn ask(device: Option<Device>, link: Option<Link>, ports: &'static [&'static str]) -> Result<GetPlan> {
        let cfg = Config::from_text("device = pc1403, pc1600\npc1600.port = A\nemulator.dir = /emu\n");
        let r = Request { device, link, hints: Some(true), ..Request::default() };
        plan(r, &cfg, &Fake(ports), &mut Silent)
    }

    #[test]
    fn the_link_asked_for() {
        let p = ask(None, None, &["/dev/cu.usbserial-A"]).unwrap();
        assert_eq!((p.device, p.route.address()), (Device::Pc1600, Some("/dev/cu.usbserial-A")));
        assert_eq!(p.how, msg::link_by_port());
        let p = ask(None, Some(Link::Audio), &[]).unwrap();
        assert_eq!((p.device, p.route.link()), (Device::Pc1403, Link::Audio));
        let p = ask(Some(Device::Pc1600), Some(Link::Audio), &[]).unwrap();
        assert_eq!((p.device, p.route.link()), (Device::Pc1600, Link::Audio));
        let p = ask(None, Some(Link::Emulator), &[]).unwrap();
        assert_eq!(p.route.address(), Some("/emu/calcu1600-rs232c.serial"));
        let e = ask(Some(Device::Pc1403), Some(Link::Emulator), &[]).err().unwrap();
        assert_eq!(e.code(), Code::LinkNone);
    }

    /// Without the cable the plan still says what to do; running it is the error.
    #[test]
    fn without_a_port() {
        let p = ask(Some(Device::Pc1600), None, &[]).unwrap();
        assert_eq!(p.route, Route::Missing(Link::Serial));
        assert_eq!(p.steps.as_ref().unwrap().steps.len(), 3);
        let e = p.run(&mut Silent).err().unwrap();
        assert_eq!(*e.message(), msg::port_none_for("PC-1600"));
    }
}
