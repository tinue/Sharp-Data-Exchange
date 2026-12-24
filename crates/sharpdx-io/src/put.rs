//! `put` from start to end: the file, its computer, the link and the port or audio output
//! ([`plan`]), then sending it ([`PutPlan::run`]).

use sharpdx::message::Context as _;
use sharpdx::{bail, msg, Error, Message, Result};

use crate::asm::{self, AsmOptions, StartInfo};
use crate::carriers::{self, Carrier, Carry};
use crate::hints::{self, Steps, What};
use crate::link::{self, Link, Probe, Route};
use crate::monitor::{Event, Monitor};
use crate::pairs::Place;
use crate::plan::Decision;
use crate::pocket_device::{no_flow_control, pocket_device, serial_link};
use crate::send_as::{self, Form, Offer};
use crate::put_cmd::{self, PutOptions};
use crate::settings::{Output, Settings, TapeRequest};
use crate::wav_cmd::{self, PlayOptions, Source};
use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::diskfs::FileName;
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
    /// For machine code: the header's load address. A file that has a header gets a new one.
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    pub include_dirs: Vec<String>,
    pub raw: bool,
    pub dry_run: bool,
    /// Without RTS/CTS (`Some(false)`: with it); `None`: as the settings say.
    pub no_flow_control: Option<bool>,
    /// Say what to do on the pocket computer, and wait until it is ready.
    pub hints: Option<bool>,
    /// To a real pocket computer or to the emulator: without a link, over the usual one of
    /// [`carriers`]. `None`: as `link` and the settings say.
    pub place: Option<Place>,
}

/// What will be sent, and how.
pub struct PutPlan {
    pub decision: Decision,
    /// What the file is sent as.
    pub form: Form,
    /// The forms it could be sent in, for this computer and link.
    pub forms: Vec<Offer>,
    /// The load and run address of machine code, as it is sent.
    pub addresses: Option<(u32, Option<u32>)>,
    pub route: Route,
    /// What could carry the file, if a place was asked for.
    pub carriers: Vec<Carrier>,
    /// The options with which `sde` does the same.
    pub same: Same,
    /// What to do on the pocket computer before sending; `None` without hints.
    pub steps: Option<Steps>,
    /// What to type there to start machine code once it is sent.
    pub start: Vec<String>,
    /// What to do once a program is sent.
    pub next: Option<Message>,
    /// The lines that say so; empty without hints.
    after: Vec<String>,
    /// Why the computer can't be reached now; only a dry run gets this far then.
    pub unreachable: Option<Error>,
    dry_run: bool,
    send: Send,
}

/// What of a request `sde` has to be told, once it is decided.
#[derive(Clone, Debug, Default)]
pub struct Same {
    /// `-d`: chosen, or `sde` would find another.
    pub device: Option<Device>,
    pub emulator: bool,
    /// A tape, which `put` takes as `-f wav`.
    pub tape: bool,
    /// The setting that makes `sde` take the same link.
    pub setting: Option<String>,
}

impl Same {
    /// For `d` over `link`, where `sde` would take `by_itself`.
    pub(crate) fn of(chosen: Option<Device>, d: Device, link: Link, by_itself: Option<Link>, put: bool) -> Same {
        let other = by_itself != Some(link);
        let (emulator, tape) = (link == Link::Emulator, put && link == Link::Audio && other);
        Same {
            device: chosen.or((other || emulator).then_some(d)),
            emulator,
            tape,
            setting: (other && !emulator && !tape).then(|| format!("{}.link={}", decide::computer_key(d), link.key())),
        }
    }
}

enum Send {
    /// A dry run of what can't be sent.
    Nothing(Error),
    Serial(Source, PutOptions),
    Tape(PlayOptions),
    /// On the interface's drive, lent for this file.
    Drive { name: FileName, bytes: Vec<u8>, whole: bool },
}

