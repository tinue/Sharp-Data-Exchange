//! PC-1403 tape-file images (`.tap`): the bytes of a `CSAVE` / `CSAVE M` file as they
//! come off the tape, every byte read high nibble first, checksums included.
//!
//! Layout (PC-1403-Ref `Shared/Tape-Format.md`; checked against real `.tap` files and
//! against the bytes the PC-1403 ROM hands its tape writer, `tests/fixtures/pc1403/`):
//!
//! | Part | Bytes |
//! |---|---|
//! | ID | `70` BASIC, `71` BASIC with password, `74` data (`PRINT#`), `76` machine code; the PC-1360 writes `72`/`73` for BASIC ([`Series`]) |
//! | Name | 8 bytes: the name field (`F5`, up to 7 characters, `00` padding) in reverse, each byte nibble-swapped (the tape sends it low nibble first); then its checksum |
//! | Password (`71`) | 8 bytes in the same form; then its checksum |
//! | Header (`76`) | 8 bytes, nibble-swapped: 4 bytes of unsettled meaning, start address high, low, length − 1 high, low; then its checksum |
//! | Body | the program lines (BASIC) or the data (machine code); a checksum after every 120 bytes |
//! | End | `FF FF`, then the checksum of the last 0–119 body bytes and the first `FF` |
//!
//! A data file (`74`, `PRINT#`) has no body and no end mark after the name; instead come
//! blocks, one per variable or array, until the image ends:
//!
//! | Block | Bytes |
//! |---|---|
//! | Fixed variables (A–Z, A(n)) | label `FE 00 00 00 00` (nibble-swapped) and its checksum; 8-byte items, each followed by its checksum; `F0` |
//! | Simple variable or array | label: total length high, low, DIM 1, DIM 2, item length (nibble-swapped) and its checksum; total length − 3 data bytes with a checksum after every 8 and after the last |
//!
//! The data bytes are kept as they are in the image. A simple variable has DIM 1 = DIM 2 = 0
//! (PC-1403-Ref `Shared/Tape-Format.md`, checked against the ROM's `PRINT#` in the emulator).
//!
//! The old series (PC-1245, PC-125x: [`Series::Old`]) has the IDs `20`, `21`, `24` and `26`, the
//! names in its own character code ([`crate::pc1250::basic`]) and another body: a checksum after
//! every 8 bytes, over all bytes since the last multiple of 80; then `F0`, which no checksum
//! covers. A last group of fewer than 8 bytes has no checksum. Name, password, header and the
//! blocks of a data file are the same (its ROM, 7041–70B0 and 7544–7811; the `CSAVE` tapes of
//! `tests/fixtures/pc1250/` are what the ROM handed its tape writer).
//!
//! Checksum: per byte, add the high nibble (carry out of bit 7 adds 1), then the low
//! nibble (carry dropped); the sum starts at 0 before each checksummed part and after each
//! 120-byte body block.

use crate::bail;
use crate::message::{msg, Message, Result};

use super::basic::{byte_to_char, char_to_byte, END_MARKER};

/// The tape ID byte of each file type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapeType {
    /// `70`: `CSAVE` of a BASIC program.
    Basic,
    /// `71`: `CSAVE` of a password-protected BASIC program.
    BasicPassword,
    /// `74`: `PRINT#` of variables.
    Data,
    /// `76`: `CSAVE M`.
    Machine,
}

/// Whose IDs a tape file carries. Data (`74`) and machine code (`76`) have the same
/// ID on the PC-1360 as on the new series, and count as [`Series::New`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Series {
    /// `70`/`71`: the PC-1403, PC-1401 and the other new-series machines.
    #[default]
    New,
    /// `72`/`73`: the PC-1360 (its ROM, bank 4 at 689F) and the PC-1475; the PC-1280 too, by
    /// PocketTools.
    Pc1360,
    /// `20`/`21`, data `24`, machine code `26`: the PC-1245 and the PC-125x, whose files have a
    /// body of their own.
    Old,
}

impl Series {
    /// The computer whose BASIC files carry this series: the PC-1403, PC-1360 or PC-1250.
    pub fn device(self) -> crate::registry::Device {
        match self {
            Series::New => crate::registry::Device::Pc1403,
            Series::Pc1360 => crate::registry::Device::Pc1360,
            Series::Old => crate::registry::Device::Pc1250,
        }
    }

    /// The byte of a character in this series' names.
    fn char_to_byte(self, c: char) -> Option<u8> {
        if self == Series::Old { crate::pc1250::basic::char_to_byte(c) } else { char_to_byte(c) }
    }

