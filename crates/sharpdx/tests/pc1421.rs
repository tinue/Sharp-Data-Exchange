//! PC-1421 tokenizer against the real ROM: the `*.ram.bin` fixtures are the program areas
//! Calc-U-1403 (PC-1421 ROM) stored after the matching `*.bas` lines were typed (see
//! `tests/fixtures/pc1421/README.md`). sde must store the same bytes.

use sharpdx::convert::{convert_with, tokenize_listing};
use sharpdx::keywords::PC1421_SET;
use sharpdx::pc1403::basic::{detokenize_to_text_as, tokenize_as, Dialect};
use sharpdx::{Device, LineEnding, SegmentMarker};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/pc1421/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// The program lines of a fixture's program area, without the `FF` markers.
fn ram_lines(stem: &str) -> Vec<u8> {
    let ram = fixture(&format!("{stem}.ram.bin"));
    assert_eq!((ram[0], ram[ram.len() - 1]), (0xFF, 0xFF), "{stem}: markers");
    ram[1..ram.len() - 1].to_vec()
}

fn tokenize(src: &str) -> Vec<u8> {
    tokenize_as(Dialect::Pc1421, src).unwrap()
}

fn detokenize(lines: &[u8]) -> String {
    detokenize_to_text_as(Dialect::Pc1421, lines, LineEnding::Lf).unwrap()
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

const TYPED: [&str; 6] = ["keywords", "abbrev", "quirks", "program", "chars", "financial"];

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
        let text = detokenize(&lines);
        assert_same(stem, &tokenize(&text), &lines);
        assert_eq!(detokenize(&tokenize(&text)), text, "{stem}");
    }
}

/// How a listing spells what the PC-1421 prints: `n` and `i` in lower case, `DAYSI` and
/// `DAYSII` with the letter I (its printer prints the numerals Ⅰ and Ⅱ).
#[test]
fn financial_words_in_a_listing() {
    let body = |src: &str| {
        let b = tokenize(&format!("10 {src}\n"));
        b[3..b.len() - 1].to_vec()
    };
    assert_eq!(body("PRINT n,i"), [0xDE, 0x6E, b',', 0x69]);
    assert_eq!(body("PRINT N,I"), [0xDE, b'N', b',', b'I']);
    // Lower case within a word is a keyword or letters, as on the other machines.
    assert_eq!(body("print ni(1)"), [0xDE, 0xF8, b'(', b'1', b')']);
    assert_eq!(body("A=DAYSI(1,2)"), body("A=DAYSⅠ(1,2)"));
    assert_eq!(body("A=DAYSII(1,2)"), body("A=DAYSⅡ(1,2)"));
    assert_eq!(&body("A=DAYSII(1,2)")[..3], [b'A', b'=', 0xBF]);
    assert_eq!(&body("A=DAYSI(1,2)")[..3], [b'A', b'=', 0xBE]);
    assert_eq!(body("DAYSI I"), [0xBE, b'I']);
    assert_eq!(body("A$=\"n,i\""), [b'A', b'$', b'=', b'"', 0x6E, b',', 0x69, b'"']);
    assert!(tokenize_as(Dialect::Pc1421, "10 A$=\"a\"\n").is_err());
    assert!(tokenize_as(Dialect::Pc1421, "10 A=π\n").is_err());
    let text = detokenize(&ram_lines("financial"));
    assert!(text.contains("PRINT n*i;N*I;"), "{text}");
    assert!(text.contains("DAYSI(1.0186,3.1586)+DAYSII(1.0186"), "{text}");
    // The letter I is DAYSI's numeral only at the end of the word.
    assert_eq!(body("A=DAYSINTE 3"), [b'A', b'=', b'D', b'A', b'Y', 0xF7, b'3']);
    // On the PC-1401, lower case outside a string is upper case.
    assert_eq!(
        tokenize_as(Dialect::Pc1401, "10 PRINT n\n").unwrap(),
        tokenize_as(Dialect::Pc1401, "10 PRINT N\n").unwrap()
    );
}

/// 118 keywords, one byte each; `EF` is `FV`, not a prefix.
#[test]
fn the_table() {
    assert_eq!(PC1421_SET.len(), 118);
    assert!(PC1421_SET.iter().all(|k| k.len == 1));
    assert_eq!(detokenize(&[0x00, 0x0A, 0x02, 0xEF, 0x0D]), "10 FV\n");
}

#[test]
fn the_device_reads_and_writes_pc1403_tapes() {
    let src = b"10 n=12:PRINT PMT\n20 GOTO 10\n";
    let tap = tokenize_listing(src, Device::Pc1421, Some("P"), true, SegmentMarker::Wire).unwrap();
    let back = convert_with(&tap, Device::Pc1421, None, true, LineEnding::Lf, SegmentMarker::Wire)
        .unwrap();
    assert_eq!(back.device, Device::Pc1421);
    assert_eq!(String::from_utf8(back.bytes).unwrap(), "10 n=12:PRINT PMT\n20 GOTO 10\n");
}
