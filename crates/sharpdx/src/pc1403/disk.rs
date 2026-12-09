//! PC-1403 binary files on a CE-140F disk (or the emulator's host drive), as `SAVE` and
//! `SAVE M` write them: a 16-byte header, then the data.
//!
//! ```text
//! FF 20 00 00 type len(3) start(2) 00 entry(2) 00 00 0F
//! ```
//!
//! `type` is `21` for `SAVE` (a program; every field after it `00`) and `10` for `SAVE M`
//! (machine code: length, start and entry address low byte first, entry `0000` for none).
//! A program's data is the program area as in memory: `FF`, the lines, `FF`. Checked on
//! Calc-U-1403's host drive with the real ROM; PC-1403-Ref `Shared/11-Pin-Port.md`.
//!
//! `SAVE …,A` writes a listing with CR LF and a final `1A`; `PRINT#` writes text. Neither
//! has a header.

use anyhow::{bail, Result};

use super::basic::END_MARKER;
use super::tape::{self, TapeType};

pub const HEADER_LEN: usize = 16;
const TYPE_PROGRAM: u8 = 0x21;
const TYPE_MACHINE: u8 = 0x10;

/// What a PC-1403 binary disk file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskFile {
    /// Program lines, without the `FF` markers.
    Basic(Vec<u8>),
    /// Machine code, its load address, and the address `LOAD M` starts it at.
    Machine {
        code: Vec<u8>,
        start: u16,
        entry: Option<u16>,
    },
}

/// Whether `data` starts with a PC-1403 binary file header (`LOAD` takes header byte 1
/// in 20–27).
pub fn is_disk_file(data: &[u8]) -> bool {
    data.len() >= HEADER_LEN
        && data[0] == 0xFF
        && (0x20..=0x27).contains(&data[1])
        && data[2] == 0
        && data[3] == 0
        && matches!(data[4], TYPE_PROGRAM | TYPE_MACHINE)
        && data[15] == 0x0F
}

/// Parse a PC-1403 binary disk file.
pub fn parse(data: &[u8]) -> Result<DiskFile> {
    if !is_disk_file(data) {
        bail!("not a PC-1403 disk file (no FF 20 header)");
    }
    let body = &data[HEADER_LEN..];
    match data[4] {
        TYPE_PROGRAM => {
            let lines = body.strip_prefix(&[END_MARKER]).unwrap_or(body);
            let lines = lines.strip_suffix(&[END_MARKER]).unwrap_or(lines);
            Ok(DiskFile::Basic(lines.to_vec()))
        }
        _ => {
            let len = u32::from_le_bytes([data[5], data[6], data[7], 0]) as usize;
            if body.len() < len {
                bail!(
                    "PC-1403 disk file: the header says {len} bytes of code, the file holds {}",
                    body.len()
                );
            }
            let start = u16::from_le_bytes([data[8], data[9]]);
            let entry = u16::from_le_bytes([data[11], data[12]]);
            Ok(DiskFile::Machine {
                code: body[..len].to_vec(),
                start,
                entry: (entry != 0).then_some(entry),
            })
        }
    }
}

/// `SAVE "X:NAME"`: a program's lines behind the header, between `FF` markers.
pub fn build_basic(lines: &[u8]) -> Vec<u8> {
    let mut out = header(TYPE_PROGRAM, 0, 0, 0);
    out.push(END_MARKER);
    out.extend_from_slice(lines);
    out.push(END_MARKER);
    out
}

/// `SAVE M "X:NAME",start,end[,entry]`.
pub fn build_machine(code: &[u8], start: u16, entry: Option<u16>) -> Result<Vec<u8>> {
    if code.is_empty() {
        bail!("no machine code to store");
    }
    if code.len() > 0x1_0000 || start as usize + code.len() > 0x1_0000 {
        bail!(
            "{} bytes from {start:#06X} run past the end of the PC-1403's address space",
            code.len()
        );
    }
    let mut out = header(TYPE_MACHINE, code.len() as u32, start, entry.unwrap_or(0));
    out.extend_from_slice(code);
    Ok(out)
}

