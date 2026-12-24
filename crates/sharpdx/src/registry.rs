//! Device-scoped keyword registry.
//!
//! One vocabulary per [`Device`], each built from a static pool
//! ([`Device::keyword_set`]) already in the intended lookup order,
//! so inserting in slice order with "later wins" reproduces the correct name/code
//! lookup semantics on collisions.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::keywords::{self, Keyword};
use crate::pc1403::tape::Series;

/// Which machine family a conversion targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Pc1500,
    Pc1600,
    /// PC-1403 / PC-1403H (SC61860): one-byte tokens, the `EF` table, its own line
    /// format rules ([`crate::pc1403`]). No serial transfer; files are tape images.
    Pc1403,
    /// PC-1401 / PC-1402 (SC61860): the PC-1403's line and tape formats, with its own
    /// keywords (no `EF` table) and characters ([`crate::pc1403::basic::Dialect`]).
    Pc1401,
    /// PC-1421: the PC-1401 with financial BASIC (`PC1421_SET`, `n` and `i`); its tape files
    /// are the PC-1401's.
    Pc1421,
    /// PC-1460: a PC-1403 with more keywords (`PC1460_SET`), in the same line, tape and disk
    /// formats. Its serial port is not used.
    Pc1460,
    /// PC-1260 / PC-1261 / PC-1262: the PC-1403's line and tape formats, with its own keywords
    /// (`PC1261_SET`, no `EF` table) and characters.
    Pc1261,
    /// PC-1360 / PC-1365 (SC61860): every keyword `FE xx`, compiled line numbers, the
    /// PC-1403's tape format with the IDs 72/73 ([`crate::pc1360`]).
    Pc1360,
    /// PC-1360K / PC-1365K: the PC-1360 whose tokenizer also takes the eight kanji-model
    /// words (`PC1360K_SET`); everything else as [`Device::Pc1360`].
    Pc1360K,
    /// PC-1450 / EL-5520: the PC-1403's line and tape formats, with its own keywords
    /// (`PC1450_SET`, no `EF` table). No disk drive.
    Pc1450,
    /// PC-1350: the PC-1403's line and tape formats, with its own keywords (`PC1350_SET`),
    /// which only capitals make. No disk drive.
    Pc1350,
    /// PC-2500: the PC-1350's keywords and `TEST` (`PC2500_SET`). No disk drive.
    Pc2500,
    /// PC-1425: a PC-1403 with more keywords (`PC1425_SET`), in the same line, tape and disk
    /// formats.
    Pc1425,
    /// PC-1475: the PC-1360's line, tape and disk formats, with its own keywords (`PC1475_SET`),
    /// which small letters make too ([`crate::pc1360::basic::Model`]).
    Pc1475,
    /// PC-1250 / PC-1251 / PC-1255: the old series, with a character code, line format and tape
    /// format of its own (`PC1250_SET`, [`crate::pc1250`]). No disk drive.
    Pc1250,
    /// PC-1245: the PC-1250 without `SETCOM` (`PC1245_SET`).
    Pc1245,
    /// PC-1252 / PC-1253: they only run programs made on another machine, a PC-1250's without
    /// `ERROR` (`PC1253_SET`).
    Pc1253,
}

/// A way to reach a pocket computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// A USB serial port (CE-158X, FTDI cable).
    Serial,
    /// Calc-U-1600's serial socket.
    Emulator,
    /// The cassette interface, through the audio output.
    Audio,
    /// The Sharp Pocket Interface, as a disk drive with the one file.
    Interface,
}

impl Link {
    /// Its name in the setting `link`.
    pub fn key(self) -> &'static str {
        match self {
            Link::Serial => "serial",
            Link::Emulator => "emulator",
            Link::Audio => "audio",
            Link::Interface => "interface",
        }
    }

    pub fn from_key(k: &str) -> Option<Link> {
        [Link::Serial, Link::Emulator, Link::Audio, Link::Interface]
            .into_iter()
            .find(|l| l.key() == k)
    }

    /// The names of `links`, joined as the setting `link` stores them.
    pub fn list(links: &[Link]) -> String {
        links.iter().map(|l| l.key()).collect::<Vec<_>>().join(", ")
    }
}