    fn byte_to_char(self, b: u8) -> Option<char> {
        if self == Series::Old { crate::pc1250::basic::byte_to_char(b) } else { byte_to_char(b) }
    }

    /// `PC-1403`, `PC-1360` or `PC-1250`.
    pub fn computer(self) -> &'static str {
        crate::decide::computer_name(self.device())
    }
}

impl TapeType {
    /// The ID of this type on the new series.
    pub fn id(self) -> u8 {
        self.id_for(Series::New)
    }

    /// The ID of this type on `series`.
    pub fn id_for(self, series: Series) -> u8 {
        let ext = u8::from(series == Series::Pc1360) * 2;
        let id = match self {
            TapeType::Basic => 0x70 + ext,
            TapeType::BasicPassword => 0x71 + ext,
            TapeType::Data => 0x74,
            TapeType::Machine => 0x76,
        };
        if series == Series::Old { id - 0x50 } else { id }
    }

    pub fn from_id(id: u8) -> Option<Self> {
        Self::from_id_series(id).map(|(t, _)| t)
    }

    /// The type and series of an ID.
    pub fn from_id_series(id: u8) -> Option<(Self, Series)> {
        match id {
            0x70 => Some((TapeType::Basic, Series::New)),
            0x71 => Some((TapeType::BasicPassword, Series::New)),
            0x72 => Some((TapeType::Basic, Series::Pc1360)),
            0x73 => Some((TapeType::BasicPassword, Series::Pc1360)),
            0x74 => Some((TapeType::Data, Series::New)),
            0x76 => Some((TapeType::Machine, Series::New)),
            0x20 => Some((TapeType::Basic, Series::Old)),
            0x21 => Some((TapeType::BasicPassword, Series::Old)),
            0x24 => Some((TapeType::Data, Series::Old)),
            0x26 => Some((TapeType::Machine, Series::Old)),
            _ => None,
        }
    }
}

/// The 8-byte machine-code header of a `CSAVE M` file (true byte values, not
/// nibble-swapped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MachineHeader {
    /// The first four bytes. Their meaning is not settled: PocketTools writes `00`s, the
    /// PC-1403 ROM writes `00`s after a cold boot (emulator), a real PC-1403H wrote other
    /// values (PC-1403-Ref). Read without insisting on a value.
    pub reserved: [u8; 4],
    /// Load (start) address.
    pub start: u16,
    /// Data length in bytes (the header stores length − 1).
    pub length: usize,
}

impl MachineHeader {
    fn to_bytes(self) -> [u8; 8] {
        let [sh, sl] = self.start.to_be_bytes();
        let [lh, ll] = ((self.length - 1) as u16).to_be_bytes();
        let r = self.reserved;
        [r[0], r[1], r[2], r[3], sh, sl, lh, ll]
    }
}

/// The label of a fixed-variable block (true byte values).
pub const FIXED_LABEL: [u8; 5] = [0xFE, 0, 0, 0, 0];
/// The end code after a fixed-variable block.
const FIXED_END: u8 = 0xF0;

/// One block of a data file (`74`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataBlock {
    /// The 5-byte label (true byte values, not nibble-swapped): [`FIXED_LABEL`], or total
    /// length high, low, DIM 1, DIM 2, item length.
    pub label: [u8; 5],
    /// The data bytes as in the image, without checksums: 8 per fixed variable.
    pub data: Vec<u8>,
    /// A fixed-variable block ended by `F0` (the ROM leaves it out after an `A(n)` extension).
    pub end_code: bool,
}

impl DataBlock {
    /// True for a block of fixed variables.
    pub fn is_fixed(&self) -> bool {
        self.label == FIXED_LABEL
    }

    /// An array or simple-variable block: `dims` (DIM 1, DIM 2), `item` bytes per element.
    pub fn array(dims: (u8, u8), item: u8, data: Vec<u8>) -> Self {
        let total = (data.len() + 3) as u16;
        let [h, l] = total.to_be_bytes();
        DataBlock {
            label: [h, l, dims.0, dims.1, item],
            data,
            end_code: false,
        }
    }

    /// A fixed-variable block of 8-byte items.
    pub fn fixed(data: Vec<u8>) -> Self {
        DataBlock {
            label: FIXED_LABEL,
            data,
            end_code: true,
        }
    }

    /// The data length the label promises (arrays and simple variables).
    fn declared_len(&self) -> usize {
        (u16::from_be_bytes([self.label[0], self.label[1]]) as usize).saturating_sub(3)
    }
}

