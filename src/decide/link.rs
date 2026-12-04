//! Steps ③ and ④ of the decision chain (Manual §2.4): over which link a computer is
//! reached, and through which port, socket or audio output.
//!
//! What is connected comes from a [`Probe`], so the rules can be tested without hardware.

use anyhow::{bail, Result};

use super::{computer_key, computer_name, Clue, COMPUTERS};
use crate::config::{Config, PC1600EMUL_SOCKET_FILENAME};
use crate::registry::Device;

/// A way to reach a pocket computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// A USB serial port (CE-158X, FTDI cable).
    Serial,
    /// Calc-U-1600's serial socket.
    Emulator,
    /// The cassette interface, through the audio output.
    Audio,
}

impl Link {
    pub fn key(self) -> &'static str {
        match self {
            Link::Serial => "serial",
            Link::Emulator => "emulator",
            Link::Audio => "audio",
        }
    }

    fn from_key(k: &str) -> Option<Link> {
        Some(match k {
            "serial" => Link::Serial,
            "emulator" => Link::Emulator,
            "audio" => Link::Audio,
            _ => return None,
        })
    }
}

/// What is connected right now.
pub trait Probe {
    /// The USB serial ports plugged in (full names, e.g. `/dev/cu.usbserial-D30IUOSH`).
    fn serial_ports(&self) -> Vec<String>;
    /// Whether a file (the emulator's socket) exists.
    fn exists(&self, path: &str) -> bool;
    /// The audio outputs (or `inputs`), the system default marked `true`.
    fn audio_devices(&self, inputs: bool) -> Result<Vec<(String, bool)>>;
}

/// The links of `d` in order: the setting `link` for it, else the built-in list.
pub fn links_for(d: Device, config: &Config) -> Vec<Link> {
    if let Some(v) = config.get_for("link", Some(computer_key(d))) {
        return v.split(", ").filter_map(Link::from_key).collect();
    }
    match d {
        Device::Pc1500 => vec![Link::Serial],
        Device::Pc1600 => vec![Link::Serial, Link::Emulator],
        Device::Pc1403 => vec![Link::Audio],
    }
}

/// The emulator socket: `--port` when it names a path, else `<emulator.dir>/calcu1600-rs232c.serial`.
pub fn emulator_socket(config: &Config) -> String {
    format!("{}/{PC1600EMUL_SOCKET_FILENAME}", config.emulator_dir().trim_end_matches('/'))
}

/// The last path component of a port name (`cu.usbserial-D30IUOSH`).
pub fn port_basename(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// The one of `names` that `want` names: the same name (or the same last path component),
/// else the only one containing it, ignoring case. `Err` lists what matched when it is
/// not exactly one.
pub fn match_name<'a>(want: &str, names: &'a [String]) -> std::result::Result<&'a String, Vec<&'a String>> {
    let w = want.to_lowercase();
    let exact: Vec<&String> =
        names.iter().filter(|n| n.to_lowercase() == w || port_basename(n).to_lowercase() == w).collect();
    if let [one] = exact[..] {
        return Ok(one);
    }
    let part: Vec<&String> = names.iter().filter(|n| n.to_lowercase().contains(&w)).collect();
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
            Ok(p) => SerialChoice { port: p.clone(), how: "--port".into() },
            // A port the probe doesn't list (Windows COM ports, a pseudo-terminal): as given.
            Err(m) if m.is_empty() => SerialChoice { port: t.to_string(), how: "--port".into() },
            Err(m) => bail!("--port {t} matches several ports: {}", list(&m)),
        }));
    }
    if let Some((want, src)) = config.lookup("port", Some(computer_key(d))) {
        return match match_name(want, plugged) {
            Ok(p) => Ok(Some(SerialChoice { port: p.clone(), how: format!("setting {}", src_key(&src)) })),
            Err(m) if m.is_empty() => Ok(None),
            Err(m) => bail!("the setting port ({want}) matches several ports: {}", list(&m)),
        };
    }
    let free: Vec<&String> = plugged.iter().filter(|p| assigned_to(p, config, plugged).is_empty()).collect();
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