fn header(kind: u8, len: u32, start: u16, entry: u16) -> Vec<u8> {
    let [l0, l1, l2, _] = len.to_le_bytes();
    let [s0, s1] = start.to_le_bytes();
    let [e0, e1] = entry.to_le_bytes();
    vec![
        0xFF, 0x20, 0, 0, kind, l0, l1, l2, s0, s1, 0, e0, e1, 0, 0, 0x0F,
    ]
}

/// The tape image (`.tap`) of a disk file, named `name` (the disk name's stem). A
/// `SAVE M` entry address has no place on a tape: it is returned so the caller can say so.
pub fn to_tap(file: &DiskFile, name: &str) -> Result<(Vec<u8>, Option<u16>)> {
    match file {
        DiskFile::Basic(lines) => Ok((super::basic_tape(lines, Some(name))?, None)),
        DiskFile::Machine { code, start, entry } => Ok((
            super::machine_tape(code, Some(name), *start as u32, None)?,
            *entry,
        )),
    }
}

/// The disk file for a tape image (`CSAVE` → `SAVE`, `CSAVE M` → `SAVE M`).
pub fn from_tap(tap: &[u8]) -> Result<Vec<u8>> {
    let f = tape::read(tap)?;
    match f.kind {
        TapeType::Basic | TapeType::BasicPassword => Ok(build_basic(&f.payload)),
        TapeType::Machine => build_machine(&f.payload, f.machine.map_or(0, |h| h.start), None),
        TapeType::Data => {
            bail!("PRINT# data on a tape has no disk form (a disk data file is text: PRINT# #n)")
        }
    }
}

/// The tape-image form of a PC-1403 file: a disk file turned into a `.tap` (no name), a
/// tape image as it is. Code that reads PC-1403 files works on tape images only.
pub fn tape_form(data: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    match parse(data) {
        Ok(f) if is_disk_file(data) => match to_tap(&f, "") {
            Ok((tap, _)) => std::borrow::Cow::Owned(tap),
            Err(_) => std::borrow::Cow::Borrowed(data),
        },
        _ => std::borrow::Cow::Borrowed(data),
    }
}

/// Host text for disk text in the PC-1403's characters (`SAVE …,A`, `PRINT#`): line ends
/// `eol`, the closing `1A` dropped. Bytes without a character are an error.
pub fn text_to_host(data: &[u8], eol: &str) -> Result<String> {
    let data = data.strip_suffix(&[0x1A]).unwrap_or(data);
    let mut out = String::new();
    let mut i = 0;
    while i < data.len() {
        match data[i] {
            b'\r' if data.get(i + 1) == Some(&b'\n') => {
                out.push_str(eol);
                i += 1;
            }
            b'\r' | b'\n' => out.push_str(eol),
            b => match super::basic::byte_to_char(b) {
                Some(c) => out.push(c),
                None => bail!("byte {b:#04X} at offset {i} is not a PC-1403 character"),
            },
        }
        i += 1;
    }
    Ok(out)
}

/// Disk text (as `PRINT#` writes it) from host text: the PC-1403's characters, CR LF line
/// ends, no `1A`.
pub fn text_from_host(text: &str) -> Result<Vec<u8>> {
    let mut out = ascii_listing(text)?;
    out.pop();
    Ok(out)
}