/// The links of a computer ([`Device::links`]).
#[derive(Clone, Copy, Debug)]
pub struct Links {
    /// Every link it has.
    pub available: &'static [Link],
    /// The ones used without the setting `link`, in order.
    pub built_in: &'static [Link],
}

impl Device {
    /// The table of links: which ones a computer has, and which are used by default.
    pub fn links(self) -> Links {
        use Link::{Audio, Emulator, Interface, Serial};
        match self {
            Device::Pc1500 | Device::Pc1600 => Links {
                available: &[Serial, Emulator, Audio],
                built_in: &[Serial, Emulator],
            },
            // The interface counts only while it is plugged in.
            Device::Pc1403
            | Device::Pc1460
            | Device::Pc1425
            | Device::Pc1360
            | Device::Pc1360K
            | Device::Pc1475 => Links {
                available: &[Interface, Audio],
                built_in: &[Interface, Audio],
            },
            // No disk drive: their port has no lines for one, or their BASIC no commands.
            Device::Pc1401
            | Device::Pc1421
            | Device::Pc1261
            | Device::Pc1450
            | Device::Pc1350
            | Device::Pc2500
            | Device::Pc1250
            | Device::Pc1245
            | Device::Pc1253 => Links {
                available: &[Audio],
                built_in: &[Audio],
            },
        }
    }

    /// The tape series of an SC61860 computer (the PC-1403 family, the PC-1360 and its
    /// variant); `None` for the PC-1500 and PC-1600.
    pub fn tape_series(self) -> Option<Series> {
        match self {
            Device::Pc1403
            | Device::Pc1401
            | Device::Pc1421
            | Device::Pc1460
            | Device::Pc1261
            | Device::Pc1450
            | Device::Pc1350
            | Device::Pc2500
            | Device::Pc1425 => Some(Series::New),
            Device::Pc1360 | Device::Pc1360K | Device::Pc1475 => Some(Series::Pc1360),
            Device::Pc1250 | Device::Pc1245 | Device::Pc1253 => Some(Series::Old),
            Device::Pc1500 | Device::Pc1600 => None,
        }
    }

    /// A PC-1245 or PC-125x: the old line, character and tape formats.
    pub fn is_old_series(self) -> bool {
        self.tape_series() == Some(Series::Old)
    }

    /// An SC61860 computer: tape files, the CE-126P, no serial transfer.
    pub fn is_sc61860(self) -> bool {
        self.tape_series().is_some()
    }

    /// A model of Calc-U-1600.
    pub fn is_emulated(self) -> bool {
        matches!(self, Device::Pc1500 | Device::Pc1600 | Device::Pc1403 | Device::Pc1401 | Device::Pc1360)
    }

    /// Has a CE-140F floppy drive (and Calc-U-1403's host drive, which stands in for it).
    pub fn has_ce140f(self) -> bool {
        self.links().available.contains(&Link::Interface)
    }

    /// Has a disk drive: the PC-1600's CE-1600F or a CE-140F.
    pub fn has_disk_drive(self) -> bool {
        self == Device::Pc1600 || self.has_ce140f()
    }

