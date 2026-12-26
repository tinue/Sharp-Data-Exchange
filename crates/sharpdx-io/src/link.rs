//! Steps ③ and ④ of the decision chain: over which link a computer is
//! reached, and through which port, socket or audio output.
//!
//! What is connected comes from a [`Probe`], so the rules can be tested without hardware.

use sharpdx::{bail, msg, Message, Result};

use sharpdx::config::{Config, CE158EMUL_SOCKET_FILENAME, PC1600EMUL_SOCKET_FILENAME};
use sharpdx::decide::{computer_key, computer_name, Clue, COMPUTERS};
use sharpdx::registry::Device;

use crate::pairs::Emulator;

pub use sharpdx::registry::Link;

/// What is connected right now.
pub trait Probe {
    /// The USB serial ports plugged in (full names, e.g. `/dev/cu.usbserial-D30IUOSH`).
    fn serial_ports(&self) -> Vec<String>;
    /// The ports of the Sharp Pocket Interfaces plugged in; `serial_ports` leaves them out.
    fn interfaces(&self) -> Vec<String> {
        Vec::new()
    }
    /// Whether a file (the emulator's socket) exists.
    fn exists(&self, path: &str) -> bool;
    /// The audio outputs (or `inputs`), the system default marked `true`.
    fn audio_devices(&self, inputs: bool) -> Result<Vec<(String, bool)>>;
    /// Whether Calc-U-1600 runs and takes a file.
    fn emulator_app(&self) -> EmulatorApp {
        EmulatorApp::Unsupported
    }
}

/// Calc-U-1600 as a program that opens a file while it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmulatorApp {
    /// On this system no other program can hand it a file: a file given to it starts another one.
    Unsupported,
    NotRunning,
    Running(Inbox),
}

/// Where a file for it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inbox {
    /// To the program, through the system.
    App,
    /// Into this folder: for tests.
    Folder(std::path::PathBuf),
}

/// What of Calc-U-1600 can be seen: the program, and the serial ports of the model it runs.
pub fn emulator(config: &Config, probe: &dyn Probe) -> (Emulator, EmulatorApp) {
    let there = |d: &Device| emulator_socket(*d, config).is_some_and(|s| probe.exists(&s));
    // A PC-1600 can have a CE-158 too: it is the PC-1600 that runs then.
    let models: Vec<Device> = [Device::Pc1600, Device::Pc1500].into_iter().filter(there).collect();
    let app = probe.emulator_app();
    (Emulator { running: !models.is_empty() || matches!(app, EmulatorApp::Running(_)), models }, app)
}

/// The macOS name of Calc-U-1600.
#[cfg(target_os = "macos")]
const EMULATOR_BUNDLE: &str = "ch.erzberger.CalcU1600Qt";

/// Have the running Calc-U-1600 open `file`, as the Finder's "Open With" does.
pub fn open_in_emulator(file: &std::path::Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let done = std::process::Command::new("/usr/bin/open").arg("-b").arg(EMULATOR_BUNDLE).arg(file).output();
        match done {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => bail!(msg::load_failed(String::from_utf8_lossy(&o.stderr).trim())),
            Err(e) => bail!(msg::load_failed(e.to_string())),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = file;
        bail!(msg::carrier_not_from_here())
    }
}

/// Whether the serial link of `d` has RTS/CTS lines.
pub fn has_flow_control(d: Device) -> bool {
    d == Device::Pc1600
}

/// The links of `d` in order: those of the setting `link` that it has, else the built-in
/// list. Empty when the setting names only links it doesn't have ([`check_links`]).
pub fn links_for(d: Device, config: &Config) -> Vec<Link> {
    let has = d.links();
    match config.get_for("link", Some(computer_key(d))) {
        Some(v) => v
            .split(", ")
            .filter_map(Link::from_key)
            .filter(|l| has.available.contains(l))
            .collect(),
        None => has.built_in.to_vec(),
    }
}

/// An error when the setting `link` leaves `d` without a link it has.
pub fn check_links(d: Device, config: &Config) -> Result<()> {
    if !links_for(d, config).is_empty() {
        return Ok(());
    }
    let has = Link::list(d.links().available);
    let (name, key) = (computer_name(d), computer_key(d));
    let set = config.get_for("link", Some(key)).unwrap_or_default();
    bail!(msg::link_none_set(name, set, &has, key))
}

/// The emulator's socket for `d`, by interface: the PC-1600's RS-232C
/// (`<emulator.dir>/calcu1600-rs232c.serial`), or for the PC-1500 the emulated CE-158
/// (`calcu1600-ce158.serial`). `None` for a computer Calc-U-1600 has no socket for.
pub fn emulator_socket(d: Device, config: &Config) -> Option<String> {
    let name = match d {
        Device::Pc1500 => CE158EMUL_SOCKET_FILENAME,
        Device::Pc1600 => PC1600EMUL_SOCKET_FILENAME,
        _ => return None,
    };
    Some(format!(
        "{}/{name}",
        config.emulator_dir().trim_end_matches('/')
    ))
}

