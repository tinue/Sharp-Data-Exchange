//! The computers no emulator of ours runs whole, against their ROMs' own tokenizers: the
//! `*.lines.bin` fixtures are what the tokenizer made of the `*.bas` lines
//! (`tests/fixtures/make_rom_tokenizer.py`). sde must store the same bytes.

mod common;

use common::{assert_same, fixture};
use sharpdx::convert::{detokenize_payload, listing_warnings, tokenize_listing};
use sharpdx::keywords::*;
use sharpdx::{Device, LineEnding, SegmentMarker};

const MACHINES: [(&str, Device); 5] = [
    ("pc1450", Device::Pc1450),
    ("pc1350", Device::Pc1350),
    ("pc2500", Device::Pc2500),
    ("pc1425", Device::Pc1425),
    ("pc1475", Device::Pc1475),
];
const LISTINGS: [&str; 4] = ["keywords", "abbrev", "quirks", "program"];

fn tokenize(d: Device, listing: &[u8]) -> sharpdx::message::Result<Vec<u8>> {
    tokenize_listing(listing, d, None, false, SegmentMarker::Wire)
}

fn list(d: Device, lines: &[u8]) -> String {
    detokenize_payload(lines, d, LineEnding::Lf).unwrap()
}

/// The body of one line, without its end byte.
fn body(d: Device, src: &str) -> Vec<u8> {
    let b = tokenize(d, format!("10 {src}\n").as_bytes()).unwrap();
    b[3..b.len() - 1].to_vec()
}

#[test]
fn tokenize_matches_the_rom() {
    for (m, d) in MACHINES {
        for stem in LISTINGS {
            let got = tokenize(d, &fixture(&format!("{m}/{stem}.bas"))).unwrap();
            assert_same(&format!("{m}/{stem}"), &got, &fixture(&format!("{m}/{stem}.lines.bin")));
        }
    }
}

/// Every keyword, every abbreviation and everything else the ROM stored lists back to a line
/// that tokenizes to the same bytes.
#[test]
fn what_the_rom_stored_lists_back() {
    for (m, d) in MACHINES {
        for stem in LISTINGS {
            let lines = fixture(&format!("{m}/{stem}.lines.bin"));
            let text = list(d, &lines);
            assert_same(&format!("{m}/{stem}"), &tokenize(d, text.as_bytes()).unwrap(), &lines);
        }
        assert_eq!(list(d, &fixture(&format!("{m}/keywords.lines.bin"))).as_bytes(), fixture(&format!("{m}/keywords.bas")));
    }
}

/// The fixtures hold every keyword of the table, stored as its code.
#[test]
fn every_keyword_has_its_code() {
    let sets = [(PC1450_SET, 100), (PC1350_SET, 92), (PC2500_SET, 93), (PC1425_SET, 128), (PC1475_SET, 152)];
    for ((m, d), (set, size)) in MACHINES.into_iter().zip(sets) {
        assert_eq!((d.keyword_set().len(), set.len()), (size, size), "{m}");
        let typed = String::from_utf8(fixture(&format!("{m}/keywords.bas"))).unwrap();
        let typed: Vec<&str> = typed.lines().map(|l| l.split_once(' ').unwrap().1).collect();
        assert_eq!(typed, set.iter().map(|k| k.name).collect::<Vec<_>>(), "{m}");
        for k in set {
            let code = if k.len == 1 { vec![k.code as u8] } else { k.code.to_be_bytes().to_vec() };
            assert_eq!(body(d, k.name), code, "{m} {}", k.name);
        }
    }
}

/// Of the four with the PC-1403's line format only the PC-1425 has two-byte codes, and only the
/// PC-1350 insists on capitals.
#[test]
fn what_tells_the_four_apart() {
    let two_bytes = |set: &[Keyword]| set.iter().filter(|k| k.len == 2).count();
    assert_eq!([PC1450_SET, PC1350_SET, PC2500_SET, PC1425_SET].map(two_bytes), [0, 0, 0, 40]);
    for (_, d) in &MACHINES[..4] {
        let d = *d;
        assert_eq!(body(d, "OPEN$"), [0xEE]);
        let small = if d == Device::Pc1350 { b"print".to_vec() } else { vec![0xDE] };
        assert_eq!(body(d, "print"), small);
    }
    assert_eq!(body(Device::Pc2500, "TEST"), [0xB9]);
    assert_eq!(body(Device::Pc1425, "ERASE"), [0xEF, 0xC0]);
}

