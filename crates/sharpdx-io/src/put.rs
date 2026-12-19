//! `put` from start to end: the file, its computer, the link and the port or audio output
//! ([`plan`]), then sending it ([`PutPlan::run`]).

use sharpdx::{bail, msg, Error, Message, Result};

use crate::asm::{self, AsmOptions, StartInfo};
use crate::hints::{self, Steps, What};
use crate::link::{self, Link, Probe, Route};
use crate::monitor::{Event, Monitor};
use crate::plan::Decision;
use crate::pocket_device::{no_flow_control, pocket_device, serial_link};
use crate::put_cmd::{self, PutOptions};
use crate::settings::{Output, Settings, TapeRequest};
use crate::wav_cmd::{self, PlayOptions, Source};
use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::registry::Device;

/// What is asked for; `None`, `false` and empty: decided from the file and the settings.
#[derive(Clone, Debug, Default)]
pub struct Request {
    /// The file to send; an assembly source is assembled first.
    pub input: String,
    pub device: Option<Device>,
    /// Over this link only; `None`: the first of the computer's links that is there.
    pub link: Option<Link>,
    /// The serial port, the emulator's socket, or the audio output.
    pub port: Option<String>,
    /// [`Output::Wav`]: as a tape through the audio output.
    pub format: Option<Output>,
    pub tape: TapeRequest,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    pub include_dirs: Vec<String>,
    pub raw: bool,
    pub dry_run: bool,
    /// Without RTS/CTS (`Some(false)`: with it); `None`: as the settings say.
    pub no_flow_control: Option<bool>,
    /// Say what to do on the pocket computer, and wait until it is ready.
    pub hints: Option<bool>,
}

/// What will be sent, and how.
pub struct PutPlan {
    pub decision: Decision,
    pub route: Route,
    /// What to do on the pocket computer before sending; `None` without hints.
    pub steps: Option<Steps>,
    /// What to type there to start machine code once it is sent.
    pub start: Vec<String>,
    /// The lines that say so; empty without hints.
    after: Vec<String>,
    /// Why the computer can't be reached now; only a dry run gets this far then.
    pub unreachable: Option<Error>,
    dry_run: bool,
    send: Send,
}

enum Send {
    Serial(Source, PutOptions),
    Tape(PlayOptions),
}

