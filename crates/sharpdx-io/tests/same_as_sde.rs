//! What a user interface plans for a place, and `sde` with the options shown for it, agree:
//! the same computer over the same link.
#![cfg(all(feature = "serial", feature = "audio"))]

use std::path::PathBuf;

use sharpdx::config::Config;
use sharpdx::registry::Device;
use sharpdx::Result;
use sharpdx_io::carriers::Carry;
use sharpdx_io::link::{EmulatorApp, Inbox, Link, Probe};
use sharpdx_io::monitor::Silent;
use sharpdx_io::pairs::Place;
use sharpdx_io::put::Same;
use sharpdx_io::settings::Output;
use sharpdx_io::{get, load, put};

#[derive(Clone, Default)]
struct Plugged {
    ports: Vec<String>,
    interfaces: Vec<String>,
    /// The emulator runs a PC-1600.
    emulator: bool,
    inbox: PathBuf,
}

impl Probe for Plugged {
    fn serial_ports(&self) -> Vec<String> {
        self.ports.clone()
    }
    fn interfaces(&self) -> Vec<String> {
        self.interfaces.clone()
    }
    fn exists(&self, path: &str) -> bool {
        self.emulator && path.contains("rs232c")
    }
    fn audio_devices(&self, _: bool) -> Result<Vec<(String, bool)>> {
        Ok(vec![("Line".into(), true)])
    }
    fn emulator_app(&self) -> EmulatorApp {
        if self.emulator { EmulatorApp::Running(Inbox::Folder(self.inbox.clone())) } else { EmulatorApp::NotRunning }
    }
}

fn worlds() -> Vec<Plugged> {
    let mut all = Vec::new();
    for ports in [vec![], vec!["/dev/cu.usbserial-A".to_string()]] {
        for interfaces in [vec![], vec!["/dev/cu.usbmodem1".to_string()]] {
            for emulator in [false, true] {
                all.push(Plugged { ports: ports.clone(), interfaces: interfaces.clone(), emulator, ..Plugged::default() });
            }
        }
    }
    all
}

const SETTINGS: [&str; 4] =
    ["", "pc1600.link = emulator, audio, serial\n", "pc1500.link = audio\n", "device = pc1403, pc1500, pc1600\n"];

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sde-same-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The settings with what `--set` adds.
fn with(settings: &str, same: &Same) -> Config {
    let Some(set) = &same.setting else { return Config::from_text(settings) };
    let key = set.split('=').next().unwrap();
    let rest: String = settings.lines().filter(|l| !l.starts_with(key)).map(|l| format!("{l}\n")).collect();
    Config::from_text(&format!("{rest}{set}\n"))
}

