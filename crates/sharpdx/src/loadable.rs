//! The loadable file of an assembled program: cuasm's plain output wrapped in the header the
//! machine loads, chosen by the source's `.machine` and `.cpu`. cuasm writes the plain bytes
//! only; `sde convert/put X.asm` and `cuasm_assemble` (libsharpdx) make these files from them.
//!
//! The source names one machine or several (`.machine pc1500, pc1500a`); they all load the same file.
//!
//! - `.machine pc1260` to `pc1460` (`.cpu sc61860`): the CE-140F disk file of `SAVE M` (`X.ce140f.bin`), a
//!   16-byte header (length, start, run address from `.entry` or `0000`; no name) in front of the
//!   unchanged bytes. The computers without a drive have it too: it keeps the run address, which the
//!   `CSAVE M` tape made from it for them has no place for.
//! - `.machine pc1500`, `pc1500a`, and `pc1600` with `.cpu lh5801` or `lh5803`: the CE-158 file (`X.ce158.bin`), a
//!   27-byte header (name of 16 characters, start, length, run address from `.entry` or
//!   `0xFFFF`) in front of the unchanged bytes.
//! - `.machine pc1600` with `.cpu z80` or `z80u`: the PC-1600 file (`X.pc1600.bin`), a
//!   16-byte header (length, start and run address of 24 bits, the bank in the top byte; no
//!   name) in front of the unchanged bytes.

use crate::bail;
use crate::message::{Message, msg, Result};
use crate::header::{build_header, BuildHeader, FileType, CE158_LEN, PC1600_LEN};
use crate::pc1403::{disk, tape::Series};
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
#[derive(Clone, Debug, PartialEq)]
pub struct Loadable {
    pub bytes: Vec<u8>,
    /// The file name's extension, without the dot: `ce140f.bin`, `ce158.bin`, `pc1600.bin`.
    pub extension: &'static str,
    /// The format's name in cuasm's debug info: `ce140f`, `ce158`, `pc1600`.
    pub format: &'static str,
    /// The length of the header in front of the unchanged payload.
    pub header_len: usize,
    /// The name written into the file (empty where the header has none: all but the CE-158's).
    pub name: String,
    /// Set when the name had to be shortened.
    pub name_warning: Option<Message>,
}

/// The loadable formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Ce140f,
    Ce158,
    Pc1600,
}

impl Format {
    /// The format a machine with a CPU loads, or None when there is none.
    fn of(machine: &str, cpu: &str) -> Option<Format> {
        use Device::{Pc1500, Pc1600};
        match (crate::decide::computer_of_machine(machine)?, cpu) {
            (d, "sc61860") if d.is_sc61860() => Some(Format::Ce140f),
            (Pc1500 | Pc1600, "lh5801") | (Pc1600, "lh5803") => Some(Format::Ce158),
            (Pc1600, "z80" | "z80u") => Some(Format::Pc1600),
            _ => None,
        }
    }

    /// The one format all `machines` load with `cpu`, or why there is none.
    fn of_all(machines: &[&str], cpu: &str) -> Result<Format> {
        let mut found = None;
        for m in machines {
            let f = Format::of(m, cpu)
                .ok_or_else(|| msg::loadable_none_for(m, cpu))?;
            if found.is_some_and(|g| g != f) {
                bail!(msg::loadable_machines_differ(machines));
            }
            found = Some(f);
        }
        found.ok_or_else(|| msg::loadable_no_machine().into())
    }

    fn extension(self) -> &'static str {
        match self {
            Format::Ce140f => "ce140f.bin",
            Format::Ce158 => "ce158.bin",
            Format::Pc1600 => "pc1600.bin",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Format::Ce140f => "ce140f",
            Format::Ce158 => "ce158",
            Format::Pc1600 => "pc1600",
        }
    }
}