    /// The keywords of this computer's BASIC, in lookup order.
    pub fn keyword_set(self) -> &'static [Keyword] {
        match self {
            Device::Pc1500 => keywords::PC1500_SET,
            Device::Pc1600 => keywords::PC1600_SET,
            Device::Pc1403 => keywords::PC1403_SET,
            Device::Pc1401 => keywords::PC1401_SET,
            Device::Pc1421 => keywords::PC1421_SET,
            Device::Pc1460 => keywords::PC1460_SET,
            Device::Pc1261 => keywords::PC1261_SET,
            Device::Pc1360 => keywords::PC1360_SET,
            Device::Pc1360K => keywords::PC1360K_SET,
            Device::Pc1450 => keywords::PC1450_SET,
            Device::Pc1350 => keywords::PC1350_SET,
            Device::Pc2500 => keywords::PC2500_SET,
            Device::Pc1425 => keywords::PC1425_SET,
            Device::Pc1475 => keywords::PC1475_SET,
            Device::Pc1250 => keywords::PC1250_SET,
            Device::Pc1245 => keywords::PC1245_SET,
            Device::Pc1253 => keywords::PC1253_SET,
        }
    }

    /// Name of this family's file header: `CE-158`, `PC-1600` or `PC-1403 tape` (its
    /// family writes the same tape files).
    pub fn header_name(self) -> &'static str {
        match self.tape_series() {
            Some(Series::New) => "PC-1403 tape",
            Some(Series::Pc1360) => "PC-1360 tape",
            Some(Series::Old) => "PC-1250 tape",
            None if self == Device::Pc1600 => "PC-1600",
            None => "CE-158",
        }
    }

    /// Hex digits of a machine-code address in this family's header: 4 (16-bit) or 6
    /// (24-bit, bank in the top byte).
    pub fn addr_hex_width(self) -> usize {
        match self {
            Device::Pc1600 => 6,
            _ => 4,
        }
    }
}

/// `REM` token, hard-coded in both directions (`0xF1AB` in both the PC-1500 and
/// PC-1600 tables).
pub const REM_CODE: u16 = 0xF1AB;

pub struct Registry {
    device: Device,
    /// Name and every dotted abbreviation prefix (upper-case) -> keyword.
    by_name: HashMap<String, &'static Keyword>,
    /// Token code -> keyword (a one-byte PC-1403 token is `0x00XX`).
    by_code: HashMap<u16, &'static Keyword>,
    /// Set of `code >> 8` over the pool: "is this byte the lead of a 2-byte token".
    high_bytes: HashSet<u8>,
    /// First ASCII letter of `name` -> keywords with that initial, sorted by name
    /// length descending (so a greedy first-match yields the longest keyword, e.g.
    /// `PEEK#` before `PEEK`). Used by the ROM-style scanner.
    by_first_letter: HashMap<u8, Vec<&'static Keyword>>,
}

