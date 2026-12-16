//! The loadable file of an assembled program: cuasm's plain output wrapped in the header the
//! machine loads, chosen by the source's `.machine` and `.cpu`. cuasm writes the plain bytes
//! only; `sde convert/put X.asm` and `cuasm_assemble` (libsharpdx) make these files from them.
//!
//! The source names one machine or several (`.machine pc1500, pc1500a`); they all load the same file.
//!
//! - `.machine pc1401`, `pc1402`, `pc1403`, `pc1403h`, `pc1421`: a `CSAVE M` tape image (`X.tap`), which
//!   carries a name (7 characters) and the start address, and no run address (`.entry` is metadata only
//!   there).
//! - `.machine pc1500`, `pc1500a`, and `pc1600` with `.cpu lh5801` or `lh5803`: the CE-158 file (`X.ce158.bin`), a
//!   27-byte header (name of 16 characters, start, length, run address from `.entry` or
//!   `0xFFFF`) in front of the unchanged bytes.
//! - `.machine pc1600` with `.cpu z80` or `z80u`: the PC-1600 file (`X.pc1600.bin`), a
//!   16-byte header (length, start and run address of 24 bits, the bank in the top byte; no
//!   name) in front of the unchanged bytes.
//!
//! The bytes are those cuasm wrote with `-f load` before 0.9.0.

use crate::header::{build_header, BuildHeader, FileType, CE158_LEN, PC1600_LEN};
use crate::registry::Device;

/// One output of an assembled program.
#[derive(Clone, Copy, Debug)]
pub struct Output<'a> {
    /// Address of the first byte.
    pub start: u32,
    /// The bank's `number=` (`bank(label)` of its labels), if the output is a bank with one.
    pub number: Option<i64>,
    pub bytes: &'a [u8],
}

/// What the header needs of an assembled program (cuasm's `Assembly`, or the `program` of
/// its request answer).
#[derive(Clone, Debug)]
pub struct Program<'a> {
    /// The `.machine` names, at least one.
    pub machines: Vec<&'a str>,
    pub cpu: &'a str,
    /// `.entry`: the run address.
    pub entry: Option<u32>,
    /// `bank()` of the `.entry` symbol, when it names a symbol with a bank.
    pub entry_bank: Option<i64>,
    pub outputs: Vec<Output<'a>>,
}

/// A loadable file, built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loadable {
    pub bytes: Vec<u8>,
    /// The file name's extension, without the dot: `tap`, `ce158.bin`, `pc1600.bin`.
    pub extension: &'static str,
    /// The format's name in cuasm's debug info: `pc1403-tap`, `ce158`, `pc1600`.
    pub format: &'static str,
    /// The length of a header in front of the unchanged payload, or None when the payload is
    /// not kept whole (the tape interleaves checksums).
    pub header_len: Option<usize>,
    /// The name written into the file (empty for the PC-1600 file, whose header has none).
    pub name: String,
    /// Set when the name had to be shortened.
    pub name_warning: Option<String>,
}

/// The loadable formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Pc1403Tap,
    Ce158,
    Pc1600,
}

impl Format {
    /// The format a machine with a CPU loads, or None when there is none.
    fn of(machine: &str, cpu: &str) -> Option<Format> {
        match (machine, cpu) {
            (
                "pc1401" | "pc1402" | "pc1403" | "pc1403h" | "pc1421" | "pc1360" | "pc1360k"
                | "pc1365" | "pc1365k",
                "sc61860",
            ) => Some(Format::Pc1403Tap),
            ("pc1500" | "pc1500a" | "pc1600", "lh5801") | ("pc1600", "lh5803") => {
                Some(Format::Ce158)
            }
            ("pc1600", "z80" | "z80u") => Some(Format::Pc1600),
            _ => None,
        }
    }

    /// The one format all `machines` load with `cpu`, or why there is none.
    fn of_all(machines: &[&str], cpu: &str) -> Result<Format, String> {
        let mut found = None;
        for m in machines {
            let f = Format::of(m, cpu)
                .ok_or_else(|| format!("no loadable file for machine {m} with cpu {cpu}"))?;
            if found.is_some_and(|g| g != f) {
                return Err(format!(
                    "the machines {} load different files",
                    machines.join(", ")
                ));
            }
            found = Some(f);
        }
        found.ok_or_else(|| "no machine: no loadable file".to_string())
    }