/// What a format's builder makes: the fields of [`Loadable`] but its extension and format.
struct Built {
    bytes: Vec<u8>,
    header_len: usize,
    name: String,
    name_warning: Option<Message>,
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
    /// Whose disk file an SC61860 program gets: the first computer with a drive, else the
    /// PC-1403's, which the computers without one share.
    fn drive_series(&self) -> Series {
        let mut computers = self.machines.iter().filter_map(|m| crate::decide::computer_of_machine(m));
        computers.find(|d| d.has_ce140f()).and_then(Device::tape_series).unwrap_or_default()
    }

    /// The loadable file of output `output`. `name` is the name for the header (the source's
    /// stem, say); it is written in upper case and cut to the format's length. The run
    /// address (`.entry`) goes into the only output, or else into the output that holds it
    /// (and, when the `.entry` symbol has a bank, whose `number=` is that bank).
    pub fn loadable(&self, output: usize, name: &str) -> Result<Loadable> {
        let o = self
            .outputs
            .get(output)
            .ok_or_else(|| msg::loadable_no_output(output))?;
        let format = Format::of_all(&self.machines, self.cpu)?;
        let holds = |a: u32| {
            a >= o.start
                && ((a - o.start) as usize) < o.bytes.len()
                && self.entry_bank.is_none_or(|b| o.number == Some(b))
        };
        let run = self.entry.filter(|&a| self.outputs.len() == 1 || holds(a));
        let b = match format {
            Format::Ce140f => ce140f(o, self.drive_series(), run)?,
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

/// The file `SAVE M` writes. A run address of 0 is none there, as the ROM has it.
fn ce140f(o: &Output, series: Series, run: Option<u32>) -> Result<Built> {
    let start = u16::try_from(o.start)
        .map_err(|_| msg::address_past(msg::address_start(), o.start, 0xFFFF_u32))?;
    let bytes = disk::build_machine_for(series, o.bytes, start, run.map(|r| r as u16))?;
    Ok(Built {
        bytes,
        header_len: disk::HEADER_LEN,
        name: String::new(),
        name_warning: None,
    })
}

/// The output's length, for a header's 16-bit fields.
fn payload_len(o: &Output, format: Format) -> Result<usize> {
    let len = o.bytes.len();
    if len == 0 {
        bail!(match format {
            Format::Pc1600 => msg::loadable_empty_pc1600(),
            _ => msg::loadable_empty_ce158(),
        });
    }
    if o.start as usize + len > 0x10000 {
        let last = o.start as usize + len - 1;
        bail!(match format {
            Format::Pc1600 => msg::loadable_past_end_pc1600(o.start, last),
            _ => msg::loadable_past_end_ce158(o.start, last),
        });
    }
    Ok(len)
}

fn ce158(o: &Output, wanted: &str, run: Option<u32>) -> Result<Built> {
    const NAME_LEN: usize = 16;
    let len = payload_len(o, Format::Ce158)?;
    let upper = wanted.to_ascii_uppercase();
    if let Some(c) = upper.chars().find(|c| !(' '..='~').contains(c)) {
        bail!(msg::loadable_ce158_name(upper, c));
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
        .then(|| msg::loadable_file_name(&header_name, NAME_LEN));
    Ok(Built {
        bytes,
        header_len: CE158_LEN,
        name: header_name,
        name_warning,
    })
}

/// Addresses of 24 bits, the bank in the top byte: the load bank is the output's `number=`
/// (0 without one), the run bank `bank()` of the `.entry` symbol, else the load bank. Without
/// a run address it is the load bank's `FFFF`, no auto-start, as the PC-1600's `BSAVE`
/// writes it.
fn pc1600(o: &Output, run: Option<u32>, entry_bank: Option<i64>) -> Result<Built> {
    let len = payload_len(o, Format::Pc1600)?;
    let bank = |b: i64, wrong: fn(i64) -> Message| {
        u8::try_from(b)
            .map(u32::from)
            .map_err(|_| wrong(b))
    };
    let load_bank = bank(o.number.unwrap_or(0), msg::loadable_bank)?;
    let run_addr = match run {
        Some(addr) => {
            (entry_bank.map_or(Ok(load_bank), |b| bank(b, msg::loadable_entry_bank))? << 16) | addr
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
        header_len: PC1600_LEN,
        name: String::new(),
        name_warning: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Code;

    fn program<'a>(machine: &'a str, cpu: &'a str, outputs: Vec<Output<'a>>) -> Program<'a> {
        Program {
            machines: machine.split(',').map(str::trim).collect(),
            cpu,
            entry: None,
            entry_bank: None,
            outputs,
        }
    }

    /// Every SC61860 computer gets the file of `SAVE M`, with the run address of `.entry`; its
    /// header is the PC-1360's or the PC-1403's, by the first computer that has a drive.
    #[test]
    fn ce140f_header_and_entry() {
        let code = [0x02, 0x41, 0x37];
        let out = Output { start: 0x8030, number: None, bytes: &code };
        for (machines, id) in [
            ("pc1401", 0x20),
            ("pc1402", 0x20),
            ("pc1421", 0x20),
            ("pc1403", 0x20),
            ("pc1403h", 0x20),
            ("pc1460", 0x20),
            ("pc1261", 0x20),
            ("pc1260", 0x20),
            ("pc1262", 0x20),
            ("el5500ii", 0x20),
            ("pc1261, pc1360", 0x30),
            ("pc1360", 0x30),
            ("pc1401, pc1360", 0x30),
            ("pc1403, pc1360", 0x20),
        ] {
            let mut p = program(machines, "sc61860", vec![out]);
            for (entry, low, high) in [(None, 0, 0), (Some(0x8031), 0x31, 0x80)] {
                p.entry = entry;
                let l = p.loadable(0, "toolongname").unwrap();
                assert_eq!((l.extension, l.format, l.name.as_str(), l.header_len), ("ce140f.bin", "ce140f", "", 16));
                assert_eq!(l.name_warning, None);
                let header = [0xFF, id, 0, 0, 0x10, 3, 0, 0, 0x30, 0x80, 0, low, high, 0, 0, 0x0F];
                assert_eq!(l.bytes, [&header[..], &code[..]].concat(), "{machines}");
            }
        }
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
            ("ce158.bin", "ce158", 27)
        );
        assert_eq!(&l.bytes[27..], code);
        let h = crate::header::find(&l.bytes).unwrap();
        assert_eq!((h.start_addr, h.run_addr), (0x40C5, 0xFFFF));
        p.entry = Some(0x40C6);
        let h = crate::header::find(&p.loadable(0, "demo").unwrap().bytes).unwrap();
        assert_eq!(h.run_addr, 0x40C6);
        assert_eq!(p.loadable(0, "é").unwrap_err().code(), Code::LoadableCe158Name);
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
        assert_eq!(one("pc1401, pc1402, pc1403h", "sc61860"), Ok("ce140f"));
        assert_eq!(
            one("pc1500, pc1403", "lh5801"),
            Err(msg::loadable_none_for("pc1403", "lh5801").into())
        );
        assert_eq!(
            one("pc1500", "lh5803"),
            Err(msg::loadable_none_for("pc1500", "lh5803").into())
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
            ("pc1600.bin", 16, &b[..])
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
        assert_eq!(p.loadable(0, "x").unwrap_err().code(), Code::LoadableEmptyCe158);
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
        assert_eq!(p.loadable(0, "x").unwrap_err().code(), Code::LoadableBank);
        assert!(program("pc1500", "z80", vec![]).loadable(0, "x").is_err());
        assert_eq!(Format::of("pc1600", "z80u"), Some(Format::Pc1600));
        assert_eq!(with_extension("/w/a-B.bin", "tap"), "/w/a-B.tap");
        assert_eq!(with_extension("x.d/a", "tap"), "x.d/a.tap");
    }
}
