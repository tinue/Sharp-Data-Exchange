//! What to do on the pocket computer for a `put` or `get`: what to
//! set up, what to plug in, what to type, and for machine code how to start it (the
//! source's `.usage`, or a PC-1403 `CALL` to its start). Shown unless the setting `hints` is off (`--no-hints`); a `put` then
//! waits for Enter, because the computer has to be ready before sde sends.
//!
//! Only what sde needs is asked for: a `put` (sde sends) never sets the computer's send
//! side up, a `get` never its receive side.

use sharpdx::registry::Device;

use crate::link::Link;

/// What a `put` sends, as far as the command to load it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// A tokenized BASIC program.
    Basic,
    /// A BASIC listing sent as text (`-f ascii`).
    AsciiListing,
    Machine,
    /// PC-1500 Reserve Area.
    Reserve,
    /// PC-1500 variables, a PC-1403 `PRINT#` file, a tape data file.
    Data,
    /// Text, `--raw` bytes, a recording played as it is: no load command to name.
    Other,
}

/// A load address as the pocket computer's BASIC writes it: `&40C5`; on the PC-1600 (bank in bits 16-23) with the
/// bank when it is not 0: `&C000 in bank 3`.
pub fn address(a: u32) -> String {
    match a >> 16 {
        0 => format!("&{:04X}", a & 0xFFFF),
        bank => format!("&{:04X} in bank {bank}", a & 0xFFFF),
    }
}

/// The lines to show before a `put`.
pub fn put(device: Device, link: Link, what: What, flow_control: bool) -> Vec<String> {
    let name = sharpdx::decide::computer_name(device);
    let mut out = vec![format!("On the {name}:")];
    match link {
        Link::Audio => {
            out.push(format!(
                "  Connect: the audio output to the {}'s tape input (the plug for the recorder's EAR socket); volume high",
                cassette_interface(device)
            ));
        }
        Link::Serial | Link::Emulator => serial(&mut out, device, link, true, flow_control),
    }
    if let Some(cmd) = load_command(device, link, what) {
        out.push(format!("  Type: {cmd}"));
    }
    out
}

/// The lines to show before a `get` (sde listens at once: the computer saves after that).
pub fn get(device: Device, link: Link, flow_control: bool) -> Vec<String> {
    let name = sharpdx::decide::computer_name(device);
    let mut out = vec![format!("On the {name}:")];
    match link {
        Link::Audio => out.push(format!(
            "  Connect: the {}'s tape output (the plug for the recorder's MIC socket) to the audio input; input volume at maximum",
            cassette_interface(device)
        )),
        Link::Serial | Link::Emulator => serial(&mut out, device, link, false, flow_control),
    }
    out.push(format!("  Then type: {}", save_command(device, link)));
    out
}

/// The lines to show once a `put` has finished: how to start machine code. The source's
/// `.usage` lines on any computer; else, on a PC-1403, a `CALL` to a known entry (the
/// PC-1500 and PC-1600 start it from the header's run address; without one, anything
/// else would be a guess).
pub fn after_put(device: Device, what: What, entry: Option<u32>, usage: &[String]) -> Vec<String> {
    if what != What::Machine {
        return Vec::new();
    }
    if !usage.is_empty() {
        return std::iter::once("To start it:".to_string())
            .chain(usage.iter().map(|l| format!("  {l}")))
            .collect();
    }
    match (device, entry) {
        (Device::Pc1403 | Device::Pc1401 | Device::Pc1421 | Device::Pc1360 | Device::Pc1360K, Some(e)) => {
            vec![format!(
                "To start it, type CALL {}",
                address(e)
            )]
        }
        _ => Vec::new(),
    }
}

/// Show `lines` on stderr.
pub fn show(lines: &[String]) {
    for l in lines {
        eprintln!("{l}");
    }
}

/// Wait for Enter (stdin at its end counts as Enter).
pub fn wait_for_enter() {
    use std::io::Write;
    eprint!("Press Enter here when it is waiting (--no-hints skips this)… ");
    std::io::stderr().flush().ok();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok();
}

fn cassette_interface(device: Device) -> &'static str {
    match device {
        Device::Pc1600 => "CE-1600P",
        Device::Pc1403 | Device::Pc1401 | Device::Pc1421 | Device::Pc1360 | Device::Pc1360K => "CE-126P",
        Device::Pc1500 => "CE-150",
    }
}

/// The serial lines: what to connect, and the setup for receiving (`put`) or sending (`get`).
fn serial(out: &mut Vec<String>, device: Device, link: Link, receive: bool, flow_control: bool) {
    out.push(format!("  Connect: {}", serial_connection(device, link)));
    out.push("  Set up (after each power-on):".into());
    let setup = serial_setup(device, link, receive, flow_control);
    out.extend(setup.into_iter().map(|l| format!("    {l}")));
}