fn src_key(src: &crate::config::Source) -> String {
    match src {
        crate::config::Source::Set(k) | crate::config::Source::File(k) => k.clone(),
        crate::config::Source::Default => "port".into(),
    }
}

fn list(names: &[&String]) -> String {
    names.iter().map(|n| port_basename(n)).collect::<Vec<_>>().join(", ")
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
        Link::Serial => matches!(serial_port(d, typed_port, config, plugged), Ok(Some(_)) | Err(_)),
        Link::Emulator => d == Device::Pc1600 && probe.exists(&emulator_socket(config)),
        Link::Audio => true,
    }
}

/// The `ports` clue for `put`: the computers none of whose links is there now are ruled
/// out (Manual §2.3). `None` when every computer can be reached.
pub fn ports_clue(typed_port: Option<&str>, config: &Config, probe: &dyn Probe) -> Option<Clue> {
    let plugged = probe.serial_ports();
    let keeps: Vec<Device> = COMPUTERS
        .iter()
        .copied()
        .filter(|d| links_for(*d, config).iter().any(|l| available(*d, *l, typed_port, config, &plugged, probe)))
        .collect();
    if keeps.len() == COMPUTERS.len() {
        return None;
    }
    let why = if plugged.is_empty() {
        "no USB serial port is plugged in".to_string()
    } else {
        format!("plugged in: {}", list(&plugged.iter().collect::<Vec<_>>()))
    };
    Some(Clue { detector: "ports", label: "port".into(), keeps, why })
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
                Some(c) => return Ok(Route::Serial { port: c.port, how: c.how }),
                None => tried.push(match config.lookup("port", Some(computer_key(d))) {
                    Some((want, src)) => format!(
                        "serial: {want} ({}) is not plugged in{}",
                        src_key(&src),
                        if plugged.is_empty() {
                            String::new()
                        } else {
                            format!("; plugged in: {}", list(&plugged.iter().collect::<Vec<_>>()))
                        }
                    ),
                    None => "serial: no USB serial port is plugged in".into(),
                }),
            },
            Link::Emulator => {
                let socket = match typed_port {
                    Some(p) => p.to_string(),
                    None => emulator_socket(config),
                };
                if d != Device::Pc1600 {
                    tried.push(format!("emulator: only the PC-1600 has one, not the {}", computer_name(d)));
                } else if forced.is_some() || probe.exists(&socket) {
                    return Ok(Route::Emulator { socket });
                } else {
                    tried.push(format!("emulator: {socket} doesn't exist (is Calc-U-1600 running?)"));
                }
            }
            Link::Audio => return audio_route(d, typed_port, config, probe, false),
        }
    }
    bail!("the {} can't be reached: {}", computer_name(d), tried.join("; "))
}

/// The audio output (`inputs`: input) for `d`: `--port`, else the setting `audio.output`,
/// else the system default. A name that matches no connected device stops sde with the
/// list (Manual §2.4): a tape must not play through the wrong speakers.
pub fn audio_route(d: Device, typed: Option<&str>, config: &Config, probe: &dyn Probe, inputs: bool) -> Result<Route> {
    let key = if inputs { "audio.input" } else { "audio.output" };
    let want = typed.map(|t| (t.to_string(), "--port".to_string())).or_else(|| {
        config.lookup(key, Some(computer_key(d))).map(|(v, s)| (v.to_string(), format!("setting {}", src_key(&s))))
    });
    let devices = probe.audio_devices(inputs)?;
    let names: Vec<String> = devices.iter().map(|(n, _)| n.clone()).collect();
    let what = if inputs { "audio input" } else { "audio output" };
    match want {
        None => {
            let name = devices.iter().find(|(_, def)| *def).map_or("system default".to_string(), |(n, _)| n.clone());
            Ok(Route::Audio { output: None, name })
        }
        Some((w, how)) => match match_name(&w, &names) {
            Ok(n) => Ok(Route::Audio { output: Some(n.clone()), name: n.clone() }),
            Err(m) if m.is_empty() => bail!(
                "the {what} {w:?} ({how}) is not connected. Connected: {}",
                if names.is_empty() { "none".into() } else { names.join(", ") }
            ),
            Err(m) => bail!(
                "the {what} {w:?} ({how}) matches several: {}",
                m.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ),
        },
    }
}