/// A parsed tape-file image.
#[derive(Clone, Debug, PartialEq)]
pub struct TapeFile {
    pub kind: TapeType,
    /// [`Series::Pc1360`] for the IDs 72 and 73, [`Series::Old`] for 20 to 26.
    pub series: Series,
    /// The file name (up to 7 characters), `""` for none.
    pub name: String,
    /// The password of a `71` file.
    pub password: Option<String>,
    /// The header of a `76` file.
    pub machine: Option<MachineHeader>,
    /// The blocks of a `74` file.
    pub blocks: Vec<DataBlock>,
    /// The program lines (BASIC, no end marker) or the data (machine code), without the
    /// checksums. For a damaged file, as much as could be read.
    pub payload: Vec<u8>,
    /// Problems found; empty for a sound file.
    pub problems: Vec<TapeProblem>,
    /// Bytes after the final checksum.
    pub trailing: usize,
}

/// What is wrong with a tape image.
#[derive(Clone, Debug, PartialEq)]
pub enum TapeProblem {
    /// A checksum does not match (`what` names the block).
    Checksum { what: Message, offset: usize },
    /// The image ends before the file does.
    Truncated,
    /// The BASIC body is not a sequence of lines.
    BadLines { offset: usize },
}

impl TapeProblem {
    pub fn message(&self) -> Message {
        match self {
            TapeProblem::Checksum { what, offset } => msg::tape_checksum(what.clone(), *offset),
            TapeProblem::Truncated => msg::tape_cut(),
            TapeProblem::BadLines { offset } => msg::tape_bad_lines(*offset),
        }
    }
}

const BLOCK: usize = 120;
/// The old series: a checksum after so many body bytes,
const OLD_GROUP: usize = 8;
/// and its sum starts anew after so many.
const OLD_BLOCK: usize = 80;
/// The old series' end mark.
const OLD_END: u8 = 0xF0;
/// The name marker `F5`, as it appears in the image (nibble-swapped).
const NAME_MARKER_SWAPPED: u8 = 0x5F;

fn swap(b: u8) -> u8 {
    b.rotate_left(4)
}

/// Add one byte (as it appears in the image) to a tape checksum.
pub fn checksum_add(sum: u8, b: u8) -> u8 {
    let mut s = sum as u16 + (b >> 4) as u16;
    if s > 0xFF {
        s = (s + 1) & 0xFF;
    }
    ((s + (b & 0x0F) as u16) & 0xFF) as u8
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |s, &b| checksum_add(s, b))
}

/// True if `data` starts like a PC-1403 tape image: a known ID, a name block ending in
/// the `F5` marker, and a matching name checksum. A bare program or a raw binary passes
/// this by chance with a probability of about 1 in 200 000.
pub fn looks_like_tape(data: &[u8]) -> bool {
    data.len() >= 10
        && TapeType::from_id(data[0]).is_some()
        && data[8] == NAME_MARKER_SWAPPED
        && checksum(&data[1..9]) == data[9]
        // The old IDs are printable characters; every such file has a 00 further on, no text has.
        && (data[0] >= 0x70 || data[10..].contains(&0))
}

/// Decode an 8-byte name block (image form) to its text: `F5` marker, characters,
/// `00` padding. Characters the computer does not show become `?`.
fn decode_name(series: Series, block: &[u8]) -> String {
    block
        .iter()
        .rev()
        .map(|&b| swap(b))
        .skip(1)
        .take_while(|&b| b != 0)
        .map(|b| series.byte_to_char(b).unwrap_or('?'))
        .collect()
}

fn encode_name(series: Series, name: &str, what: Message) -> Result<[u8; 8]> {
    let mut field = [0u8; 8];
    field[0] = 0xF5;
    let chars: Vec<char> = name.chars().collect();
    if chars.len() > 7 {
        bail!(msg::tape_name_length(what, name));
    }
    for (i, &c) in chars.iter().enumerate() {
        match series.char_to_byte(c) {
            Some(b) => field[i + 1] = b,
            None => bail!(msg::tape_name_character(what, name, c, c, series.computer())),
        }
    }
    let mut out = [0u8; 8];
    for (i, b) in field.iter().rev().enumerate() {
        out[i] = swap(*b);
    }
    Ok(out)
}

/// Read the body: bytes with a checksum after every 120, ended by `FF FF` and a final
/// checksum. `basic` walks the program lines to find the end; otherwise `length` data
/// bytes come before the `FF FF`.
struct BodyReader<'a> {
    data: &'a [u8],
    pos: usize,
    sum: u8,
    in_block: usize,
    problems: Vec<TapeProblem>,
    block_no: usize,
}

