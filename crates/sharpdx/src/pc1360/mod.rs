//! Sharp PC-1360 (and PC-1360K, PC-1365, PC-1365K): BASIC lines and the program files they
//! come in. The tape format is the PC-1403's ([`crate::pc1403::tape`]) with the IDs 72/73.

pub mod basic;

use anyhow::Result;

use crate::pc1403::tape::{self, Series, TapeType};

/// Tokenized BASIC lines as a PC-1360 `CSAVE` tape image (ID 72).
pub fn basic_tape(lines: &[u8], name: Option<&str>) -> Result<Vec<u8>> {
    tape::build_for(Series::Pc1360, TapeType::Basic, &crate::pc1403::tape_name(name), None, None, lines)
}

/// Headerless machine code as a `CSAVE M` tape image loading at `start`: the PC-1403's
/// (ID 76), which is the same on the PC-1360 (its ROM, bank 4 at 616B).
pub fn machine_tape(payload: &[u8], name: Option<&str>, start: u32, run: Option<u32>) -> Result<Vec<u8>> {
    crate::pc1403::machine_tape(payload, name, start, run)
        .map_err(|e| anyhow::anyhow!("{}", e.to_string().replace("PC-1403", "PC-1360")))
}
