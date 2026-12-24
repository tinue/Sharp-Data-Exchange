//! CLI-only: `sde config` with no action, a one-time walk through the settings most users
//! change. It asks only about the computers chosen first, shows each current
//! value, and Enter keeps it. Nothing is written until the end, after a summary.
//!
//! Input, output and what is connected ([`Probe`]) are passed in, so the questions can be
//! tested without a terminal or hardware.

use std::io::{BufRead, Write};

use anyhow::{bail, Result};

use sharpdx_io::link::{links_for, port_basename, Link, Probe};
use sharpdx::config::{normalize, spec_default, Config, Source, DEFAULT_PC1600EMUL_DIR};
use sharpdx::decide::{computer_from_key, computer_key, computer_name};
use sharpdx::registry::Device;

/// One change to the settings file: `value` `None` removes the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub value: Option<String>,
}

/// Read one answer. End of input cancels the setup.
fn read_answer(input: &mut dyn BufRead) -> Result<String> {
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        bail!("cancelled; nothing written");
    }
    Ok(line.trim().to_string())
}

/// Ask for one (or, with `many`, one or more, in order) of `options` (each a value and a
/// note), numbered from 1. `current` is shown in brackets. `None`: Enter, keep the current
/// value. A wrong answer is asked again.
pub fn choose(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    question: &str,
    options: &[(String, String)],
    many: bool,
    current: Option<&str>,
) -> Result<Option<Vec<String>>> {
    let w = options
        .iter()
        .map(|o| o.0.chars().count())
        .max()
        .unwrap_or(0);
    for (i, (v, note)) in options.iter().enumerate() {
        writeln!(
            out,
            "{}",
            format!("{:>3}  {v:<w$}  {note}", i + 1).trim_end()
        )?;
    }
    let n = options.len();
    let how = match (many, n) {
        (true, _) => "one or more, in order, e.g. 2,1".to_string(),
        (false, 1) => "1".to_string(),
        (false, _) => format!("1–{n}"),
    };
    let keep = current
        .map(|c| format!(" [{}]", if c.is_empty() { "(empty)" } else { c }))
        .unwrap_or_default();
    loop {
        write!(out, "{question} ({how}){keep}: ")?;
        out.flush()?;
        let line = read_answer(input)?;
        if line.is_empty() {
            if current.is_some() {
                return Ok(None);
            }
            writeln!(out, "  Give a number from 1 to {n}.")?;
            continue;
        }
        let mut picked: Vec<String> = Vec::new();
        let mut bad = None;
        for t in line
            .split([',', ' '])
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            match t.parse::<usize>() {
                Ok(i) if (1..=n).contains(&i) && !picked.contains(&options[i - 1].0) => {
                    picked.push(options[i - 1].0.clone())
                }
                Ok(i) if (1..=n).contains(&i) => bad = Some(format!("{i} is given twice")),
                _ => bad = Some(format!("{t:?} is not a number from 1 to {n}")),
            }
        }
        if bad.is_none() && !many && picked.len() > 1 {
            bad = Some("give just one number".into());
        }
        match bad {
            Some(why) => writeln!(out, "  {why}.")?,
            None => return Ok(Some(picked)),
        }
    }
}

/// The setup's state: the settings as they are, the changes so far.
struct Setup<'a> {
    config: &'a Config,
    probe: &'a dyn Probe,
    input: &'a mut dyn BufRead,
    out: &'a mut dyn Write,
    changes: Vec<Change>,
    /// `emulator.dir` is one folder for all computers: asked once.
    asked_emulator_dir: bool,
}

