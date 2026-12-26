//! The commands made by `sharpdx_io::command`, run by a shell: `sde` does with them what the
//! plan beside them says.
#![cfg(all(unix, feature = "cli"))]

use std::path::{Path, PathBuf};
use std::process::Command;

use sharpdx::config::Config;
use sharpdx::registry::Device;
use sharpdx_io::anywhere::{self, Target};
use sharpdx_io::command::{self, Conversion, Reach, Shell, Style};
use sharpdx_io::convert::Request;
use sharpdx_io::monitor::Silent;
use sharpdx_io::paths::Dest;
use sharpdx_io::settings::Output;

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let d = std::env::temp_dir().join(format!("sde-shown-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("it's $HOME")).unwrap();
        Home(d)
    }

    fn style(&self) -> Style {
        Style { shell: Shell::Unix, home: Some(self.0.to_string_lossy().into_owned()) }
    }

    fn sh(&self, command: &str) -> (bool, String) {
        let sde = Path::new(env!("CARGO_BIN_EXE_sde")).parent().unwrap();
        let path = format!("{}:{}", sde.display(), std::env::var("PATH").unwrap());
        let out = Command::new("sh").arg("-c").arg(command).env("PATH", path).env("HOME", &self.0).output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }
}

#[test]
fn conversions() {
    let home = Home::new("convert");
    let from = home.0.join("it's $HOME");
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(from.join(name), bytes).unwrap();
        from.join(name).to_string_lossy().into_owned()
    };
    let bas = write("a b.bas", b"10 PRINT 1\n");
    let bin = write("m.bin", &[0x9A, 0x9A]);
    let image = home.0.join("P.floppy.yaml").to_string_lossy().into_owned();
    sharpdx_io::disk_cmd::create(Path::new(&image)).unwrap();

    let config = Config::from_text("");
    let one = |input: &str, target: String| Conversion { input: input.into(), target, ..Conversion::default() };
    let to = format!("{}/out/", home.0.display());
    std::fs::create_dir(&to).unwrap();
    let cases = [
        Conversion { device: Some(Device::Pc1500), format: Some(Output::Wav), ..one(&bas, to.clone()) },
        Conversion { device: Some(Device::Pc1600), ..one(&bas, format!("{to}other name.bbas")) },
        Conversion {
            device: Some(Device::Pc1600),
            start_address: Some(0xC0C5),
            run_address: Some(0xC0C6),
            ..one(&bin, to.clone())
        },
        Conversion { device: Some(Device::Pc1600), ..one(&bas, format!("{image}:0:AB.BAS")) },
        Conversion { copy: true, replaces: true, ..one(&bas, format!("{image}:0:AB.BAS")) },
        one(&format!("{image}:0:AB.BAS"), to.clone()),
    ];
    for c in &cases {
        let shown = command::convert(std::slice::from_ref(c), &home.style()).unwrap();
        let r = Request {
            device: c.device,
            format: c.format,
            start_address: c.start_address,
            run_address: c.run_address,
            ..Request::default()
        };
        let target = match c.target.strip_suffix('/') {
            _ if c.target.contains(".floppy.yaml") => Target::Drive(c.target.clone()),
            Some(folder) => Target::Files(Dest::Dir(folder.into())),
            None => Target::Files(Dest::File(PathBuf::from(&c.target))),
        };
        let plan = anywhere::plan(&c.input, &target, &r, c.copy, &config, None, &mut Silent).unwrap();
        let writes: Vec<(PathBuf, Vec<u8>)> =
            plan.writes().unwrap().iter().map(|(w, _)| (w.path.clone(), w.bytes.clone())).collect();
        drop(plan);
        let (ok, said) = home.sh(&shown);
        assert!(ok, "{shown}\n{said}");
        for (path, bytes) in writes {
            if matches!(target, Target::Drive(_)) {
                let read = home.sh(&format!("sde dir {}", home.style().path(&image)));
                assert!(read.1.contains("AB.BAS"), "{shown}\n{}", read.1);
            } else {
                assert!(std::fs::read(&path).unwrap() == bytes, "{shown}: {}", path.display());
            }
        }
    }
}

#[test]
fn puts() {
    let home = Home::new("put");
    let file = home.0.join("it's $HOME/m.bin");
    std::fs::write(&file, [0x9A, 0x9A]).unwrap();
    let file = file.to_string_lossy();
    let cases = [
        (Reach { device: Some(Device::Pc1600), emulator: true, ..Reach::default() }, None),
        (Reach { device: Some(Device::Pc1500), ..Reach::default() }, Some(Output::Wav)),
        (
            Reach {
                device: Some(Device::Pc1600),
                port: Some("cu.none such"),
                setting: Some("pc1600.link=serial".into()),
                flow_control: Some((false, true)),
                ..Reach::default()
            },
            None,
        ),
        (Reach { device: Some(Device::Pc1600), flow_control: Some((true, false)), ..Reach::default() }, None),
    ];
    for (reach, format) in cases {
        let shown = command::put(&file, &reach, format, false, (Some(0x40C5), Some(0x40C5)), &home.style());
        let (ok, said) = home.sh(&format!("{shown} --dry-run --no-hints"));
        assert!(ok, "{shown}\n{said}");
        let name = sharpdx::decide::computer_name(reach.device.unwrap());
        assert!(said.contains(name), "{shown}\n{said}");
    }
}

#[test]
fn onto_a_drive_of_the_pc1600() {
    let home = Home::new("pocket");
    let file = home.0.join("it's $HOME/a b.bas");
    std::fs::write(&file, "10 PRINT 1\n").unwrap();
    let input = file.to_string_lossy().into_owned();
    let to = |target: &str| Conversion { input: input.clone(), target: target.into(), replaces: true, ..Conversion::default() };
    let reach = Reach { device: Some(Device::Pc1600), emulator: true, ..Reach::default() };
    let shown = command::pocket(&[to("S2:NEW.BAS")], &reach, &home.style()).unwrap();
    let (ok, said) = home.sh(&format!("{shown} --dry-run"));
    assert!(ok && said.contains("NEW.BAS"), "{shown}\n{said}");
}

/// The options of `get` and `drive` are ones that `sde` knows: it fails for want of a device only.
#[test]
fn gets_and_drives() {
    let home = Home::new("get");
    let folder = format!("{}/it's $HOME/", home.0.display());
    let reach = Reach { device: Some(Device::Pc1600), setting: Some("pc1600.link=serial".into()), port: Some("/none"), ..Reach::default() };
    for (shown, why) in [
        (command::get(&folder, &reach, Some(Output::Binary), false, &home.style()), "/none"),
        (command::drive(&format!("host:{folder}:"), None, Some("none"), &home.style()), "Sharp Pocket Interface"),
    ] {
        let (ok, said) = home.sh(&shown);
        assert!(!ok && said.contains(why) && !said.contains("Usage") && !said.contains("--help"), "{shown}\n{said}");
    }
}