    fn extension(self) -> &'static str {
        match self {
            Format::Pc1403Tap => "tap",
            Format::Ce158 => "ce158.bin",
            Format::Pc1600 => "pc1600.bin",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Format::Pc1403Tap => "pc1403-tap",
            Format::Ce158 => "ce158",
            Format::Pc1600 => "pc1600",
        }
    }
}

/// What a format's builder makes: the fields of [`Loadable`] but its extension and format.
struct Built {
    bytes: Vec<u8>,
    header_len: Option<usize>,
    name: String,
    name_warning: Option<String>,
}

/// `p` with its extension (after the file name's last dot, unless the name starts with it)
/// replaced by `ext`: the loadable file's path beside the plain one.
pub fn with_extension(p: &str, ext: &str) -> String {
    let name_at = p.rfind('/').map_or(0, |i| i + 1);
    let stem = match p[name_at..].rfind('.') {
        Some(i) if i > 0 => &p[..name_at + i],
        _ => p,
    };
    format!("{stem}.{ext}")
}

impl Program<'_> {
    /// The loadable file of output `output`. `name` is the name for the header (the source's
    /// stem, say); it is written in upper case and cut to the format's length. The run
    /// address (`.entry`) goes into the only output, or else into the output that holds it
    /// (and, when the `.entry` symbol has a bank, whose `number=` is that bank).
    pub fn loadable(&self, output: usize, name: &str) -> Result<Loadable, String> {
        let o = self
            .outputs
            .get(output)
            .ok_or_else(|| format!("there is no output {output}"))?;
        let format = Format::of_all(&self.machines, self.cpu)?;
        let holds = |a: u32| {
            a >= o.start
                && ((a - o.start) as usize) < o.bytes.len()
                && self.entry_bank.is_none_or(|b| o.number == Some(b))
        };
        let run = self.entry.filter(|&a| self.outputs.len() == 1 || holds(a));
        let b = match format {
            Format::Pc1403Tap => pc1403_tape(o, name)?,
            Format::Ce158 => ce158(o, name, run)?,
            Format::Pc1600 => pc1600(o, run, self.entry_bank)?,
        };
        Ok(Loadable {
            bytes: b.bytes,
            extension: format.extension(),
            format: format.name(),
            header_len: b.header_len,
            name: b.name,
            name_warning: b.name_warning,
        })
    }
}

fn pc1403_tape(o: &Output, wanted: &str) -> Result<Built, String> {
    let header_name = crate::pc1403::tape_name(Some(wanted));
    let bytes = crate::pc1403::machine_tape(o.bytes, Some(&header_name), o.start, None)
        .map_err(|e| format!("cannot write the PC-1403 tape: {e}"))?;
    let name_warning = (header_name != wanted.to_uppercase()).then(|| {
        format!("the tape name is `{header_name}`: a PC-1403 tape name has at most 7 characters")
    });
    Ok(Built {
        bytes,
        header_len: None,
        name: header_name,
        name_warning,
    })
}

/// The output's length, for a header's 16-bit fields (`file` names the format, `past` says
/// why FFFF is the end).
fn payload_len(o: &Output, file: &str, past: &str) -> Result<usize, String> {
    let len = o.bytes.len();
    if len == 0 {
        return Err(format!(
            "the output is empty: {file} needs at least one byte"
        ));
    }
    if o.start as usize + len > 0x10000 {
        return Err(format!(
            "the output runs from {:04X} to {:X}, past FFFF: {past}",
            o.start,
            o.start as usize + len - 1
        ));
    }
    Ok(len)
}

