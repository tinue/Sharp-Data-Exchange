//! What to do on the pocket computer for a `put` or `get`: what to
//! set up, what to plug in, what to type, and for machine code how to start it (the
//! source's `.usage`, or a PC-1403 `CALL` to its start). Shown unless the setting `hints` is off (`--no-hints`); a `put` then
//! waits until the user says so, because the computer has to be ready before sde sends.
//!
//! Only what sde needs is asked for: a `put` (sde sends) never sets the computer's send
//! side up, a `get` never its receive side.

use sharpdx::diskfs::FileName;
use sharpdx::registry::Device;

use crate::link::Link;
use crate::pocket_device::CE158_BAUD;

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

/// What a [`Step`] asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Connect,
    /// After each power-on of the pocket computer.
    SetUp,
    /// The command that loads or saves.
    Type,
    /// The machine, before a program is put into its memory.
    Prepare,
}

impl Action {
    pub fn key(self) -> &'static str {
        match self {
            Action::Connect => "connect",
            Action::SetUp => "set-up",
            Action::Type => "type",
            Action::Prepare => "prepare",
        }
    }
}

/// One thing to do on the pocket computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub action: Action,
    /// What to connect; for a command what belongs to it, such as its other forms.
    pub text: String,
    /// What to type.
    pub typed: Vec<String>,
}

/// What to do on a pocket computer, in order.
#[derive(Clone, Debug)]
pub struct Steps {
    pub device: Device,
    pub steps: Vec<Step>,
    /// For a `put`: the command is typed before sde sends. For a `get` sde listens first.
    put: bool,
}

impl Steps {
    /// The lines `sde` shows.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!("On the {}:", sharpdx::decide::computer_name(self.device))];
        for s in &self.steps {
            match s.action {
                Action::Connect => out.push(format!("  Connect: {}", s.text)),
                Action::SetUp => {
                    out.push("  Set up (after each power-on):".into());
                    out.extend(s.typed.iter().map(|l| format!("    {l}")));
                }
                Action::Prepare => out.push(format!("  In PRO mode, type: {}", s.typed.join(" "))),
                Action::Type => {
                    let cmd = s.typed.join(" ");
                    let what = match (s.text.is_empty(), self.put) {
                        (true, _) => cmd,
                        (_, true) => format!("{cmd} {}", s.text),
                        (_, false) => format!("{cmd} ({})", s.text),
                    };
                    out.push(format!("  {}: {what}", if self.put { "Type" } else { "Then type" }));
                }
            }
        }
        out
    }
}

/// What to do before a `put`.
pub fn put(device: Device, link: Link, what: What, flow_control: bool) -> Steps {
    let mut steps = connect(device, link, true, flow_control);
    if let Some((cmd, text)) = load_command(device, link, what) {
        steps.push(Step { action: Action::Type, text: text.into(), typed: vec![cmd.into()] });
    }
    Steps { device, steps, put: true }
}

/// What to do for a `get` (sde listens at once: the computer saves after that).
pub fn get(device: Device, link: Link, flow_control: bool) -> Steps {
    let mut steps = connect(device, link, false, flow_control);
    let (cmd, text) = save_command(device, link);
    steps.push(Step { action: Action::Type, text: text.into(), typed: vec![cmd.into()] });
    Steps { device, steps, put: false }
}

/// What to do in Calc-U-1600 before it puts a file into the memory of its `device`: a program
/// there is cleared.
pub fn load(device: Device, what: What) -> Steps {
    let clear = if device.is_sc61860() { "NEW" } else { "NEW0" };
    let steps = match what {
        What::Basic => vec![Step { action: Action::Prepare, text: String::new(), typed: vec![clear.into()] }],
        _ => Vec::new(),
    };
    Steps { device, steps, put: true }
}

