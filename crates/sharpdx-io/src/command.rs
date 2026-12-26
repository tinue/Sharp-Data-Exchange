//! The `sde` command that does the same as a request, for a user interface to show and copy.
//! `crates/sde/tests/shown_commands.rs` runs what is made here.

use sharpdx::config::Config;
use sharpdx::decide::computer_key;
use sharpdx::registry::Device;

use crate::location::{is_disk_addr, parse_pocket};
use crate::settings::Output;

/// The shell the command is typed into. A parameter, not the system of the build: the tests
/// check both forms everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// `sh`, `bash`, `zsh`.
    Unix,
    /// `cmd` and PowerShell.
    Windows,
}

impl Shell {
    /// That of this system.
    pub fn here() -> Shell {
        if cfg!(windows) { Shell::Windows } else { Shell::Unix }
    }

    pub fn from_key(key: &str) -> Option<Shell> {
        match key {
            "unix" => Some(Shell::Unix),
            "windows" => Some(Shell::Windows),
            _ => None,
        }
    }
}

/// How the words of a command are written: the shell, and the home folder that `~` stands for.
#[derive(Clone, Debug)]
pub struct Style {
    pub shell: Shell,
    /// With `/`, without one at the end; `None`: nothing is shortened.
    pub home: Option<String>,
}

impl Style {
    pub fn of(shell: Shell) -> Style {
        let home = sharpdx::config::home_dir().map(|h| slashes(&h.to_string_lossy()));
        Style { shell, home: home.map(|h| h.trim_end_matches('/').to_string()).filter(|h| !h.is_empty()) }
    }

    /// A path as an argument, also one with a floppy side and a name after it.
    pub fn path(&self, path: &str) -> String {
        match self.shell {
            Shell::Windows => self.quoted(&path.replace('/', "\\")),
            // The shell expands `~` only outside quotes.
            Shell::Unix => match self.below_home(path) {
                Some(rest) => format!("~/{}", if rest.is_empty() { String::new() } else { self.quoted(rest) }),
                None => self.quoted(path),
            },
        }
    }

    /// A place as an argument: `host:<folder>:[NAME]`, whose `~` `sde` reads itself, or a path.
    pub fn place(&self, place: &str) -> String {
        let Some(folder) = place.strip_prefix("host:") else { return self.path(place) };
        let short = match self.below_home(folder) {
            Some(rest) => format!("~/{rest}"),
            None => folder.to_string(),
        };
        self.quoted(&match self.shell {
            Shell::Unix => format!("host:{short}"),
            Shell::Windows => format!("host:{}", short.replace('/', "\\")),
        })
    }

    fn below_home<'a>(&self, path: &'a str) -> Option<&'a str> {
        path.strip_prefix(self.home.as_deref()?)?.strip_prefix('/')
    }

    /// `word`, in quotes if the shell would take it apart.
    pub fn quoted(&self, word: &str) -> String {
        let plain = |c: char| {
            c.is_alphanumeric() || "_-.,:/+@=".contains(c) || (self.shell == Shell::Windows && "\\~".contains(c))
        };
        // `~` is only special at the start of a word.
        let inside = word.strip_prefix("host:~").unwrap_or(word);
        if !word.is_empty() && inside.chars().all(plain) {
            return word.to_string();
        }
        match self.shell {
            Shell::Unix => format!("'{}'", word.replace('\'', "'\\''")),
            // Before the closing quote a backslash would take it for a character.
            Shell::Windows => match word.strip_suffix('\\') {
                Some(w) => format!("\"{w}/\""),
                None => format!("\"{word}\""),
            },
        }
    }
}

fn slashes(path: &str) -> String {
    if cfg!(windows) { path.replace('\\', "/") } else { path.to_string() }
}

fn hex(address: u32) -> String {
    format!("{address:04X}")
}

/// One file of a conversion, as [`crate::anywhere::plan`] is asked for it.
#[derive(Clone, Debug, Default)]
pub struct Conversion {
    /// The file, or its address on a drive.
    pub input: String,
    /// A folder (with a `/` at its end), a file, or a drive's address with or without a name.
    pub target: String,
    /// The same bytes under the same name.
    pub copy: bool,
    pub format: Option<Output>,
    pub device: Option<Device>,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    /// It replaces a file.
    pub replaces: bool,
}

/// The `sde convert` commands for `files`, one for each set of options and target, joined with
/// `&&`. `None` if there is nothing for `sde` to do: a copy between folders.
pub fn convert(files: &[Conversion], style: &Style) -> Option<String> {
    let mut groups: Vec<(String, String)> = Vec::new();
    for f in files {
        let (onto, off) = (is_disk_addr(&f.target), is_disk_addr(&f.input));
        if f.copy && !onto && !off {
            continue;
        }
        let mut o = String::new();
        // From drive to drive a file is copied anyway.
        if f.copy && !(onto && off) {
            o += " --raw";
        }
        if let Some(format) = f.format {
            o += &format!(" -f {}", format.key());
        }
        if let Some(d) = f.device {
            o += &format!(" -d {}", computer_key(d));
        }
        o += &addresses(f.start_address, f.run_address);
        // Into a folder sde replaces without being told.
        if f.replaces && onto {
            o += " --force";
        }
        o += &format!(" {}", style.place(&f.target));
        let input = format!(" {}", style.place(&f.input));
        match groups.iter_mut().find(|g| g.0 == o) {
            Some(g) => g.1 += &input,
            None => groups.push((o, input)),
        }
    }
    let all: Vec<String> = groups.iter().map(|(o, inputs)| format!("sde convert{inputs}{o}")).collect();
    (!all.is_empty()).then(|| all.join(" && "))
}

