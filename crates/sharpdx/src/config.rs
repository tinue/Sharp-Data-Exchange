//! Settings, as the manual's Settings chapter specifies them: every option is a setting
//! with the same name, plus a few that control detection. They live in `~/.sderc`
//! (`%USERPROFILE%\.sderc` on Windows), one `key = value` per line, `#` for comments.
//!
//! A key applies to all computers (`eol`) or to one (`pc1600.eol`). A value is looked up
//! in this order: `--set` for the computer, `--set`, the file's key for the computer, the
//! file's key, the built-in default. An option typed on the command line comes before all
//! of them; that is the caller's business ([`Config`] never sees it).
//!
//! Every key and value is checked when it is set. A hand-edited file may still hold
//! unknown keys or bad values: they are ignored and reported in [`Config::problems`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::bail;
use crate::message::{msg, Context, Message, Result};

use crate::decide::{computer_from_key, computer_name};
use crate::registry::{Device, Link};

/// Calc-U-1600's pseudo-terminal sockets inside `emulator.dir`, one per interface: the
/// PC-1600's own RS-232C (there while the PC-1600 is the running model) …
pub const PC1600EMUL_SOCKET_FILENAME: &str = "calcu1600-rs232c.serial";
/// … and the emulated CE-158 (there while it is powered). A PC-1500 is reached through
/// it, and so is a PC-1600 with a CE-158, as a PC-1500.
pub const CE158EMUL_SOCKET_FILENAME: &str = "calcu1600-ce158.serial";
/// `emulator.dir` when it is not set (`~` is the home folder).
pub const DEFAULT_PC1600EMUL_DIR: &str = "~/Calc-U-1600";
/// The setting `emulator.dir`.
pub const KEY_EMULATOR_DIR: &str = "emulator.dir";
/// The key 0.3.x used for `emulator.dir`; still read.
pub const LEGACY_KEY_PC1600EMUL_PORT: &str = "pc1600emul.port";
/// The setting `verbose`.
pub const KEY_VERBOSE: &str = "verbose";
/// The setting `hints`: say what to do on the pocket computer, and wait for Enter.
pub const KEY_HINTS: &str = "hints";
/// The key up to 0.8 for "don't wait for Enter" (the reverse of `hints`); still read.
pub const LEGACY_KEY_YES: &str = "yes";
/// The setting of the default host drive of the CE-1600F (PC-1600).
pub const KEY_HOST_CE1600F: &str = "host.ce1600f";
/// The setting of the default host drive of the CE-140F (PC-1403, PC-1460, PC-1425,
/// PC-1360, PC-1475).
pub const KEY_HOST_CE140F: &str = "host.ce140f";

/// The names of the computers. A key can be scoped to each (`pc1600.eol`) but the [`ALIASES`].
pub const DEVICES: &[&str] = &[
    "pc1500", "pc1500a", "pc1600", "pc1403", "pc1403h", "el5500iii", "pc1401", "pc1402", "el5500ii",
    "pc1421", "el5510", "pc1460", "pc1261", "pc1260", "pc1262", "pc1360", "pc1360k", "pc1365", "pc1365k",
    "pc1450", "el5520", "pc1425", "pc1350", "pc2500", "pc1475",
    "pc1250", "pc1250a", "pc1251", "pc1255", "pc1245", "pc1253", "pc1252",
];

/// Names that only stand for another computer: `-d`, the setting `device` and `.machine` take them, a key
/// is scoped to the computer itself.
pub const ALIASES: &[(&str, &str)] = &[
    ("pc1500a", "pc1500"),
    ("pc1403h", "pc1403"),
    ("el5500iii", "pc1403"),
    ("pc1402", "pc1401"),
    ("el5500ii", "pc1401"),
    ("el5510", "pc1421"),
    ("pc1260", "pc1261"),
    ("pc1262", "pc1261"),
    ("pc1365", "pc1360"),
    ("pc1365k", "pc1360k"),
    ("el5520", "pc1450"),
    ("pc1250a", "pc1250"),
    ("pc1251", "pc1250"),
    ("pc1255", "pc1250"),
    ("pc1252", "pc1253"),
];

/// The computer `name` is an alias of.
pub fn alias_of(name: &str) -> Option<&'static str> {
    ALIASES.iter().find(|(a, _)| *a == name).map(|(_, d)| *d)
}

/// The home folder: `$HOME`, on Windows `%USERPROFILE%`.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// `p` with a `~` or `~/…` at the start replaced by the home folder.
pub fn expand_home(p: &str) -> PathBuf {
    let rest = match p {
        "~" => Some(""),
        _ => p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")),
    };
    match (rest, home_dir()) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(p),
    }
}

