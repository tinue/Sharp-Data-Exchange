//! Steps ③ and ④ of the decision chain: over which link a computer is
//! reached, and through which port, socket or audio output.
//!
//! What is connected comes from a [`Probe`], so the rules can be tested without hardware.

use anyhow::{bail, Result};

use sharpdx::config::{Config, CE158EMUL_SOCKET_FILENAME, PC1600EMUL_SOCKET_FILENAME};
use sharpdx::decide::{computer_key, computer_name, Clue, COMPUTERS};
use sharpdx::registry::Device;

pub use sharpdx::registry::Link;

/// What is connected right now.
pub trait Probe {
    /// The USB serial ports plugged in (full names, e.g. `/dev/cu.usbserial-D30IUOSH`).
    fn serial_ports(&self) -> Vec<String>;
    /// Whether a file (the emulator's socket) exists.
    fn exists(&self, path: &str) -> bool;
    /// The audio outputs (or `inputs`), the system default marked `true`.
    fn audio_devices(&self, inputs: bool) -> Result<Vec<(String, bool)>>;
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
    let has = d.links().available.iter().map(|l| l.key()).collect::<Vec<_>>().join(", ");
    let (name, key) = (computer_name(d), computer_key(d));
    let set = config.get_for("link", Some(key)).unwrap_or_default();
    bail!("the {name} has no {set} link (setting link), only {has}: `sde config set {key}.link {has}`")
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
                how: "--port".into(),
            },
            // A port the probe doesn't list (Windows COM ports, a pseudo-terminal): as given.
            Err(m) if m.is_empty() => SerialChoice {
                port: t.to_string(),
                how: "--port".into(),
            },
            Err(m) => bail!("--port {t} matches several ports: {}", list(&m)),
        }));
    }
    if let Some((want, src)) = config.lookup("port", Some(computer_key(d))) {
        return match match_name(want, plugged) {
            Ok(p) => Ok(Some(SerialChoice {
                port: p.clone(),
                how: format!("setting {}", src_key(&src)),
            })),
            Err(m) if m.is_empty() => Ok(None),
            Err(m) => bail!(
                "the setting port ({want}) matches several ports: {}",
                list(&m)
            ),
        };
    }
    let free: Vec<&String> = plugged
        .iter()
        .filter(|p| assigned_to(p, config, plugged).is_empty())
        .collect();
    match free[..] {
        [] => Ok(None),
        [one] => Ok(Some(SerialChoice { port: one.clone(), how: "the only one plugged in".into() })),
        _ => bail!(
            "{} serial ports are plugged in ({}), and none is assigned to the {}. Name one: --port, or for good \
             `sde config pick {}.port`",
            free.len(),
            list(&free),
            computer_name(d),
            computer_key(d)
        ),
    }
}

/// A serial port and how it was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerialChoice {
    pub port: String,
    pub how: String,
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

fn list(names: &[&String]) -> String {
    names
        .iter()
        .map(|n| port_basename(n))
        .collect::<Vec<_>>()
        .join(", ")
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
    }
}

/// The `ports` clue for `put`: the computers none of whose links is there now are ruled
/// out. `None` when every computer can be reached.
pub fn ports_clue(typed_port: Option<&str>, config: &Config, probe: &dyn Probe) -> Option<Clue> {
    let plugged = probe.serial_ports();
    let keeps: Vec<Device> = COMPUTERS
        .iter()
        .copied()
        .filter(|d| {
            links_for(*d, config)
                .iter()
                .any(|l| available(*d, *l, typed_port, config, &plugged, probe))
        })
        .collect();
    if keeps.len() == COMPUTERS.len() {
        return None;
    }
    let why = if plugged.is_empty() {
        "no USB serial port is plugged in".to_string()
    } else {
        format!("plugged in: {}", list(&plugged.iter().collect::<Vec<_>>()))
    };
    Some(Clue {
        detector: "ports",
        label: "port".into(),
        keeps,
        why,
    })
}