fn addresses(start: Option<u32>, run: Option<u32>) -> String {
    let one = |name, a: Option<u32>| a.map(|a| format!(" --{name} {}", hex(a))).unwrap_or_default();
    one("start-address", start) + &one("run-address", run)
}

fn form(format: Option<Output>, raw: bool) -> String {
    let format = format.map(|f| format!(" -f {}", f.key())).unwrap_or_default();
    format + if raw { " --raw" } else { "" }
}

/// How a `put` or `get` finds its computer and its link.
#[derive(Clone, Debug, Default)]
pub struct Reach<'a> {
    /// `-d`, where `sde` would not find the same one by itself.
    pub device: Option<Device>,
    /// In the emulator, which is part of `-d`.
    pub emulator: bool,
    pub port: Option<&'a str>,
    /// `pc1500.link=audio`, for the link asked for.
    pub setting: Option<String>,
    /// With RTS/CTS or without, and whether the settings have it on.
    pub flow_control: Option<(bool, bool)>,
}

impl Reach<'_> {
    fn words(&self, style: &Style) -> String {
        let mut o = String::new();
        if let Some(d) = self.device {
            o += &format!(" -d {}{}", computer_key(d), if self.emulator { "emul" } else { "" });
        }
        if let Some(p) = self.port {
            o += &format!(" -p {}", style.path(p));
        }
        if let Some(s) = &self.setting {
            o += &format!(" --set {}", style.quoted(s));
        }
        match self.flow_control {
            Some((false, _)) => o += " --no-flowcontrol",
            Some((true, false)) => o += " --set no-flowcontrol=false",
            _ => {}
        }
        o
    }
}

/// `sde put`.
pub fn put(
    input: &str,
    reach: &Reach,
    format: Option<Output>,
    raw: bool,
    (start, run): (Option<u32>, Option<u32>),
    style: &Style,
) -> String {
    format!("sde put{}{}{} {}", reach.words(style), form(format, raw), addresses(start, run), style.path(input))
}

/// `sde get`, into the file or folder `output`.
pub fn get(output: &str, reach: &Reach, format: Option<Output>, raw: bool, style: &Style) -> String {
    format!("sde get{}{} {}", reach.words(style), form(format, raw), style.path(output))
}

/// The `sde put` and `sde get` commands for `files` onto or off a drive of a PC-1600: one `put` for each set
/// of options and target, one `get` for each file. `None` if `sde` has none: off such a drive onto another
/// drive.
pub fn pocket(files: &[Conversion], reach: &Reach, style: &Style) -> Option<String> {
    let start = reach.words(style);
    let mut all: Vec<(String, String)> = Vec::new();
    for f in files {
        let options = form(f.format, f.copy) + &addresses(f.start_address, f.run_address);
        let (input, target) = (style.place(&f.input), style.place(&f.target));
        if parse_pocket(&f.input).is_some() {
            if parse_pocket(&f.target).is_some() || is_disk_addr(&f.target) {
                return None;
            }
            all.push((format!("sde get{start}{options} {input}"), format!(" {target}")));
            continue;
        }
        let force = if f.replaces { " --force" } else { "" };
        let end = format!("{options}{force} {target}");
        match all.iter_mut().find(|c| c.1 == end) {
            Some(c) => c.0 += &format!(" {input}"),
            None => all.push((format!("sde put{start} {input}"), end)),
        }
    }
    let all: Vec<String> = all.into_iter().map(|(a, b)| a + &b).collect();
    (!all.is_empty()).then(|| all.join(" && "))
}

/// `sde drive`, for the drives `x` and `y`.
pub fn drive(x: &str, y: Option<&str>, port: Option<&str>, style: &Style) -> String {
    let port = port.map(|p| format!(" -p {}", style.path(p))).unwrap_or_default();
    let y = y.map(|y| format!(" {}", style.place(y))).unwrap_or_default();
    format!("sde drive{port} {}{y}", style.place(x))
}