impl<'a> BodyReader<'a> {
    /// A full 120-byte block is followed by its checksum, unless the file ends there:
    /// the ROM writes no block checksum right before the end mark (checked in the
    /// emulator for BASIC and machine code; PocketTools writes the same).
    fn take_block_checksum(&mut self) {
        if self.in_block != BLOCK {
            return;
        }
        self.block_no += 1;
        if let Some(&cs) = self.data.get(self.pos) {
            if cs != self.sum {
                self.problems.push(TapeProblem::Checksum {
                    what: msg::block_body(self.block_no),
                    offset: self.pos,
                });
            }
            self.pos += 1;
        }
        self.sum = 0;
        self.in_block = 0;
    }

    fn next(&mut self) -> Option<u8> {
        self.take_block_checksum();
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        self.sum = checksum_add(self.sum, b);
        self.in_block += 1;
        Some(b)
    }

    /// True if the end mark `FF FF` starts here (after a whole block it follows at once).
    fn at_end_mark(&self) -> bool {
        match self.data.get(self.pos) {
            Some(&END_MARKER) if self.in_block == BLOCK => {
                self.data.get(self.pos + 1) == Some(&END_MARKER)
            }
            Some(&END_MARKER) => true,
            _ => false,
        }
    }

    /// The end mark after the body: `FF` (summed with the last block), `FF`, checksum.
    fn end(&mut self) -> bool {
        match self.data.get(self.pos..self.pos + 3) {
            Some(&[END_MARKER, END_MARKER, cs]) => {
                let sum = checksum_add(self.sum, END_MARKER);
                if cs != sum {
                    self.problems.push(TapeProblem::Checksum {
                        what: msg::block_final(),
                        offset: self.pos + 2,
                    });
                }
                self.pos += 3;
                true
            }
            Some(_) => {
                self.problems
                    .push(TapeProblem::BadLines { offset: self.pos });
                false
            }
            None => false,
        }
    }
}

/// Read the body of an old-series file from `pos`: `length` bytes of machine code, or program
/// lines up to the end mark. Gives where the file ends, or `None` if it is cut off or damaged.
fn read_old_body(data: &[u8], mut pos: usize, length: Option<usize>, f: &mut TapeFile) -> Option<usize> {
    let mut sum = 0;
    // The first byte of the line being read, and how many of its bytes are read.
    let (mut line, mut in_line) = (pos, 0);
    loop {
        let done = match length {
            Some(n) => f.payload.len() == n,
            None => in_line == 0 && data.get(pos) == Some(&OLD_END),
        };
        let &b = data.get(pos)?;
        if done {
            if b == OLD_END {
                return Some(pos + 1);
            }
            f.problems.push(TapeProblem::BadLines { offset: pos });
            return None;
        }
        if in_line == 0 {
            line = pos;
        }
        pos += 1;
        f.payload.push(b);
        in_line += 1;
        if length.is_none() {
            let n = f.payload.len();
            if in_line == 2 && crate::pc1250::basic::stored_number(f.payload[n - 2], b).is_none() {
                f.problems.push(TapeProblem::BadLines { offset: line });
                return None;
            }
            if in_line > 2 && b == crate::pc1250::basic::LINE_END {
                in_line = 0;
            }
        }
        sum = checksum_add(sum, b);
        if f.payload.len().is_multiple_of(OLD_GROUP) {
            if *data.get(pos)? != sum {
                let what = msg::block_body(f.payload.len() / OLD_GROUP);
                f.problems.push(TapeProblem::Checksum { what, offset: pos });
            }
            pos += 1;
            if f.payload.len().is_multiple_of(OLD_BLOCK) {
                sum = 0;
            }
        }
    }
}

/// Parse a tape image that must be whole: not one, or one with a problem, is an error.
pub fn read(data: &[u8]) -> Result<TapeFile> {
    let Some(f) = parse(data) else {
        bail!(msg::tape_not_pc1403())
    };
    if let Some(p) = f.problems.first() {
        bail!(msg::tape_damaged().because(p.message()));
    }
    Ok(f)
}