/// Where a file goes (steps ③ and ④).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Serial {
        port: String,
        how: String,
    },
    Emulator {
        socket: String,
    },
    /// `output`: the name of the audio output; `None` for the system default.
    Audio {
        output: Option<String>,
        name: String,
    },
}

impl Route {
    pub fn link(&self) -> Link {
        match self {
            Route::Serial { .. } => Link::Serial,
            Route::Emulator { .. } => Link::Emulator,
            Route::Audio { .. } => Link::Audio,
        }
    }

    /// `serial cu.usbserial-X`, `emulator /tmp/…`, `tape via "Name"` for the decision line.
    pub fn describe(&self) -> String {
        match self {
            Route::Serial { port, .. } => format!("serial {}", port_basename(port)),
            Route::Emulator { socket } => format!("emulator {socket}"),
            Route::Audio { name, .. } => format!("tape via \"{name}\""),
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
                    Some((want, src)) => format!(
                        "serial: {want} ({}) is not plugged in{}",
                        src_key(&src),
                        if plugged.is_empty() {
                            String::new()
                        } else {
                            format!(
                                "; plugged in: {}",
                                list(&plugged.iter().collect::<Vec<_>>())
                            )
                        }
                    ),
                    None => "serial: no USB serial port is plugged in".into(),
                }),
            },
            Link::Emulator => {
                let socket = match (typed_port, emulator_socket(d, config)) {
                    (_, None) => {
                        tried.push(format!(
                            "emulator: Calc-U-1600 has no serial socket for the {}",
                            computer_name(d)
                        ));
                        continue;
                    }
                    (Some(p), _) => p.to_string(),
                    (None, Some(s)) => s,
                };
                if forced.is_some() || probe.exists(&socket) {
                    return Ok(Route::Emulator { socket });
                } else {
                    let what = if d == Device::Pc1500 {
                        "with its CE-158 powered"
                    } else {
                        "the PC-1600"
                    };
                    tried.push(format!(
                        "emulator: {socket} doesn't exist (is Calc-U-1600 running {what}?)"
                    ));
                }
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
    bail!(
        "the {} can't be reached: {}",
        computer_name(d),
        tried.join("; ")
    )
}

/// An audio output or input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// The device to open; `None` for the system default.
    pub id: Option<String>,
    /// Its name for messages.
    pub name: String,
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
    let key = if inputs {
        "audio.input"
    } else {
        "audio.output"
    };
    let want = typed
        .map(|t| (t.to_string(), "--port".to_string()))
        .or_else(|| {
            config
                .lookup(key, Some(computer_key(d)))
                .map(|(v, s)| (v.to_string(), format!("setting {}", src_key(&s))))
        });
    let devices = probe.audio_devices(inputs)?;
    let names: Vec<String> = devices.iter().map(|(n, _)| n.clone()).collect();
    let what = if inputs {
        "audio input"
    } else {
        "audio output"
    };
    match want {
        None => {
            let name = devices
                .iter()
                .find(|(_, def)| *def)
                .map_or("system default".to_string(), |(n, _)| n.clone());
            Ok(AudioDevice { id: None, name })
        }
        Some((w, how)) => match match_name(&w, &names) {
            Ok(n) => Ok(AudioDevice {
                id: Some(n.clone()),
                name: n.clone(),
            }),
            Err(m) if m.is_empty() => bail!(
                "the {what} {w:?} ({how}) is not connected. Connected: {}",
                if names.is_empty() {
                    "none".into()
                } else {
                    names.join(", ")
                }
            ),
            Err(m) => bail!(
                "the {what} {w:?} ({how}) matches several: {}",
                m.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ),
        },
    }
}