/// The last path component of a port name (`cu.usbserial-D30IUOSH`).
pub fn port_basename(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// The one of `names` that `want` names: the same name (or the same last path component),
/// else the only one containing it, ignoring case. `Err` lists what matched when it is
/// not exactly one.
pub fn match_name<'a>(
    want: &str,
    names: &'a [String],
) -> std::result::Result<&'a String, Vec<&'a String>> {
    let w = want.to_lowercase();
    let exact: Vec<&String> = names
        .iter()
        .filter(|n| n.to_lowercase() == w || port_basename(n).to_lowercase() == w)
        .collect();
    if let [one] = exact[..] {
        return Ok(one);
    }
    let part: Vec<&String> = names
        .iter()
        .filter(|n| n.to_lowercase().contains(&w))
        .collect();
    match part[..] {
        [one] => Ok(one),
        _ => Err(part),
    }
}

/// The serial port for `d`, if one can be found without asking: `--port` (`typed`), else
/// the setting `port` for it, else the only plugged-in port no other computer is assigned.
/// `Ok(None)`: no port for it. `Err`: a configured port isn't plugged in, or several fit.
pub fn serial_port(
    d: Device,
    typed: Option<&str>,
    config: &Config,
    plugged: &[String],
) -> Result<Option<SerialChoice>> {
    if let Some(t) = typed {
        return Ok(Some(match match_name(t, plugged) {
            Ok(p) => SerialChoice {
                port: p.clone(),
                how: msg::link_given(),
            },
            // A port the probe doesn't list (Windows COM ports, a pseudo-terminal): as given.
            Err(m) if m.is_empty() => SerialChoice {
                port: t.to_string(),
                how: msg::link_given(),
            },
            Err(m) => bail!(msg::port_several(t, list(&m))),
        }));
    }
    if let Some((want, src)) = config.lookup("port", Some(computer_key(d))) {
        return match match_name(want, plugged) {
            Ok(p) => Ok(Some(SerialChoice {
                port: p.clone(),
                how: msg::link_setting(src_key(&src)),
            })),
            Err(m) if m.is_empty() => Ok(None),
            Err(m) => bail!(msg::port_setting_several(want, list(&m))),
        };
    }
    let free: Vec<&String> = plugged
        .iter()
        .filter(|p| assigned_to(p, config, plugged).is_empty())
        .collect();
    match free[..] {
        [] => Ok(None),
        [one] => Ok(Some(SerialChoice { port: one.clone(), how: msg::link_only_one() })),
        _ => bail!(msg::port_not_assigned(free.len(), list(&free), computer_name(d), computer_key(d))),
    }
}

/// The port of the Sharp Pocket Interface: the one `typed` names, else the only one.
pub fn interface_port(typed: Option<&str>, plugged: &[String]) -> Result<String> {
    match (typed, plugged) {
        (_, []) => bail!(msg::interface_none()),
        (Some(t), _) => match match_name(t, plugged) {
            Ok(one) => Ok(one.clone()),
            Err(_) => bail!(msg::interface_no_match(t, plugged.to_vec())),
        },
        (None, [one]) => Ok(one.clone()),
        (None, _) => bail!(msg::interface_several(plugged.to_vec())),
    }
}

/// The first link of `d` that counts now: the interface only while one is plugged in, and
/// with `--port` only if that names it.
pub fn first_link(d: Device, typed_port: Option<&str>, config: &Config, probe: &dyn Probe) -> Option<Link> {
    links_for(d, config).into_iter().find(|l| *l != Link::Interface || has_interface(typed_port, probe))
}

pub(crate) fn has_interface(typed_port: Option<&str>, probe: &dyn Probe) -> bool {
    let plugged = probe.interfaces();
    match typed_port {
        Some(t) => match_name(t, &plugged).is_ok(),
        None => !plugged.is_empty(),
    }
}

/// A serial port and how it was found.
#[derive(Clone, Debug, PartialEq)]
pub struct SerialChoice {
    pub port: String,
    pub how: Message,
}

/// The computers whose setting `port` names `port`.
fn assigned_to(port: &String, config: &Config, plugged: &[String]) -> Vec<Device> {
    COMPUTERS
        .iter()
        .copied()
        .filter(|d| {
            config
                .lookup("port", Some(computer_key(*d)))
                .is_some_and(|(want, _)| match_name(want, plugged).is_ok_and(|p| p == port))
        })
        .collect()
}

fn src_key(src: &sharpdx::config::Source) -> String {
    match src {
        sharpdx::config::Source::Set(k) | sharpdx::config::Source::File(k) => k.clone(),
        sharpdx::config::Source::Default => "port".into(),
    }
}

fn list(names: &[&String]) -> Vec<String> {
    names.iter().map(|n| port_basename(n).to_string()).collect()
}

