//! Addresses of files on a floppy side or a host drive (manual, "Addresses"):
//!
//! * `<image>.floppy.yaml:<side>:[NAME|pattern]`, the side `0` or `1` (`A` and `B` are
//!   still read); `<image>.floppy.yaml` alone (both sides) for `dir`.
//! * `host:<folder>:[NAME|pattern]`: the folder runs from `host:` to the last `:`, so
//!   `host:C:\pc\s3:` works on Windows; a leading `~` is the home folder.
//! * `host:` and `host:NAME`: the default host drive, from the setting `host.ce1600f` or
//!   `host.ce140f` ([`default_host_for`]).

use std::path::{Path, PathBuf};

use sharpdx::{bail, msg, Message, Result};

use sharpdx::config::{expand_home, Config, KEY_HOST_CE1600F, KEY_HOST_CE140F};
use sharpdx::floppy_image::{Side, FILE_SUFFIX};
use sharpdx::registry::Device;

/// The prefix of a host drive address.
pub const HOST_PREFIX: &str = "host:";

/// Where files of the pocket computer's own form live.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drive {
    /// A floppy image; `side` is `None` only for `dir` of the whole image.
    Floppy { image: PathBuf, side: Option<Side> },
    /// A host drive: a folder, or `None` for the default host drive of the settings.
    Host(Option<PathBuf>),
}

/// A drive, and a file name or pattern on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskAddr {
    pub drive: Drive,
    /// File name or DOS pattern; `None` when the address ends with the location's `:`.
    pub name: Option<String>,
}

impl DiskAddr {
    /// The side of a floppy address, or an error that says how to give it.
    pub fn require_side(&self, arg: &str) -> Result<Side> {
        match &self.drive {
            Drive::Floppy {
                side: Some(side), ..
            } => Ok(*side),
            Drive::Floppy { image, side: None } => {
                bail!(msg::drive_no_side(arg, image))
            }
            Drive::Host(_) => unreachable!("only a floppy address has a side"),
        }
    }

    /// The name, or an error that names what is missing.
    pub fn require_name(&self, arg: &str, what: Message) -> Result<&str> {
        required(&self.name, arg, what)
    }
}

fn required<'a>(name: &'a Option<String>, arg: &str, what: Message) -> Result<&'a str> {
    match name {
        Some(n) => Ok(n),
        None => bail!(msg::drive_no_name(arg, what)),
    }
}

/// Recognize a floppy or host drive address. `None` for anything else (a file or folder
/// of your computer); an error for an address that is malformed.
pub fn parse(arg: &str) -> Result<Option<DiskAddr>> {
    if let Some(rest) = arg.strip_prefix(HOST_PREFIX) {
        return parse_host(arg, rest).map(Some);
    }
    parse_floppy(arg)
}

/// Whether `arg` is a floppy or host drive address (a malformed one counts).
pub fn is_disk_addr(arg: &str) -> bool {
    !matches!(parse(arg), Ok(None))
}

fn parse_host(arg: &str, rest: &str) -> Result<DiskAddr> {
    if let Some((folder, name)) = rest.rsplit_once(':') {
        if folder.is_empty() {
            bail!(msg::drive_no_folder_name(arg));
        }
        return Ok(DiskAddr {
            drive: Drive::Host(Some(expand_home(folder))),
            name: (!name.is_empty()).then(|| name.to_string()),
        });
    }
    if rest.is_empty() {
        return Ok(DiskAddr {
            drive: Drive::Host(None),
            name: None,
        });
    }
    // A part without `:` is a name on the default host drive; one that looks like a
    // folder is a host drive whose closing `:` is missing.
    if rest.contains(['/', '\\']) || rest.starts_with('~') || expand_home(rest).is_dir() {
        bail!(msg::drive_colon_missing(arg, arg));
    }
    Ok(DiskAddr {
        drive: Drive::Host(None),
        name: Some(rest.to_string()),
    })
}

