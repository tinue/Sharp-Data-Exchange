//! `get` from start to end: the link, the port or audio input and the computer ([`plan`]),
//! then receiving and writing the file ([`GetPlan::run`]).

use anyhow::{bail, Result};

use crate::get_cmd::{self, GetOptions};
use crate::hints;
use crate::link::{self, Link, Probe};
use crate::monitor::{Event, Monitor};
use crate::pocket_device::{no_flow_control, pocket_device, serial_link};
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
    /// From `device` in the emulator.
    pub emulator: bool,
    /// The serial port, the emulator's socket, or the audio input.
    pub port: Option<String>,
    pub format: Option<Output>,
    pub tape: TapeRequest,
    pub eol: Option<LineEnding>,
    pub skip_header: bool,
    pub raw: bool,
    pub dry_run: bool,
    pub no_flow_control: bool,
    /// Say what to do on the pocket computer.
    pub hints: Option<bool>,
    /// The file or folder to write to; `None`: the current folder.
    pub output: Option<String>,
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
            config
                .device_order()
                .iter()
                .filter_map(|d| decide::computer_from_key(d))
                .find(|d| d.links().available.contains(&Link::Serial))
                .unwrap_or(Device::Pc1500)
        });
        let g = self.settle(&Settings::of(config, expected))?;
        if g.tape.is_some() && (self.skip_header || self.raw) {
            bail!("--skip-header and --raw do not apply with -f wav");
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
    pub link: Link,
    /// What to do on the pocket computer; empty without hints.
    pub hints: Vec<String>,
    receive: Receive,
}

enum Receive {
    Serial(GetOptions),
    Audio(AudioGetOptions),
}

/// Decide everything about a `get`; nothing is opened yet.
pub fn plan(
    r: Request,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<GetPlan> {
    let g = r.settle_expected(config)?;
    // A computer whose first link is audio (the PC-1403; the PC-1600 with
    // `pc1600.link = audio`): record the tape from the audio input. Only when asked for.
    let typed = r.device.filter(|_| !r.emulator);
    if let Some(d) = typed {
        link::check_links(d, config)?;
    }
    match typed.filter(|d| link::links_for(*d, config).first() == Some(&Link::Audio)) {
        Some(d) => plan_audio(d, r, g, config, probe),
        None => plan_serial(r, g, config, probe, mon),
    }
}

/// From the audio input.
fn plan_audio(
    d: Device,
    r: Request,
    g: Settled,
    config: &Config,
    probe: &dyn Probe,
) -> Result<GetPlan> {
    if r.raw || r.no_flow_control {
        bail!("--raw and --no-flowcontrol do not apply to the audio input");
    }
    let input = link::audio_device(d, r.port.as_deref(), config, probe, true)?;
    let hints = if Settings::of(config, d).hints(r.hints) {
        hints::get(d, Link::Audio, false)
    } else {
        Vec::new()
    };
    Ok(GetPlan {
        device: d,
        link: Link::Audio,
        hints: hints.clone(),
        receive: Receive::Audio(AudioGetOptions {
            hints,
            device: d,
            input: input.id,
            output: r.output,
            get: WavGetOptions {
                machine_as_ce140f: false,
                device: Some(d),
                format: g.format.and_then(Output::file_format),
                skip_header: g.skip_header,
                eol: g.eol,
            },
            dry_run: g.dry_run,
            tape: g.tape,
        }),
    })
}

/// Over serial or from the emulator: the port first, then the computer.
fn plan_serial(
    r: Request,
    g: Settled,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<GetPlan> {
    let (pocket, port) = if let Some(dev) = r.device.filter(|_| r.emulator) {
        let socket = match r.port.clone() {
            Some(p) => p,
            None => link::emulator_socket(dev, config).expect("PC-1500 and PC-1600 have a socket"),
        };
        mon.status(format!(
            "Waiting on {socket} ({} in Calc-U-1600) …",
            decide::computer_name(dev)
        ));
        (pocket_device(dev, Link::Emulator), socket)
    } else {
        let (port, dev, how) = link::get_route(r.port.as_deref(), r.device, config, probe)?;
        let pocket = pocket_device(dev, Link::Serial);
        mon.status(format!(
            "Waiting on {} ({} ({how}), {} baud) …",
            link::port_basename(&port),
            decide::computer_name(dev),
            pocket.baud_rate()
        ));
        (pocket, port)
    };
    let dev = pocket.to_registry_device();
    let s = Settings::of(config, dev);
    // Not asked for, the port named the computer: its settings count, not the expected one's.
    let g = if r.device.is_none() { r.settle(&s)? } else { g };
    let no_flow_control = no_flow_control(r.no_flow_control, pocket, &s);
    let (link, flow) = serial_link(pocket, no_flow_control);
    let hints = if s.hints(r.hints) {
        hints::get(dev, link, flow)
    } else {
        Vec::new()
    };
    Ok(GetPlan {
        device: dev,
        link,
        hints,
        receive: Receive::Serial(GetOptions {
            device: pocket,
            port,
            format: g.format.and_then(Output::file_format),
            tape: g.tape,
            skip_header: g.skip_header,
            eol: s.eol(r.eol),
            raw: r.raw,
            dry_run: g.dry_run,
            no_flow_control,
            output_file: r.output,
        }),
    })
}

impl GetPlan {
    /// Wait for the file and write it. Returns the text to report. Cancelled, it writes
    /// nothing.
    pub fn run(self, mon: &mut dyn Monitor) -> Result<String> {
        match self.receive {
            Receive::Audio(o) => wav_cmd::run_get_audio(&o, mon),
            Receive::Serial(o) => {
                mon.event(Event::Hints(self.hints));
                get_cmd::run_get(&o, mon)
            }
        }
    }
}