/// The file `convert` writes for machine code of an SC61860 computer: the tape image or the
/// CE-140F disk file.
pub const KEY_MACHINE_FILE: &str = "machine-file";

/// Options that are not settings: each belongs to one file.
pub const NOT_SETTINGS: &[&str] = &["start-address", "run-address", "raw", "force", "name"];

/// The kinds `ext.<extension>` can name.
pub const EXT_KINDS: &[&str] = &[
    "basic",
    "basic-tokenized",
    "machine",
    "tape-image",
    "bare-basic",
    "wav",
    "reserve",
    "variables",
    "text",
    "none",
];

/// What a setting's value may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Bool,
    /// One of these words.
    Choice(&'static [&'static str]),
    /// A comma-separated list of these words, each at most once (may be empty when
    /// `empty_ok`).
    List {
        of: &'static [&'static str],
        empty_ok: bool,
    },
    /// Seconds (`0 < s <= 600`), `default` or `rom`.
    Leader,
    /// 16000–192000.
    SampleRate,
    /// A port or device name (free text; may be shortened).
    Name,
    /// A folder.
    Path,
}

/// One setting.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub key: &'static str,
    pub ty: ValueType,
    /// The built-in default, as `config list` shows it.
    pub default: &'static str,
    /// May be scoped to one computer (`pc1600.<key>`).
    pub per_device: bool,
}

const BOOL: ValueType = ValueType::Bool;
const fn spec(key: &'static str, ty: ValueType, default: &'static str, per_device: bool) -> Spec {
    Spec {
        key,
        ty,
        default,
        per_device,
    }
}

/// Every setting except `ext.<extension>`, in the order of the manual's table of all
/// settings.
pub const SPECS: &[Spec] = &[
    spec(
        "device",
        ValueType::List {
            of: DEVICES,
            empty_ok: false,
        },
        "pc1500, pc1600, pc1403, pc1360, pc1401, pc1460, pc1261, pc1450, pc1425, pc1350, pc2500, pc1475, pc1250, pc1245, pc1253, pc1421",
        false,
    ),
    spec(
        "link",
        ValueType::List {
            of: &["serial", "emulator", "audio", "interface"],
            empty_ok: false,
        },
        "(per computer)",
        true,
    ),
    spec("port", ValueType::Name, "(automatic)", true),
    spec(
        KEY_EMULATOR_DIR,
        ValueType::Path,
        DEFAULT_PC1600EMUL_DIR,
        false,
    ),
    spec(KEY_HOST_CE1600F, ValueType::Path, "(the current folder)", false),
    spec(KEY_HOST_CE140F, ValueType::Path, "(the current folder)", false),
    spec("audio.output", ValueType::Name, "(system default)", true),
    spec("audio.input", ValueType::Name, "(system default)", true),
    spec(
        "format",
        ValueType::Choice(&["ascii", "binary"]),
        "(put: binary, get: ascii)",
        true,
    ),
    spec(
        KEY_MACHINE_FILE,
        ValueType::Choice(&["tap", "ce140f"]),
        "(computers with a CE-140F: ce140f, others: tap)",
        true,
    ),
    spec(
        "eol",
        ValueType::Choice(&["auto", "lf", "crlf", "cr"]),
        "auto",
        true,
    ),
    spec("no-flowcontrol", BOOL, "false", true),
    spec("skip-header", BOOL, "false", true),
    spec("leader", ValueType::Leader, "default", true),
    spec("sample-rate", ValueType::SampleRate, "48000", true),
    spec(KEY_HINTS, BOOL, "true", true),
    spec("dry-run", BOOL, "false", true),
    spec(KEY_VERBOSE, BOOL, "false", false),
    spec(
        "detect.extension",
        ValueType::Choice(&["on", "off"]),
        "on",
        false,
    ),
    spec(
        "detect.device",
        ValueType::List {
            of: &["keywords", "characters", "structure", "ports", "cpu"],
            empty_ok: true,
        },
        "keywords, characters, structure, ports",
        false,
    ),
];

/// The setting `key` stands for: its spec, and the computer it is scoped to.
/// `ext.<extension>` has a spec of its own. `None` for an unknown key.
pub fn spec_for(key: &str) -> Option<(Spec, Option<&'static str>)> {
    if let Some(s) = SPECS.iter().find(|s| s.key == key) {
        return Some((*s, None));
    }
    if let Some(ext) = key.strip_prefix("ext.") {
        let ok = !ext.is_empty()
            && ext
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        return ok.then_some((spec("ext.*", ValueType::Choice(EXT_KINDS), "", false), None));
    }
    let (dev, rest) = key.split_once('.')?;
    let dev = DEVICES
        .iter()
        .find(|d| **d == dev && alias_of(d).is_none())?;
    let s = SPECS.iter().find(|s| s.key == rest && s.per_device)?;
    Some((*s, Some(*dev)))
}

