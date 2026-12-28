//! The computers no emulator of ours runs whole, against their ROMs' own tokenizers: the
//! `*.lines.bin` fixtures are what the tokenizer made of the `*.bas` lines
//! (`tests/fixtures/make_rom_tokenizer.py`). sde must store the same bytes. Also the PC-1600's line
//! numbers, typed into the emulator (`make_pc1600.py`).

mod common;

use common::{assert_same, fixture};
use sharpdx::convert::{detokenize_payload, listing_warnings, tokenize_listing};
use sharpdx::keywords::*;
use sharpdx::{Device, LineEnding, SegmentMarker};

const MACHINES: [(&str, Device); 7] = [
    ("pc1450", Device::Pc1450),
    ("pc1350", Device::Pc1350),
    ("pc2500", Device::Pc2500),
    ("pc1425", Device::Pc1425),
    ("pc1475", Device::Pc1475),
    ("pc1250", Device::Pc1250),
    ("pc1245", Device::Pc1245),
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
    // The line number, and but for the old series a length.
    let start = if d.is_old_series() { 2 } else { 3 };
    b[start..b.len() - 1].to_vec()
}

/// The PC-1600 stores a constant line number in binary and keeps the digits of a calculated one.
#[test]
fn line_numbers_of_the_pc1600() {
    let lines = fixture("pc1600/line-numbers.lines.bin");
    assert_same("typed", &tokenize(Device::Pc1600, &fixture("pc1600/line-numbers.bas")).unwrap(), &lines);
    let text = list(Device::Pc1600, &lines);
    assert_same("listed", &tokenize(Device::Pc1600, text.as_bytes()).unwrap(), &lines);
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
        // windows: ok, only opens a fixture
        assert_eq!(list(d, &fixture(&format!("{m}/keywords.lines.bin"))).as_bytes(), fixture(&format!("{m}/keywords.bas")));
    }
}