/// The command that loads `name` from drive X:, where `sde` has put it.
pub fn put_on_drive(device: Device, what: What, name: &FileName) -> Steps {
    // LOAD takes .BAS for a name without an extension.
    let short = if name.ext() == "BAS" { name.stem() } else { name.to_string() };
    let (typed, text) = match what {
        What::Basic | What::AsciiListing => (format!(r#"LOAD "X:{short}""#), ""),
        What::Machine => (format!(r#"LOAD M "X:{name}""#), ""),
        _ => (format!(r#"OPEN "X:{name}" FOR INPUT AS #2"#), "in a program, then INPUT #2 and CLOSE #2"),
    };
    on_drive(device, typed, text)
}

/// The command that saves onto drive X:, which `sde` has emptied.
pub fn get_from_drive(device: Device) -> Steps {
    on_drive(
        device,
        r#"SAVE "X:FILE""#.into(),
        r#"any name; SAVE "X:FILE",A as text, SAVE M "X:FILE.BIN",<start>,<end>[,<run>] for machine code"#,
    )
}

fn on_drive(device: Device, typed: String, text: &str) -> Steps {
    let plug = "the Sharp Pocket Interface to the 11-pin port, then its USB cable to the computer";
    let steps = vec![
        Step { action: Action::Connect, text: plug.into(), typed: Vec::new() },
        Step { action: Action::Type, text: text.into(), typed: vec![typed] },
    ];
    // The disk is there before the command is typed.
    Steps { device, steps, put: false }
}

/// The link, and for a serial one its setup for receiving (`put`) or sending (`get`).
fn connect(device: Device, link: Link, put: bool, flow_control: bool) -> Vec<Step> {
    let plug = |text| Step { action: Action::Connect, text, typed: Vec::new() };
    if link == Link::Audio {
        // The Sharp Pocket Interface is a sound card of its own and needs no cable: hence the condition.
        return vec![plug(if put {
            "with a Sharp cassette interface, the audio output to its tape input (the plug for the recorder's EAR socket); volume high".into()
        } else {
            "with a Sharp cassette interface, its tape output (the plug for the recorder's MIC socket) to the audio input; input volume at maximum".into()
        })];
    }
    let typed = serial_setup(device, link, put, flow_control);
    vec![
        plug(serial_connection(device, link).into()),
        Step { action: Action::SetUp, text: String::new(), typed },
    ]
}

/// What starts the machine code a `put` has sent: the source's `.usage` lines on any computer;
/// else, on a PC-1403, a `CALL` to a known entry (the PC-1500 and PC-1600 start it from the
/// header's run address; without one, anything else would be a guess).
pub fn start(device: Device, what: What, entry: Option<u32>, usage: &[String]) -> Vec<String> {
    match entry {
        _ if what != What::Machine => Vec::new(),
        _ if !usage.is_empty() => usage.to_vec(),
        Some(e) if device.is_sc61860() => vec![format!("CALL {}", address(e))],
        _ => Vec::new(),
    }
}

/// The lines to show once a `put` has finished: how to start machine code ([`start`]).
pub fn after_put(device: Device, what: What, entry: Option<u32>, usage: &[String]) -> Vec<String> {
    let typed = start(device, what, entry, usage);
    match &typed[..] {
        [] => Vec::new(),
        [call] if usage.is_empty() => vec![format!("To start it, type {call}")],
        lines => std::iter::once("To start it:".to_string()).chain(lines.iter().map(|l| format!("  {l}"))).collect(),
    }
}

/// The cassette interface of `device`.
pub fn cassette_interface(device: Device) -> &'static str {
    match device {
        Device::Pc1600 => "CE-1600P",
        Device::Pc1500 => "CE-150",
        _ => "CE-126P",
    }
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
        // After power-on it is 300 baud.
        _ if emul => vec![format!("SETCOM {CE158_BAUD}"), "SETDEV CI,CO".into()],
        _ => vec!["SETDEV U1,CI,CO".into()],
    }
}

/// The command that loads, and what belongs after it.
fn load_command(device: Device, link: Link, what: What) -> Option<(&'static str, &'static str)> {
    if link == Link::Audio {
        return match what {
            What::Machine => Some(("CLOAD M", "")),
            What::Data => Some(("INPUT#", "with the variables to load")),
            What::Other => None,
            _ => Some(("CLOAD", "")),
        };
    }
    match (device, what) {
        (Device::Pc1600, What::Basic | What::AsciiListing) => Some((r#"LOAD "COM1:""#, "")),
        (Device::Pc1600, What::Machine) => Some((r#"BLOAD "COM1:""#, "")),
        (Device::Pc1600, _) => None,
        (_, What::Basic) => Some(("CLOAD", "")),
        (_, What::AsciiListing) => Some(("CLOADa", "")),
        (_, What::Machine) => Some(("CLOADM", "")),
        (_, What::Reserve) => Some(("CLOADr", "")),
        (_, What::Data) => Some(("INPUT#", "with the variables to load, e.g. INPUT# A$(*)")),
        (_, What::Other) => None,
    }
}

/// The command that saves a program, and those for other files.
fn save_command(device: Device, link: Link) -> (&'static str, &'static str) {
    match (device, link) {
        (d, _) if d.is_sc61860() => ("CSAVE", "CSAVE M <start>,<end> for machine code, PRINT# for data"),
        (Device::Pc1600, Link::Audio) => ("CSAVE", "CSAVE M for machine code"),
        (Device::Pc1600, _) => (
            r#"SAVE "COM1:""#,
            r#"SAVE "COM1:",A as text; BSAVE "COM1:",#<bank>,<start>,<end>[,<run>] for machine code"#,
        ),
        (_, Link::Audio) => ("CSAVE", "CSAVE M <start>,<end>[,<run>] for machine code, PRINT# for variables"),
        _ => (
            "CSAVE",
            "CSAVEa as text, CSAVEr for the reserve area, CSAVE M <start>,<end>[,<run>] for machine code, PRINT# for variables",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(steps: &Steps) -> String {
        steps.lines().join("\n")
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
        // The stock CE-158 at its full speed, both ways; the CE-158X has its own.
        assert!(p.contains("SETCOM 2400"), "{p}");
        assert!(text(&get(Device::Pc1500, Link::Emulator, false)).contains("SETCOM 2400"));
        assert!(!text(&put(Device::Pc1500, Link::Serial, What::Basic, false)).contains("SETCOM"));
    }

    #[test]
    fn tapes() {
        let p = text(&put(Device::Pc1403, Link::Audio, What::Machine, false));
        assert!(
            p.contains("with a Sharp cassette interface, the audio output to its tape input") && p.ends_with("Type: CLOAD M"),
            "{p}"
        );
        assert!(!p.contains("Set up"), "{p}");
        assert!(text(&put(Device::Pc1600, Link::Audio, What::Data, false))
            .ends_with("Type: INPUT# with the variables to load"));
        assert!(!text(&put(Device::Pc1403, Link::Audio, What::Other, false)).contains("Type:"));
        let g = text(&get(Device::Pc1403, Link::Audio, false));
        assert!(
            g.contains("with a Sharp cassette interface, its tape output") && g.contains("Then type: CSAVE (CSAVE M"),
            "{g}"
        );
    }

    #[test]
    fn the_drive_of_the_interface() {
        let put = |what, name: &str| text(&put_on_drive(Device::Pc1403, what, &FileName::parse(name).unwrap()));
        assert!(put(What::Basic, "SUM.BAS").ends_with(r#"Then type: LOAD "X:SUM""#));
        assert!(put(What::Basic, "SUM").ends_with(r#"Then type: LOAD "X:SUM""#));
        assert!(put(What::Machine, "SND.BIN").ends_with(r#"Then type: LOAD M "X:SND.BIN""#));
        assert!(put(What::Other, "D.TXT").contains(r#"OPEN "X:D.TXT" FOR INPUT AS #2 (in a program"#));
        let g = text(&get_from_drive(Device::Pc1360));
        assert!(g.contains("11-pin port") && g.contains(r#"Then type: SAVE "X:FILE" (any name"#), "{g}");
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