/// Parse a tape image. `None` if `data` does not start like one ([`looks_like_tape`]).
pub fn parse(data: &[u8]) -> Option<TapeFile> {
    if !looks_like_tape(data) {
        return None;
    }
    let (kind, series) = TapeType::from_id_series(data[0])?;
    let mut f = TapeFile {
        kind,
        series,
        name: decode_name(series, &data[1..9]),
        password: None,
        machine: None,
        blocks: Vec::new(),
        payload: Vec::new(),
        problems: Vec::new(),
        trailing: 0,
    };
    let mut pos = 10;
    // A checksummed 8-byte block after the name.
    let mut block = |what: Message, f: &mut TapeFile| -> Option<[u8; 8]> {
        let Some(b) = data.get(pos..pos + 9) else {
            f.problems.push(TapeProblem::Truncated);
            return None;
        };
        if checksum(&b[..8]) != b[8] {
            f.problems.push(TapeProblem::Checksum {
                what,
                offset: pos + 8,
            });
        }
        pos += 9;
        Some(b[..8].try_into().unwrap())
    };
    match kind {
        TapeType::Basic => {}
        TapeType::Data => {
            read_data(data, pos, &mut f);
            return Some(f);
        }
        TapeType::BasicPassword => match block(msg::block_password(), &mut f) {
            Some(b) => f.password = Some(decode_name(series, &b)),
            None => return Some(f),
        },
        TapeType::Machine => match block(msg::block_header(), &mut f) {
            Some(b) => {
                let t = b.map(swap);
                f.machine = Some(MachineHeader {
                    reserved: [t[0], t[1], t[2], t[3]],
                    start: u16::from_be_bytes([t[4], t[5]]),
                    length: u16::from_be_bytes([t[6], t[7]]) as usize + 1,
                });
            }
            None => return Some(f),
        },
    }
    if series == Series::Old {
        match read_old_body(data, pos, f.machine.map(|h| h.length), &mut f) {
            Some(end) => f.trailing = data.len() - end,
            None if f.problems.iter().any(|p| matches!(p, TapeProblem::BadLines { .. })) => {}
            None => f.problems.push(TapeProblem::Truncated),
        }
        return Some(f);
    }
    let mut r = BodyReader {
        data,
        pos,
        sum: 0,
        in_block: 0,
        problems: Vec::new(),
        block_no: 0,
    };
    let ended = match f.machine {
        Some(h) => {
            while f.payload.len() < h.length {
                match r.next() {
                    Some(b) => f.payload.push(b),
                    None => break,
                }
            }
            f.payload.len() == h.length && r.end()
        }
        None => read_lines(&mut r, &mut f.payload),
    };
    f.problems.append(&mut r.problems);
    if !ended
        && !f
            .problems
            .iter()
            .any(|p| matches!(p, TapeProblem::BadLines { .. }))
    {
        f.problems.push(TapeProblem::Truncated);
    }
    if ended {
        f.trailing = data.len() - r.pos;
    }
    Some(f)
}

/// `n` bytes at `*pos` and their checksum, appended to `out`; false (and `Truncated`) if
/// the image ends first.
fn data_group(
    data: &[u8],
    pos: &mut usize,
    n: usize,
    what: Message,
    out: &mut Vec<u8>,
    f: &mut TapeFile,
) -> bool {
    let Some(g) = data.get(*pos..*pos + n + 1) else {
        f.problems.push(TapeProblem::Truncated);
        return false;
    };
    if checksum(&g[..n]) != g[n] {
        f.problems.push(TapeProblem::Checksum {
            what,
            offset: *pos + n,
        });
    }
    out.extend_from_slice(&g[..n]);
    *pos += n + 1;
    true
}

/// The blocks of a data file, from `pos` to the end of the image.
fn read_data(data: &[u8], mut pos: usize, f: &mut TapeFile) {
    while pos < data.len() {
        let no = f.blocks.len() + 1;
        let mut raw = Vec::new();
        if !data_group(data, &mut pos, 5, msg::block_label(no), &mut raw, f) {
            return;
        }
        let mut block = DataBlock {
            label: [0; 5],
            data: Vec::new(),
            end_code: false,
        };
        for (l, &b) in block.label.iter_mut().zip(&raw) {
            *l = swap(b);
        }
        let ok = if block.is_fixed() {
            // Items until the end code or the image's end (no F0 after an A(n) extension).
            loop {
                match data.get(pos) {
                    None => break true,
                    Some(&FIXED_END) => {
                        block.end_code = true;
                        pos += 1;
                        break true;
                    }
                    Some(_) => {
                        if !data_group(
                            data,
                            &mut pos,
                            8,
                            msg::block_item(no),
                            &mut block.data,
                            f,
                        ) {
                            break false;
                        }
                    }
                }
            }
        } else {
            let mut left = block.declared_len();
            let mut ok = true;
            while ok && left > 0 {
                let n = left.min(8);
                ok = data_group(
                    data,
                    &mut pos,
                    n,
                    msg::block_data(no),
                    &mut block.data,
                    f,
                );
                left -= n;
            }
            ok
        };
        f.blocks.push(block);
        if !ok {
            return;
        }
    }
}

