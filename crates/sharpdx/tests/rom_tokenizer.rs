//! The computers no emulator of ours runs whole, against their ROMs' own tokenizers: the
//! `*.lines.bin` fixtures are what the tokenizer made of the `*.bas` lines
//! (`tests/fixtures/make_rom_tokenizer.py`). sde must store the same bytes.

mod common;

use common::{assert_same, fixture};
use sharpdx::convert::{detokenize_payload, tokenize_listing};
use sharpdx::keywords::*;
use sharpdx::{Device, LineEnding, SegmentMarker};

const MACHINES: [(&str, Device); 4] = [
    ("pc1450", Device::Pc1450),
    ("pc1350", Device::Pc1350),
    ("pc2500", Device::Pc2500),
    ("pc1425", Device::Pc1425),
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
    let sets = [(PC1450_SET, 100), (PC1350_SET, 92), (PC2500_SET, 93), (PC1425_SET, 128)];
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

/// Only the PC-1425 has two-byte codes, and only the PC-1350 insists on capitals.
#[test]
fn what_tells_the_four_apart() {
    let two_bytes = |set: &[Keyword]| set.iter().filter(|k| k.len == 2).count();
    assert_eq!([PC1450_SET, PC1350_SET, PC2500_SET, PC1425_SET].map(two_bytes), [0, 0, 0, 40]);
    for (_, d) in MACHINES {
        assert_eq!(body(d, "OPEN$"), [0xEE]);
        let small = if d == Device::Pc1350 { b"print".to_vec() } else { vec![0xDE] };
        assert_eq!(body(d, "print"), small);
    }
    assert_eq!(body(Device::Pc2500, "TEST"), [0xB9]);
    assert_eq!(body(Device::Pc1425, "ERASE"), [0xEF, 0xC0]);
}