/// The fixtures hold every keyword of the table, stored as its code.
#[test]
fn every_keyword_has_its_code() {
    let sets = [
        (PC1450_SET, 100),
        (PC1350_SET, 92),
        (PC2500_SET, 93),
        (PC1425_SET, 128),
        (PC1475_SET, 152),
        (PC1250_SET, 85),
        (PC1245_SET, 84),
    ];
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

/// The PC-1252 and PC-1253 have no tokenizer to compare with: the PC-1250's codes, without `ERROR`.
#[test]
fn the_pc1253_has_the_pc1250s_codes() {
    let d = Device::Pc1253;
    assert_eq!((d.keyword_set().len(), PC1253_SET.len()), (84, 84));
    for k in PC1250_SET {
        let known = PC1253_SET.iter().any(|x| x.name == k.name);
        assert_eq!(known, k.name != "ERROR", "{}", k.name);
        if known {
            assert_eq!(body(d, k.name), body(Device::Pc1250, k.name), "{}", k.name);
            let abbrev = PC1253_SET.iter().find(|x| x.name == k.name).unwrap().abbrev;
            if !abbrev.is_empty() && abbrev != k.name {
                assert_eq!(body(d, &format!("{abbrev}.")), [k.code as u8], "{abbrev}.");
            }
        }
    }
    assert_eq!(list(d, &tokenize(d, b"10 SETCOM\n").unwrap()), "10 SETCOM\n");
}

/// The tapes of the PC-1250's ROM: found, listed, renamed, and through a recording unchanged.
#[test]
fn old_series_tapes() {
    use sharpdx::detect::{detect, Content};
    use sharpdx::info::{classify, FileKind};
    use sharpdx::wav::{decode, encode, from_image, to_image, EncodeOptions};
    let old = [Device::Pc1250, Device::Pc1245, Device::Pc1253];
    for (stem, content, kind) in [
        ("csave", Content::Pc1250Basic, FileKind::BasicPc1250),
        ("csave-password", Content::Pc1250Basic, FileKind::BasicPc1250),
        ("csave-80", Content::Pc1250Basic, FileKind::BasicPc1250),
        ("csave-24", Content::Pc1250Basic, FileKind::BasicPc1250),
        ("csave-m", Content::Pc1250Machine, FileKind::MlSc61860),
    ] {
        let tap = fixture(&format!("pc1250/{stem}.tap"));
        assert_eq!((detect(&tap), classify(&tap).kind), (content, kind), "{stem}");
        let f = from_image(&tap, None).unwrap();
        assert!(!f.devices().is_empty() && f.devices().iter().all(|d| old.contains(d)), "{stem}");
        let r = decode(&encode(&[f], &EncodeOptions::default()).unwrap()).unwrap();
        assert!(r.issues.is_empty(), "{stem}: {:?}", r.issues);
        assert_eq!(to_image(&r.files[0]).unwrap(), tap, "{stem}");
        assert_eq!(r.files[0].describe_tape(), "PC-1250 (CE-126P)");
        let renamed = from_image(&tap, Some("other")).unwrap();
        assert_eq!((from_image(&to_image(&renamed).unwrap(), None).unwrap().name.as_str(), tap.len()), ("OTHER", renamed.header.len()));
        // One wrong byte, or a missing one, is not read as a sound file.
        let mut bad = tap.clone();
        bad[30] ^= 0x10;
        assert!(from_image(&bad, None).is_err(), "{stem}");
        assert!(from_image(&tap[..tap.len() - 1], None).is_err(), "{stem}");
    }
}

/// A listing becomes the tape the ROM wrote from the same program.
#[test]
fn a_listing_becomes_the_roms_tape() {
    let tap = fixture("pc1250/csave.tap");
    let f = sharpdx::pc1403::tape::read(&tap).unwrap();
    let text = list(Device::Pc1250, &f.payload);
    let ours = tokenize_listing(text.as_bytes(), Device::Pc1250, Some(&f.name), true, SegmentMarker::Wire).unwrap();
    assert_same("csave", &ours, &tap);
}

/// `PRINT#`: the blocks of the new series behind the ID 24, in the ROM's framing.
#[test]
fn old_series_data() {
    use sharpdx::pc1403::tape::{build_data_for, read, DataBlock, Series, TapeType};
    use sharpdx::wav::{decode, encode, from_image, to_image, EncodeOptions};
    let blocks = [DataBlock::fixed(vec![0x12; 16]), DataBlock::array((3, 0), 8, vec![7; 32]), DataBlock::array((2, 0), 3, vec![9; 9])];
    let tap = build_data_for(Series::Old, "DATA", &blocks).unwrap();
    // The ID, the name, and the label of the fixed variables with its checksum (ROM 77D2).
    assert_eq!((tap[0], &tap[10..16]), (0x24, &[0xEF, 0, 0, 0, 0, 0x1D][..]));
    let f = read(&tap).unwrap();
    assert_eq!((f.kind, f.series, f.name.as_str(), &f.blocks[..]), (TapeType::Data, Series::Old, "DATA", &blocks[..]));
    let wav = encode(&[from_image(&tap, None).unwrap()], &EncodeOptions::default()).unwrap();
    let r = decode(&wav).unwrap();
    assert_eq!((r.issues.len(), to_image(&r.files[0]).unwrap()), (0, tap));
}

/// What tells the three apart, and which files are theirs.
#[test]
fn old_series_computers() {
    use sharpdx::decide::{basic_devices, computer_from_key, kind_of, COMPUTERS};
    use sharpdx::pc1403::tape::Series;
    let of = |src: &str| basic_devices(Series::Old, &tokenize(Device::Pc1250, src.as_bytes()).unwrap());
    assert_eq!(of("10 PRINT 1\n"), [Device::Pc1250, Device::Pc1245, Device::Pc1253]);
    assert_eq!(of("10 SETCOM\n"), [Device::Pc1250, Device::Pc1253]);
    assert_eq!(of("10 ON ERROR GOTO 5\n"), [Device::Pc1250, Device::Pc1245]);
    for (name, d) in [("pc1251", Device::Pc1250), ("pc1255", Device::Pc1250), ("pc1250a", Device::Pc1250), ("pc1252", Device::Pc1253)] {
        assert_eq!(computer_from_key(name), Some(d));
    }
    let config = sharpdx::config::Config::from_text("");
    let lines = fixture("pc1250/program.lines.bin");
    let kind = kind_of(Some(std::path::Path::new("p.img")), &lines, &config);
    assert!(kind.bare_basic);
    let fit = sharpdx::decide::computers_that_fit(&kind, &lines, &config).unwrap();
    assert!(!fit.is_empty() && fit.iter().all(|d| d.is_old_series()), "{fit:?}");
    assert!(COMPUTERS.iter().filter(|d| d.is_old_series()).all(|d| !d.has_disk_drive()));
}

/// A number typed with the letter E is stored that way, and warned about.
#[test]
fn letter_exponents_are_warned_about() {
    let warns = |src: &str, d| listing_warnings(src.as_bytes(), d).len();
    assert_eq!(warns("10 A=1E5\n", Device::Pc1250), 1);
    assert_eq!(warns("10 A=1ᴇ5\n", Device::Pc1250), 0);
    assert_eq!(warns("10 A=1E5\n", Device::Pc1403), 0);
}

/// A file of a format that only a few computers share is taken for the first of them when the
/// setting `device` names none.
#[test]
fn a_setting_without_them_leaves_the_first() {
    use sharpdx::decide::{decide_device, kind_of, COMPUTERS};
    let tape = |d, src: &[u8]| tokenize_listing(src, d, Some("A"), true, SegmentMarker::Wire).unwrap();
    let decided = |setting: &str, file: &[u8]| {
        let c = sharpdx::config::Config::from_text(setting);
        decide_device(&kind_of(None, file, &c), file, None, &[], &COMPUTERS, &[], &c).unwrap().device
    };
    let old = tape(Device::Pc1250, b"10 PRINT 1\n");
    let fe = tape(Device::Pc1360, b"10 PRINT 1\n");
    let without = "device = pc1403, pc1500\n";
    assert_eq!((decided(without, &old), decided(without, &fe)), (Device::Pc1250, Device::Pc1360));
    let bare = tokenize(Device::Pc1360, b"10 PRINT 1\n").unwrap();
    assert_eq!(decided(without, &bare), Device::Pc1360);
    assert_eq!(decided(without, &tokenize(Device::Pc1250, b"10 PRINT 1\n").unwrap()), Device::Pc1250);
    let with = "device = pc1245, pc1475\n";
    assert_eq!((decided(with, &old), decided(with, &fe)), (Device::Pc1245, Device::Pc1475));
}