/// Write a data-file image (`74`).
pub fn build_data(name: &str, blocks: &[DataBlock]) -> Result<Vec<u8>> {
    build_data_for(Series::New, name, blocks)
}

/// [`build_data`] with the ID and the name of `series` (`24` for the old one). The blocks are
/// written as they are: their strings are in the character code of the computer they came from.
pub fn build_data_for(series: Series, name: &str, blocks: &[DataBlock]) -> Result<Vec<u8>> {
    let mut out = vec![TapeType::Data.id_for(series)];
    let group = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend_from_slice(b);
        out.push(checksum(b));
    };
    group(&mut out, &encode_name(series, name, msg::block_name())?);
    for b in blocks {
        group(&mut out, &b.label.map(swap));
        if b.is_fixed() {
            if b.data.len() % 8 != 0 {
                bail!(msg::tape_variables_length(b.data.len()));
            }
            for item in b.data.chunks(8) {
                group(&mut out, item);
            }
            if b.end_code {
                out.push(FIXED_END);
            }
        } else {
            if b.data.len() != b.declared_len() {
                bail!(msg::tape_label_length(b.declared_len(), b.data.len()));
            }
            for g in b.data.chunks(8) {
                group(&mut out, g);
            }
        }
    }
    Ok(out)
}

/// Walk BASIC lines until the `FF` that starts the end mark; true if the end mark is
/// complete.
fn read_lines(r: &mut BodyReader, out: &mut Vec<u8>) -> bool {
    loop {
        if r.at_end_mark() {
            return r.end();
        }
        if r.pos >= r.data.len() {
            return false;
        }
        let start = r.pos;
        let mut header = [0u8; 3];
        for h in &mut header {
            match r.next() {
                Some(b) => *h = b,
                None => return false,
            }
        }
        out.extend_from_slice(&header);
        if header[2] == 0 {
            r.problems.push(TapeProblem::BadLines { offset: start });
            return false;
        }
        let mut last = 0;
        for _ in 0..header[2] {
            match r.next() {
                Some(b) => {
                    out.push(b);
                    last = b;
                }
                None => return false,
            }
        }
        if last != 0x0D {
            r.problems.push(TapeProblem::BadLines { offset: start });
            return false;
        }
    }
}

/// Write a tape image. `payload` is the program lines (BASIC; an `FF` end marker at its
/// end is dropped) or the data (`Machine`, which needs `machine`).
pub fn build(
    kind: TapeType,
    name: &str,
    password: Option<&str>,
    machine: Option<MachineHeader>,
    payload: &[u8],
) -> Result<Vec<u8>> {
    build_for(Series::New, kind, name, password, machine, payload)
}

