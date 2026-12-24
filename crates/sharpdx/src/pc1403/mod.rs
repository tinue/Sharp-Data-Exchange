//! Sharp PC-1403 / PC-1403H (SC61860): BASIC lines and the program files they come in.

pub mod basic;
pub mod disk;
pub mod tape;

use crate::bail;
use crate::message::{msg, Result};

/// The name for a tape header from a caller's name (e.g. a file stem): upper case, at
/// most 7 characters; `""` for none.
pub fn tape_name(name: Option<&str>) -> String {
    name.unwrap_or("")
        .chars()
        .take(7)
        .collect::<String>()
        .to_uppercase()
}

/// Tokenized BASIC lines as a `CSAVE` tape image.
pub fn basic_tape(lines: &[u8], name: Option<&str>) -> Result<Vec<u8>> {
    basic_tape_for(tape::Series::New, lines, name)
}

/// [`basic_tape`] with `series`' ID: 70 (PC-1403, PC-1401), 72 (PC-1360) or 20 (PC-125x).
pub fn basic_tape_for(series: tape::Series, lines: &[u8], name: Option<&str>) -> Result<Vec<u8>> {
    tape::build_for(series, tape::TapeType::Basic, &tape_name(name), None, None, lines)
}

/// Whether `data` is bare program lines in the token format of one of `series`' computers.
pub fn is_bare_program_for(series: tape::Series, data: &[u8]) -> bool {
    match series {
        tape::Series::New => basic::is_bare_program(data),
        _ => crate::decide::COMPUTERS
            .into_iter()
            .any(|d| d.tape_series() == Some(series) && crate::decide::bare_lines_fit(data, d)),
    }
}

/// Headerless machine code as a `CSAVE M` tape image loading at `start`. The header's
/// four unsettled bytes are written as `00` (see [`tape::MachineHeader::reserved`]). The
/// tape format has no run address. The file (ID 76) is the same on the PC-1360 (its ROM,
/// bank 4 at 616B).
pub fn machine_tape(
    payload: &[u8],
    name: Option<&str>,
    start: u32,
    run: Option<u32>,
) -> Result<Vec<u8>> {
    machine_tape_for(tape::Series::New, payload, name, start, run)
}

/// [`machine_tape`] for `series`' computers: the old series has its own ID and body.
pub fn machine_tape_for(
    series: tape::Series,
    payload: &[u8],
    name: Option<&str>,
    start: u32,
    run: Option<u32>,
) -> Result<Vec<u8>> {
    if run.is_some() {
        bail!(msg::tape_no_run_address());
    }
    if start > 0xFFFF {
        bail!(msg::machine_start_range(start));
    }
    if start as usize + payload.len() > 0x1_0000 {
        bail!(msg::machine_past_end(payload.len(), start));
    }
    let header = tape::MachineHeader {
        reserved: [0; 4],
        start: start as u16,
        length: payload.len(),
    };
    tape::build_for(
        series,
        tape::TapeType::Machine,
        &tape_name(name),
        None,
        Some(header),
        payload,
    )
}