/// Decide everything about a `put`; nothing is sent. The decision line is reported.
pub fn plan(
    mut r: Request,
    config: &Config,
    probe: &dyn Probe,
    mon: &mut dyn Monitor,
) -> Result<PutPlan> {
    let assembled = asm::is_source(&r.input) && !r.raw;
    let (source, start) = read_source(&mut r, mon)?;

    // ① and ②: the file, and its computer.
    let kind = decide::kind_of(Some(&source.path), &source.bytes, config);
    // The computers that could have written a recording's file.
    let certain = source.files.as_ref().map(|f| f[0].devices()).unwrap_or_default();
    let mut forced = match (r.format, r.link, r.place) {
        (Some(Output::Wav), ..) => Some(Link::Audio),
        (_, None, Some(Place::Emulator)) => Some(Link::Emulator),
        (_, link, _) => link,
    };
    let decided = |forced, real| {
        let clues: Vec<decide::Clue> = match (r.device, certain.is_empty()) {
            (None, true) => link::ports_clue(forced, real, r.port.as_deref(), config, probe).into_iter().collect(),
            _ => Vec::new(),
        };
        decide::decide_device(&kind, &source.bytes, r.device, &certain, &decide::COMPUTERS, &clues, config)
    };
    let d = decided(forced, r.place == Some(Place::Pocket))?;
    let device = d.device;
    let carriers = match r.place {
        Some(Place::Pocket) => {
            let forms = |l| Some(send_as::offers(&kind, assembled, device, l));
            carriers::to_pocket(device, forms, config, link::has_interface(None, probe))
        }
        Some(Place::Emulator) => {
            let (emulator, app) = link::emulator(config, probe);
            carriers::to_emulator(Some(device), None, &app, &emulator, config)
        }
        _ => Vec::new(),
    };
    if let (None, Some(Place::Pocket), Some(Carry::Link(l))) = (forced, r.place, carriers::usual(&carriers)) {
        forced = Some(l);
    }
    let s = Settings::of(config, device);
    let format = s.format(r.format);
    let dry_run = s.flag(r.dry_run, "dry-run");
    // ③ and ④: the link, and its port or output.
    match forced {
        Some(l) => link::check_link(device, l)?,
        None => link::check_links(device, config)?,
    }
    let same = {
        let link = |r: &Result<Route>| r.as_ref().ok().map(Route::link);
        // What sde would do with neither computer nor link given.
        let by_itself = link(&link::route(device, None, None, config, probe))
            .or_else(|| link::links_for(device, config).into_iter().find(|l| *l != Link::Interface));
        let taken = forced.or(by_itself).unwrap_or(Link::Serial);
        // `-f wav` is asked for as a format, not as a link.
        let taken_by_itself = if r.format == Some(Output::Wav) { Some(taken) } else { by_itself };
        let mut same = Same::of(r.device, device, taken, taken_by_itself, true);
        if same.device.is_none() && !decided(None, false).is_ok_and(|d| d.device == device) {
            same.device = Some(device);
        }
        same
    };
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
    let forms = send_as::offers(&kind, assembled, device, route.link());
    let form = match () {
        _ if r.raw => Form::Raw,
        _ if format == Some(Output::Ascii) && forms.iter().any(|f| f.form == Form::Text && f.refused.is_none()) => Form::Text,
        _ => forms[0].form,
    };
    let addresses = match (form, r.start_address) {
        (Form::AddHeader, Some(load)) => Some((load, r.run_address)),
        (Form::AsIs | Form::Assembled, _) if !kind.recording => crate::examine::own_addresses(&source.bytes),
        _ => None,
    };
    mon.status(msg::decision_send(&source.name, what, d.term(), form.term(), via));
    if let Some(e) = &unreachable {
        mon.warn(e.clone());
    }
    for l in &d.detail {
        mon.detail(l.clone());
    }
    if !r.raw {
        mon.listing_warnings(kind.content, &source.bytes, device);
    }

    let show_hints = s.hints(r.hints);
    let (what, via, flow, entry, send) = match route.link() {
        Link::Audio => {
            if r.no_flow_control == Some(true) || r.raw {
                bail!(msg::put_not_for_tape());
            }
            wav_cmd::check_run_address_fits(device, r.run_address)?;
            let entry = tape_entry(device, &source.bytes, start.entry);
            let mut tape = r.tape.options(&s);
            tape.name = tape.name.or(start.name.clone());
            if assembled {
                asm::warn_short_tape_name(&r.input, &source.name, tape.name.as_deref(), device, mon);
            }
            // A recording is played as a freshly encoded tape, never as recorded: a WAV that
            // doesn't decode is an error that names the damaged place.
            let files = match source.files {
                Some(f) => Ok(f),
                None => wav_cmd::tape_files_from(
                    &source.bytes,
                    &source.name,
                    device,
                    r.start_address,
                    r.run_address,
                    &tape,
                ),
            };
            let (what, send) = match files {
                Ok(files) => {
                    let what = match files[0].kind {
                        sharpdx::wav::TapeKind::Machine => What::Machine,
                        sharpdx::wav::TapeKind::Data => What::Data,
                        _ => What::Basic,
                    };
                    let output = route.address().map(str::to_string);
                    (what, Send::Tape(PlayOptions { files, output, tape }))
                }
                // Over a serial link, too, a dry run finds out when it is run.
                Err(e) if dry_run => {
                    let what = if form == Form::AddHeader { What::Machine } else { What::Other };
                    (what, Send::Nothing(e))
                }
                Err(e) => return Err(e),
            };
            (what, Link::Audio, false, entry, send)
        }
        Link::Interface => {
            if r.no_flow_control == Some(true) {
                bail!(msg::put_not_for_drive());
            }
            r.tape.for_format(None, &s)?;
            let mut what = put_what(&kind, kind.recording, format, r.raw, r.start_address);
            let send = match drive_file(source, &r, device, format, config, mon) {
                Ok((name, bytes, stored)) => {
                    if !r.raw {
                        what = stored;
                    }
                    let whole = matches!(what, What::Basic | What::AsciiListing | What::Machine);
                    Send::Drive { name, bytes, whole }
                }
                Err(e) if dry_run => Send::Nothing(e),
                Err(e) => return Err(e),
            };
            // LOAD M starts a program that names its run address.
            (what, Link::Interface, false, None, send)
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
        _ => device,
    };
    let steps = show_hints.then(|| match &send {
        Send::Drive { name, .. } => hints::put_on_drive(hinted, what, name),
        _ => hints::put(hinted, via, what, flow),
    });
    let after = match show_hints {
        true => hints::after_put(hinted, what, entry, &start.usage),
        false => Vec::new(),
    };
    Ok(PutPlan {
        decision: Decision { kind, device: d },
        form,
        forms,
        addresses,
        route,
        carriers,
        same,
        steps,
        start: hints::start(hinted, what, entry, &start.usage),
        next: matches!(what, What::Basic | What::AsciiListing).then(msg::load_run),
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
            Send::Nothing(e) => return Err(e),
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
            Send::Drive { name, bytes, whole } => {
                mon.event(Event::Hints(hints.unwrap_or_default()));
                if self.dry_run {
                    mon.event(Event::Result(msg::put_would_lend(name, bytes.len())));
                } else {
                    let port = self.route.address().unwrap_or_default();
                    mon.status(msg::put_on_drive(name, bytes.len()));
                    crate::interface::lend(port, name, &bytes, whole, mon)?;
                    mon.event(Event::Result(msg::put_loaded(name, bytes.len())));
                }
                mon.event(Event::Hints(self.after));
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

/// The file as `convert` stores it on a drive, with the name there and what it is.
fn drive_file(
    source: Source,
    r: &Request,
    device: Device,
    format: Option<Output>,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<(FileName, Vec<u8>, What)> {
    use sharpdx::transfer::{self, DiskFileKind, Endpoint};
    let (input, content, out) = built(source, r, device, format, Endpoint::Disk, config, mon)?;
    let hint = msg::drive_rename_first();
    let (name, _) = crate::disk_cmd::default_disk_name(&input, out.kind, &out.bytes, &hint, true)?;
    let what = match transfer::classify_disk_file(&out.bytes) {
        DiskFileKind::Basic { .. } => What::Basic,
        DiskFileKind::Machine { .. } => What::Machine,
        DiskFileKind::AsciiBasic if content != sharpdx::detect::Content::Text => What::AsciiListing,
        _ => What::Other,
    };
    Ok((name, out.bytes, what))
}

/// The bytes for `endpoint`, with the name and the content of what they are made from.
fn built(
    source: Source,
    r: &Request,
    device: Device,
    format: Option<Output>,
    endpoint: sharpdx::transfer::Endpoint,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<(String, sharpdx::detect::Content, sharpdx::transfer::PutBytes)> {
    let file = source.name.clone();
    let (raw, tape_name) = source.into_image(mon)?;
    let input = tape_name.unwrap_or(file);
    let kind = decide::kind_of(None, &raw, config);
    let spec = sharpdx::transfer::PutSpec {
        source_name: &input,
        device,
        format: format.and_then(Output::file_format),
        start_address: r.start_address,
        run_address: r.run_address,
        raw: r.raw,
        endpoint,
    };
    let out = sharpdx::transfer::build_put(&raw, sharpdx::header::find(&raw).as_ref(), kind.content, &spec)
        .with_context(|| msg::file_in(&input))?;
    Ok((input, kind.content, out))
}

/// The file as Calc-U-1600 opens it: tokenized or machine code, with the header of `device`. Its
/// name says what it is; the content is what counts.
pub(crate) fn loadable(source: Source, r: &Request, device: Device, config: &Config, mon: &mut dyn Monitor) -> Result<(String, Vec<u8>)> {
    use sharpdx::transfer::Endpoint;
    let endpoint = if device.is_sc61860() { Endpoint::Disk } else { Endpoint::Serial };
    let (input, _, out) = built(source, r, device, None, endpoint, config, mon)?;
    let name = sharpdx::filename::base_stem(std::path::Path::new(&input)).to_string();
    let ext = if crate::examine::own_addresses(&out.bytes).is_some() { "bin" } else { "bas" };
    Ok((format!("{name}.{ext}"), out.bytes))
}

/// The input, read. An assembly source is sent as its loadable file, assembled in memory
/// (on an error nothing is sent); `--raw` sends the text.
pub(crate) fn read_source(r: &mut Request, mon: &mut dyn Monitor) -> Result<(Source, StartInfo)> {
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
            target: None,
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
    let mut source = Source::read(&r.input, mon)?;
    if source.bytes.is_empty() {
        bail!(msg::file_empty(&source.path));
    }
    if let (Some(start), None, false) = (r.start_address, &source.files, r.raw) {
        if let Some(bytes) = with_addresses(&source, start, r.run_address)? {
            source.bytes = bytes;
            (r.start_address, r.run_address) = (None, None);
        }
    }
    Ok((source, StartInfo::default()))
}

/// Machine code that has a PC-1500 or PC-1600 header, with a new one for these addresses;
/// `None` for anything else.
fn with_addresses(source: &Source, start: u32, run: Option<u32>) -> Result<Option<Vec<u8>>> {
    use sharpdx::header::{self, FileType};
    let Some(h) = header::find(&source.bytes).filter(|h| h.file_type == FileType::Machine) else {
        return Ok(None);
    };
    let code = &source.bytes[h.payload_start()..];
    let code = &code[..h.length.min(code.len())];
    let name = h.filename.clone().unwrap_or_else(|| sharpdx::filename::synth_basename(&source.name));
    Ok(Some(sharpdx::convert::add_machine_header(code, h.device, Some(&name), start, run)?))
}

/// For a dry run, which still answers "what would you do?" when the computer can't be
/// reached now: the route it would take.
fn unreachable_route(d: Device, forced: Option<Link>, config: &Config) -> Route {
    let links = link::links_for(d, config);
    let link = forced.or_else(|| links.iter().copied().find(|l| *l != Link::Interface)).or(links.first().copied());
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
        Content::Ce158Variables | Content::Pc1403Data | Content::Pc1250Data => What::Data,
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
    use crate::monitor::Silent;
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

    /// Only a tape shortens the name of an assembled program: over the interface's drive there is
    /// no warning.
    #[test]
    fn a_long_name_is_a_warning_for_the_tape_only() {
        struct Plugged;
        impl Probe for Plugged {
            fn serial_ports(&self) -> Vec<String> {
                Vec::new()
            }
            fn interfaces(&self) -> Vec<String> {
                vec!["/dev/cu.usbmodem1".into()]
            }
            fn exists(&self, _: &str) -> bool {
                false
            }
            fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
                Ok(vec![("Speakers".into(), true)])
            }
        }
        #[derive(Default)]
        struct Warnings(Vec<Message>);
        impl Monitor for Warnings {
            fn event(&mut self, e: Event) {
                if let Event::Warning(t) = e {
                    self.0.push(t);
                }
            }
        }
        let input = file("longername.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\nrtn\n");
        let warned = |link: Link, name: Option<&str>| {
            let mut log = Warnings::default();
            let mut r = Request { input: input.clone(), link: Some(link), dry_run: true, ..Request::default() };
            r.tape.name = name.map(str::to_string);
            let p = plan(r, &Config::from_text(""), &Plugged, &mut log).unwrap();
            assert_eq!(p.route.link(), link);
            assert!(!matches!(p.send, Send::Nothing(_)));
            log.0.iter().any(|m| m.code() == Code::AsmHeaderWarning)
        };
        assert!(warned(Link::Audio, None));
        assert!(!warned(Link::Audio, Some("SHORT")));
        assert!(!warned(Link::Interface, None));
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
        assert_eq!(log.0[0].get("form"), Some(&msg::send_tokenized().into()));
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

    /// What each file can be sent as; a form that is not possible says why.
    #[test]
    fn forms() {
        let ask = |input: &str, link, f: &dyn Fn(&mut Request)| {
            let mut r = Request {
                input: input.into(),
                device: Some(Device::Pc1600),
                link: Some(link),
                dry_run: true,
                hints: Some(true),
                ..Request::default()
            };
            f(&mut r);
            plan(r, &Config::from_text(""), &Fake, &mut Silent).unwrap()
        };
        let list = |p: &PutPlan| -> Vec<String> {
            p.forms.iter().map(|f| format!("{}{}", f.form.key(), if f.refused.is_some() { "!" } else { "" })).collect()
        };
        let bas = file("f.bas", "10 PRINT \"HI\"\n");
        let p = ask(&bas, Link::Serial, &|_| {});
        assert_eq!((p.form, list(&p)), (Form::Tokenized, vec!["tokenized".into(), "text".into()]));
        assert_eq!(ask(&bas, Link::Serial, &|r| r.format = Some(Output::Ascii)).form, Form::Text);
        let p = ask(&bas, Link::Audio, &|r| r.format = Some(Output::Ascii));
        assert_eq!((p.form, list(&p)), (Form::Tokenized, vec!["tokenized".into(), "text!".into()]));

        // Bytes need an address: without one the plan is there, and its dry run the error.
        let bin = file("f.bin", "\u{1}\u{2}\u{3}\u{4}");
        for link in [Link::Serial, Link::Audio] {
            let p = ask(&bin, link, &|_| {});
            assert!(p.form == Form::AddHeader && p.forms[0].needs_load && p.addresses.is_none());
            assert_eq!(p.run(&mut Silent).unwrap_err().code(), Code::TransferNoStartAddress, "{link:?}");
            let p = ask(&bin, link, &|r| r.start_address = Some(0xC100));
            assert_eq!(p.addresses, Some((0xC100, None)));
            p.run(&mut Silent).unwrap();
        }
        assert_eq!(list(&ask(&bin, Link::Audio, &|_| {})), ["add-header", "raw!"]);
        assert_eq!(ask(&bin, Link::Serial, &|r| r.raw = true).form, Form::Raw);

        let txt = file("f.txt", "some text\n");
        assert_eq!(list(&ask(&txt, Link::Serial, &|_| {})), ["sharp-text"]);
        assert_eq!(list(&ask(&txt, Link::Audio, &|_| {})), ["sharp-text!"]);
        let asm = file("f.asm", ".cpu z80\n.machine pc1600\n.org 0xC100\nret\n");
        let p = ask(&asm, Link::Serial, &|_| {});
        assert_eq!((p.form, p.addresses), (Form::Assembled, Some((0xC100, None))));
    }

    /// The addresses of machine code that has a header can be replaced.
    #[test]
    fn a_header_s_addresses_are_replaced() {
        let code = [0x3E, 1, 0xC9];
        for (device, load) in [(Device::Pc1600, 0x1C000), (Device::Pc1500, 0x40C5)] {
            let bytes = sharpdx::convert::add_machine_header(&code, device, Some("M"), load, Some(load)).unwrap();
            let input = file(&format!("{device:?}.bin"), "");
            std::fs::write(&input, &bytes).unwrap();
            let ask = |start, run| {
                let mut r = Request { input: input.clone(), start_address: start, run_address: run, ..Request::default() };
                let (source, _) = read_source(&mut r, &mut Silent).unwrap();
                assert!(r.start_address.is_none() || start.is_none());
                source.bytes
            };
            assert_eq!(ask(None, None), bytes);
            let new = ask(Some(load + 16), Some(load + 17));
            assert_eq!(crate::examine::own_addresses(&new), Some((load + 16, Some(load + 17))));
            assert!(new.ends_with(&code) && new.len() == bytes.len());
            assert_eq!(crate::examine::own_addresses(&ask(Some(load), None)), Some((load, None)));
        }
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
        assert_eq!(*e.message(), msg::link_none("PC-1403", "serial", "interface, audio"));
    }
}