fn ce158(o: &Output, wanted: &str, run: Option<u32>) -> Result<Built, String> {
    const NAME_LEN: usize = 16;
    let len = payload_len(o, "a CE-158 file", "a CE-158 file has 16-bit addresses")?;
    let upper = wanted.to_ascii_uppercase();
    if let Some(c) = upper.chars().find(|c| !(' '..='~').contains(c)) {
        return Err(format!(
            "cannot write the CE-158 header: name \"{upper}\" has `{c}`, which is not printable ASCII"
        ));
    }
    let header_name: String = upper.chars().take(NAME_LEN).collect();
    let mut bytes = build_header(BuildHeader {
        device: Device::Pc1500,
        file_type: FileType::Machine,
        name: Some(&header_name),
        payload_len: len,
        start_addr: o.start,
        run_addr: run.unwrap_or(0xFFFF),
    });
    debug_assert_eq!(bytes.len(), CE158_LEN);
    bytes.extend_from_slice(o.bytes);
    let name_warning = (header_name != upper)
        .then(|| format!("the file name is `{header_name}`: a CE-158 file name has at most {NAME_LEN} characters"));
    Ok(Built {
        bytes,
        header_len: Some(CE158_LEN),
        name: header_name,
        name_warning,
    })
}

/// Addresses of 24 bits, the bank in the top byte: the load bank is the output's `number=`
/// (0 without one), the run bank `bank()` of the `.entry` symbol, else the load bank. Without
/// a run address it is the load bank's `FFFF`, no auto-start, as the PC-1600's `BSAVE`
/// writes it.
fn pc1600(o: &Output, run: Option<u32>, entry_bank: Option<i64>) -> Result<Built, String> {
    let len = payload_len(
        o,
        "a PC-1600 file",
        "a PC-1600 file's addresses are 16 bits in a bank",
    )?;
    let bank = |b: i64, what: &str| {
        u8::try_from(b)
            .map(u32::from)
            .map_err(|_| format!("{what} {b} does not fit the PC-1600 file's bank byte (0..255)"))
    };
    let load_bank = bank(o.number.unwrap_or(0), "bank number")?;
    let run_addr = match run {
        Some(addr) => {
            (entry_bank.map_or(Ok(load_bank), |b| bank(b, "the `.entry` bank"))? << 16) | addr
        }
        None => (load_bank << 16) | crate::transfer::PC1600_NO_AUTORUN,
    };
    let mut bytes = build_header(BuildHeader {
        device: Device::Pc1600,
        file_type: FileType::Machine,
        name: None,
        payload_len: len,
        start_addr: (load_bank << 16) | o.start,
        run_addr,
    });
    debug_assert_eq!(bytes.len(), PC1600_LEN);
    bytes.extend_from_slice(o.bytes);
    Ok(Built {
        bytes,
        header_len: Some(PC1600_LEN),
        name: String::new(),
        name_warning: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program<'a>(machine: &'a str, cpu: &'a str, outputs: Vec<Output<'a>>) -> Program<'a> {
        Program {
            machines: machine.split(',').map(str::trim).collect(),
            cpu,
            entry: None,
            entry_bank: None,
            outputs,
        }
    }

    #[test]
    fn pc1403_tape_round_trip() {
        let code = [0x02, 0x41, 0x37];
        let p = program(
            "pc1403",
            "sc61860",
            vec![Output {
                start: 0x8030,
                number: None,
                bytes: &code,
            }],
        );
        let l = p.loadable(0, "count").unwrap();
        assert_eq!(
            (l.extension, l.format, l.name.as_str(), l.header_len),
            ("tap", "pc1403-tap", "COUNT", None)
        );
        let t = crate::pc1403::tape::read(&l.bytes).unwrap();
        assert_eq!(
            (t.name.as_str(), t.machine.unwrap().start),
            ("COUNT", 0x8030)
        );
        let l = p.loadable(0, "toolongname").unwrap();
        assert_eq!(l.name, "TOOLONG");
        assert!(l.name_warning.unwrap().contains("at most 7 characters"));
    }

    #[test]
    fn ce158_header_and_entry() {
        let code = [0xA5, 0x9A];
        let mut p = program(
            "pc1500",
            "lh5801",
            vec![Output {
                start: 0x40C5,
                number: None,
                bytes: &code,
            }],
        );
        let l = p.loadable(0, "demo").unwrap();
        assert_eq!(
            (l.extension, l.format, l.header_len),
            ("ce158.bin", "ce158", Some(27))
        );
        assert_eq!(&l.bytes[27..], code);
        let h = crate::header::find(&l.bytes).unwrap();
        assert_eq!((h.start_addr, h.run_addr), (0x40C5, 0xFFFF));
        p.entry = Some(0x40C6);
        let h = crate::header::find(&p.loadable(0, "demo").unwrap().bytes).unwrap();
        assert_eq!(h.run_addr, 0x40C6);
        assert!(p
            .loadable(0, "é")
            .unwrap_err()
            .contains("not printable ASCII"));
        assert!(p
            .loadable(0, "a-name-of-twenty-chars")
            .unwrap()
            .name_warning
            .is_some());
        // The PC-1500A and the PC-1600's PC-1500 side load the same file.
        p.machines = vec!["pc1500", "pc1500a", "pc1600"];
        assert_eq!(p.loadable(0, "demo").unwrap().format, "ce158");
        p.machines = vec!["pc1600"];
        p.cpu = "lh5803";
        assert_eq!(p.loadable(0, "demo").unwrap().format, "ce158");
    }

    #[test]
    fn every_machine_of_a_list_loads_the_one_file() {
        let code = [0x37];
        let one = |machines: &str, cpu: &str| {
            program(
                machines,
                cpu,
                vec![Output {
                    start: 0x8030,
                    number: None,
                    bytes: &code,
                }],
            )
            .loadable(0, "x")
            .map(|l| l.format)
        };
        assert_eq!(one("pc1401, pc1402, pc1403h", "sc61860"), Ok("pc1403-tap"));
        assert_eq!(
            one("pc1500, pc1403", "lh5801"),
            Err("no loadable file for machine pc1403 with cpu lh5801".into())
        );
        assert_eq!(
            one("pc1500", "lh5803"),
            Err("no loadable file for machine pc1500 with cpu lh5803".into())
        );
    }

    #[test]
    fn pc1600_banks() {
        let (a, b) = ([0x00], [0xC9]);
        let p = Program {
            machines: vec!["pc1600"],
            cpu: "z80",
            entry: Some(0xC000),
            entry_bank: Some(2),
            outputs: vec![
                Output {
                    start: 0x8000,
                    number: None,
                    bytes: &a,
                },
                Output {
                    start: 0xC000,
                    number: Some(2),
                    bytes: &b,
                },
            ],
        };
        let main = p.loadable(0, "p").unwrap();
        let h = crate::header::find(&main.bytes).unwrap();
        // The entry is in the other output: no auto-start here.
        assert_eq!((h.start_addr, h.run_addr), (0x8000, 0xFFFF));
        let bank = p.loadable(1, "p").unwrap();
        let h = crate::header::find(&bank.bytes).unwrap();
        assert_eq!((h.start_addr, h.run_addr), (0x2_C000, 0x2_C000));
        assert_eq!(
            (bank.extension, bank.header_len, &bank.bytes[16..]),
            ("pc1600.bin", Some(16), &b[..])
        );
    }

    #[test]
    fn refusals() {
        let empty: [u8; 0] = [];
        let p = program(
            "pc1500",
            "lh5801",
            vec![Output {
                start: 0,
                number: None,
                bytes: &empty,
            }],
        );
        assert!(p.loadable(0, "x").unwrap_err().contains("empty"));
        let one = [0];
        let p = program(
            "pc1600",
            "z80",
            vec![Output {
                start: 0,
                number: Some(300),
                bytes: &one,
            }],
        );
        assert!(p.loadable(0, "x").unwrap_err().contains("bank byte"));
        assert!(program("pc1500", "z80", vec![]).loadable(0, "x").is_err());
        assert_eq!(Format::of("pc1600", "z80u"), Some(Format::Pc1600));
        assert_eq!(with_extension("/w/a-B.bin", "tap"), "/w/a-B.tap");
        assert_eq!(with_extension("x.d/a", "tap"), "x.d/a.tap");
    }
}