/// An error when `d` doesn't have the link asked for.
pub fn check_link(d: Device, link: Link) -> Result<()> {
    let has = d.links().available;
    if !has.contains(&link) {
        bail!(msg::link_none(computer_name(d), link.key(), Link::list(has)));
    }
    Ok(())
}

/// Whether `link` can reach `d` now.
fn available(
    d: Device,
    link: Link,
    typed_port: Option<&str>,
    config: &Config,
    plugged: &[String],
    probe: &dyn Probe,
) -> bool {
    match link {
        Link::Serial => matches!(
            serial_port(d, typed_port, config, plugged),
            Ok(Some(_)) | Err(_)
        ),
        Link::Emulator => emulator_socket(d, config).is_some_and(|s| probe.exists(&s)),
        Link::Audio => true,
        Link::Interface => has_interface(typed_port, probe),
    }
}

/// The `ports` clue for `put`: the computers none of whose links (`forced`: that link; `real`:
/// any but the emulator) is there now are ruled out. `None` when every computer can be reached.
pub fn ports_clue(
    forced: Option<Link>,
    real: bool,
    typed_port: Option<&str>,
    config: &Config,
    probe: &dyn Probe,
) -> Option<Clue> {
    let plugged = probe.serial_ports();
    let keeps: Vec<Device> = COMPUTERS
        .iter()
        .copied()
        .filter(|d| {
            let links = match forced {
                Some(l) => d.links().available.contains(&l).then_some(l).into_iter().collect(),
                None => links_for(*d, config),
            };
            links.iter().filter(|l| !real || **l != Link::Emulator).any(|l| available(*d, *l, typed_port, config, &plugged, probe))
        })
        .collect();
    if keeps.len() == COMPUTERS.len() {
        return None;
    }
    let why = if plugged.is_empty() {
        msg::port_none()
    } else {
        msg::port_plugged_in(list(&plugged.iter().collect::<Vec<_>>()))
    };
    Some(Clue {
        detector: "ports",
        label: msg::clue_port(),
        keeps,
        why,
    })
}

/// Where a file goes (steps ③ and ④).
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Serial {
        port: String,
        how: Message,
    },
    Emulator {
        socket: String,
    },
    /// `output`: the audio output to open, `None` for the system default; `name`: its name,
    /// when known.
    Audio {
        output: Option<String>,
        name: Option<String>,
    },
    Interface {
        port: String,
    },
    /// The link a dry run would take, which can't be reached now.
    Missing(Link),
}

impl Route {
    pub fn link(&self) -> Link {
        match self {
            Route::Serial { .. } => Link::Serial,
            Route::Emulator { .. } => Link::Emulator,
            Route::Audio { .. } => Link::Audio,
            Route::Interface { .. } => Link::Interface,
            Route::Missing(link) => *link,
        }
    }

    /// The port, the socket or the audio output to open.
    pub fn address(&self) -> Option<&str> {
        match self {
            Route::Serial { port, .. } | Route::Interface { port } => Some(port),
            Route::Emulator { socket } => Some(socket),
            Route::Audio { output, .. } => output.as_deref(),
            Route::Missing(_) => None,
        }
    }

    /// `serial cu.usbserial-X`, `emulator /tmp/…`, `tape via "Name"` for the decision line.
    pub fn term(&self) -> Message {
        match self {
            Route::Serial { port, .. } => msg::route_serial(port_basename(port)),
            Route::Emulator { socket } => msg::route_emulator(socket),
            Route::Audio { name: Some(name), .. } => msg::route_tape(name),
            Route::Audio { name: None, .. } => msg::route_tape_default(),
            Route::Missing(Link::Serial) => msg::route_no_port(),
            Route::Missing(Link::Emulator) => msg::route_no_emulator(),
            Route::Missing(Link::Audio) => msg::route_no_audio(),
            Route::Interface { .. } => msg::route_interface(),
            Route::Missing(Link::Interface) => msg::route_no_interface(),
        }
    }
}

/// Step ③ and ④ for `d`: the first available link in its list (`forced`: this link
/// only, as `-f wav` and `pc1600emul` ask), and its port or output.
pub fn route(
    d: Device,
    forced: Option<Link>,
    typed_port: Option<&str>,
    config: &Config,
    probe: &dyn Probe,
) -> Result<Route> {
    let links = match forced {
        Some(l) => vec![l],
        None => links_for(d, config),
    };
    route_over(d, links, forced.is_some(), typed_port, config, probe)
}

/// The links of `d` that carry both ways at once, in the order they are tried; never empty, also
/// when the setting `link` names none of them.
pub(crate) fn links_both_ways(d: Device, config: &Config) -> Vec<Link> {
    let both = [Link::Serial, Link::Emulator];
    let links: Vec<Link> = links_for(d, config).into_iter().filter(|l| both.contains(l)).collect();
    if links.is_empty() { both.to_vec() } else { links }
}