#[test]
fn a_put() {
    let d = scratch("put");
    let (any, code) = (d.join("any.bas"), d.join("k.bas"));
    std::fs::write(&any, "10 PRINT 1\n").unwrap();
    std::fs::write(&code, "10 LLINE 0,1\n").unwrap();
    let mut seen = 0;
    for file in [&any, &code] {
        for world in worlds() {
            for settings in SETTINGS {
                for place in [Place::Pocket, Place::Emulator] {
                    for device in [None, Some(Device::Pc1500), Some(Device::Pc1600), Some(Device::Pc1403)] {
                        for link in [None, Some(Link::Serial), Some(Link::Audio), Some(Link::Interface), Some(Link::Emulator)] {
                            if link.is_some_and(|l| (l == Link::Emulator) != (place == Place::Emulator)) {
                                continue;
                            }
                            let r = put::Request {
                                input: file.to_string_lossy().into_owned(),
                                device,
                                link,
                                dry_run: true,
                                place: Some(place),
                                ..put::Request::default()
                            };
                            let config = Config::from_text(settings);
                            // A link the computer does not have.
                            let Ok(p) = put::plan(r.clone(), &config, &world, &mut Silent) else { continue };
                            let sde = put::Request {
                                input: r.input,
                                device: p.same.device,
                                link: p.same.emulator.then_some(Link::Emulator),
                                format: p.same.tape.then_some(Output::Wav),
                                dry_run: true,
                                ..put::Request::default()
                            };
                            let q = put::plan(sde, &with(settings, &p.same), &world, &mut Silent).unwrap();
                            let told = format!("{file:?} {settings:?} {place:?} {device:?} {link:?} {:?}", p.same);
                            assert_eq!(p.decision.device.device, q.decision.device.device, "{told}");
                            assert_eq!(p.route.link(), q.route.link(), "{told}");
                            assert_eq!(place == Place::Emulator, p.route.link() == Link::Emulator, "{told}");
                            seen += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(seen > 300, "{seen}");
}

#[test]
fn a_get() {
    for world in worlds() {
        for settings in SETTINGS {
            for place in [Place::Pocket, Place::Emulator] {
                for device in [None, Some(Device::Pc1500), Some(Device::Pc1600), Some(Device::Pc1403)] {
                    let r = get::Request { device, place: Some(place), ..get::Request::default() };
                    let config = Config::from_text(settings);
                    let Ok(p) = get::plan(r, &config, &world, &mut Silent) else { continue };
                    let sde = get::Request {
                        device: p.same.device,
                        link: p.same.emulator.then_some(Link::Emulator),
                        ..get::Request::default()
                    };
                    let q = get::plan(sde, &with(settings, &p.same), &world, &mut Silent).unwrap();
                    let told = format!("{settings:?} {place:?} {device:?} {:?}", p.same);
                    assert_eq!((p.device, p.route.link()), (q.device, q.route.link()), "{told}");
                }
            }
        }
    }
}

#[test]
fn a_file_is_handed_to_the_emulator() {
    let d = scratch("load");
    let inbox = d.join("inbox");
    std::fs::create_dir(&inbox).unwrap();
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(d.join(name), bytes).unwrap();
        d.join(name).to_string_lossy().into_owned()
    };
    let asm = write("mon.asm", b".cpu z80\n.machine pc1600\n.org 0xC0C5\n.entry go\ngo: ret\n");
    let bas = write("hi.bas", b"10 PRINT 1\n");
    let bin = write("prog.bin", &[0x9A]);
    let world = Plugged { emulator: true, inbox: inbox.clone(), ..Plugged::default() };
    let config = Config::from_text("");
    let ask = |input: &str, device, start| {
        let r = put::Request {
            input: input.into(),
            device,
            start_address: start,
            run_address: start,
            place: Some(Place::Emulator),
            ..put::Request::default()
        };
        load::plan(r, &config, &world, &mut Silent).unwrap()
    };

    let p = ask(&bas, None, None);
    assert_eq!(p.decision.device.device, Device::Pc1600, "the one that runs");
    assert_eq!(p.steps.steps[0].typed, ["NEW0"]);
    assert_eq!(p.carriers.iter().find(|c| c.usual).unwrap().by, Carry::Direct);
    assert!(p.problem.is_none());
    let size = p.file().unwrap().1;
    p.run(&mut Silent).unwrap();
    assert_eq!(std::fs::read(inbox.join("hi.bas")).unwrap().len(), size);

    let p = ask(&asm, None, Some(0xC100));
    assert_eq!(p.addresses, Some((0xC100, Some(0xC100))));
    p.run(&mut Silent).unwrap();
    assert_eq!(std::fs::read(inbox.join("mon.bin")).unwrap()[0], 0xFF);

    // Bytes without a header need an address.
    assert!(ask(&bin, Some(Device::Pc1600), None).file().is_err());
    assert!(ask(&bin, Some(Device::Pc1600), Some(0xC100)).file().is_ok());
    // Another model.
    let p = ask(&bas, Some(Device::Pc1403), None);
    assert_eq!(p.problem.as_ref().unwrap().code(), sharpdx::Code::PairOtherModel);
    assert!(p.run(&mut Silent).is_err());
}