/// The computers to choose from, each with those that are never told apart from it (its aliases).
const COMPUTER_LABELS: [(&str, &str); 16] = [
    ("pc1500", "PC-1500 / PC-1500A"),
    ("pc1600", "PC-1600 (also Calc-U-1600)"),
    ("pc1403", "PC-1403 / PC-1403H / EL-5500III"),
    ("pc1360", "PC-1360 / PC-1365 (K)"),
    ("pc1401", "PC-1401 / PC-1402 / EL-5500II"),
    ("pc1460", "PC-1460"),
    ("pc1261", "PC-1260 / PC-1261 / PC-1262"),
    ("pc1450", "PC-1450 / EL-5520"),
    ("pc1425", "PC-1425"),
    ("pc1350", "PC-1350"),
    ("pc2500", "PC-2500"),
    ("pc1475", "PC-1475"),
    ("pc1250", "PC-1250 (A) / PC-1251 / PC-1255"),
    ("pc1245", "PC-1245"),
    ("pc1253", "PC-1252 / PC-1253"),
    ("pc1421", "PC-1421 / EL-5510"),
];

impl Setup<'_> {
    /// The value of `key` for `device` (scoped key, else the plain key), if one is set.
    fn current(&self, key: &str, device: Option<&str>) -> Option<String> {
        self.config.lookup(key, device).map(|(v, _)| v.to_string())
    }

    /// Whether the settings file holds exactly `key`.
    fn in_file(&self, key: &str) -> bool {
        self.config
            .lookup(key, None)
            .is_some_and(|(_, s)| s == Source::File(key.to_string()))
    }

    /// Note the answer for `key` (`None`: the built-in default). An answer equal to the
    /// value in effect changes nothing; one equal to `builtin` removes the key instead of
    /// storing it, which keeps the file short.
    fn record(
        &mut self,
        key: &str,
        current: Option<&str>,
        new: Option<String>,
        builtin: Option<&str>,
    ) -> Result<()> {
        let new = match new {
            Some(v) => Some(normalize(key, &v)?),
            None => None,
        };
        let new = new.filter(|v| Some(v.as_str()) != builtin);
        let effective = current.filter(|c| Some(*c) != builtin);
        if new.as_deref() == effective {
            return Ok(());
        }
        if new.is_none() && !self.in_file(key) {
            // The value comes from a broader key (`port` for `pc1600.port`).
            let general = key.split_once('.').map_or(key, |(_, k)| k);
            writeln!(
                self.out,
                "  Note: `{general}` still applies; `sde config unset {general}` removes it."
            )?;
            return Ok(());
        }
        self.changes.retain(|c| c.key != key);
        self.changes.push(Change {
            key: key.to_string(),
            value: new,
        });
        Ok(())
    }

    fn ask(
        &mut self,
        question: &str,
        options: &[(String, String)],
        many: bool,
        current: &str,
    ) -> Result<Option<Vec<String>>> {
        choose(self.input, self.out, question, options, many, Some(current))
    }

    /// A yes/no question; Enter keeps `current`.
    fn yes_no(&mut self, question: &str, current: bool) -> Result<bool> {
        loop {
            write!(
                self.out,
                "{question} [{}]: ",
                if current { "Y/n" } else { "y/N" }
            )?;
            self.out.flush()?;
            match read_answer(self.input)?.to_ascii_lowercase().as_str() {
                "" => return Ok(current),
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => writeln!(self.out, "  Answer y or n.")?,
            }
        }
    }

    /// A free-text answer; Enter keeps `current`.
    fn text(&mut self, question: &str, current: &str) -> Result<Option<String>> {
        write!(self.out, "{question} [{current}]: ")?;
        self.out.flush()?;
        let line = read_answer(self.input)?;
        Ok((!line.is_empty()).then_some(line))
    }

    fn heading(&mut self, title: &str) -> Result<()> {
        writeln!(self.out, "\n── {title} ──")?;
        Ok(())
    }

    /// ① The computers, most used first: the setting `device`.
    fn computers(&mut self) -> Result<Vec<Device>> {
        self.heading("Pocket computers")?;
        let options: Vec<(String, String)> =
            COMPUTER_LABELS.iter().map(|(k, n)| (k.to_string(), n.to_string())).collect();
        let builtin = spec_default("device");
        let current = self.current("device", None);
        let shown = current.clone().unwrap_or_else(|| builtin.to_string());
        let answer = self.ask("Which do you use? Most used first", &options, true, &shown)?;
        let order = match answer {
            Some(picked) => {
                let v = picked.join(", ");
                self.record("device", current.as_deref(), Some(v.clone()), Some(builtin))?;
                v
            }
            None => shown,
        };
        let mut devices: Vec<Device> = Vec::new();
        for d in order.split(", ").filter_map(computer_from_key) {
            if !devices.contains(&d) {
                devices.push(d);
            }
        }
        Ok(devices)
    }

    /// ② How one computer is connected; returns its links.
    fn computer(&mut self, d: Device) -> Result<Vec<Link>> {
        let name = computer_name(d);
        let key = computer_key(d);
        self.heading(name)?;
        let options: &[(&str, &str)] = match d {
            Device::Pc1500 => &[
                ("serial", "USB serial cable (CE-158 / CE-158X)"),
                ("emulator", "Calc-U-1600, its CE-158"),
                ("audio", "tapes, through the audio output (CE-150)"),
            ],
            Device::Pc1600 => &[
                ("serial", "USB serial cable"),
                ("emulator", "Calc-U-1600, its RS-232C"),
                ("audio", "tapes, through the audio output (CE-1600P)"),
            ],
            _ => &[],
        };
        let links = if options.is_empty() {
            writeln!(
                self.out,
                "Tapes, through the audio output and input (CE-126P){}.",
                if d.has_ce140f() { ", and the Sharp Pocket Interface while it is plugged in" } else { "" }
            )?;
            let mut links = links_for(d, self.config);
            if links.is_empty() {
                // The `link` for all computers names none it has: it needs its own.
                links = d.links().built_in.to_vec();
                let current = self.current("link", Some(key));
                self.record(
                    &format!("{key}.link"),
                    current.as_deref(),
                    Some(Link::list(&links)),
                    None,
                )?;
            }
            links
        } else {
            let options: Vec<(String, String)> = options
                .iter()
                .map(|(k, n)| (k.to_string(), n.to_string()))
                .collect();
            let builtin = Link::list(d.links().built_in);
            let current = self.current("link", Some(key));
            let shown = Link::list(&links_for(d, self.config));
            match self.ask(
                "How is it connected? Preferred first",
                &options,
                true,
                &shown,
            )? {
                Some(picked) => {
                    let v = picked.join(", ");
                    self.record(
                        &format!("{key}.link"),
                        current.as_deref(),
                        Some(v.clone()),
                        Some(&builtin),
                    )?;
                    v.split(", ").filter_map(Link::from_key).collect()
                }
                None => links_for(d, self.config),
            }
        };
        if links.contains(&Link::Serial) {
            self.serial_port(key, name)?;
            if d == Device::Pc1600 {
                let has = !self.config.flag("no-flowcontrol", Some(key));
                let now =
                    self.yes_no("Does the cable have working RTS/CTS handshake lines?", has)?;
                let current = self.current("no-flowcontrol", Some(key));
                self.record(
                    &format!("{key}.no-flowcontrol"),
                    current.as_deref(),
                    Some((!now).to_string()),
                    Some("false"),
                )?;
            }
        }
        if links.contains(&Link::Emulator) && !self.asked_emulator_dir {
            self.asked_emulator_dir = true;
            let current = self.current("emulator.dir", None);
            let shown = self.config.emulator_dir().to_string();
            if let Some(dir) = self.text("Folder of Calc-U-1600's serial sockets", &shown)? {
                self.record(
                    "emulator.dir",
                    current.as_deref(),
                    Some(dir),
                    Some(DEFAULT_PC1600EMUL_DIR),
                )?;
            }
        }
        Ok(links)
    }

    /// The serial port of a computer: one plugged in now, or automatic.
    fn serial_port(&mut self, key: &str, name: &str) -> Result<()> {
        let ports = self.probe.serial_ports();
        let current = self.current("port", Some(key));
        if ports.is_empty() {
            writeln!(
                self.out,
                "No USB serial port is plugged in now (port: {}). To assign one, plug in the cable and run `sde config` again.",
                current.as_deref().unwrap_or("automatic")
            )?;
            return Ok(());
        }
        let mut options: Vec<(String, String)> = ports
            .iter()
            .map(|p| (port_basename(p).to_string(), String::new()))
            .collect();
        options.push(("automatic".into(), "the only port plugged in".into()));
        let shown = current.clone().unwrap_or_else(|| "automatic".into());
        if let Some(picked) = self.ask(
            &format!("Serial port of the {name}"),
            &options,
            false,
            &shown,
        )? {
            let new = Some(picked[0].clone()).filter(|p| p != "automatic");
            self.record(&format!("{key}.port"), current.as_deref(), new, None)?;
        }
        Ok(())
    }

    /// ③ The audio output and input, once for all computers.
    fn audio(&mut self, input: bool) -> Result<()> {
        let key = if input { "audio.input" } else { "audio.output" };
        let devices = match self.probe.audio_devices(input) {
            Ok(d) if !d.is_empty() => d,
            Ok(_) => {
                return Ok(writeln!(
                    self.out,
                    "No audio {} found.",
                    if input { "input" } else { "output" }
                )?)
            }
            Err(e) => return Ok(writeln!(self.out, "Cannot list the audio devices: {}", crate::text::message(e.message()))?),
        };
        let mut options: Vec<(String, String)> = devices
            .into_iter()
            .map(|(n, d)| {
                (
                    n,
                    if d {
                        "(system default now)".to_string()
                    } else {
                        String::new()
                    },
                )
            })
            .collect();
        options.push(("system default".into(), "whichever the system uses".into()));
        let current = self.current(key, None);
        let shown = current.clone().unwrap_or_else(|| "system default".into());
        let question = if input {
            "Audio input, from the cassette interface (for `sde get`)"
        } else {
            "Audio output, to the cassette interface"
        };
        if let Some(picked) = self.ask(question, &options, false, &shown)? {
            let new = Some(picked[0].clone()).filter(|p| p != "system default");
            self.record(key, current.as_deref(), new, None)?;
        }
        // A computer's own key still wins over this one.
        let scoped: Vec<String> = self
            .config
            .list()
            .into_iter()
            .filter(|(k, _, s)| k.ends_with(&format!(".{key}")) && *s == Source::File(k.clone()))
            .map(|(k, v, _)| format!("{k} = {v}"))
            .collect();
        for s in scoped {
            writeln!(self.out, "  Note: {s} still applies to that computer.")?;
        }
        Ok(())
    }

    /// ④ How files are sent and kept, and how much sde explains.
    fn general(&mut self) -> Result<()> {
        self.heading("Files and messages")?;
        let options = vec![
            (
                "built-in".to_string(),
                "put tokenizes listings, get saves listings as text".to_string(),
            ),
            (
                "ascii".to_string(),
                "put sends listings as text, too".to_string(),
            ),
            (
                "binary".to_string(),
                "get keeps received programs tokenized, too".to_string(),
            ),
        ];
        let current = self.current("format", None);
        let shown = current.clone().unwrap_or_else(|| "built-in".into());
        if let Some(picked) = self.ask("Format of listings", &options, false, &shown)? {
            let new = Some(picked[0].clone()).filter(|p| p != "built-in");
            self.record("format", current.as_deref(), new, None)?;
        }
        let now = self.yes_no(
            "Explain every decision, as with -v?",
            self.config.verbose().unwrap_or(false),
        )?;
        let current = self.current("verbose", None);
        self.record(
            "verbose",
            current.as_deref(),
            Some(now.to_string()),
            Some("false"),
        )
    }

    /// ⑤ The changes, and whether to write them.
    fn confirm(&mut self) -> Result<bool> {
        self.heading("Summary")?;
        if self.changes.is_empty() {
            writeln!(self.out, "No changes.")?;
            return Ok(false);
        }
        let w = self.changes.iter().map(|c| c.key.len()).max().unwrap_or(0);
        for c in &self.changes {
            match &c.value {
                Some(v) => writeln!(self.out, "  {:<w$} = {v}", c.key)?,
                None => writeln!(
                    self.out,
                    "  {:<w$}   (removed: the built-in default applies)",
                    c.key
                )?,
            }
        }
        let path = Config::path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "~/.sderc".into());
        let yes = self.yes_no(&format!("Write to {path}?"), true)?;
        if !yes {
            writeln!(self.out, "Nothing written.")?;
        }
        Ok(yes)
    }
}