/// The path up to and including `.floppy.yaml` (any case), then optionally `:<side>`, then
/// optionally `:` and a name. Windows drive letters are fine: the image is found by its
/// suffix, not by splitting on `:`.
fn parse_floppy(arg: &str) -> Result<Option<DiskAddr>> {
    let lower = arg.to_ascii_lowercase();
    let Some(at) = lower.rfind(FILE_SUFFIX) else {
        return Ok(None);
    };
    let (image, rest) = arg.split_at(at + FILE_SUFFIX.len());
    if rest.is_empty() {
        return Ok(Some(DiskAddr {
            drive: Drive::Floppy {
                image: image.into(),
                side: None,
            },
            name: None,
        }));
    }
    let Some(rest) = rest.strip_prefix(':') else {
        return Ok(None); // e.g. "x.floppy.yaml.bak"
    };
    let (side, name) = rest.split_once(':').unwrap_or((rest, ""));
    let side = Side::from_str_ci(side)
        .ok_or_else(|| msg::drive_bad_side(arg, side))?;
    Ok(Some(DiskAddr {
        drive: Drive::Floppy {
            image: image.into(),
            side: Some(side),
        },
        name: (!name.is_empty()).then(|| name.to_string()),
    }))
}

// ── The drives of a PC-1600 ─────────────────────────────────────────────

/// A drive of a PC-1600, reached through the sde manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PocketDrive {
    S1,
    S2,
    X,
    Y,
}

impl PocketDrive {
    pub const ALL: [PocketDrive; 4] = [PocketDrive::S1, PocketDrive::S2, PocketDrive::X, PocketDrive::Y];

    /// The computer that has these drives.
    pub const COMPUTER: Device = Device::Pc1600;

    /// The drives of `d` that the sde manager reaches: none on a computer it doesn't run on.
    pub fn of(d: Device) -> &'static [PocketDrive] {
        if d == PocketDrive::COMPUTER { &PocketDrive::ALL } else { &[] }
    }

    /// Whether Windows can have a drive of that name, too.
    pub fn is_windows_letter(self) -> bool {
        matches!(self, PocketDrive::X | PocketDrive::Y)
    }

    /// The name, without its `:`.
    pub fn name(self) -> &'static str {
        match self {
            PocketDrive::S1 => "S1",
            PocketDrive::S2 => "S2",
            PocketDrive::X => "X",
            PocketDrive::Y => "Y",
        }
    }
}

impl std::fmt::Display for PocketDrive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:", self.name())
    }
}

/// A drive of a PC-1600, and a file name or pattern on it: `S2:`, `x:*.BAS`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PocketAddr {
    pub drive: PocketDrive,
    pub name: Option<String>,
}

impl PocketAddr {
    /// As [`DiskAddr::require_name`].
    pub fn require_name(&self, arg: &str, what: Message) -> Result<&str> {
        required(&self.name, arg, what)
    }
}

/// Recognize the address of a drive of a PC-1600. `None` for anything else; so is `X:\NAME`,
/// a path on a drive of Windows.
pub fn parse_pocket(arg: &str) -> Option<PocketAddr> {
    let (drive, name) = arg.split_once(':')?;
    let drive = PocketDrive::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(drive))?;
    if name.contains(['/', '\\']) {
        return None;
    }
    Some(PocketAddr { drive, name: (!name.is_empty()).then(|| name.to_string()) })
}

// ── Patterns in file names of your computer ────────────────────────────

/// A file argument of your computer, expanded. The shell expands `*` and `?` everywhere
/// but on Windows, where the command prompt leaves them: there sde expands them itself (in
/// the last part of the path, case ignored). Elsewhere the argument is kept as it is.
pub fn expand_pattern(arg: &str) -> Result<Vec<String>> {
    if cfg!(windows) {
        expand_in_folder(arg)
    } else {
        Ok(vec![arg.to_string()])
    }
}

fn expand_in_folder(arg: &str) -> Result<Vec<String>> {
    let p = Path::new(arg);
    let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
        return Ok(vec![arg.to_string()]);
    };
    if !name.contains(['*', '?']) || p.exists() {
        return Ok(vec![arg.to_string()]);
    }
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty());
    let mut found = Vec::new();
    let folder = dir.unwrap_or(Path::new("."));
    let unreadable = |e: std::io::Error| msg::file_read(folder, e);
    for entry in std::fs::read_dir(folder).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let Some(n) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if entry.file_type().map_err(unreadable)?.is_file() && wildcard_match(name, &n) {
            found.push(match dir {
                Some(d) => d.join(&n).to_string_lossy().into_owned(),
                None => n,
            });
        }
    }
    if found.is_empty() {
        bail!(msg::file_no_match(arg));
    }
    found.sort();
    Ok(found)
}