/// As [`route`], to the sde manager on `d`: only the links that carry both ways at once count.
pub fn route_both_ways(
    d: Device,
    forced: Option<Link>,
    typed_port: Option<&str>,
    config: &Config,
    probe: &dyn Probe,
) -> Result<Route> {
    let links = forced.map_or_else(|| links_both_ways(d, config), |l| vec![l]);
    route_over(d, links, forced.is_some(), typed_port, config, probe)
}

fn route_over(
    d: Device,
    links: Vec<Link>,
    forced: bool,
    typed_port: Option<&str>,
    config: &Config,
    probe: &dyn Probe,
) -> Result<Route> {
    let plugged = probe.serial_ports();
    let mut tried = Vec::new();
    for link in &links {
        match link {
            Link::Serial => match serial_port(d, typed_port, config, &plugged)? {
                Some(c) => {
                    return Ok(Route::Serial {
                        port: c.port,
                        how: c.how,
                    })
                }
                None => tried.push(match config.lookup("port", Some(computer_key(d))) {
                    Some((want, src)) if plugged.is_empty() => msg::link_not_plugged_in(want, src_key(&src)),
                    Some((want, src)) => {
                        let ports = list(&plugged.iter().collect::<Vec<_>>());
                        msg::link_not_plugged_in_others(want, src_key(&src), ports)
                    }
                    None => msg::link_no_serial(),
                }),
            },
            Link::Emulator => {
                let socket = match (typed_port, emulator_socket(d, config)) {
                    (_, None) => {
                        tried.push(msg::link_no_socket(computer_name(d)));
                        continue;
                    }
                    (Some(p), _) => p.to_string(),
                    (None, Some(s)) => s,
                };
                if forced || probe.exists(&socket) {
                    return Ok(Route::Emulator { socket });
                } else {
                    tried.push(if d == Device::Pc1500 {
                        msg::link_no_emulator_ce158(&socket)
                    } else {
                        msg::link_no_emulator(&socket)
                    });
                }
            }
            Link::Interface => {
                // `--port` may name the audio output instead.
                if forced || has_interface(typed_port, probe) {
                    let port = interface_port(typed_port, &probe.interfaces())?;
                    return Ok(Route::Interface { port });
                }
                tried.push(msg::interface_none());
            }
            Link::Audio => {
                let out = audio_device(d, typed_port, config, probe, false)?;
                return Ok(Route::Audio {
                    output: out.id,
                    name: out.name,
                });
            }
        }
    }
    bail!(msg::link_unreachable(computer_name(d), tried))
}

/// An audio output or input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// The device to open; `None` for the system default.
    pub id: Option<String>,
    /// Its name for messages, when known.
    pub name: Option<String>,
}

/// The audio output (`inputs`: input) for `d`: `--port`, else the setting `audio.output`,
/// else the system default. A name that matches no connected device stops sde with the
/// list: a tape must not play through the wrong speakers.
pub fn audio_device(
    d: Device,
    typed: Option<&str>,
    config: &Config,
    probe: &dyn Probe,
    inputs: bool,
) -> Result<AudioDevice> {
    choose_audio(Some(d), typed, config, &probe.audio_devices(inputs)?, inputs)
}

/// As [`audio_device`], among `devices`; without a computer by the settings for all of them.
fn choose_audio(
    d: Option<Device>,
    typed: Option<&str>,
    config: &Config,
    devices: &[(String, bool)],
    inputs: bool,
) -> Result<AudioDevice> {
    let key = if inputs { "audio.input" } else { "audio.output" };
    let want = typed
        .map(|t| (t.to_string(), msg::link_given()))
        .or_else(|| {
            config
                .lookup(key, d.map(computer_key))
                .map(|(v, s)| (v.to_string(), msg::link_setting(src_key(&s))))
        });
    let names: Vec<String> = devices.iter().map(|(n, _)| n.clone()).collect();
    let device = if inputs { msg::audio_input() } else { msg::audio_output() };
    match want {
        None => {
            let name = devices.iter().find(|(_, def)| *def).map(|(n, _)| n.clone());
            Ok(AudioDevice { id: None, name })
        }
        Some((w, how)) => match match_name(&w, &names) {
            Ok(n) => Ok(AudioDevice {
                id: Some(n.clone()),
                name: Some(n.clone()),
            }),
            Err(m) if m.is_empty() && names.is_empty() => bail!(msg::audio_none_connected(device, w, how)),
            Err(m) if m.is_empty() => bail!(msg::audio_others_connected(device, w, how, names)),
            Err(m) => bail!(msg::audio_several(device, &w, how, m.iter().map(|s| s.as_str()).collect::<Vec<_>>())),
        },
    }
}

/// The first computer of the setting `device` that `fits`, else the PC-1500.
pub fn first_in_order(config: &Config, fits: impl Fn(Device) -> bool) -> Device {
    let order = config.device_order();
    let mut computers = order.iter().filter_map(|k| sharpdx::decide::computer_from_key(k));
    computers.find(|d| fits(*d)).unwrap_or(Device::Pc1500)
}