/// Whether the settings use RTS/CTS for `d`.
pub fn flow_control_set(d: Device, config: &Config) -> bool {
    !config.flag("no-flowcontrol", Some(computer_key(d)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(shell: Shell) -> Style {
        Style { shell, home: Some("/Users/x".into()) }
    }

    fn file(input: &str, target: &str) -> Conversion {
        Conversion { input: input.into(), target: target.into(), ..Conversion::default() }
    }

    #[test]
    fn paths_and_places() {
        let (u, w) = (style(Shell::Unix), style(Shell::Windows));
        assert_eq!(u.path("/Users/x/my dir/a"), "~/'my dir/a'");
        assert_eq!(u.path("/Users/x/"), "~/");
        assert_eq!(u.path("/Users/xy/a"), "/Users/xy/a");
        assert_eq!(u.path("/p/it's"), "'/p/it'\\''s'");
        assert_eq!(u.path("/p/~a"), "'/p/~a'");
        assert_eq!(u.path("/p/Löwe.bas"), "/p/Löwe.bas");
        assert_eq!(u.place("host:/Users/x/s3:"), "host:~/s3:");
        assert_eq!(u.place("host:/o x:A.BAS"), "'host:/o x:A.BAS'");
        assert_eq!(w.path("D:/my dir/"), "\"D:\\my dir/\"");
        assert_eq!(w.path("D:/a/b.bas"), "D:\\a\\b.bas");
        assert_eq!(w.place("host:/Users/x/s 3:"), "\"host:~\\s 3:\"");
        assert_eq!(w.path("D:/P.floppy.yaml:0:A.BAS"), "D:\\P.floppy.yaml:0:A.BAS");
        assert_eq!(u.path("/p/$HOME;x"), "'/p/$HOME;x'");
    }

    #[test]
    fn conversions_share_a_command_when_their_options_are_the_same() {
        let u = style(Shell::Unix);
        let wav = |i| Conversion { device: Some(Device::Pc1500), format: Some(Output::Wav), ..file(i, "/o/") };
        let code = Conversion { start_address: Some(0x1C000), ..file("/p/c.bin", "/o/") };
        assert_eq!(
            convert(&[wav("/p/a.bas"), code, wav("/p/b b.bas")], &u).unwrap(),
            "sde convert /p/a.bas '/p/b b.bas' -f wav -d pc1500 /o/ && sde convert /p/c.bin --start-address 1C000 /o/"
        );
        let copy = |i, t| Conversion { copy: true, replaces: true, ..file(i, t) };
        assert_eq!(convert(&[copy("/p/a", "/o/")], &u), None);
        assert_eq!(convert(&[copy("/p/a", "host:/o:")], &u).unwrap(), "sde convert /p/a --raw --force host:/o:");
        assert_eq!(
            convert(&[copy("/p/P.floppy.yaml:0:A", "host:/o:")], &u).unwrap(),
            "sde convert /p/P.floppy.yaml:0:A --force host:/o:"
        );
    }

    #[test]
    fn onto_and_off_a_drive_of_the_pc1600() {
        let u = style(Shell::Unix);
        let emulator = Reach { device: Some(Device::Pc1600), emulator: true, ..Reach::default() };
        let named = Conversion { replaces: true, ..file("/p/c.bin", "S2:D.BIN") };
        assert_eq!(
            pocket(&[file("/p/a.bas", "S2:"), named, file("/p/b b.bas", "S2:")], &emulator, &u).unwrap(),
            "sde put -d pc1600emul /p/a.bas '/p/b b.bas' S2: && sde put -d pc1600emul /p/c.bin --force S2:D.BIN"
        );
        let stored = Conversion { copy: true, ..file("X:A.BAS", "/Users/x/in/") };
        let tokenized = Conversion { format: Some(Output::Binary), ..file("X:B.BAS", "/Users/x/in/") };
        let none = Reach::default();
        assert_eq!(
            pocket(&[stored, tokenized], &none, &u).unwrap(),
            "sde get --raw X:A.BAS ~/in/ && sde get -f binary X:B.BAS ~/in/"
        );
        assert_eq!(pocket(&[file("S2:A.BAS", "/p/P.floppy.yaml:0:")], &none, &u), None);
        assert_eq!(pocket(&[], &none, &u), None);
    }

    #[test]
    fn put_get_and_drive() {
        let u = style(Shell::Unix);
        let none = Reach::default();
        assert_eq!(put("/p/a.bas", &none, None, false, (None, None), &u), "sde put /p/a.bas");
        let emulator = Reach { device: Some(Device::Pc1600), emulator: true, ..Reach::default() };
        assert_eq!(
            put("/p/a.asm", &emulator, None, false, (Some(0xC100), Some(0xC100)), &u),
            "sde put -d pc1600emul --start-address C100 --run-address C100 /p/a.asm"
        );
        let audio = Reach { device: Some(Device::Pc1500), setting: Some("pc1500.link=audio".into()), ..Reach::default() };
        assert_eq!(
            get("/Users/x/in/", &audio, Some(Output::Binary), false, &u),
            "sde get -d pc1500 --set pc1500.link=audio -f binary ~/in/"
        );
        let flow = Reach { flow_control: Some((false, true)), port: Some("cu.usbserial-A"), ..Reach::default() };
        assert_eq!(put("/a", &flow, None, true, (None, None), &u), "sde put -p cu.usbserial-A --no-flowcontrol --raw /a");
        assert_eq!(drive("host:/Users/x/s3:", None, None, &u), "sde drive host:~/s3:");
    }
}