/// [`spec_for`], with the error for an unknown key.
pub fn known_spec(key: &str) -> Result<(Spec, Option<&'static str>)> {
    if let Some(s) = spec_for(key) {
        return Ok(s);
    }
    if let Some((name, rest)) = key.split_once('.') {
        let meant = alias_of(name).map(|d| (d, format!("{d}.{rest}")));
        if let Some((d, meant)) = meant.filter(|(_, m)| spec_for(m).is_some()) {
            bail!(msg::setting_alias(key, &meant, name, d));
        }
    }
    bail!(msg::setting_unknown(key))
}

/// `key`, the setting `link` of the computer `d`, may only name links it has.
fn check_link_words(key: &str, d: Device, words: &[&str]) -> Result<()> {
    let has = d.links().available;
    if let Some(w) = words.iter().find(|w| has.iter().all(|l| l.key() != **w)) {
        bail!(msg::setting_no_link(key, computer_name(d), w, Link::list(has)));
    }
    Ok(())
}

/// Check `value` for `key` and return it in its stored form (lower case words, lists
/// joined with `, `). The error says what the key takes.
pub fn normalize(key: &str, value: &str) -> Result<String> {
    let (spec, scope) = known_spec(key)?;
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    if spec.key == KEY_MACHINE_FILE {
        if let Some(d) = scope.and_then(computer_from_key).filter(|d| !d.is_sc61860()) {
            bail!(msg::setting_no_machine_file(key, computer_name(d)));
        }
    }
    match spec.ty {
        ValueType::Bool => match lower.as_str() {
            "true" | "yes" | "on" | "1" => Ok("true".into()),
            "false" | "no" | "off" | "0" => Ok("false".into()),
            _ => bail!(msg::setting_not_bool(key, v)),
        },
        ValueType::Choice(words) => {
            if words.contains(&lower.as_str()) {
                Ok(lower)
            } else {
                bail!(msg::setting_not_one_of(key, v, words))
            }
        }
        ValueType::List { of, empty_ok } => {
            let mut out: Vec<&str> = Vec::new();
            for w in lower
                .split([',', ' '])
                .map(str::trim)
                .filter(|w| !w.is_empty())
            {
                let Some(w) = of.iter().find(|x| **x == w) else {
                    bail!(msg::setting_not_a_list(key, v, of));
                };
                if out.contains(w) {
                    bail!(msg::setting_twice(key, w));
                }
                out.push(w);
            }
            if out.is_empty() && !empty_ok {
                bail!(msg::setting_give_one(key, of));
            }
            if spec.key == "link" {
                if let Some(d) = scope.and_then(computer_from_key) {
                    check_link_words(key, d, &out)?;
                }
            }
            Ok(out.join(", "))
        }
        ValueType::Leader => match lower.as_str() {
            "rom" | "default" => Ok(lower),
            s => match s.trim_end_matches('s').parse::<f32>() {
                Ok(x) if x > 0.0 && x <= 600.0 => Ok(x.to_string()),
                _ => bail!(msg::setting_not_a_leader(key, v)),
            },
        },
        ValueType::SampleRate => match v.parse::<u32>() {
            Ok(r) if (16_000..=192_000).contains(&r) => Ok(r.to_string()),
            _ => bail!(msg::setting_not_a_rate(key, v)),
        },
        ValueType::Name | ValueType::Path => {
            if v.is_empty() {
                bail!(msg::setting_no_value(key));
            }
            Ok(v.to_string())
        }
    }
}

/// Where a value comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// `--set key=value` (the key as given, maybe scoped).
    Set(String),
    /// The settings file (the key as written there).
    File(String),
    /// Nothing set: the built-in default.
    Default,
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Source::Set(k) => write!(f, "--set {k}"),
            Source::File(k) => write!(f, "~/.sderc ({k})"),
            Source::Default => f.write_str("built-in"),
        }
    }
}

pub struct Config {
    /// Valid entries of the file, normalized. The legacy key is stored as `emulator.dir`.
    entries: BTreeMap<String, String>,
    /// Valid `--set` entries, normalized.
    overrides: BTreeMap<String, String>,
    problems: Vec<Message>,
}