fn serial_connection(device: Device, link: Link) -> &'static str {
    match (device, link) {
        (Device::Pc1600, Link::Emulator) => "Calc-U-1600 running the PC-1600 (its RS-232C socket)",
        (_, Link::Emulator) => {
            "Calc-U-1600 with the CE-158 attached and powered (its CE-158 socket)"
        }
        (Device::Pc1600, _) => "the USB/UART cable to the PC-1600's 15-pin serial port",
        _ => "the USB cable to the CE-158X's U1 port; CE-158X on",
    }
}

/// The commands that set the serial port up: for receiving (`put`) or sending (`get`).
fn serial_setup(device: Device, link: Link, receive: bool, flow_control: bool) -> Vec<String> {
    let emul = link == Link::Emulator;
    match device {
        Device::Pc1600 => {
            let mut v = vec![r#"SETCOM "COM1:",9600,8,N,1,N,N"#.to_string()];
            if receive {
                v.push(r#"INIT "COM1:",1024"#.into());
                // Automatic RTS: the PC-1600 holds sde off while its buffer is full.
                if flow_control && !emul {
                    v.push(r#"OUTSTAT "COM1:""#.into());
                }
                v.push(r#"RCVSTAT "COM1:",28,0"#.into());
            } else {
                let protocol = if flow_control && !emul { 24 } else { 28 };
                v.push(format!(r#"SNDSTAT "COM1:",{protocol},0"#));
            }
            v
        }
        _ if emul => vec!["SETDEV CI,CO".into()],
        _ => vec!["SETDEV U1,CI,CO".into()],
    }
}

fn load_command(device: Device, link: Link, what: What) -> Option<&'static str> {
    if link == Link::Audio {
        return match what {
            What::Machine => Some("CLOAD M"),
            What::Data => Some("INPUT# with the variables to load"),
            What::Other => None,
            _ => Some("CLOAD"),
        };
    }
    match (device, what) {
        (Device::Pc1600, What::Basic | What::AsciiListing) => Some(r#"LOAD "COM1:""#),
        (Device::Pc1600, What::Machine) => Some(r#"BLOAD "COM1:""#),
        (Device::Pc1600, _) => None,
        (_, What::Basic) => Some("CLOAD"),
        (_, What::AsciiListing) => Some("CLOADa"),
        (_, What::Machine) => Some("CLOADM"),
        (_, What::Reserve) => Some("CLOADr"),
        (_, What::Data) => Some("INPUT# with the variables to load, e.g. INPUT# A$(*)"),
        (_, What::Other) => None,
    }
}

fn save_command(device: Device, link: Link) -> &'static str {
    match (device, link) {
        (Device::Pc1403 | Device::Pc1401 | Device::Pc1421 | Device::Pc1360 | Device::Pc1360K, _) => "CSAVE (CSAVE M <start>,<end> for machine code, PRINT# for data)",
        (Device::Pc1600, Link::Audio) => "CSAVE (CSAVE M for machine code)",
        (Device::Pc1600, _) => {
            r#"SAVE "COM1:" (SAVE "COM1:",A as text; BSAVE "COM1:",#<bank>,<start>,<end>[,<run>] for machine code)"#
        }
        (_, Link::Audio) => "CSAVE (CSAVE M <start>,<end>[,<run>] for machine code, PRINT# for variables)",
        _ => "CSAVE (CSAVEa as text, CSAVEr for the reserve area, CSAVE M <start>,<end>[,<run>] for machine code, PRINT# for variables)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[String]) -> String {
        lines.join("\n")
    }

    #[test]
    fn pc1500_serial() {
        let p = text(&put(Device::Pc1500, Link::Serial, What::Basic, false));
        assert!(p.contains("CE-158X's U1 port"), "{p}");
        assert!(p.contains("SETDEV U1,CI,CO"), "{p}");
        assert!(p.ends_with("Type: CLOAD"), "{p}");
        assert!(text(&put(
            Device::Pc1500,
            Link::Serial,
            What::AsciiListing,
            false
        ))
        .ends_with("Type: CLOADa"));
        assert!(
            text(&put(Device::Pc1500, Link::Serial, What::Machine, false))
                .ends_with("Type: CLOADM")
        );
        assert!(
            text(&put(Device::Pc1500, Link::Serial, What::Reserve, false))
                .ends_with("Type: CLOADr")
        );
        assert!(!text(&put(Device::Pc1500, Link::Serial, What::Other, false)).contains("Type:"));
        let g = text(&get(Device::Pc1500, Link::Serial, false));
        assert!(
            g.contains("SETDEV U1,CI,CO") && g.contains("Then type: CSAVE ("),
            "{g}"
        );
    }

    #[test]
    fn pc1600_put_sets_up_receiving_only() {
        let p = text(&put(Device::Pc1600, Link::Serial, What::Basic, true));
        for l in [
            r#"SETCOM "COM1:",9600"#,
            r#"INIT "COM1:",1024"#,
            r#"OUTSTAT "COM1:""#,
            r#"RCVSTAT "COM1:",28,0"#,
        ] {
            assert!(p.contains(l), "{l} missing:\n{p}");
        }
        assert!(!p.contains("SNDSTAT"), "{p}");
        assert!(p.ends_with(r#"Type: LOAD "COM1:""#), "{p}");
        // Without flow control the PC-1600's RTS is of no use.
        assert!(!text(&put(Device::Pc1600, Link::Serial, What::Basic, false)).contains("OUTSTAT"));
        assert!(
            text(&put(Device::Pc1600, Link::Serial, What::Machine, true))
                .ends_with(r#"Type: BLOAD "COM1:""#)
        );
    }

    #[test]
    fn pc1600_get_sets_up_sending_only() {
        let g = text(&get(Device::Pc1600, Link::Serial, true));
        assert!(g.contains(r#"SNDSTAT "COM1:",24,0"#), "{g}");
        for l in ["INIT", "OUTSTAT", "RCVSTAT"] {
            assert!(!g.contains(l), "{l} in:\n{g}");
        }
        assert!(text(&get(Device::Pc1600, Link::Serial, false)).contains(r#"SNDSTAT "COM1:",28,0"#));
        assert!(g.contains(r#"Then type: SAVE "COM1:""#), "{g}");
    }

    #[test]
    fn emulators() {
        let p = text(&put(Device::Pc1600, Link::Emulator, What::Basic, false));
        assert!(
            p.contains("Calc-U-1600 running the PC-1600") && !p.contains("OUTSTAT"),
            "{p}"
        );
        assert!(
            text(&get(Device::Pc1600, Link::Emulator, false)).contains(r#"SNDSTAT "COM1:",28,0"#)
        );
        let p = text(&put(Device::Pc1500, Link::Emulator, What::Basic, false));
        assert!(
            p.contains("CE-158 attached") && p.contains("SETDEV CI,CO") && !p.contains("U1"),
            "{p}"
        );
    }

    #[test]
    fn tapes() {
        let p = text(&put(Device::Pc1403, Link::Audio, What::Machine, false));
        assert!(
            p.contains("CE-126P's tape input") && p.ends_with("Type: CLOAD M"),
            "{p}"
        );
        assert!(!p.contains("Set up"), "{p}");
        assert!(text(&put(Device::Pc1500, Link::Audio, What::Basic, false)).contains("CE-150"));
        assert!(text(&put(Device::Pc1600, Link::Audio, What::Data, false)).contains("CE-1600P"));
        assert!(text(&put(Device::Pc1600, Link::Audio, What::Data, false))
            .ends_with("Type: INPUT# with the variables to load"));
        assert!(!text(&put(Device::Pc1403, Link::Audio, What::Other, false)).contains("Type:"));
        let g = text(&get(Device::Pc1403, Link::Audio, false));
        assert!(
            g.contains("CE-126P's tape output") && g.contains("Then type: CSAVE (CSAVE M"),
            "{g}"
        );
    }

    #[test]
    fn after_only_for_a_known_pc1403_entry() {
        assert_eq!(
            after_put(Device::Pc1403, What::Machine, Some(0x8030), &[]),
            ["To start it, type CALL &8030"]
        );
        assert!(after_put(Device::Pc1403, What::Machine, None, &[]).is_empty());
        assert!(after_put(Device::Pc1403, What::Basic, Some(0x8030), &[]).is_empty());
        assert!(after_put(Device::Pc1500, What::Machine, Some(0x40C5), &[]).is_empty());
        assert!(after_put(Device::Pc1600, What::Machine, Some(0xC000), &[]).is_empty());
    }

    #[test]
    fn after_shows_the_usage_on_any_computer() {
        let usage = [
            "X=[number of passes]: CALL &40C5,X".to_string(),
            "Then press DEF A".to_string(),
        ];
        let want = [
            "To start it:",
            "  X=[number of passes]: CALL &40C5,X",
            "  Then press DEF A",
        ];
        assert_eq!(after_put(Device::Pc1500, What::Machine, None, &usage), want);
        assert_eq!(
            after_put(Device::Pc1600, What::Machine, Some(0xC000), &usage),
            want
        );
        // On a PC-1403 it takes the place of the CALL line.
        assert_eq!(
            after_put(Device::Pc1403, What::Machine, Some(0x8030), &usage),
            want
        );
        assert!(after_put(Device::Pc1500, What::Basic, None, &usage).is_empty());
    }
}