/// A listing for `SAVE …,A`: the PC-1403's characters, CR LF after each line, `1A` at the
/// end. Lines are taken as they are (not re-listed).
pub fn ascii_listing(listing: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for (i, line) in listing.lines().enumerate() {
        for c in line.chars() {
            match super::basic::char_to_byte(c) {
                Some(b) => out.push(b),
                None if c == '\t' => out.push(b' '),
                None => bail!("line {}: the PC-1403 has no character {c:?}", i + 1),
            }
        }
        out.extend_from_slice(b"\r\n");
    }
    out.push(0x1A);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the ROM's `SAVE "X:CAL"` wrote on Calc-U-1403's host drive, for the program
    /// of `tests/fixtures/pc1403/wav/csave.tap`.
    const ROM_SAVE: &str = "ff 20 00 00 21 00 00 00 00 00 00 00 00 00 00 0f ff 00 0a 06 d7 20 43 41 4c 0d 00 14 08 df \
                            22 41 3d 22 3b 41 0d 00 1e 05 de 41 2a 41 0d 00 28 04 c6 32 30 0d ff";
    /// `POKE &8100,1,2,3,4` then `SAVE M "X:AE.BIN",&8100,&8103,&8102`.
    const ROM_SAVE_M: &str = "ff 20 00 00 10 04 00 00 00 81 00 02 81 00 00 0f 01 02 03 04";
    /// The same without an entry address.
    const ROM_SAVE_M_NO_ENTRY: &str = "ff 20 00 00 10 04 00 00 00 81 00 00 00 00 00 0f 01 02 03 04";

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/pc1403")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn rom_files_parse_and_build_back() {
        let save = hex(ROM_SAVE);
        let tap = fixture("wav/csave.tap");
        let lines = tape::parse(&tap).unwrap().payload;
        assert_eq!(parse(&save).unwrap(), DiskFile::Basic(lines.clone()));
        assert_eq!(build_basic(&lines), save);
        assert_eq!(from_tap(&tap).unwrap(), save);

        let m = hex(ROM_SAVE_M);
        let want = DiskFile::Machine {
            code: vec![1, 2, 3, 4],
            start: 0x8100,
            entry: Some(0x8102),
        };
        assert_eq!(parse(&m).unwrap(), want);
        assert_eq!(
            build_machine(&[1, 2, 3, 4], 0x8100, Some(0x8102)).unwrap(),
            m
        );
        let m0 = hex(ROM_SAVE_M_NO_ENTRY);
        assert_eq!(build_machine(&[1, 2, 3, 4], 0x8100, None).unwrap(), m0);
        assert!(matches!(
            parse(&m0).unwrap(),
            DiskFile::Machine { entry: None, .. }
        ));
    }

    #[test]
    fn to_and_from_tape_images() {
        let save = hex(ROM_SAVE);
        let (tap, entry) = to_tap(&parse(&save).unwrap(), "CAL").unwrap();
        assert_eq!((tap.clone(), entry), (fixture("wav/csave.tap"), None));
        let (tap, entry) = to_tap(&parse(&hex(ROM_SAVE_M)).unwrap(), "AE").unwrap();
        assert_eq!(entry, Some(0x8102));
        let f = tape::parse(&tap).unwrap();
        assert_eq!(
            (f.kind, f.machine.map(|h| h.start), f.payload),
            (TapeType::Machine, Some(0x8100), vec![1, 2, 3, 4])
        );
        assert_eq!(from_tap(&tap).unwrap(), hex(ROM_SAVE_M_NO_ENTRY));
        assert!(from_tap(&fixture("wav/print-mixed.tap")).is_err());
    }

    #[test]
    fn not_disk_files() {
        assert!(!is_disk_file(&fixture("wav/csave.tap")));
        assert!(!is_disk_file(b"10 PRINT 1\r\n\x1a"));
        let pc1600 = crate::header::build(crate::registry::Device::Pc1600, None, 4);
        assert!(!is_disk_file(&pc1600));
    }

    #[test]
    fn listings() {
        // What the ROM's `SAVE "X:CALA",A` wrote (it lists `REM` with a space after it).
        let rom = b"10 REM  CAL\r\n20 INPUT \"A=\";A\r\n30 PRINT A*A\r\n40 GOTO 20\r\n\x1a";
        let listing = "10 REM  CAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n";
        assert_eq!(ascii_listing(listing).unwrap(), rom);
        assert_eq!(
            ascii_listing("10 PRINT \"√\"\n").unwrap(),
            b"10 PRINT \"\xfc\"\r\n\x1a"
        );
        assert!(ascii_listing("10 PRINT \"ü\"\n").is_err());
        assert_eq!(text_to_host(rom, "\n").unwrap(), listing);
        assert_eq!(
            text_to_host(b"10 PRINT \"\xfc\"\r\n\x1a", "\n").unwrap(),
            "10 PRINT \"√\"\n"
        );
        assert_eq!(text_from_host("AB\n12\n").unwrap(), b"AB\r\n12\r\n");
    }

    #[test]
    fn tape_form_of_a_disk_file() {
        let tap = fixture("wav/csave.tap");
        assert_eq!(&*tape_form(&tap), &tap[..]);
        let from_disk = tape_form(&hex(ROM_SAVE)).into_owned();
        assert_eq!(
            tape::parse(&from_disk).unwrap().payload,
            tape::parse(&tap).unwrap().payload
        );
    }
}
