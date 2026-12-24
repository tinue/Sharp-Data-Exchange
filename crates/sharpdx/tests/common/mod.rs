//! The ROM fixtures (`tests/fixtures/<machine>/`) and comparing sde with them.

/// A fixture by its path: `pc1460/program.bas`.
pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// The program lines of a fixture's program area, without the `FF` markers.
#[allow(dead_code)] // not every test file has such fixtures
pub fn ram_lines(machine: &str, stem: &str) -> Vec<u8> {
    let ram = fixture(&format!("{machine}/{stem}.ram.bin"));
    assert_eq!((ram[0], ram[ram.len() - 1]), (0xFF, 0xFF), "{machine}/{stem}: markers");
    ram[1..ram.len() - 1].to_vec()
}

pub fn assert_same(what: &str, got: &[u8], want: &[u8]) {
    if got != want {
        let at = got.iter().zip(want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
        let from = at.saturating_sub(8);
        panic!(
            "{what}: sde differs from the ROM at byte {at}\n  sde: {:02X?}\n  ROM: {:02X?}",
            &got[from..(at + 8).min(got.len())],
            &want[from..(at + 8).min(want.len())]
        );
    }
}