/// Everything that could reach a pocket computer right now, for a list to choose from.
pub struct Connected {
    pub computers: Vec<Reach>,
    /// The serial ports plugged in, each with the computers it is assigned to.
    pub ports: Vec<(String, Vec<Device>)>,
    /// The audio outputs and inputs, the system default marked `true`; or why there is no list.
    pub outputs: Result<Vec<(String, bool)>>,
    pub inputs: Result<Vec<(String, bool)>>,
    /// The ports of the Sharp Pocket Interfaces.
    pub interfaces: Vec<String>,
    pub emulator: Emulator,
    pub emulator_app: EmulatorApp,
    /// The audio output and input in use for a computer without its own; `None`: not there.
    pub output: Option<String>,
    pub input: Option<String>,
}

/// How one computer can be reached.
pub struct Reach {
    pub device: Device,
    /// Its serial port, if one can be found without asking; or why not.
    pub serial: Result<Option<SerialChoice>>,
    /// The emulator's socket for it, and whether it is there.
    pub socket: Option<(String, bool)>,
    /// Whether the settings use RTS/CTS for it; `None`: its link has no such lines.
    pub flow_control: Option<bool>,
    /// The audio output and input a tape would use now; `None`: not there.
    pub output: Option<String>,
    pub input: Option<String>,
}

/// What is connected, by the settings and the probe.
pub fn connected(config: &Config, probe: &dyn Probe) -> Connected {
    let plugged = probe.serial_ports();
    let (outputs, inputs) = (probe.audio_devices(false), probe.audio_devices(true));
    let audio = |d: Option<Device>, input: bool| {
        let devices = if input { &inputs } else { &outputs };
        choose_audio(d, None, config, devices.as_deref().ok()?, input).ok()?.name
    };
    let reach = |d: Device| Reach {
        device: d,
        serial: match d.links().available.contains(&Link::Serial) {
            true => serial_port(d, None, config, &plugged),
            false => Ok(None),
        },
        socket: emulator_socket(d, config).map(|s| {
            let there = probe.exists(&s);
            (s, there)
        }),
        flow_control: has_flow_control(d).then(|| !config.flag("no-flowcontrol", Some(computer_key(d)))),
        output: audio(Some(d), false),
        input: audio(Some(d), true),
    };
    let (emulator, emulator_app) = emulator(config, probe);
    Connected {
        emulator,
        emulator_app,
        computers: COMPUTERS.iter().copied().map(reach).collect(),
        ports: plugged.iter().map(|p| (p.clone(), assigned_to(p, config, &plugged))).collect(),
        interfaces: probe.interfaces(),
        output: audio(None, false),
        input: audio(None, true),
        outputs,
        inputs,
    }
}

/// `get` over serial: the port first, then the computer.
pub fn get_route(
    typed_port: Option<&str>,
    typed: Option<Device>,
    config: &Config,
    probe: &dyn Probe,
) -> Result<(String, Device, Message)> {
    let plugged = probe.serial_ports();
    // 1. The port: --port, else a port assigned to -d's computer (or to any computer),
    // else the only one plugged in.
    let port = if let Some(t) = typed_port {
        let c = serial_port(typed.unwrap_or(Device::Pc1500), Some(t), config, &plugged)?
            .expect("typed");
        c.port
    } else if let Some(d) = typed {
        match serial_port(d, None, config, &plugged)? {
            Some(c) => c.port,
            None => bail!(msg::port_none_for(computer_name(d))),
        }
    } else {
        let assigned: Vec<&String> = plugged
            .iter()
            .filter(|p| !assigned_to(p, config, &plugged).is_empty())
            .collect();
        match (&assigned[..], &plugged[..]) {
            ([one], _) => (*one).clone(),
            ([], [one]) => one.clone(),
            ([], []) => bail!(msg::port_none_for_get()),
            ([], many) => bail!(msg::port_name_one(many.len(), list(&many.iter().collect::<Vec<_>>()))),
            (several, _) => {
                bail!(msg::port_several_assigned(list(several)))
            }
        }
    };
    // 2. The computer: the port's, else -d, else the first of `device` that has a serial link.
    let owners = assigned_to(&port, config, &plugged);
    let (device, how) = match (typed, owners.as_slice()) {
        (Some(d), _) => (d, msg::link_computer_given()),
        (None, [one]) => (*one, msg::link_by_port()),
        (None, _) => {
            let d = first_in_order(config, |d| links_for(d, config).contains(&Link::Serial));
            (d, msg::link_setting("device"))
        }
    };
    Ok((port, device, how))
}

/// The names, and whether it is the system's default.
type AudioDevices = Vec<(String, bool)>;