/// `get` over serial (Manual §3.3): the port first, then the computer.
pub fn get_route(
    typed_port: Option<&str>,
    typed: Option<Device>,
    config: &Config,
    probe: &dyn Probe,
) -> Result<(String, Device, String)> {
    let plugged = probe.serial_ports();
    // 1. The port: --port, else a port assigned to -d's computer (or to any computer),
    // else the only one plugged in.
    let (port, port_how) = if let Some(t) = typed_port {
        let c = serial_port(typed.unwrap_or(Device::Pc1500), Some(t), config, &plugged)?.expect("typed");
        (c.port, c.how)
    } else if let Some(d) = typed {
        match serial_port(d, None, config, &plugged)? {
            Some(c) => (c.port, c.how),
            None => bail!("no serial port for the {} is plugged in", computer_name(d)),
        }
    } else {
        let assigned: Vec<&String> = plugged.iter().filter(|p| !assigned_to(p, config, &plugged).is_empty()).collect();
        match (&assigned[..], &plugged[..]) {
            ([one], _) => ((*one).clone(), "assigned".into()),
            ([], [one]) => (one.clone(), "the only one plugged in".into()),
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
                .filter_map(|k| super::computer_from_key(k))
                .find(|d| links_for(*d, config).contains(&Link::Serial))
                .unwrap_or(Device::Pc1500);
            (d, "setting device".to_string())
        }
    };
    let _ = port_how;
    Ok((port, device, how))
}

/// The real [`Probe`]: serial ports through `serialport`, audio devices through `cpal`.
pub struct RealProbe;

impl Probe for RealProbe {
    fn serial_ports(&self) -> Vec<String> {
        #[cfg(feature = "serial")]
        {
            crate::serial::usb_serial_ports().unwrap_or_default()
        }
        #[cfg(not(feature = "serial"))]
        {
            Vec::new()
        }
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
        socket: bool,
        outputs: Vec<(&'static str, bool)>,
    }

    impl Probe for Fake {
        fn serial_ports(&self) -> Vec<String> {
            self.ports.iter().map(|s| s.to_string()).collect()
        }
        fn exists(&self, _: &str) -> bool {
            self.socket
        }
        fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
            Ok(self.outputs.iter().map(|(n, d)| (n.to_string(), *d)).collect())
        }
    }

    const A: &str = "/dev/cu.usbserial-D30IUOSH";
    const B: &str = "/dev/cu.usbserial-FTD4RJIR";