/// `*` and `?` as a shell matches them, case ignored.
fn wildcard_match(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some('?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&p, &n)
}

// ── The default host drive ──────────────────────────────────────────────

/// The setting that names the default host drive of `device`'s floppy drive, or `None`
/// for a computer without one.
pub fn host_key(device: Device) -> Option<&'static str> {
    match device {
        Device::Pc1600 => Some(KEY_HOST_CE1600F),
        d => d.has_ce140f().then_some(KEY_HOST_CE140F),
    }
}

/// [`host_key`], or the error for a computer without a disk drive.
pub fn require_drive(device: Device) -> Result<&'static str> {
    host_key(device).ok_or_else(|| msg::drive_none(sharpdx::decide::computer_name(device)).into())
}

/// The folder of the default host drive named by `key`: the setting's folder, which must
/// exist, or the current folder when it isn't set.
pub fn host_folder(key: &str, config: &Config) -> Result<PathBuf> {
    match config.get(key) {
        None => Ok(PathBuf::from(".")),
        Some(v) => {
            let dir = expand_home(v);
            if !dir.is_dir() {
                bail!(msg::drive_setting_folder_none(key, v));
            }
            Ok(dir)
        }
    }
}

/// The default host drive's folder for files written for `device` (the machine of each
/// file decides).
pub fn default_host_for(device: Device, config: &Config) -> Result<PathBuf> {
    host_folder(require_drive(device)?, config)
}

/// The default host drive's folder for reading (`convert` from `host:`, `dir`, `del`):
/// `-d` decides; else the only one of the two settings that is set; else the first
/// computer of the setting `device` that has a drive.
pub fn default_host_to_read(typed: Option<Device>, config: &Config) -> Result<PathBuf> {
    if let Some(d) = typed {
        return default_host_for(d, config);
    }
    let set: Vec<&str> = [KEY_HOST_CE1600F, KEY_HOST_CE140F]
        .into_iter()
        .filter(|k| config.get(k).is_some())
        .collect();
    if let [only] = set[..] {
        return host_folder(only, config);
    }
    let key = config
        .device_order()
        .iter()
        .filter_map(|k| sharpdx::decide::computer_from_key(k))
        .find_map(host_key)
        .unwrap_or(KEY_HOST_CE1600F);
    host_folder(key, config)
}