impl Config {
    /// The settings file: `~/.sderc` (`%USERPROFILE%\.sderc` on Windows). It need not
    /// exist.
    pub fn path() -> Result<PathBuf> {
        let home = home_dir().ok_or_else(msg::file_no_home)?;
        Ok(home.join(".sderc"))
    }

    /// Load the settings file and apply `--set key=value` entries. A bad `--set` is an
    /// error; a bad line in the file only a [`Config::problems`] entry.
    pub fn load_with(sets: &[String]) -> Result<Config> {
        let mut c = Self::from_text(&Self::read_file()?);
        for s in sets {
            let Some((k, v)) = s.split_once('=') else {
                bail!(msg::setting_set_form(s));
            };
            let k = k.trim().to_ascii_lowercase();
            let v = normalize(&k, v).with_context(|| msg::setting_set(s))?;
            c.overrides.insert(k, v);
        }
        Ok(c)
    }

    /// A config from the text of a settings file.
    pub fn from_text(text: &str) -> Config {
        let lines = parse(text);
        // The new key wins over the legacy one, wherever each line is.
        let has_new = lines.iter().any(|(k, _)| k == KEY_EMULATOR_DIR);
        let mut entries = BTreeMap::new();
        let mut problems = Vec::new();
        let keys: Vec<String> = lines.iter().map(|(k, _)| k.clone()).collect();
        for (k, v) in lines {
            let k = match k.as_str() {
                LEGACY_KEY_PC1600EMUL_PORT if has_new => continue,
                LEGACY_KEY_PC1600EMUL_PORT => KEY_EMULATOR_DIR.to_string(),
                _ => k,
            };
            // `yes` (0.8 and before) is the reverse of `hints`; `hints` wins where both are.
            if let Some(scope) = legacy_yes_scope(&k) {
                let new = scope.map_or(KEY_HINTS.to_string(), |d| format!("{d}.{KEY_HINTS}"));
                let Ok(yes) = normalize(&new, &v) else {
                    problems.push(msg::setting_yes_ignored(&k, &v));
                    continue;
                };
                let hints = if yes == "true" { "false" } else { "true" };
                problems.push(msg::setting_yes(&k, &new, hints));
                if !keys.contains(&new) {
                    entries.insert(new, hints.to_string());
                }
                continue;
            }
            if k == "clean" || k.ends_with(".clean") {
                problems.push(msg::setting_clean(&k));
                continue;
            }
            match normalize(&k, &v) {
                Ok(v) => {
                    entries.insert(k, v);
                }
                Err(e) => problems.push(msg::setting_ignored(e, &k)),
            }
        }
        Config {
            entries,
            overrides: BTreeMap::new(),
            problems,
        }
    }

    /// Lines of the file that were ignored, and why.
    pub fn problems(&self) -> &[Message] {
        &self.problems
    }

    /// Build a `Config` directly from entries, bypassing the filesystem and checks. For
    /// tests (also `sde`'s).
    #[doc(hidden)]
    pub fn from_entries_for_test(entries: BTreeMap<String, String>) -> Config {
        Config {
            entries,
            overrides: BTreeMap::new(),
            problems: Vec::new(),
        }
    }

    /// The value of the setting `key` as written (`pc1600.port`, `eol`, `ext.txt`): for a
    /// per-computer key also the general one. `None` when only the built-in default
    /// applies, or for an unknown key.
    pub fn current(&self, key: &str) -> Option<(&str, Source)> {
        let (spec, dev) = spec_for(key)?;
        self.lookup(spec.key, dev)
            .filter(|_| !key.starts_with("ext."))
            .or(self.lookup(key, None))
    }

    /// The value of `key` for `device` (a [`DEVICES`] name, or `None` for no computer),
    /// and where it comes from. `None` when only the built-in default applies. One of the
    /// [`ALIASES`] has the settings of the computer it stands for.
    pub fn lookup(&self, key: &str, device: Option<&str>) -> Option<(&str, Source)> {
        let scoped = device.map(|d| format!("{}.{key}", alias_of(d).unwrap_or(d)));
        let keys: Vec<&str> = scoped.as_deref().into_iter().chain([key]).collect();
        for k in &keys {
            if let Some(v) = self.overrides.get(*k) {
                return Some((v, Source::Set((*k).to_string())));
            }
        }
        for k in &keys {
            if let Some(v) = self.entries.get(*k) {
                return Some((v, Source::File((*k).to_string())));
            }
        }
        None
    }

