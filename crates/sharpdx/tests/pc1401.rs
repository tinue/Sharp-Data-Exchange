//! PC-1401 tokenizer against the real ROM: the `*.ram.bin` fixtures are the program areas
//! Calc-U-1403 (PC-1401 ROM) stored after the matching `*.bas` lines were typed (see
//! `tests/fixtures/pc1401/README.md`). sde must store the same bytes.

use sharpdx::convert::{convert_with, detokenize_payload, tokenize_listing};
use sharpdx::keywords::{PC1401_SET, PC1403_SET};
use sharpdx::pc1403::basic::{detokenize_to_text_as, tokenize_as, Dialect};
use sharpdx::{Device, LineEnding, SegmentMarker};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/pc1401/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// The program lines of a fixture's program area, without the `FF` markers.
fn ram_lines(stem: &str) -> Vec<u8> {
    let ram = fixture(&format!("{stem}.ram.bin"));
    assert_eq!(
        (ram[0], ram[ram.len() - 1]),
        (0xFF, 0xFF),
        "{stem}: markers"
    );
    ram[1..ram.len() - 1].to_vec()
}

fn tokenize(src: &str) -> Vec<u8> {
    tokenize_as(Dialect::Pc1401, src).unwrap()
}

fn assert_same(stem: &str, got: &[u8], want: &[u8]) {
    if got != want {
        let at = got
            .iter()
            .zip(want)
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(want.len()));
        let from = at.saturating_sub(8);
        panic!(
            "{stem}: sde differs from the ROM at byte {at}\n  sde: {:02X?}\n  ROM: {:02X?}",
            &got[from..(at + 8).min(got.len())],
            &want[from..(at + 8).min(want.len())]
        );
    }
}

const TYPED: [&str; 6] = [
    "keywords",
    "abbrev",
    "quirks",
    "program",
    "chars",
    "pc1403-words",
];

#[test]
fn tokenize_matches_the_rom() {
    for stem in TYPED {
        let bas = String::from_utf8(fixture(&format!("{stem}.bas"))).unwrap();
        assert_same(stem, &tokenize(&bas), &ram_lines(stem));
    }
}

#[test]
fn detokenized_rom_programs_tokenize_back() {
    for stem in TYPED {
        let lines = ram_lines(stem);
        let text = detokenize_to_text_as(Dialect::Pc1401, &lines, LineEnding::Lf).unwrap();
        assert_same(stem, &tokenize(&text), &lines);
        let again =
            detokenize_to_text_as(Dialect::Pc1401, &tokenize(&text), LineEnding::Lf).unwrap();
        assert_eq!(again, text, "{stem}");
    }
}

/// The PC-1401's keywords are the PC-1403's main table, in its order and with its codes
/// and abbreviations, without seven keywords and the `EF` table.
#[test]
fn the_table_is_the_pc1403_main_table_minus_its_own_keywords() {
    const PC1403_ONLY: [&str; 7] = ["MDF", "MERGE", "OPEN", "CLOSE", "SAVE", "LOAD", "CHAIN"];
    let main: Vec<_> = PC1403_SET
        .iter()
        .filter(|k| k.len == 1 && !PC1403_ONLY.contains(&k.name))
        .collect();
    assert_eq!(PC1401_SET.len(), 90);
    for (a, b) in PC1401_SET.iter().zip(main) {
        assert_eq!(
            (a.name, a.abbrev, a.code, a.len, a.kind),
            (b.name, b.abbrev, b.code, b.len, b.kind)
        );
    }
}

#[test]
fn characters() {
    let body = |src: &str| {
        let b = tokenize(&format!("10 {src}\n"));
        b[3..b.len() - 1].to_vec()
    };
    assert_eq!(
        body("A$=\"¥\\\""),
        [b'A', b'$', b'=', b'"', 0x5C, 0x5C, b'"']
    );
    assert!(tokenize_as(Dialect::Pc1401, "10 A$=\"a\"\n").is_err());
    assert!(tokenize_as(Dialect::Pc1401, "10 A$=\"♠\"\n").is_err());
    assert_eq!(
        detokenize_to_text_as(Dialect::Pc1401, &tokenize("10 A$=\"\\\"\n"), LineEnding::Lf)
            .unwrap(),
        "10 A$=\"¥\"\n"
    );
    // The PC-1403's second table is not the PC-1401's.
    assert!(detokenize_to_text_as(
        Dialect::Pc1401,
        &[0x00, 0x0A, 0x03, 0xEF, 0xA8, 0x0D],
        LineEnding::Lf
    )
    .is_err());
    assert!(detokenize_to_text_as(
        Dialect::Pc1401,
        &[0x00, 0x0A, 0x02, 0x80, 0x0D],
        LineEnding::Lf
    )
    .is_err());
}

#[test]
fn the_device_reads_and_writes_pc1403_tapes() {
    let src = b"10 PRINT \"A\"\n20 GOTO 10\n";
    let tap = tokenize_listing(src, Device::Pc1401, Some("P"), true, SegmentMarker::Wire).unwrap();
    assert_eq!(
        tap,
        tokenize_listing(src, Device::Pc1403, Some("P"), true, SegmentMarker::Wire).unwrap()
    );
    let back = convert_with(
        &tap,
        Device::Pc1401,
        None,
        true,
        LineEnding::Lf,
        SegmentMarker::Wire,
    )
    .unwrap();
    assert_eq!(back.device, Device::Pc1401);
    assert_eq!(back.bytes, src);
    let bare = tokenize_listing(src, Device::Pc1401, None, false, SegmentMarker::Wire).unwrap();
    assert_eq!(
        detokenize_payload(&bare, Device::Pc1401, LineEnding::Lf)
            .unwrap()
            .as_bytes(),
        src
    );
}