/// `get` over serial: the port first, then the computer.
pub fn get_route(
    typed_port: Option<&str>,
    typed: Option<Device>,
    config: &Config,
    probe: &dyn Probe,
) -> Result<(String, Device, String)> {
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
            None => bail!("no serial port for the {} is plugged in", computer_name(d)),
        }
    } else {
        let assigned: Vec<&String> = plugged
            .iter()
            .filter(|p| !assigned_to(p, config, &plugged).is_empty())
            .collect();
        match (&assigned[..], &plugged[..]) {
            ([one], _) => (*one).clone(),
            ([], [one]) => one.clone(),
            ([], []) => bail!("no USB serial port is plugged in (get never listens on the audio input without -d)"),
            ([], many) => bail!(
                "{} serial ports are plugged in ({}); name one: --port, or for good `sde config pick <computer>.port`",
                many.len(),
                list(&many.iter().collect::<Vec<_>>())
            ),
            (several, _) => {
                bail!("several assigned serial ports are plugged in ({}); name one with --port", list(several))
            }
        }
    };
    // 2. The computer: the port's, else -d, else the first of `device` that has a serial link.
    let owners = assigned_to(&port, config, &plugged);
    let (device, how) = match (typed, owners.as_slice()) {
        (Some(d), _) => (d, "-d".to_string()),
        (None, [one]) => (*one, "port".to_string()),
        (None, _) => {
            let order = config.device_order();
            let d = order
                .iter()
                .filter_map(|k| sharpdx::decide::computer_from_key(k))
                .find(|d| links_for(*d, config).contains(&Link::Serial))
                .unwrap_or(Device::Pc1500);
            (d, "setting device".to_string())
        }
    };
    Ok((port, device, how))
}

/// The real [`Probe`]: serial ports through `serialport`, audio devices through `cpal`.
/// The ports are listed once per probe (one command asks several times).
#[derive(Default)]
pub struct RealProbe {
    ports: std::cell::OnceCell<Vec<String>>,
}