/// The real [`Probe`]: serial ports through `serialport`, audio devices through `cpal`.
/// Both are listed once per probe (one command asks several times).
#[derive(Default)]
pub struct RealProbe {
    /// The serial ports, and those of the Sharp Pocket Interfaces.
    ports: std::cell::OnceCell<(Vec<String>, Vec<String>)>,
    /// The audio outputs, and the inputs.
    audio: [std::cell::OnceCell<Result<AudioDevices>>; 2],
}

impl RealProbe {
    fn ports(&self) -> &(Vec<String>, Vec<String>) {
        self.ports.get_or_init(|| {
            #[cfg(feature = "serial")]
            return crate::serial::usb_ports().unwrap_or_default();
            #[cfg(not(feature = "serial"))]
            return Default::default();
        })
    }
}

impl Probe for RealProbe {
    fn serial_ports(&self) -> Vec<String> {
        self.ports().0.clone()
    }

    fn interfaces(&self) -> Vec<String> {
        self.ports().1.clone()
    }

    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn audio_devices(&self, inputs: bool) -> Result<Vec<(String, bool)>> {
        let list = || {
            #[cfg(feature = "audio")]
            return crate::audio_out::device_names(inputs);
            #[cfg(not(feature = "audio"))]
            return Ok(Vec::new());
        };
        self.audio[usize::from(inputs)].get_or_init(list).clone()
    }