/// Decide everything about a `put`; nothing is sent. The decision line is reported.
pub fn plan(
    mut r: Request,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<PutPlan> {
    let (source, start) = read_source(&mut r, mon)?;

    // ① and ②: the file, and its computer.
    let kind = decide::kind_of(Some(&source.path), &source.bytes, config);
    // The computers that could have written a recording's file.
    let certain = source.files.as_ref().map(|f| f[0].devices()).unwrap_or_default();
    let forced = if r.format == Some(Output::Wav) {
        Some(Link::Audio)
    } else {
        r.link
    };
    let clues: Vec<decide::Clue> = match (r.device, certain.is_empty()) {
        (None, true) => link::ports_clue(forced, r.port.as_deref(), config, probe)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    let d = decide::decide_device(
        &kind,
        &source.bytes,
        r.device,
        &certain,
        &decide::COMPUTERS,
        &clues,
        config,
    )?;
    let device = d.device;
    let s = Settings::of(config, device);
    let format = s.format(r.format);
    let dry_run = s.flag(r.dry_run, "dry-run");
    // ③ and ④: the link, and its port or output.
    match forced {
        Some(l) => link::check_link(device, l)?,
        None => link::check_links(device, config)?,
    }
    let (route, unreachable) = match link::route(device, forced, r.port.as_deref(), config, probe) {
        Ok(route) => (route, None),
        Err(e) if dry_run => (unreachable_route(device, forced, config), Some(e)),
        Err(e) => return Err(e),
    };
    let pocket = pocket_device(device, route.link());
    let no_flow_control = no_flow_control(r.no_flow_control, pocket, &s);
    let mut what = describe_kind(&kind, &source.bytes);
    if let Some((ext, _)) = &kind.ext_ignored {
        what = msg::decision_extension_ignored(what, ext);
    }
    let mut via = route.term();
    if pocket.uses_hardware_flow_control(no_flow_control) && route.link() == Link::Serial {
        via = msg::route_handshake(via);
    }
    mon.status(msg::decision_route(&source.name, what, d.term(), via));
    if let Some(e) = &unreachable {
        mon.warn(e.clone());
    }
    for l in &d.detail {
        mon.detail(l.clone());
    }

    let show_hints = s.hints(r.hints);
    let (what, via, flow, entry, send) = match route.link() {
        Link::Audio => {
            if r.no_flow_control == Some(true) || r.raw {
                bail!(msg::put_not_for_tape());
            }
            wav_cmd::check_run_address_fits(device, r.run_address)?;
            let entry = tape_entry(device, &source.bytes, start.entry);
            let tape = r.tape.options(&s);
            // A recording is played as a freshly encoded tape, never as recorded: a WAV that
            // doesn't decode is an error that names the damaged place.
            let files = match source.files {
                Some(f) => f,
                None => wav_cmd::tape_files_from(
                    &source.bytes,
                    &source.name,
                    device,
                    r.start_address,
                    r.run_address,
                    &tape,
                )?,
            };
            let what = match files[0].kind {
                sharpdx::wav::TapeKind::Machine => What::Machine,
                sharpdx::wav::TapeKind::Data => What::Data,
                _ => What::Basic,
            };
            let o = PlayOptions {
                files,
                output: route.address().map(str::to_string),
                tape,
            };
            (what, Link::Audio, false, entry, Send::Tape(o))
        }
        Link::Serial | Link::Emulator => {
            r.tape.for_format(None, &s)?;
            let what = put_what(&kind, kind.recording, format, r.raw, r.start_address);
            let o = PutOptions {
                device: Some(pocket),
                port: route.address().unwrap_or_default().to_string(),
                format: format.and_then(Output::file_format),
                start_address: r.start_address,
                run_address: r.run_address,
                raw: r.raw,
                dry_run,
                no_flow_control,
                input_file: source.name.clone(),
                content: (!kind.recording).then_some(kind.content),
            };
            let (via, flow) = serial_link(pocket, no_flow_control);
            (what, via, flow, start.entry, Send::Serial(source, o))
        }
    };
    // On a tape the file names the computer.
    let hinted = match &send {
        Send::Tape(o) => o.files[0].device_for(Some(device)),
        Send::Serial(..) => device,
    };
    let after = match show_hints {
        true => hints::after_put(hinted, what, entry, &start.usage),
        false => Vec::new(),
    };
    Ok(PutPlan {
        decision: Decision { kind, device: d },
        route,
        steps: show_hints.then(|| hints::put(hinted, via, what, flow)),
        start: hints::start(hinted, what, entry, &start.usage),
        after,
        unreachable,
        dry_run,
        send,
    })
}

impl PutPlan {
    /// Send it, or say what would be sent if the plan is for a dry run. The outcome is an
    /// [`Event::Result`].
    pub fn run(self, mon: &mut dyn Monitor) -> Result<()> {
        let hints = self.steps.as_ref().map(Steps::lines);
        match self.send {
            Send::Tape(o) if self.dry_run => {
                let text = wav_cmd::describe_play(&o)?;
                mon.event(Event::Hints(hints.unwrap_or_default()));
                mon.event(Event::Hints(self.after));
                mon.event(Event::Result(text));
            }
            Send::Tape(o) => {
                let text = wav_cmd::run_play(&o, hints, mon)?;
                mon.event(Event::Hints(self.after));
                mon.event(Event::Result(text));
            }
            Send::Serial(source, o) => {
                if let Some(hints) = hints {
                    mon.event(Event::Hints(hints));
                    if !self.dry_run {
                        mon.ready();
                        mon.check_cancelled()?;
                    }
                }
                let text = put_cmd::run_put(source, &o, mon)?;
                mon.event(Event::Result(text));
                mon.event(Event::Hints(self.after));
            }
        }
        Ok(())
    }
}

/// The input, read. An assembly source is sent as its loadable file, assembled in memory
/// (on an error nothing is sent); `--raw` sends the text.
fn read_source(r: &mut Request, mon: &mut dyn Monitor) -> Result<(Source, StartInfo)> {
    let assemble = asm::is_source(&r.input) && !r.raw;
    if !r.include_dirs.is_empty() && !assemble {
        bail!(msg::convert_includes_only_source());
    }
    if assemble && std::path::Path::new(&r.input).is_file() {
        let o = AsmOptions {
            include_dirs: std::mem::take(&mut r.include_dirs),
            name: r.tape.name.take(),
            // They are in the file's header then.
            start_address: r.start_address.take(),
            run_address: r.run_address.take(),
        };
        let (file, start) = asm::stand_in(&r.input, &o, mon)?;
        let source = Source {
            path: file.path.clone().into(),
            name: file.path,
            bytes: file.bytes,
            files: None,
        };
        return Ok((source, start));
    }
    crate::convert::check_addresses(r.start_address, r.run_address)?;
    let source = Source::read(&r.input, mon)?;
    if source.bytes.is_empty() {
        bail!(msg::file_empty(&source.path));
    }
    Ok((source, StartInfo::default()))
}

/// For a dry run, which still answers "what would you do?" when the computer can't be
/// reached now: the route it would take.
fn unreachable_route(d: Device, forced: Option<Link>, config: &Config) -> Route {
    let link = forced.or_else(|| link::links_for(d, config).first().copied());
    let link = link.unwrap_or(Link::Serial);
    match link::emulator_socket(d, config).filter(|_| link == Link::Emulator) {
        Some(socket) => Route::Emulator { socket },
        None => Route::Missing(link),
    }
}

/// Where the program on a PC-1403 or PC-1360 tape starts, for the hint (the tape can't start
/// it): from a `.ce140f.bin` header, else the source's `.entry`.
fn tape_entry(d: Device, data: &[u8], entry: Option<u32>) -> Option<u32> {
    use sharpdx::pc1403::disk::{parse, DiskFile};
    if !d.is_sc61860() {
        return None;
    }
    match parse(data) {
        Ok(DiskFile::Machine { entry: Some(e), .. }) => Some(e.into()),
        _ => entry,
    }
}

/// What a serial `put` sends, for the command that loads it.
fn put_what(
    kind: &decide::Kind,
    recording: bool,
    format: Option<Output>,
    raw: bool,
    start_address: Option<u32>,
) -> What {
    use sharpdx::detect::Content;
    if raw || recording {
        return What::Other;
    }
    if start_address.is_some() {
        return What::Machine;
    }
    if kind.bare_basic {
        return What::Basic;
    }
    match kind.content {
        Content::AsciiBasic if format == Some(Output::Ascii) => What::AsciiListing,
        Content::AsciiBasic => What::Basic,
        c if c.is_basic() => What::Basic,
        c if c.is_machine() => What::Machine,
        Content::Ce158Reserve => What::Reserve,
        Content::Ce158Variables | Content::Pc1403Data => What::Data,
        _ => What::Other,
    }
}

/// For the decision line: what step ① found, a tape image named as one.
fn describe_kind(kind: &decide::Kind, data: &[u8]) -> Message {
    match sharpdx::wav::tap_format(data) {
        Some(f) if kind.recording && !kind.wav => {
            msg::tape_image(f.describe())
        }
        _ => kind.term(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;

    /// One serial port, one audio output.
    struct Fake;

    impl Probe for Fake {
        fn serial_ports(&self) -> Vec<String> {
            vec!["/dev/cu.usbserial-A".into()]
        }
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
            Ok(vec![("Speakers".into(), true)])
        }
    }

    #[derive(Default)]
    struct Log(Vec<Message>);

    impl Monitor for Log {
        fn event(&mut self, e: Event) {
            if let Event::Status(t) | Event::Result(t) = e {
                self.0.push(t);
            }
        }
    }

    fn file(name: &str, text: &str) -> String {
        let d = std::env::temp_dir().join(format!("sde_putplan_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), text).unwrap();
        d.join(name).to_string_lossy().into_owned()
    }

    /// The plan names computer, link and what to type; a dry run sends nothing.
    #[test]
    fn a_plan_over_serial() {
        let mut log = Log::default();
        let r = Request {
            input: file("p.bas", "10 PRINT \"HI\"\n"),
            device: Some(Device::Pc1600),
            dry_run: true,
            hints: Some(true),
            ..Request::default()
        };
        let p = plan(r, &Config::from_text(""), &Fake, &mut log).unwrap();
        assert_eq!(p.decision.device.device, Device::Pc1600);
        assert_eq!(p.route.link(), Link::Serial);
        let steps = p.steps.as_ref().unwrap();
        assert_eq!(steps.steps.last().unwrap().typed, ["LOAD \"COM1:\""]);
        let by = msg::route_handshake(msg::route_serial("cu.usbserial-A"));
        assert_eq!(log.0[0].get("route"), Some(&by.into()));
        p.run(&mut log).unwrap();
        assert!(log.0[1].code() == Code::PutWouldSend, "{:?}", log.0);
    }

    #[test]
    fn a_plan_for_a_tape() {
        let mut log = Log::default();
        let r = Request {
            input: file("t.bas", "10 PRINT \"HI\"\n"),
            device: Some(Device::Pc1403),
            dry_run: true,
            hints: Some(false),
            ..Request::default()
        };
        let p = plan(r, &Config::from_text(""), &Fake, &mut log).unwrap();
        assert_eq!(p.route.link(), Link::Audio);
        assert!(p.steps.is_none());
        p.run(&mut log).unwrap();
        assert!(log.0[1].code() == Code::TapeWouldPlay, "{:?}", log.0);
    }

    /// The link asked for picks among the computers the file fits, and must be one of the
    /// computer's.
    #[test]
    fn a_plan_over_the_link_asked_for() {
        let cfg = Config::from_text("device = pc1403, pc1600\n");
        let ask = |device, link| {
            let r = Request {
                input: file("l.bas", "10 PRINT \"HI\"\n"),
                device,
                link: Some(link),
                dry_run: true,
                ..Request::default()
            };
            plan(r, &cfg, &Fake, &mut Log::default())
        };
        assert_eq!(ask(None, Link::Audio).unwrap().decision.device.device, Device::Pc1403);
        let p = ask(None, Link::Serial).unwrap();
        assert_eq!((p.decision.device.device, p.route.link()), (Device::Pc1600, Link::Serial));
        let p = ask(Some(Device::Pc1600), Link::Audio).unwrap();
        assert_eq!(p.route.link(), Link::Audio);
        let e = ask(Some(Device::Pc1403), Link::Serial).err().unwrap();
        assert_eq!(*e.message(), msg::link_none("PC-1403", "serial", "audio"));
    }
}