/// [`build`] with the IDs of `series` (`72`/`73` for a PC-1360 program), and its body.
pub fn build_for(
    series: Series,
    kind: TapeType,
    name: &str,
    password: Option<&str>,
    machine: Option<MachineHeader>,
    payload: &[u8],
) -> Result<Vec<u8>> {
    let mut out = vec![kind.id_for(series)];
    let block = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend_from_slice(b);
        out.push(checksum(b));
    };
    block(&mut out, &encode_name(series, name, msg::block_name())?);
    let body: &[u8] = match kind {
        TapeType::Basic | TapeType::BasicPassword => {
            match (kind, password) {
                (TapeType::Basic, Some(_)) => {
                    bail!(msg::tape_password_type())
                }
                (TapeType::BasicPassword, None) => bail!(msg::tape_no_password()),
                (_, Some(pw)) => block(&mut out, &encode_name(series, pw, msg::block_password())?),
                _ => {}
            }
            payload.strip_suffix(&[END_MARKER]).unwrap_or(payload)
        }
        TapeType::Data => bail!(msg::tape_data_builder()),
        TapeType::Machine => {
            let Some(h) = machine else {
                bail!(msg::machine_no_start())
            };
            if payload.is_empty() || payload.len() > 0x1_0000 {
                bail!(msg::tape_machine_length(payload.len()));
            }
            if h.length != payload.len() {
                bail!(msg::tape_header_length(h.length, payload.len()));
            }
            block(&mut out, &h.to_bytes().map(swap));
            payload
        }
    };
    let mut sum = 0u8;
    if series == Series::Old {
        for (i, &b) in (1..).zip(body) {
            out.push(b);
            sum = checksum_add(sum, b);
            if i % OLD_GROUP == 0 {
                out.push(sum);
            }
            if i % OLD_BLOCK == 0 {
                sum = 0;
            }
        }
        out.push(OLD_END);
        return Ok(out);
    }
    for (i, &b) in body.iter().enumerate() {
        out.push(b);
        sum = checksum_add(sum, b);
        if (i + 1) % BLOCK == 0 && i + 1 < body.len() {
            out.push(sum);
            sum = 0;
        }
    }
    out.push(END_MARKER);
    sum = checksum_add(sum, END_MARKER);
    out.extend_from_slice(&[END_MARKER, sum]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rom_machine_code_stream() {
        // What the PC-1403H ROM hands its tape writer for CSAVE M "AB";&8100,&8103 after
        // a cold boot (Calc-U-1403, breakpoint on TAPE_WRBYTE 09EE; the writer sends A
        // low nibble first, so the image byte is A nibble-swapped).
        let sent = [
            0x67, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x41, 0xF5, 0xF1, 0x00, 0x00, 0x00, 0x00,
            0x81, 0x00, 0x00, 0x03, 0xC0, 0x10, 0x20, 0x30, 0x40, 0xFF, 0xFF, 0x82,
        ];
        let image = image(&sent);
        let f = parse(&image).unwrap();
        assert_eq!(f.problems, []);
        assert_eq!((f.kind, f.name.as_str()), (TapeType::Machine, "AB"));
        assert_eq!(
            f.machine,
            Some(MachineHeader {
                reserved: [0; 4],
                start: 0x8100,
                length: 4
            })
        );
        assert_eq!(f.payload, [1, 2, 3, 4]);
        let h = f.machine.unwrap();
        assert_eq!(
            build(TapeType::Machine, "AB", None, Some(h), &[1, 2, 3, 4]).unwrap(),
            image
        );
    }

    #[test]
    fn basic_roundtrip_with_blocks_and_password() {
        let lines = super::super::basic::tokenize("10 REM ABCDEFGHIJKLMNOPQRSTUVWXYZ\n").unwrap();
        let mut long = Vec::new();
        for n in 1..=20u16 {
            long.extend(
                super::super::basic::tokenize(&format!("{n} PRINT \"0123456789\"\n")).unwrap(),
            );
        }
        for (payload, pw) in [(lines, None), (long, Some("SECRET"))] {
            let kind = if pw.is_some() {
                TapeType::BasicPassword
            } else {
                TapeType::Basic
            };
            let img = build(kind, "PROG", pw, None, &payload).unwrap();
            assert!(looks_like_tape(&img));
            let f = parse(&img).unwrap();
            assert_eq!(f.problems, [], "{f:?}");
            assert_eq!(
                (f.name.as_str(), f.password.as_deref(), f.trailing),
                ("PROG", pw, 0)
            );
            assert_eq!(f.payload, payload);
            // A flipped body byte is a checksum problem, not a silent change.
            let mut bad = img.clone();
            let n = bad.len();
            bad[n - 5] ^= 0x01;
            assert!(!parse(&bad).unwrap().problems.is_empty());
            let cut = parse(&img[..n - 2]).unwrap();
            assert!(cut.problems.contains(&TapeProblem::Truncated), "{cut:?}");
        }
    }

    /// The image of what the ROM sends: each byte nibble-swapped.
    fn image(sent: &[u8]) -> Vec<u8> {
        sent.iter().map(|&b| swap(b)).collect()
    }

    #[test]
    fn rom_writes_no_block_checksum_before_the_end() {
        // Calc-U-1403, breakpoint on TAPE_WRBYTE: CSAVE "B" of two 60-byte lines, and
        // CSAVE M "M";&8100,&8177 of 120 zero bytes. Both end FF FF cs right after
        // byte 120.
        let a55 = "A".repeat(55);
        let lines = super::super::basic::tokenize(&format!("10 REM{a55}\n20 REM{a55}\n")).unwrap();
        assert_eq!(lines.len(), 120);
        let mut sent = vec![0x07, 0, 0, 0, 0, 0, 0, 0x42, 0xF5, 0xA1];
        sent.extend(lines.iter().map(|&b| swap(b)));
        sent.extend([0xFF, 0xFF, 0xFA]);
        let img = image(&sent);
        assert_eq!(
            build(TapeType::Basic, "B", None, None, &lines).unwrap(),
            img
        );
        let f = parse(&img).unwrap();
        assert_eq!(
            (f.problems.as_slice(), f.payload.as_slice()),
            (&[][..], &lines[..])
        );

        let mut sent = vec![
            0x67, 0, 0, 0, 0, 0, 0, 0x4D, 0xF5, 0x52, 0, 0, 0, 0, 0x81, 0x00, 0x00, 0x77, 0x71,
        ];
        sent.extend([0; 120]);
        sent.extend([0xFF, 0xFF, 0xE1]);
        let img = image(&sent);
        let h = MachineHeader {
            reserved: [0; 4],
            start: 0x8100,
            length: 120,
        };
        assert_eq!(
            build(TapeType::Machine, "M", None, Some(h), &[0; 120]).unwrap(),
            img
        );
        let f = parse(&img).unwrap();
        assert_eq!((f.problems.as_slice(), f.payload.len()), (&[][..], 120));
        // 121 bytes: now a block checksum follows byte 120.
        let h = MachineHeader { length: 121, ..h };
        let img = build(TapeType::Machine, "M", None, Some(h), &[0; 121]).unwrap();
        assert_eq!(img.len(), 19 + 121 + 1 + 3);
        assert_eq!(parse(&img).unwrap().problems, []);
    }

    /// Every fixture the PC-1403 and PC-1360 ROMs made parses without a problem and
    /// builds back to the same bytes.
    #[test]
    fn rom_fixtures_parse_and_build_back() {
        let dirs = ["pc1403/wav", "pc1360/wav", "pc1250"]
            .map(|m| format!("{}/tests/fixtures/{m}", env!("CARGO_MANIFEST_DIR")));
        let mut seen = 0;
        for e in dirs.iter().flat_map(|d| std::fs::read_dir(d).unwrap()) {
            let path = e.unwrap().path();
            if path.extension().and_then(|x| x.to_str()) != Some("tap")
                || path.ends_with("two-files.tap")
            {
                continue;
            }
            let img = std::fs::read(&path).unwrap();
            let f = parse(&img).unwrap();
            assert_eq!(
                (f.problems.as_slice(), f.trailing),
                (&[][..], 0),
                "{path:?}"
            );
            let back = match f.kind {
                TapeType::Data => build_data(&f.name, &f.blocks),
                k => build_for(
                    f.series,
                    k,
                    &f.name,
                    f.password.as_deref(),
                    f.machine,
                    &f.payload,
                ),
            };
            assert_eq!(back.unwrap(), img, "{path:?}");
            seen += 1;
        }
        assert!(seen >= 25);
    }

    #[test]
    fn rom_data_blocks() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pc1403/wav/");
        let read = |n: &str| parse(&std::fs::read(format!("{dir}{n}.tap")).unwrap()).unwrap();
        // PRINT# "V";AB,CD$: two simple variables, DIM 1 = DIM 2 = 0.
        let f = read("print-simple");
        assert_eq!(f.kind, TapeType::Data);
        let labels: Vec<_> = f.blocks.iter().map(|b| b.label).collect();
        assert_eq!(labels, [[0, 11, 0, 0, 8], [0, 19, 0, 0, 16]]);
        // PRINT# "M";A,B$,C(*): two fixed-variable blocks, each with F0, then the array.
        let f = read("print-mixed");
        let shape: Vec<_> = f
            .blocks
            .iter()
            .map(|b| (b.is_fixed(), b.data.len(), b.end_code))
            .collect();
        assert_eq!(
            shape,
            [(true, 8, true), (true, 8, true), (false, 16, false)]
        );
        // DIM X$(2)*5: 15 data bytes, checksums after bytes 8 and 15.
        let f = read("print-array-str");
        assert_eq!(
            (f.blocks[0].label, f.blocks[0].data.len()),
            ([0, 18, 2, 0, 5], 15)
        );
        assert_eq!(
            f.blocks[0],
            DataBlock::array((2, 0), 5, f.blocks[0].data.clone())
        );
        assert_eq!(
            read("print-num").blocks,
            [DataBlock::fixed(read("print-num").blocks[0].data.clone())]
        );
    }

    #[test]
    fn names() {
        assert_eq!(
            encode_name(Series::New, "TEST", msg::block_name()).unwrap(),
            [0x00, 0x00, 0x00, 0x45, 0x35, 0x54, 0x45, 0x5F]
        );
        assert_eq!(
            decode_name(Series::New, &[0x00, 0x00, 0x00, 0x45, 0x35, 0x54, 0x45, 0x5F]),
            "TEST"
        );
        assert_eq!(decode_name(Series::New, &[0, 0, 0, 0, 0, 0, 0, 0x5F]), "");
        assert!(encode_name(Series::New, "TOOLONG8", msg::block_name()).is_err());
    }

    #[test]
    fn not_a_tape() {
        assert!(!looks_like_tape(&[0x00, 0x0A, 0x02, 0x41, 0x0D]));
        assert!(parse(b"70 not a tape").is_none());
    }
}