    fn emulator_app(&self) -> EmulatorApp {
        #[cfg(target_os = "macos")]
        {
            let asked = std::process::Command::new("/usr/bin/lsappinfo")
                .args(["find", &format!("bundleid={EMULATOR_BUNDLE}")])
                .output();
            // It names the program's ASN, or nothing.
            match asked {
                Ok(o) if o.stdout.starts_with(b"ASN:") => EmulatorApp::Running(Inbox::App),
                _ => EmulatorApp::NotRunning,
            }
        }
        #[cfg(not(target_os = "macos"))]
        EmulatorApp::Unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;

    struct Fake {
        ports: Vec<&'static str>,
        /// The emulator sockets that exist (file names).
        sockets: Vec<&'static str>,
        outputs: Vec<(&'static str, bool)>,
    }

    impl Probe for Fake {
        fn serial_ports(&self) -> Vec<String> {
            self.ports.iter().map(|s| s.to_string()).collect()
        }
        fn exists(&self, path: &str) -> bool {
            self.sockets
                .iter()
                .any(|s| path.ends_with(&format!("/{s}")))
        }
        fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
            Ok(self
                .outputs
                .iter()
                .map(|(n, d)| (n.to_string(), *d))
                .collect())
        }
    }

    const A: &str = "/dev/cu.usbserial-D30IUOSH";
    const B: &str = "/dev/cu.usbserial-FTD4RJIR";

    fn fake(ports: &[&'static str]) -> Fake {
        Fake {
            ports: ports.to_vec(),
            sockets: vec![],
            outputs: vec![
                ("MacBook Pro Speakers", true),
                ("CalDigit TS4 Audio - Rear", false),
            ],
        }
    }

    /// Whether `e` says that this was tried.
    fn tried(e: &sharpdx::Error, what: Message) -> bool {
        let Some(sharpdx::message::Value::List(l)) = e.message().get("tried") else { return false };
        l.contains(&what.into())
    }

    fn cfg(t: &str) -> Config {
        Config::from_text(t)
    }

    #[test]
    fn the_interface_counts_only_while_it_is_plugged_in() {
        struct Plugged(usize);
        impl Probe for Plugged {
            fn serial_ports(&self) -> Vec<String> {
                Vec::new()
            }
            fn interfaces(&self) -> Vec<String> {
                ["/dev/cu.usbmodem1", "/dev/cu.usbmodem2"][..self.0].iter().map(|s| s.to_string()).collect()
            }
            fn exists(&self, _: &str) -> bool {
                false
            }
            fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
                Ok(vec![("Speakers".into(), true)])
            }
        }
        let c = cfg("");
        let link = |d, forced, port, n| route(d, forced, port, &c, &Plugged(n)).map(|r| r.link());
        assert_eq!(link(Device::Pc1403, None, None, 0).unwrap(), Link::Audio);
        assert_eq!(link(Device::Pc1403, None, None, 1).unwrap(), Link::Interface);
        assert_eq!(link(Device::Pc1360, None, Some("modem2"), 2).unwrap(), Link::Interface);
        // `--port` with the audio output, and a tape asked for.
        assert_eq!(link(Device::Pc1403, None, Some("Speakers"), 1).unwrap(), Link::Audio);
        assert_eq!(link(Device::Pc1403, Some(Link::Audio), None, 1).unwrap(), Link::Audio);
        // The PC-1401's port has no lines for a drive.
        assert_eq!(link(Device::Pc1401, None, None, 1).unwrap(), Link::Audio);
        assert_eq!(link(Device::Pc1403, None, None, 2).unwrap_err().code(), sharpdx::Code::InterfaceSeveral);
        assert_eq!(link(Device::Pc1403, Some(Link::Interface), None, 0).unwrap_err().code(), sharpdx::Code::InterfaceNone);
        assert_eq!(first_link(Device::Pc1403, None, &c, &Plugged(0)), Some(Link::Audio));
        assert_eq!(first_link(Device::Pc1403, None, &c, &Plugged(1)), Some(Link::Interface));
        let only_tapes = cfg("pc1403.link = audio\n");
        assert_eq!(first_link(Device::Pc1403, None, &only_tapes, &Plugged(1)), Some(Link::Audio));
    }

    #[test]
    fn names_may_be_shortened() {
        let names = vec![A.to_string(), B.to_string()];
        assert_eq!(match_name("d30iuosh", &names), Ok(&names[0]));
        assert_eq!(match_name("cu.usbserial-FTD4RJIR", &names), Ok(&names[1]));
        assert_eq!(match_name("usbserial", &names).unwrap_err().len(), 2);
        assert!(match_name("nothing", &names).unwrap_err().is_empty());
    }

    #[test]
    fn the_only_port() {
        let r = route(Device::Pc1500, None, None, &cfg(""), &fake(&[A])).unwrap();
        assert_eq!(r.term(), msg::route_serial("cu.usbserial-D30IUOSH"));
        let e = route(Device::Pc1500, None, None, &cfg(""), &fake(&[A, B])).unwrap_err();
        assert_eq!(e.code(), Code::PortNotAssigned);
        let e = route(Device::Pc1500, None, None, &cfg(""), &fake(&[])).unwrap_err();
        assert!(tried(&e, msg::link_no_serial()), "{e}");
    }

    #[test]
    fn assigned_ports() {
        let c = cfg("pc1500.port = D30IUOSH\npc1600.port = FTD4RJIR\n");
        let both = fake(&[A, B]);
        assert_eq!(
            route(Device::Pc1500, None, None, &c, &both)
                .unwrap()
                .term(),
            msg::route_serial("cu.usbserial-D30IUOSH")
        );
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &both)
                .unwrap()
                .term(),
            msg::route_serial("cu.usbserial-FTD4RJIR")
        );
        // Only the PC-1600's cable: the PC-1500 can't be reached.
        let e = route(Device::Pc1500, None, None, &c, &fake(&[B])).unwrap_err();
        assert!(tried(&e, msg::link_not_plugged_in_others("D30IUOSH", "pc1500.port", [port_basename(B)])), "{e}");
        // An unassigned port next to an assigned one is free for a computer with none.
        let c = cfg("pc1600.port = FTD4RJIR\n");
        assert_eq!(
            route(Device::Pc1500, None, None, &c, &both)
                .unwrap()
                .term(),
            msg::route_serial("cu.usbserial-D30IUOSH")
        );
    }

    const RS232C: &str = "calcu1600-rs232c.serial";
    const CE158: &str = "calcu1600-ce158.serial";

    #[test]
    fn emulator_link() {
        let c = cfg("emulator.dir = /tmp/emu/\n");
        let mut p = fake(&[]);
        p.sockets = vec![RS232C];
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &p).unwrap(),
            Route::Emulator {
                socket: "/tmp/emu/calcu1600-rs232c.serial".into()
            }
        );
        p.sockets = vec![];
        let e = route(Device::Pc1600, None, None, &c, &p).unwrap_err();
        assert!(e.to_string().contains("link.no-emulator ("), "{e}");
        // pc1600.link = emulator, serial: the emulator first.
        let c = cfg("pc1600.link = emulator, serial\n");
        let mut p = fake(&[A]);
        p.sockets = vec![RS232C];
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &p).unwrap().link(),
            Link::Emulator
        );
        p.sockets = vec![];
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &p).unwrap().link(),
            Link::Serial
        );
        // The PC-1403 has no socket.
        let e = route(Device::Pc1403, Some(Link::Emulator), None, &c, &p).unwrap_err();
        assert!(tried(&e, msg::link_no_socket("PC-1403")), "{e}");
    }

    /// The PC-1500 is reached through the emulated CE-158's socket, after the cable.
    #[test]
    fn emulator_ce158() {
        let c = cfg("emulator.dir = /tmp/emu\n");
        let mut p = fake(&[]);
        p.sockets = vec![CE158];
        assert_eq!(
            route(Device::Pc1500, None, None, &c, &p).unwrap(),
            Route::Emulator {
                socket: "/tmp/emu/calcu1600-ce158.serial".into()
            }
        );
        // Not the PC-1600's socket.
        p.sockets = vec![RS232C];
        let e = route(Device::Pc1500, None, None, &c, &p).unwrap_err();
        assert!(e.to_string().contains("link.no-emulator-ce158"), "{e}");
        // A cable plugged in comes first.
        p = fake(&[A]);
        p.sockets = vec![CE158];
        assert_eq!(
            route(Device::Pc1500, None, None, &c, &p).unwrap().link(),
            Link::Serial
        );
    }

    #[test]
    fn audio_outputs() {
        let p = fake(&[]);
        assert_eq!(
            route(Device::Pc1403, None, None, &cfg(""), &p)
                .unwrap()
                .term(),
            msg::route_tape("MacBook Pro Speakers")
        );
        let c = cfg("audio.output = caldigit\n");
        assert_eq!(
            route(Device::Pc1403, None, None, &c, &p).unwrap(),
            Route::Audio {
                output: Some("CalDigit TS4 Audio - Rear".into()),
                name: Some("CalDigit TS4 Audio - Rear".into())
            }
        );
        let c = cfg("audio.output = BlackHole\n");
        let e = route(Device::Pc1403, None, None, &c, &p).unwrap_err();
        assert_eq!(e.code(), Code::AudioOthersConnected);
        // pc1600.link = audio: the PC-1600 as a tape.
        let c = cfg("pc1600.link = audio\n");
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &fake(&[A]))
                .unwrap()
                .link(),
            Link::Audio
        );
    }

    #[test]
    fn links_a_computer_does_not_have() {
        // For one computer the setting itself is refused.
        for key in ["pc1403.link", "pc1360.link"] {
            let e = sharpdx::config::normalize(key, "audio, serial").unwrap_err();
            assert_eq!(e.code(), Code::SettingNoLink);
        }
        assert!(sharpdx::config::normalize("pc1600.link", "audio, serial").is_ok());
        // For all computers: each takes the links it has, and needs one.
        let c = cfg("link = serial, audio\n");
        assert_eq!(links_for(Device::Pc1500, &c), [Link::Serial, Link::Audio]);
        assert_eq!(links_for(Device::Pc1403, &c), [Link::Audio]);
        let c = cfg("link = serial\n");
        assert!(check_links(Device::Pc1600, &c).is_ok());
        let e = check_links(Device::Pc1403, &c).unwrap_err();
        assert_eq!(e.code(), Code::LinkNoneSet);
    }

    #[test]
    fn the_ports_clue() {
        let tape: Vec<Device> = sharpdx::decide::COMPUTERS.into_iter().filter(|d| d.is_sc61860()).collect();
        let with = |first: &[Device]| [first, &tape].concat();
        // No serial port: only the tape computers (audio) are left.
        let clue = ports_clue(None, false, None, &cfg(""), &fake(&[])).unwrap();
        assert_eq!(
            clue.keeps,
            with(&[])
        );
        // One port, unassigned: everyone can be reached.
        assert!(ports_clue(None, false, None, &cfg(""), &fake(&[A])).is_none());
        // The only port is the PC-1600's: the PC-1500 is out.
        let c = cfg("pc1500.port = D30IUOSH\npc1600.port = FTD4RJIR\n");
        assert_eq!(
            ports_clue(None, false, None, &c, &fake(&[B])).unwrap().keeps,
            with(&[Device::Pc1600])
        );
        // The emulator's RS-232C socket keeps the PC-1600, its CE-158 the PC-1500.
        let mut p = fake(&[]);
        p.sockets = vec![RS232C];
        assert_eq!(
            ports_clue(None, false, None, &cfg(""), &p).unwrap().keeps,
            with(&[Device::Pc1600])
        );
        p.sockets = vec![CE158];
        assert_eq!(
            ports_clue(None, false, None, &cfg(""), &p).unwrap().keeps,
            with(&[Device::Pc1500])
        );
        // Both (a PC-1600 with its CE-158 powered): the clue leaves both.
        p.sockets = vec![RS232C, CE158];
        assert!(ports_clue(None, false, None, &cfg(""), &p).is_none());
    }

    #[test]
    fn get_finds_the_port_first() {
        let c = cfg("");
        assert_eq!(
            get_route(None, None, &c, &fake(&[A])).unwrap(),
            (A.into(), Device::Pc1500, msg::link_setting("device"))
        );
        assert_eq!(get_route(None, None, &c, &fake(&[])).unwrap_err().code(), Code::PortNoneForGet);
        assert_eq!(get_route(None, None, &c, &fake(&[A, B])).unwrap_err().code(), Code::PortNameOne);
        let c = cfg("pc1600.port = FTD4RJIR\n");
        assert_eq!(
            get_route(None, None, &c, &fake(&[A, B])).unwrap(),
            (B.into(), Device::Pc1600, msg::link_by_port())
        );
        assert_eq!(
            get_route(None, None, &c, &fake(&[A])).unwrap().1,
            Device::Pc1500
        );
        // device = pc1403, pc1600: the first with a serial link.
        let c = cfg("device = pc1403, pc1600\n");
        assert_eq!(
            get_route(None, None, &c, &fake(&[A])).unwrap().1,
            Device::Pc1600
        );
        assert_eq!(
            get_route(Some("d30"), None, &cfg(""), &fake(&[A, B]))
                .unwrap()
                .0,
            A
        );
    }
}