/// Ask the questions; returns the changes to write (none if nothing changed or the user
/// said no). Writing them is the caller's business.
pub fn run(
    config: &Config,
    probe: &dyn Probe,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<Vec<Change>> {
    writeln!(
        out,
        "sde setup: the settings most setups need. The value in [brackets] is the current one;"
    )?;
    writeln!(
        out,
        "Enter keeps it. Nothing is written before the summary at the end."
    )?;
    writeln!(out)?;
    writeln!(
        out,
        "First connect everything you use with your pocket computers: the USB serial cables, the"
    )?;
    writeln!(
        out,
        "audio interface, and turn on the CE-158. sde can only list what is connected now."
    )?;
    write!(out, "Press Enter to start (Ctrl-C quits): ")?;
    out.flush()?;
    read_answer(input)?;
    let mut s = Setup {
        config,
        probe,
        input,
        out,
        changes: Vec::new(),
        asked_emulator_dir: false,
    };
    let devices = s.computers()?;
    let mut audio = false;
    for d in devices {
        audio |= s.computer(d)?.contains(&Link::Audio);
    }
    if audio {
        s.heading("Audio")?;
        s.audio(false)?;
        s.audio(true)?;
    }
    s.general()?;
    Ok(if s.confirm()? { s.changes } else { Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        ports: Vec<String>,
    }

    impl Probe for Fake {
        fn serial_ports(&self) -> Vec<String> {
            self.ports.clone()
        }
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn audio_devices(&self, inputs: bool) -> sharpdx::Result<Vec<(String, bool)>> {
            Ok(if inputs {
                vec![("Mic".into(), true), ("TS4 In".into(), false)]
            } else {
                vec![("Speakers".into(), true), ("TS4 Out".into(), false)]
            })
        }
    }

    fn fake() -> Fake {
        Fake {
            ports: vec![
                "/dev/cu.usbserial-AAA".into(),
                "/dev/cu.usbserial-BBB".into(),
            ],
        }
    }

    /// Run the setup on `rc` with `answers` (one per line); the changes and the output.
    fn setup(rc: &str, answers: &[&str]) -> (Result<Vec<Change>>, String) {
        let config = Config::from_text(rc);
        // The first Enter starts the setup.
        let text: String = std::iter::once(&"")
            .chain(answers)
            .map(|a| format!("{a}\n"))
            .collect();
        let mut input = text.as_bytes();
        let mut out = Vec::new();
        let r = run(&config, &fake(), &mut input, &mut out);
        (r, String::from_utf8(out).unwrap())
    }

    fn change(k: &str, v: Option<&str>) -> Change {
        Change {
            key: k.into(),
            value: v.map(String::from),
        }
    }

    #[test]
    fn enter_everywhere_changes_nothing() {
        // device; PC-1500: link, port, emulator folder; PC-1600: link, port, RTS; output,
        // input; format, verbose.
        let (r, out) = setup("", &[""; 11]);
        assert_eq!(r.unwrap(), vec![], "{out}");
        assert!(out.contains("No changes."));
    }

    #[test]
    fn only_the_chosen_computers_are_asked() {
        // pc1403, pc1500: PC-1500 link = audio; output, input; format, verbose; write.
        let (r, out) = setup("", &["3,1", "3", "2", "", "", "y", ""]);
        assert!(!out.contains("── PC-1600"), "{out}");
        assert_eq!(
            r.unwrap(),
            vec![
                change("device", Some("pc1403, pc1500")),
                change("pc1500.link", Some("audio")),
                change("audio.output", Some("TS4 Out")),
                change("verbose", Some("true")),
            ]
        );
    }

    #[test]
    fn serial_and_audio_per_computer() {
        // pc1600, pc1500: PC-1600 serial, port BBB, RTS no; PC-1500 audio; output TS4,
        // input TS4; format ascii; verbose; write.
        let (r, out) = setup("", &["2,1", "1", "2", "n", "3", "2", "2", "2", "", ""]);
        assert_eq!(
            r.unwrap(),
            vec![
                change("device", Some("pc1600, pc1500")),
                change("pc1600.link", Some("serial")),
                change("pc1600.port", Some("cu.usbserial-BBB")),
                change("pc1600.no-flowcontrol", Some("true")),
                change("pc1500.link", Some("audio")),
                change("audio.output", Some("TS4 Out")),
                change("audio.input", Some("TS4 In")),
                change("format", Some("ascii")),
            ],
            "{out}"
        );
    }

    #[test]
    fn the_built_in_value_removes_the_key() {
        let rc = "device = pc1403\naudio.output = TS4 Out\n";
        let all = (1..=COMPUTER_LABELS.len()).map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        // device back to the built-in order; PC-1500 link, port, emulator folder; PC-1600
        // link, port, RTS; output system default; input; format; verbose; write.
        let (r, out) = setup(
            rc,
            &[&all, "", "", "", "", "", "", "3", "", "", "", ""],
        );
        assert!(
            out.contains("[pc1403]"),
            "the current value is shown: {out}"
        );
        assert!(out.contains("[TS4 Out]"), "{out}");
        assert_eq!(
            r.unwrap(),
            vec![change("device", None), change("audio.output", None)]
        );
    }

    /// Every computer is offered, and its label names all its aliases.
    #[test]
    fn every_computer_and_alias_is_offered() {
        use sharpdx::{config::ALIASES, decide};
        assert_eq!(COMPUTER_LABELS.map(|(k, _)| k), decide::COMPUTERS.map(decide::computer_key));
        for (alias, _) in ALIASES {
            let d = decide::base_computer(computer_from_key(alias).unwrap());
            let (_, label) = COMPUTER_LABELS.iter().find(|(k, _)| *k == decide::computer_key(d)).unwrap();
            let names: String = label.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
            assert!(names.contains(alias), "{label} lacks {alias}");
        }
    }

    #[test]
    fn wrong_answers_are_asked_again() {
        let count = COMPUTER_LABELS.len();
        let (r, out) = setup("", &[&(count + 1).to_string(), "1,1", "3", "", "", "", "", "", "", ""]);
        assert!(out.contains(&format!("not a number from 1 to {count}")), "{out}");
        assert!(out.contains("given twice"), "{out}");
        assert_eq!(r.unwrap(), vec![change("device", Some("pc1403"))]);
    }

    /// The PC-1500 in the emulator; the folder is asked once for both computers.
    #[test]
    fn the_emulator_folder_is_asked_once() {
        // pc1500, pc1600: PC-1500 link emulator, folder; PC-1600 link emulator; format,
        // verbose; write.
        let (r, out) = setup("", &["1,2", "2", "~/emu", "2", "", "", ""]);
        assert_eq!(out.matches("serial sockets").count(), 1, "{out}");
        assert_eq!(
            r.unwrap(),
            vec![
                change("device", Some("pc1500, pc1600")),
                change("pc1500.link", Some("emulator")),
                change("emulator.dir", Some("~/emu")),
                change("pc1600.link", Some("emulator")),
            ]
        );
    }

    /// `link = serial` for all computers leaves the PC-1403 without a link: it gets its own.
    #[test]
    fn a_tape_computer_under_a_serial_link_for_all() {
        // pc1403; output, input; format, verbose; write.
        let (r, out) = setup("link = serial\n", &["3", "2", "", "", "", ""]);
        assert_eq!(
            r.unwrap(),
            vec![
                change("device", Some("pc1403")),
                change("pc1403.link", Some("interface, audio")),
                change("audio.output", Some("TS4 Out")),
            ],
            "{out}"
        );
    }

    #[test]
    fn end_of_input_writes_nothing() {
        let (r, _) = setup("", &["3"]);
        assert!(r.unwrap_err().to_string().contains("cancelled"));
    }

    #[test]
    fn saying_no_writes_nothing() {
        let (r, out) = setup("", &["3", "", "", "", "", "n"]);
        assert_eq!(r.unwrap(), vec![]);
        assert!(out.contains("Nothing written."), "{out}");
    }
}