    /// The value of `key` (for all computers).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.lookup(key, None).map(|(v, _)| v)
    }

    /// The value of `key` for `device`.
    pub fn get_for(&self, key: &str, device: Option<&str>) -> Option<&str> {
        self.lookup(key, device).map(|(v, _)| v)
    }

    /// A true/false setting for `device`; its built-in default when unset.
    pub fn flag(&self, key: &str, device: Option<&str>) -> bool {
        self.get_for(key, device).unwrap_or(spec_default(key)) == "true"
    }

    /// Whether `verbose` is set, and to what.
    pub fn verbose(&self) -> Option<bool> {
        self.get(KEY_VERBOSE).map(|v| v == "true")
    }

    /// `emulator.dir`, or its default, with a leading `~` replaced by the home folder.
    pub fn emulator_dir(&self) -> String {
        let dir = self.get(KEY_EMULATOR_DIR).unwrap_or(DEFAULT_PC1600EMUL_DIR);
        expand_home(dir).to_string_lossy().into_owned()
    }

    /// The setting `device`: the computers in order of preference.
    pub fn device_order(&self) -> Vec<&str> {
        self.get("device")
            .unwrap_or(spec_default("device"))
            .split(", ")
            .collect()
    }

    /// Every setting with its value and source, for `config list`: the keys of
    /// [`SPECS`], then every scoped and `ext.` key that is set.
    pub fn list(&self) -> Vec<(String, String, Source)> {
        let mut out: Vec<(String, String, Source)> = SPECS
            .iter()
            .map(|s| match self.lookup(s.key, None) {
                Some((v, src)) => (s.key.to_string(), v.to_string(), src),
                None => (s.key.to_string(), s.default.to_string(), Source::Default),
            })
            .collect();
        let extra: std::collections::BTreeSet<&String> = self
            .overrides
            .keys()
            .chain(self.entries.keys())
            .filter(|k| SPECS.iter().all(|s| s.key != k.as_str()))
            .collect();
        for k in extra {
            let (v, src) = match (self.overrides.get(k), self.entries.get(k)) {
                (Some(v), _) => (v, Source::Set(k.clone())),
                (None, Some(v)) => (v, Source::File(k.clone())),
                (None, None) => unreachable!("listed keys are set"),
            };
            out.push((k.clone(), v.clone(), src));
        }
        out
    }

    /// Store `key = value` (checked first) in the settings file. Returns the value as
    /// stored.
    pub fn set(&mut self, key: &str, value: &str) -> Result<String> {
        let key = key.trim().to_ascii_lowercase();
        let value = normalize(&key, value)?;
        let path = Self::path()?;
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let legacy = (key == KEY_EMULATOR_DIR).then_some(LEGACY_KEY_PC1600EMUL_PORT);
        std::fs::write(&path, with_key(&text, &key, Some(&value), legacy))
            .map_err(|e| msg::file_write(&path, e))?;
        self.entries.insert(key, value.clone());
        Ok(value)
    }

    /// Make `changes` in the settings file ([`edited`]), all or none.
    pub fn change_file(changes: &[(String, Option<String>)]) -> Result<()> {
        let path = Self::path()?;
        let text = Self::read_file()?;
        let new = edited(&text, changes)?;
        if new != text {
            std::fs::write(&path, new).map_err(|e| msg::file_write(&path, e))?;
        }
        Ok(())
    }

    /// The text of the settings file, empty when there is none.
    pub fn read_file() -> Result<String> {
        let path = Self::path()?;
        match std::fs::read_to_string(&path) {
            Ok(t) => Ok(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => bail!(msg::file_read(&path, e)),
        }
    }

    /// Remove `key` from the settings file. `false` if it was not set.
    pub fn unset(&mut self, key: &str) -> Result<bool> {
        let key = key.trim().to_ascii_lowercase();
        let path = Self::path()?;
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // An unknown key can still be removed, if the file has it.
        if parse(&text).iter().all(|(k, _)| *k != key) {
            known_spec(&key)?;
        }
        let legacy = (key == KEY_EMULATOR_DIR).then_some(LEGACY_KEY_PC1600EMUL_PORT);
        let new = with_key(&text, &key, None, legacy);
        let was = new != text;
        if was {
            std::fs::write(&path, new)
                .map_err(|e| msg::file_write(&path, e))?;
        }
        self.entries.remove(&key);
        Ok(was)
    }
}

/// The value `key` has when nothing is set; for `link` that of its computer. `None` where
/// the default is no value but a way to find one (`port`: automatic), or for an unknown key.
pub fn built_in(key: &str) -> Option<String> {
    let (spec, dev) = spec_for(key)?;
    match dev.and_then(computer_from_key) {
        Some(d) if spec.key == "link" => Some(Link::list(d.links().built_in)),
        _ => (!spec.default.is_empty() && !spec.default.starts_with('(')).then(|| spec.default.to_string()),
    }
}