    fn fake(ports: &[&'static str]) -> Fake {
        Fake {
            ports: ports.to_vec(),
            socket: false,
            outputs: vec![("MacBook Pro Speakers", true), ("CalDigit TS4 Audio - Rear", false)],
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
        assert_eq!(route(Device::Pc1500, None, None, &c, &both).unwrap().describe(), "serial cu.usbserial-D30IUOSH");
        assert_eq!(route(Device::Pc1600, None, None, &c, &both).unwrap().describe(), "serial cu.usbserial-FTD4RJIR");
        // Only the PC-1600's cable: the PC-1500 can't be reached.
        let e = route(Device::Pc1500, None, None, &c, &fake(&[B])).unwrap_err();
        assert!(e.to_string().contains("D30IUOSH (pc1500.port) is not plugged in"), "{e}");
        // An unassigned port next to an assigned one is free for a computer with none.
        let c = cfg("pc1600.port = FTD4RJIR\n");
        assert_eq!(route(Device::Pc1500, None, None, &c, &both).unwrap().describe(), "serial cu.usbserial-D30IUOSH");
    }

    #[test]
    fn emulator_link() {
        let c = cfg("emulator.dir = /tmp/emu/\n");
        let mut p = fake(&[]);
        p.socket = true;
        assert_eq!(
            route(Device::Pc1600, None, None, &c, &p).unwrap(),
            Route::Emulator { socket: "/tmp/emu/calcu1600-rs232c.serial".into() }
        );
        p.socket = false;
        let e = route(Device::Pc1600, None, None, &c, &p).unwrap_err();
        assert!(e.to_string().contains("is Calc-U-1600 running?"), "{e}");
        // pc1600.link = emulator, serial: the emulator first.
        let c = cfg("pc1600.link = emulator, serial\n");
        let mut p = fake(&[A]);
        p.socket = true;
        assert_eq!(route(Device::Pc1600, None, None, &c, &p).unwrap().link(), Link::Emulator);
        p.socket = false;
        assert_eq!(route(Device::Pc1600, None, None, &c, &p).unwrap().link(), Link::Serial);
    }

    #[test]
    fn audio_outputs() {
        let p = fake(&[]);
        assert_eq!(
            route(Device::Pc1403, None, None, &cfg(""), &p).unwrap().describe(),
            "tape via \"MacBook Pro Speakers\""
        );
        let c = cfg("audio.output = caldigit\n");
        assert_eq!(
            route(Device::Pc1403, None, None, &c, &p).unwrap(),
            Route::Audio { output: Some("CalDigit TS4 Audio - Rear".into()), name: "CalDigit TS4 Audio - Rear".into() }
        );
        let c = cfg("audio.output = BlackHole\n");
        let e = route(Device::Pc1403, None, None, &c, &p).unwrap_err();
        assert!(e.to_string().contains("not connected. Connected: MacBook Pro Speakers, CalDigit"), "{e}");
        // pc1600.link = audio: the PC-1600 as a tape.
        let c = cfg("pc1600.link = audio\n");
        assert_eq!(route(Device::Pc1600, None, None, &c, &fake(&[A])).unwrap().link(), Link::Audio);
    }

    #[test]
    fn the_ports_clue() {
        // No serial port: only the PC-1403 (audio) is left.
        let clue = ports_clue(None, &cfg(""), &fake(&[])).unwrap();
        assert_eq!(clue.keeps, [Device::Pc1403]);
        // One port, unassigned: everyone can be reached.
        assert!(ports_clue(None, &cfg(""), &fake(&[A])).is_none());
        // The only port is the PC-1600's: the PC-1500 is out.
        let c = cfg("pc1500.port = D30IUOSH\npc1600.port = FTD4RJIR\n");
        assert_eq!(ports_clue(None, &c, &fake(&[B])).unwrap().keeps, [Device::Pc1600, Device::Pc1403]);
        // The emulator's socket keeps the PC-1600.
        let mut p = fake(&[]);
        p.socket = true;
        assert_eq!(ports_clue(None, &cfg(""), &p).unwrap().keeps, [Device::Pc1600, Device::Pc1403]);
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
        assert!(get_route(None, None, &c, &fake(&[A, B])).unwrap_err().to_string().contains("name one"));
        let c = cfg("pc1600.port = FTD4RJIR\n");
        assert_eq!(get_route(None, None, &c, &fake(&[A, B])).unwrap(), (B.into(), Device::Pc1600, "port".into()));
        assert_eq!(get_route(None, None, &c, &fake(&[A])).unwrap().1, Device::Pc1500);
        // device = pc1403, pc1600: the first with a serial link.
        let c = cfg("device = pc1403, pc1600\n");
        assert_eq!(get_route(None, None, &c, &fake(&[A])).unwrap().1, Device::Pc1600);
        assert_eq!(get_route(Some("d30"), None, &cfg(""), &fake(&[A, B])).unwrap().0, A);
    }
}