impl Registry {
    pub fn for_device(device: Device) -> &'static Registry {
        const COUNT: usize = Device::Pc1253 as usize + 1;
        static CELLS: [OnceLock<Registry>; COUNT] = [const { OnceLock::new() }; COUNT];
        CELLS[device as usize].get_or_init(|| Registry::build(device))
    }

    fn build(device: Device) -> Registry {
        let pool = device.keyword_set();
        let mut by_name = HashMap::new();
        let mut by_code = HashMap::new();
        let mut high_bytes = HashSet::new();
        let mut by_first_letter: HashMap<u8, Vec<&'static Keyword>> = HashMap::new();
        // On a same-name collision the last pool entry wins, matching `by_name`'s
        // `HashMap::insert` "later wins" semantics. `by_first_letter` feeds the
        // ROM-style scanner via `longest_keyword_prefix`, which returns the first
        // list match -- so without shadowing here the scanner would disagree with
        // `lookup()`: e.g. PC-1600 `LCURSOR` would tokenize to the CE-150 token
        // 0xE683 instead of the native 0xF0A5 (pool order is Ce150 ++ Ce158 ++
        // Pc1600, so the native entry comes last).
        let mut last_idx: HashMap<&str, usize> = HashMap::new();
        for (idx, kw) in pool.iter().enumerate() {
            last_idx.insert(kw.name, idx);
        }
        for (idx, kw) in pool.iter().enumerate() {
            by_name.insert(kw.name.to_string(), kw);
            for abbr in all_abbreviations(kw) {
                by_name.insert(abbr, kw);
            }
            by_code.insert(kw.code, kw);
            if kw.len == 2 {
                high_bytes.insert((kw.code >> 8) as u8);
            }
            if last_idx[kw.name] != idx {
                continue; // shadowed by a later entry with the same name
            }
            if let Some(&first) = kw.name.as_bytes().first() {
                by_first_letter.entry(first).or_default().push(kw);
            }
        }
        for list in by_first_letter.values_mut() {
            // Longest name first; stable within a length so pool order (later wins) is
            // preserved for same-name/same-length collisions.
            list.sort_by_key(|kw| std::cmp::Reverse(kw.name.len()));
        }
        Registry {
            device,
            by_name,
            by_code,
            high_bytes,
            by_first_letter,
        }
    }

    /// Longest keyword whose `name` is a prefix of `rest` (an upper-case byte string),
    /// or `None`. Case-sensitive: the ROM only matches upper-case `A..=Z`.
    pub fn longest_keyword_prefix(&self, rest: &[u8]) -> Option<&'static Keyword> {
        let first = *rest.first()?;
        let candidates = self.by_first_letter.get(&first)?;
        candidates
            .iter()
            .copied()
            .find(|kw| rest.starts_with(kw.name.as_bytes()))
    }

    pub fn device(&self) -> Device {
        self.device
    }

    /// Look up by full name or dotted abbreviation, case-insensitively.
    pub fn lookup(&self, name_or_abbrev: &str) -> Option<&'static Keyword> {
        if name_or_abbrev.is_empty() {
            return None;
        }
        self.by_name
            .get(&name_or_abbrev.to_ascii_uppercase())
            .copied()
    }

    pub fn lookup_code(&self, code: u16) -> Option<&'static Keyword> {
        self.by_code.get(&code).copied()
    }

    /// True if `high_byte` starts at least one 2-byte token in this registry.
    pub fn is_two_byte_token_high_byte(&self, high_byte: u8) -> bool {
        self.high_bytes.contains(&high_byte)
    }
}

/// All valid dotted forms, shortest to longest, excluding the bare full name.
/// `PRINT`/`P` -> `["P.", "PR.", "PRI.", "PRIN."]`; no abbreviation -> empty.
/// Mirrors `BasicKeyword.getAllAbbreviations()`.
fn all_abbreviations(kw: &Keyword) -> Vec<String> {
    let name = kw.name;
    let abbr = kw.abbrev;
    if abbr.len() >= name.len() {
        return Vec::new();
    }
    (abbr.len()..name.len())
        .map(|len| format!("{}.", &name[..len]))
        .collect()
}

pub fn pc1500() -> &'static Registry {
    Registry::for_device(Device::Pc1500)
}