/// 80 bytes with the digits of the line number and the end mark, and not one more.
#[test]
fn the_pc1475_counts_the_digits_of_the_line_number() {
    let d = Device::Pc1475;
    assert_same("length", &tokenize(d, &fixture("pc1475/length.bas")).unwrap(), &fixture("pc1475/length.lines.bin"));
    let refused = String::from_utf8(fixture("pc1475/refused.bas")).unwrap();
    for line in refused.lines() {
        assert!(tokenize(d, line.as_bytes()).is_err(), "{line}");
    }
    assert_eq!(refused.lines().count(), 4);
}

/// The PC-1475's ROM makes `XOR` of `W OR`. sde does not, and names exactly the lines in which
/// the two differ.
#[test]
fn w_or_is_not_xor() {
    let d = Device::Pc1475;
    let typed = String::from_utf8(fixture("pc1475/wor.bas")).unwrap();
    let rom = fixture("pc1475/wor.lines.bin");
    let ours = tokenize(d, typed.as_bytes()).unwrap();
    let lines = |mut b: &[u8]| {
        let mut out = Vec::new();
        while !b.is_empty() {
            let (line, rest) = b.split_at(3 + b[2] as usize);
            out.push((u16::from_be_bytes([line[0], line[1]]), line[3..].to_vec()));
            b = rest;
        }
        out
    };
    let differ: Vec<u16> =
        lines(&rom).iter().zip(lines(&ours)).filter(|(r, o)| **r != *o).map(|(r, _)| r.0).collect();
    assert_eq!(differ, [10, 20, 40, 70, 80, 100, 110]);
    assert_eq!(sharpdx::pc1360::basic::read_as_xor(&typed), differ);
    assert_eq!(body(d, "PRINT W OR 1"), [0xFE, 0x60, b'W', 0xFE, 0xA2, b'1']);
    let xor = |src: &str, d| !listing_warnings(src.as_bytes(), d).is_empty();
    assert!(xor("10 A=W OR 1\n", d));
    assert!(!xor("10 A=(W) OR 1:PRINT \"W OR\":REM W OR\n", d));
    assert!(!xor("10 A=W OR 1\n", Device::Pc1360));
    // What the ROM stored lists as what it is.
    assert!(list(d, &rom).starts_with("10 PRINT XOR 1\n"));
}

/// Words with `$`, and which tapes and disk files are the PC-1475's.
#[test]
fn pc1475_and_pc1360_share_their_tapes() {
    use sharpdx::decide::{basic_devices, ce140f_computers};
    use sharpdx::pc1403::{disk::build_basic_for, tape::Series};
    let d = Device::Pc1475;
    for (src, want) in [("HEX$", vec![0xFE, 0xF2]), ("HEX $", vec![0xFE, 0xF2]), ("HE. $", vec![0xFE, 0x85, b'$'])] {
        assert_eq!(body(d, src), want, "{src}");
    }
    let of = |d, src: &str| basic_devices(Series::Pc1360, &tokenize(d, src.as_bytes()).unwrap());
    assert_eq!(of(d, "10 PRINT 1:GOTO 10\n"), [Device::Pc1360, d]);
    assert_eq!(of(d, "10 A=5 XOR 3\n"), [d]);
    assert_eq!(of(Device::Pc1360, "10 PSET (1,1)\n"), [Device::Pc1360]);
    // Small letters outside strings: the PC-1475 would have stored capitals.
    assert_eq!(of(Device::Pc1360, "10 a=1\n"), [Device::Pc1360]);
    let file = build_basic_for(Series::Pc1360, &tokenize(d, b"10 AUTO\n").unwrap());
    assert_eq!(ce140f_computers(&file), [d]);
}
