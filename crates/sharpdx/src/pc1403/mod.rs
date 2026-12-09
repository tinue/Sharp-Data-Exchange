//! Sharp PC-1403 / PC-1403H (SC61860): BASIC lines and the program files they come in.

pub mod basic;
pub mod disk;
pub mod tape;

use anyhow::{bail, Result};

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
    tape::build(tape::TapeType::Basic, &tape_name(name), None, None, lines)
}

/// Headerless machine code as a `CSAVE M` tape image loading at `start`. The header's
/// four unsettled bytes are written as `00` (see [`tape::MachineHeader::reserved`]). The
/// PC-1403 tape format has no run address.
pub fn machine_tape(
    payload: &[u8],
    name: Option<&str>,
    start: u32,
    run: Option<u32>,
) -> Result<Vec<u8>> {
    if run.is_some() {
        bail!("a PC-1403 tape file has no run address (CSAVE M saves only the start address and length)");
    }
    if start > 0xFFFF {
        bail!("start address {start:#X} does not fit in 16 bits (PC-1403 address)");
    }
    if start as usize + payload.len() > 0x1_0000 {
        bail!("{} bytes from {start:#06X} run past FFFF", payload.len());
    }
    let header = tape::MachineHeader {
        reserved: [0; 4],
        start: start as u16,
        length: payload.len(),
    };
    tape::build(
        tape::TapeType::Machine,
        &tape_name(name),
        None,
        Some(header),
        payload,
    )
}