/// The text of a settings file with `changes` made: each a key and its new value, `None` to
/// remove it. All are checked before any is made. A value that is the built-in one is not
/// stored, unless the key is a computer's and the one for all computers says something else.
pub fn edited(text: &str, changes: &[(String, Option<String>)]) -> Result<String> {
    let mut new = Vec::new();
    for (key, value) in changes {
        let key = key.trim().to_ascii_lowercase();
        let value = match value {
            Some(v) => Some(normalize(&key, v)?),
            None => {
                known_spec(&key)?;
                None
            }
        };
        new.push((key, value));
    }
    let write = |text: &str, key: &str, value: Option<&str>| {
        with_key(text, key, value, (key == KEY_EMULATOR_DIR).then_some(LEGACY_KEY_PC1600EMUL_PORT))
    };
    let text = new.iter().fold(text.to_string(), |t, (k, v)| write(&t, k, v.as_deref()));
    let config = Config::from_text(&text);
    let for_all = |key: &str| {
        let (spec, scope) = spec_for(key)?;
        scope.and(config.get(spec.key))
    };
    let needless = |(k, v): &&(String, Option<String>)| v.is_some() && *v == built_in(k) && for_all(k).is_none();
    Ok(new.iter().filter(needless).fold(text.clone(), |t, (k, _)| write(&t, k, None)))
}

/// For the legacy key `yes` or `<computer>.yes`: `Some(the computer)`.
fn legacy_yes_scope(key: &str) -> Option<Option<&'static str>> {
    if key == LEGACY_KEY_YES {
        return Some(None);
    }
    let (dev, rest) = key.split_once('.')?;
    if rest != LEGACY_KEY_YES {
        return None;
    }
    DEVICES.iter().find(|d| **d == dev).map(|d| Some(*d))
}

/// The built-in default of a [`SPECS`] key.
pub fn spec_default(key: &str) -> &'static str {
    SPECS
        .iter()
        .find(|s| s.key == key)
        .map_or("", |s| s.default)
}

/// `key = value` lines, keys in lower case. `#` comments, blank lines and lines without
/// `=` are skipped.
fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect()
}