impl Probe for RealProbe {
    fn serial_ports(&self) -> Vec<String> {
        self.ports
            .get_or_init(|| {
                #[cfg(feature = "serial")]
                {
                    crate::serial::usb_serial_ports().unwrap_or_default()
                }
                #[cfg(not(feature = "serial"))]
                {
                    Vec::new()
                }
            })
            .clone()
    }

    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn audio_devices(&self, inputs: bool) -> Result<Vec<(String, bool)>> {
        #[cfg(feature = "audio")]
        {
            crate::audio_out::device_names(inputs)
        }
        #[cfg(not(feature = "audio"))]
        {
            let _ = inputs;
            Ok(Vec::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn cfg(t: &str) -> Config {
        Config::from_text(t)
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
        assert_eq!(r.describe(), "serial cu.usbserial-D30IUOSH");
        let e = route(Device::Pc1500, None, None, &cfg(""), &fake(&[A, B])).unwrap_err();
        assert!(e.to_string().contains("sde config pick pc1500.port"), "{e}");
        let e = route(Device::Pc1500, None, None, &cfg(""), &fake(&[])).unwrap_err();
        assert!(e.to_string().contains("no USB serial port"), "{e}");
    }

    #[test]
    fn assigned_ports() {
        let c = cfg("pc1500.port = D30IUOSH\npc1600.port = FTD4RJIR\n");
        let both = fake(&[A, B]);
        assert_eq!(
            route(Device::Pc1500, None, None, &c, &both)
                .unwrap()
                .describe(),
            "serial cu.usbserial-D30IUOSH"
        );
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &both)
                .unwrap()
                .describe(),
            "serial cu.usbserial-FTD4RJIR"
        );
        // Only the PC-1600's cable: the PC-1500 can't be reached.
        let e = route(Device::Pc1500, None, None, &c, &fake(&[B])).unwrap_err();
        assert!(
            e.to_string()
                .contains("D30IUOSH (pc1500.port) is not plugged in"),
            "{e}"
        );
        // An unassigned port next to an assigned one is free for a computer with none.
        let c = cfg("pc1600.port = FTD4RJIR\n");
        assert_eq!(
            route(Device::Pc1500, None, None, &c, &both)
                .unwrap()
                .describe(),
            "serial cu.usbserial-D30IUOSH"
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
        assert!(
            e.to_string()
                .contains("is Calc-U-1600 running the PC-1600?"),
            "{e}"
        );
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
        assert!(
            e.to_string().contains("no serial socket for the PC-1403"),
            "{e}"
        );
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
        assert!(
            e.to_string().contains("running with its CE-158 powered"),
            "{e}"
        );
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
                .describe(),
            "tape via \"MacBook Pro Speakers\""
        );
        let c = cfg("audio.output = caldigit\n");
        assert_eq!(
            route(Device::Pc1403, None, None, &c, &p).unwrap(),
            Route::Audio {
                output: Some("CalDigit TS4 Audio - Rear".into()),
                name: "CalDigit TS4 Audio - Rear".into()
            }
        );
        let c = cfg("audio.output = BlackHole\n");
        let e = route(Device::Pc1403, None, None, &c, &p).unwrap_err();
        assert!(
            e.to_string()
                .contains("not connected. Connected: MacBook Pro Speakers, CalDigit"),
            "{e}"
        );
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
        // For one computer the setting itself is refused, under its other name too.
        for key in ["pc1403.link", "pc1365.link"] {
            let e = sharpdx::config::normalize(key, "audio, serial").unwrap_err();
            assert!(e.to_string().contains("has no serial link, only audio"), "{e}");
        }
        assert!(sharpdx::config::normalize("pc1600.link", "audio, serial").is_ok());
        // For all computers: each takes the links it has, and needs one.
        let c = cfg("link = serial, audio\n");
        assert_eq!(links_for(Device::Pc1500, &c), [Link::Serial, Link::Audio]);
        assert_eq!(links_for(Device::Pc1403, &c), [Link::Audio]);
        let c = cfg("link = serial\n");
        assert!(check_links(Device::Pc1600, &c).is_ok());
        let e = check_links(Device::Pc1403, &c).unwrap_err();
        assert!(e.to_string().contains("the PC-1403 has no serial link"), "{e}");
    }

    #[test]
    fn the_ports_clue() {
        // No serial port: only the tape computers (audio) are left.
        let clue = ports_clue(None, &cfg(""), &fake(&[])).unwrap();
        assert_eq!(
            clue.keeps,
            [Device::Pc1403, Device::Pc1360, Device::Pc1401, Device::Pc1421]
        );
        // One port, unassigned: everyone can be reached.
        assert!(ports_clue(None, &cfg(""), &fake(&[A])).is_none());
        // The only port is the PC-1600's: the PC-1500 is out.
        let c = cfg("pc1500.port = D30IUOSH\npc1600.port = FTD4RJIR\n");
        assert_eq!(
            ports_clue(None, &c, &fake(&[B])).unwrap().keeps,
            [Device::Pc1600, Device::Pc1403, Device::Pc1360, Device::Pc1401, Device::Pc1421]
        );
        // The emulator's RS-232C socket keeps the PC-1600, its CE-158 the PC-1500.
        let mut p = fake(&[]);
        p.sockets = vec![RS232C];
        assert_eq!(
            ports_clue(None, &cfg(""), &p).unwrap().keeps,
            [Device::Pc1600, Device::Pc1403, Device::Pc1360, Device::Pc1401, Device::Pc1421]
        );
        p.sockets = vec![CE158];
        assert_eq!(
            ports_clue(None, &cfg(""), &p).unwrap().keeps,
            [Device::Pc1500, Device::Pc1403, Device::Pc1360, Device::Pc1401, Device::Pc1421]
        );
        // Both (a PC-1600 with its CE-158 powered): the clue leaves both.
        p.sockets = vec![RS232C, CE158];
        assert!(ports_clue(None, &cfg(""), &p).is_none());
    }

    #[test]
    fn get_finds_the_port_first() {
        let c = cfg("");
        assert_eq!(
            get_route(None, None, &c, &fake(&[A])).unwrap(),
            (A.into(), Device::Pc1500, "setting device".into())
        );
        assert!(get_route(None, None, &c, &fake(&[]))
            .unwrap_err()
            .to_string()
            .contains("never listens on the audio input"));
        assert!(get_route(None, None, &c, &fake(&[A, B]))
            .unwrap_err()
            .to_string()
            .contains("name one"));
        let c = cfg("pc1600.port = FTD4RJIR\n");
        assert_eq!(
            get_route(None, None, &c, &fake(&[A, B])).unwrap(),
            (B.into(), Device::Pc1600, "port".into())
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