pub fn pc1600() -> &'static Registry {
    Registry::for_device(Device::Pc1600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_lookups() {
        let r = pc1500();
        assert_eq!(r.lookup("PRINT").unwrap().code, 0xF097);
        assert_eq!(r.lookup("print").unwrap().code, 0xF097);
        assert_eq!(r.lookup("P.").unwrap().code, 0xF097);
        assert_eq!(r.lookup("PR.").unwrap().code, 0xF097);
        assert_eq!(r.lookup("PRIN.").unwrap().code, 0xF097);
        assert!(r.lookup("PRINT.").is_none()); // full-length dotted form is not registered
        assert_eq!(r.lookup_code(0xF097).unwrap().name, "PRINT");
        assert_eq!(r.lookup_code(REM_CODE).unwrap().name, "REM");
    }

    #[test]
    fn high_byte_set_is_data_driven() {
        let r = pc1500();
        assert!(r.is_two_byte_token_high_byte(0xF0));
        assert!(r.is_two_byte_token_high_byte(0xF1));
        assert!(r.is_two_byte_token_high_byte(0xE6)); // CE-150
        assert!(r.is_two_byte_token_high_byte(0xE8)); // CE-158
        assert!(!r.is_two_byte_token_high_byte(0x41)); // 'A'
        assert!(!r.is_two_byte_token_high_byte(0xF2)); // PC-1600 only
    }

    #[test]
    fn pc1600_collisions_resolve_to_native() {
        let r = pc1600();
        // CE-150 LCURSOR 0xE683 is overridden by PC-1600 native 0xF0A5 (pool order).
        assert_eq!(r.lookup("LCURSOR").unwrap().code, 0xF0A5);
        assert_eq!(r.lookup("LINE").unwrap().code, 0xF099);
        assert_eq!(r.lookup_code(0xF0B7).unwrap().name, "LLINE");
        assert!(r.is_two_byte_token_high_byte(0xF2));
        assert!(r.is_two_byte_token_high_byte(0xE3)); // PAPER 0xE381
    }

    #[test]
    fn pc1600_abbreviations() {
        for (short, name, code) in [
            ("P.", "PRINT", 0xF097),
            ("S.", "SAVE", 0xF299),
            ("ST.", "STOP", 0xF1AC),
            ("TI.", "TIME$", 0xF258),
            ("PE.", "PEEK#", 0xF26E),
            ("PO.", "POKE", 0xF28C),
            ("XP.", "XPEEK#", 0xF16E),
            ("XPO.", "XPOKE#", 0xF1A0),
            // The PC-1600's own codes, not the CE-150's F0B7 and E683.
            ("LIN.", "LINE", 0xF099),
            ("LC.", "LCURSOR", 0xF0A5),
            ("LCU.", "LCURSOR", 0xF0A5),
        ] {
            let kw = pc1600().lookup(short).unwrap();
            assert_eq!((kw.name, kw.code), (name, code), "{short}");
        }
        for (short, name) in [("S.", "STOP"), ("TI.", "TIME"), ("PO.", "POKE#")] {
            assert_eq!(pc1500().lookup(short).unwrap().name, name, "{short}");
        }
        for name in ["PEEK", "XPEEK", "XPOKE", "TIME"] {
            let kw = pc1600().lookup(name).unwrap();
            assert_eq!((kw.name, kw.abbrev), (name, name));
        }
    }

    /// Every abbreviation of the PC-1600's own table, and every longer form of it, gives its
    /// keyword: no CE-150 or CE-158 entry of the pool takes it over.
    #[test]
    fn pc1600_native_abbreviations_win() {
        let r = pc1600();
        let native = || keywords::PC1600_SET.iter().filter(|k| k.category == keywords::Category::Pc1600);
        assert!(native().count() > 100);
        for kw in native() {
            for short in all_abbreviations(kw) {
                assert_eq!(r.lookup(&short).unwrap().code, kw.code, "{short} {}", kw.name);
            }
        }
    }

    #[test]
    fn scanner_prefix_match_agrees_with_lookup_on_collisions() {
        // The ROM-style scanner path (`longest_keyword_prefix`) must resolve a
        // same-name collision to the same keyword `lookup()` does -- the later
        // pool entry: PC-1600 `LCURSOR` / `LINE` resolve to the native keyword, not
        // the earlier CE-150 entry.
        let r = pc1600();
        for name in ["LCURSOR", "LINE", "GLCURSOR", "COLOR", "SORGN"] {
            let via_scan = r.longest_keyword_prefix(name.as_bytes()).unwrap().code;
            let via_name = r.lookup(name).unwrap().code;
            assert_eq!(
                via_scan, via_name,
                "{name}: scanner {via_scan:#06X} != lookup {via_name:#06X}"
            );
        }
        assert_eq!(r.longest_keyword_prefix(b"LCURSOR").unwrap().code, 0xF0A5);
        assert_eq!(r.longest_keyword_prefix(b"LINE").unwrap().code, 0xF099);
    }
}