/// `text` with `key` set to `value` (`None`: removed), comments and other lines kept.
/// The first line of the key is replaced, later ones (and `legacy` lines) removed; a new
/// key goes at the end.
fn with_key(text: &str, key: &str, value: Option<&str>, legacy: Option<&str>) -> String {
    let mut out = String::new();
    let mut done = false;
    for line in text.lines() {
        let k = line
            .trim()
            .split_once('=')
            .filter(|_| !line.trim_start().starts_with('#'));
        let k = k.map(|(k, _)| k.trim().to_ascii_lowercase());
        if k.as_deref() == Some(key) || (k.is_some() && k.as_deref() == legacy) {
            if let (Some(v), false) = (value, done) {
                out.push_str(&format!("{key} = {v}\n"));
                done = true;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if let (Some(v), false) = (value, done) {
        out.push_str(&format!("{key} = {v}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Code;

    #[test]
    fn machine_file_is_for_sc61860_computers() {
        assert_eq!(normalize("pc1401.machine-file", "CE140F").unwrap(), "ce140f");
        assert_eq!(normalize("machine-file", "tap").unwrap(), "tap");
        for key in ["pc1500.machine-file", "pc1600.machine-file"] {
            assert_eq!(normalize(key, "tap").unwrap_err().code().name(), "setting.no-machine-file");
        }
    }

    #[test]
    fn keys_and_scopes() {
        assert_eq!(
            spec_for("eol").map(|(s, d)| (s.key, d)),
            Some(("eol", None))
        );
        assert_eq!(
            spec_for("pc1600.eol").map(|(s, d)| (s.key, d)),
            Some(("eol", Some("pc1600")))
        );
        assert_eq!(
            spec_for("pc1403.audio.output").map(|(s, d)| (s.key, d)),
            Some(("audio.output", Some("pc1403")))
        );
        assert!(
            spec_for("pc1600.device").is_none(),
            "device is not per computer"
        );
        assert!(spec_for("pc1600.verbose").is_none());
        assert!(spec_for("pc1234.eol").is_none());
        assert!(spec_for("colour").is_none());
        assert!(spec_for("start-address").is_none());
        assert!(spec_for("ext.b16").is_some());
        assert!(spec_for("ext.").is_none());
    }

    #[test]
    fn values_are_checked_and_normalized() {
        assert_eq!(normalize("eol", "CRLF").unwrap(), "crlf");
        assert!(normalize("eol", "dos").is_err());
        assert_eq!(normalize("hints", "on").unwrap(), "true");
        assert_eq!(
            normalize("device", "PC1600,pc1403 pc1500").unwrap(),
            "pc1600, pc1403, pc1500"
        );
        assert!(normalize("device", "pc1600, pc1600").is_err());
        assert!(normalize("device", "").is_err());
        assert_eq!(normalize("detect.device", "").unwrap(), "");
        assert_eq!(normalize("leader", "2.5s").unwrap(), "2.5");
        assert_eq!(normalize("pc1403.leader", "ROM").unwrap(), "rom");
        assert!(normalize("leader", "0").is_err());
        assert!(normalize("sample-rate", "8000").is_err());
        assert_eq!(normalize("ext.b16", "basic").unwrap(), "basic");
        assert!(normalize("ext.b16", "pc1600").is_err());
        assert_eq!(
            normalize("audio.output", " CalDigit TS4 Audio - Rear ").unwrap(),
            "CalDigit TS4 Audio - Rear"
        );
        assert!(normalize("start-address", "1000").is_err());
    }

    #[test]
    fn the_more_specific_wins() {
        let mut c = Config::from_text("eol = crlf\npc1600.eol = cr\npc1500.hints = false\n");
        assert_eq!(
            c.lookup("eol", Some("pc1600")),
            Some(("cr", Source::File("pc1600.eol".into())))
        );
        assert_eq!(
            c.lookup("eol", Some("pc1500")),
            Some(("crlf", Source::File("eol".into())))
        );
        assert_eq!(
            c.lookup("eol", None),
            Some(("crlf", Source::File("eol".into())))
        );
        // `-d pc1500a` uses the PC-1500's keys.
        assert!(!c.flag("hints", Some("pc1500a")));
        assert!(c.flag("hints", Some("pc1600")));
        // --set beats the file, even the file's key for the computer.
        c.overrides.insert("eol".into(), "lf".into());
        assert_eq!(
            c.lookup("eol", Some("pc1600")),
            Some(("lf", Source::Set("eol".into())))
        );
        c.overrides.insert("pc1600.eol".into(), "crlf".into());
        assert_eq!(
            c.lookup("eol", Some("pc1600")).map(|(v, _)| v),
            Some("crlf")
        );
        assert_eq!(c.lookup("eol", Some("pc1403")).map(|(v, _)| v), Some("lf"));
        assert_eq!(c.lookup("leader", None), None);
    }

    #[test]
    fn bad_lines_are_reported_and_ignored() {
        let c =
            Config::from_text("# comment\n\neol = dos\ncolour = red\nhints = false\nnot a line\n");
        assert_eq!(c.problems().len(), 2, "{:?}", c.problems());
        assert_eq!(c.get("eol"), None);
        assert!(!c.flag("hints", None));
    }

    #[test]
    fn legacy_emulator_key() {
        let c = Config::from_text("pc1600emul.port = /tmp/emul\n");
        assert_eq!(c.emulator_dir(), "/tmp/emul");
        let c = Config::from_text("emulator.dir = /new\npc1600emul.port = /old\n");
        assert_eq!(c.emulator_dir(), "/new");
        let c = Config::from_text("pc1600emul.port = /old\nemulator.dir = /new\n");
        assert_eq!(c.emulator_dir(), "/new");
        // As paths: the home folder is joined with `\` on Windows.
        let home = home_dir().unwrap();
        assert_eq!(
            PathBuf::from(Config::from_text("").emulator_dir()),
            home.join("Calc-U-1600")
        );
        assert_eq!(
            PathBuf::from(Config::from_text("emulator.dir = ~/x\n").emulator_dir()),
            home.join("x")
        );
        assert_eq!(
            Config::from_text("emulator.dir = ~x\n").emulator_dir(),
            "~x"
        );
    }

    #[test]
    fn legacy_yes_is_the_reverse_of_hints() {
        let c = Config::from_text("pc1403.yes = true\n");
        assert!(!c.flag("hints", Some("pc1403")));
        assert!(c.flag("hints", Some("pc1600")));
        assert_eq!(c.problems().len(), 1);
        assert_eq!(c.problems(), [msg::setting_yes("pc1403.yes", "pc1403.hints", "false")]);
        let c = Config::from_text("yes = false\n");
        assert!(c.flag("hints", None));
        // The new key wins, wherever each line is.
        let c = Config::from_text("pc1403.hints = true\npc1403.yes = true\n");
        assert!(c.flag("hints", Some("pc1403")));
        assert_eq!(c.problems().len(), 1);
        let c = Config::from_text("yes = maybe\n");
        assert!(c.flag("hints", None));
        assert_eq!(c.problems()[0].code(), Code::SettingYesIgnored);
        assert!(spec_for("yes").is_none());
    }

    #[test]
    fn device_order() {
        assert_eq!(
            Config::from_text("").device_order(),
            ["pc1500", "pc1600", "pc1403", "pc1360", "pc1401", "pc1460", "pc1261", "pc1450", "pc1425", "pc1350", "pc2500", "pc1475", "pc1250", "pc1245", "pc1253", "pc1421"]
        );
        assert_eq!(
            Config::from_text("device = pc1403\n").device_order(),
            ["pc1403"]
        );
    }

    #[test]
    fn aliases_have_no_settings_of_their_own() {
        for (alias, device) in ALIASES {
            assert!(DEVICES.contains(alias) && DEVICES.contains(device));
        }
        assert_eq!(
            normalize("pc1402.leader", "20").unwrap_err(),
            msg::setting_alias("pc1402.leader", "pc1401.leader", "pc1402", "pc1401").into()
        );
        let e = normalize("pc1402.colour", "1").unwrap_err();
        assert_eq!(e.code(), Code::SettingUnknown);
        // In the file: ignored with the same message.
        let c = Config::from_text("pc1365.leader = 20\npc1360.leader = 10\n");
        let alias = msg::setting_alias("pc1365.leader", "pc1360.leader", "pc1365", "pc1360");
        assert_eq!(c.problems()[0], msg::setting_ignored(alias, "pc1365.leader"));
        // `-d pc1365` uses the PC-1360's settings; `device` takes the name.
        assert_eq!(c.get_for("leader", Some("pc1365")), Some("10"));
        assert!(normalize("device", "pc1402, pc1600").is_ok());
    }

    #[test]
    fn editing_keeps_comments() {
        let text = "# mine\neol = crlf   \n# PC-1600\npc1600emul.port = /x\nyes = true\n";
        assert_eq!(
            with_key(text, "eol", Some("lf"), None),
            "# mine\neol = lf\n# PC-1600\npc1600emul.port = /x\nyes = true\n"
        );
        assert_eq!(
            // windows: ok, the setting as it was typed
            with_key(text, "emulator.dir", Some("/y"), Some("pc1600emul.port")),
            "# mine\neol = crlf   \n# PC-1600\nemulator.dir = /y\nyes = true\n"
        );
        assert_eq!(
            with_key(text, "yes", None, None),
            "# mine\neol = crlf   \n# PC-1600\npc1600emul.port = /x\n"
        );
        assert_eq!(
            with_key("", "device", Some("pc1403"), None),
            "device = pc1403\n"
        );
    }

    #[test]
    fn several_changes_at_once() {
        let set = |k: &str, v: &str| (k.to_string(), Some(v.to_string()));
        let text = "# mine\ndevice = pc1403\npc1600.port = X\n";
        let new = edited(text, &[set("pc1600.link", "AUDIO"), ("pc1600.port".into(), None), set("eol", "cr")]).unwrap();
        assert_eq!(new, "# mine\ndevice = pc1403\npc1600.link = audio\neol = cr\n");
        // A built-in value is not stored, …
        let order = spec_default("device");
        assert_eq!(edited("device = pc1403\n", &[set("device", order)]).unwrap(), "");
        assert_eq!(edited("", &[set("pc1600.link", "serial, emulator")]).unwrap(), "");
        // … unless the key for all computers says something else.
        let new = edited("link = audio\n", &[set("pc1600.link", "serial, emulator")]).unwrap();
        assert_eq!(new, "link = audio\npc1600.link = serial, emulator\n");
        // An empty list is a value.
        assert_eq!(edited("", &[set("detect.device", "")]).unwrap(), "detect.device = \n");
        // One mistake, and nothing is changed.
        assert!(edited("", &[set("eol", "cr"), set("pc1403.link", "serial")]).is_err());
        assert!(edited("", &[("colour".into(), None)]).is_err());
        assert_eq!(built_in("port"), None);
    }

    #[test]
    fn list_shows_sources() {
        let c = Config::from_text("eol = cr\npc1600.port = cu.usbserial-X\next.b16 = basic\n");
        let l = c.list();
        assert!(l.contains(&("eol".into(), "cr".into(), Source::File("eol".into()))));
        assert!(l.contains(&("hints".into(), "true".into(), Source::Default)));
        assert!(l.contains(&(
            "pc1600.port".into(),
            "cu.usbserial-X".into(),
            Source::File("pc1600.port".into())
        )));
        assert!(l.contains(&(
            "ext.b16".into(),
            "basic".into(),
            Source::File("ext.b16".into())
        )));
    }
}