/// The folder of a host drive address: its own, else the default for reading.
pub fn host_to_read(folder: &Option<PathBuf>, typed: Option<Device>, config: &Config) -> Result<PathBuf> {
    match folder {
        Some(f) => {
            if !f.is_dir() {
                bail!(msg::drive_no_such_folder(f));
            }
            Ok(f.clone())
        }
        None => default_host_to_read(typed, config),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;

    fn floppy(image: &str, side: Option<Side>, name: Option<&str>) -> Option<DiskAddr> {
        Some(DiskAddr {
            drive: Drive::Floppy {
                image: image.into(),
                side,
            },
            name: name.map(str::to_string),
        })
    }

    #[test]
    fn floppy_addresses() {
        assert_eq!(parse("P.floppy.yaml").unwrap(), floppy("P.floppy.yaml", None, None));
        assert_eq!(parse("P.floppy.yaml:0:").unwrap(), floppy("P.floppy.yaml", Some(Side::A), None));
        assert_eq!(parse("P.floppy.yaml:1").unwrap(), floppy("P.floppy.yaml", Some(Side::B), None));
        assert_eq!(
            parse("d/P.floppy.yaml:b:HI.BAS").unwrap(),
            floppy("d/P.floppy.yaml", Some(Side::B), Some("HI.BAS"))
        );
        assert_eq!(
            parse("C:\\x\\P.FLOPPY.YAML:A:*.BAS").unwrap(),
            floppy("C:\\x\\P.FLOPPY.YAML", Some(Side::A), Some("*.BAS"))
        );
        assert!(parse("P.floppy.yaml:2:").is_err());
        assert_eq!(parse("P.floppy.yaml.bak").unwrap(), None);
        assert_eq!(parse("hello.bas").unwrap(), None);
        assert_eq!(parse("tape.wav:NAME").unwrap(), None);
    }

    #[test]
    fn host_addresses() {
        let host = |f: Option<&str>, n: Option<&str>| {
            Some(DiskAddr {
                drive: Drive::Host(f.map(PathBuf::from)),
                name: n.map(str::to_string),
            })
        };
        assert_eq!(parse("host:").unwrap(), host(None, None));
        assert_eq!(parse("host:HELLO.BAS").unwrap(), host(None, Some("HELLO.BAS")));
        assert_eq!(parse("host:s3:").unwrap(), host(Some("s3"), None));
        assert_eq!(parse("host:/a/s3:*.BAS").unwrap(), host(Some("/a/s3"), Some("*.BAS")));
        assert_eq!(
            parse("host:C:\\pc\\s3:HI.BAS").unwrap(),
            host(Some("C:\\pc\\s3"), Some("HI.BAS"))
        );
        let e = parse("host:~/s3").unwrap_err();
        assert_eq!(e.code(), Code::DriveColonMissing);
        assert!(parse("host::X").is_err());
        if let Some(home) = std::env::var_os("HOME") {
            assert_eq!(
                parse("host:~/s3:").unwrap(),
                host(Some(&PathBuf::from(home).join("s3").to_string_lossy()), None)
            );
        }
    }

    #[test]
    fn drives_of_a_pc1600() {
        let addr = |drive, name: Option<&str>| Some(PocketAddr { drive, name: name.map(str::to_string) });
        assert_eq!(parse_pocket("S2:"), addr(PocketDrive::S2, None));
        assert_eq!(parse_pocket("s1:hi.bas"), addr(PocketDrive::S1, Some("hi.bas")));
        assert_eq!(parse_pocket("x:*.*"), addr(PocketDrive::X, Some("*.*")));
        assert_eq!(parse_pocket("Y:"), addr(PocketDrive::Y, None));
        for other in ["X:\\a.bas", "x:/a.bas", "S3:", "C:a.bas", "host:x", "hello.bas", "S2"] {
            assert_eq!(parse_pocket(other), None, "{other}");
        }
    }

    #[test]
    fn windows_patterns() {
        assert!(wildcard_match("*.wav", "Tape1.WAV"));
        assert!(wildcard_match("t?pe*", "tape.wav"));
        assert!(!wildcard_match("*.wav", "tape.bas"));
        let d = std::env::temp_dir().join(format!("sde-glob-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["b.wav", "a.wav", "c.bas"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let got = expand_in_folder(&d.join("*.wav").to_string_lossy()).unwrap();
        assert_eq!(got.len(), 2);
        assert!(got[0].ends_with("a.wav") && got[1].ends_with("b.wav"));
        assert!(expand_in_folder(&d.join("*.txt").to_string_lossy()).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn default_host_drive() {
        let dir = std::env::temp_dir();
        let d = dir.to_string_lossy().to_string();
        let cfg = |kv: &[(&str, &str)]| {
            Config::from_entries_for_test(
                kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            )
        };
        let none = cfg(&[]);
        assert_eq!(default_host_for(Device::Pc1600, &none).unwrap(), PathBuf::from("."));
        let c = cfg(&[(KEY_HOST_CE140F, d.as_str())]);
        assert_eq!(default_host_for(Device::Pc1403, &c).unwrap(), dir);
        assert_eq!(default_host_for(Device::Pc1600, &c).unwrap(), PathBuf::from("."));
        // Only one is set: reading takes it.
        assert_eq!(default_host_to_read(None, &c).unwrap(), dir);
        let missing = cfg(&[(KEY_HOST_CE1600F, "/no/such/dir")]);
        let e = default_host_for(Device::Pc1600, &missing).unwrap_err();
        // windows: ok, the setting as it was typed
        assert_eq!(*e.message(), msg::drive_setting_folder_none(KEY_HOST_CE1600F, "/no/such/dir"));
        assert!(default_host_for(Device::Pc1500, &none).is_err());
    }
}
