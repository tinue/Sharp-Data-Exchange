//! The PC-1460 and PC-1261 tokenizers against the real ROMs: the `*.ram.bin` fixtures are the
//! program areas the machines stored in Calc-U's harness after the matching `*.bas` lines were
//! typed (see `tests/fixtures/pc1460/README.md`). sde must store the same bytes.

use sharpdx::config::ALIASES;
use sharpdx::convert::{convert_with, tokenize_listing};
use sharpdx::decide::{computer_from_key, computer_of_machine, new_series_basic_devices};
use sharpdx::keywords::{PC1261_SET, PC1403_SET, PC1460_SET};
use sharpdx::pc1403::basic::{detokenize_to_text_as, tokenize_as, Dialect};
use sharpdx::{Device, LineEnding, SegmentMarker};

const MACHINES: [(&str, Dialect, Device); 2] = [
    ("pc1460", Dialect::Pc1460, Device::Pc1460),
    ("pc1261", Dialect::Pc1261, Device::Pc1261),
];
const TYPED: [&str; 4] = ["keywords", "abbrev", "quirks", "program"];

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn listing(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

/// The program lines of a fixture's program area, without the `FF` markers.
fn ram_lines(machine: &str, stem: &str) -> Vec<u8> {
    let ram = fixture(&format!("{machine}/{stem}.ram.bin"));
    assert_eq!((ram[0], ram[ram.len() - 1]), (0xFF, 0xFF), "{machine}/{stem}: markers");
    ram[1..ram.len() - 1].to_vec()
}

fn assert_same(what: &str, got: &[u8], want: &[u8]) {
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

/// The body of one line.
fn body(d: Dialect, src: &str) -> Vec<u8> {
    let b = tokenize_as(d, &format!("10 {src}\n")).unwrap();
    b[3..b.len() - 1].to_vec()
}

#[test]
fn tokenize_matches_the_rom() {
    for (m, d, _) in MACHINES {
        for stem in TYPED {
            let got = tokenize_as(d, &listing(&format!("{m}/{stem}.bas"))).unwrap();
            assert_same(&format!("{m}/{stem}"), &got, &ram_lines(m, stem));
        }
        // The comment above each key sequence is the listing it types.
        let typed: String = listing(&format!("{m}/lowercase.keys"))
            .lines()
            .filter_map(|l| l.strip_prefix("# "))
            .map(|l| format!("{}\n", l.split("  (").next().unwrap().trim_end()))
            .collect();
        assert_same(&format!("{m}/lowercase"), &tokenize_as(d, &typed).unwrap(), &ram_lines(m, "lowercase"));
    }
}

#[test]
fn detokenized_rom_programs_tokenize_back() {
    for (m, d, _) in MACHINES {
        for stem in TYPED.into_iter().chain(["lowercase"]) {
            let lines = ram_lines(m, stem);
            let text = detokenize_to_text_as(d, &lines, LineEnding::Lf).unwrap();
            assert_same(&format!("{m}/{stem}"), &tokenize_as(d, &text).unwrap(), &lines);
        }
    }
}

#[test]
fn the_tables() {
    assert_eq!((PC1460_SET.len(), PC1261_SET.len()), (131, 80));
    assert_eq!(PC1460_SET.iter().filter(|k| k.len == 2).count(), 30);
    assert!(PC1261_SET.iter().all(|k| k.len == 1));
    // The PC-1460 has every PC-1403 keyword with its code.
    for k in PC1403_SET {
        assert!(PC1460_SET.iter().any(|n| (n.name, n.code) == (k.name, k.code)), "{}", k.name);
    }
}

/// `OPEN$` and `MEM#` stand behind `OPEN` and `MEM` in their tables: the character behind the
/// shorter word makes the longer one, past blanks only after the whole word.
#[test]
fn joined_keywords() {
    let p60 = |s: &str| body(Dialect::Pc1460, s);
    for s in ["OPEN$", "OP.$", "open$", "O P E N$", "OPEN $"] {
        assert_eq!(p60(s), [0xEE], "{s}");
    }
    assert_eq!(p60("OP. $"), [0xBB, b'$']);
    assert_eq!(p60("OPEN"), [0xBB]);
    assert_eq!((p60("TE."), p60("TEN"), p60("TEXT")), (vec![0xED], vec![0x86], vec![0xED]));
    let p61 = |s: &str| body(Dialect::Pc1261, s);
    for s in ["MEM#", "M.#", "ME.#", "MEM #"] {
        assert_eq!(p61(s), [0xBA], "{s}");
    }
    assert_eq!(p61("M. #"), [0xAF, b'#']);
    assert_eq!((p61("PO."), p61("POKE")), (vec![0xCD], vec![0xCD]));
    // Only on their own machine.
    assert_eq!(body(Dialect::Pc1403, "OPEN$"), [0xBB, b'$']);
    assert_eq!(p60("MEM#"), [0xAF, b'#']);
    for (d, line) in [
        (Dialect::Pc1460, "10 A$=OPEN$ :TEXT :TEN 2\n"),
        (Dialect::Pc1261, "10 PRINT MEM#:POKE 1,2\n"),
        (Dialect::Pc1460, "10 OP. $:A$=OPEN$\n"),
        (Dialect::Pc1261, "10 M. #:A=MEM#\n"),
    ] {
        let bytes = tokenize_as(d, line).unwrap();
        let text = detokenize_to_text_as(d, &bytes, LineEnding::Lf).unwrap();
        assert_eq!(tokenize_as(d, &text).unwrap(), bytes, "{text}");
        assert!(text.contains("OPEN$") || text.contains("MEM#"), "{text}");
    }
}

#[test]
fn characters() {
    let ok = |d, c: &str| tokenize_as(d, &format!("10 A$=\"{c}\"\n")).is_ok();
    assert!(ok(Dialect::Pc1460, "a~♠π√\\"));
    assert!(ok(Dialect::Pc1261, "az¥π√\\"));
    for c in ["♠", "~", "{", "`"] {
        assert!(!ok(Dialect::Pc1261, c), "{c}");
    }
}

/// The PC-1261 keeps small letters outside strings as they are typed, and the program stops
/// there (ERROR 9). sde stores capitals, as for every machine, and lists what a tape holds.
#[test]
fn small_letters_outside_strings_on_the_pc1261() {
    let rom = ram_lines("pc1261", "small");
    let text = detokenize_to_text_as(Dialect::Pc1261, &rom, LineEnding::Lf).unwrap();
    assert_eq!(text, "10 b=1\n20 printx\n");
    assert_eq!(body(Dialect::Pc1261, "b=1"), *b"B=1");
    assert_eq!(body(Dialect::Pc1261, "print x"), [0xDE, b'X']);
}

/// Text to a tape image and back, and which computers the tape is for.
#[test]
fn a_program_survives_the_tape() {
    for (m, d, device) in MACHINES {
        let src = detokenize_to_text_as(d, &ram_lines(m, "program"), LineEnding::Lf).unwrap();
        let wire = SegmentMarker::Wire;
        let tap = tokenize_listing(src.as_bytes(), device, Some("P"), true, wire).unwrap();
        assert_eq!(tap[0], 0x70);
        let back = convert_with(&tap, device, None, true, LineEnding::Lf, wire).unwrap();
        assert_eq!(back.device, device);
        assert_eq!(String::from_utf8(back.bytes).unwrap(), src);
        // The PC-1421 may read its codes as other words, but comes after it.
        assert_eq!(new_series_basic_devices(&ram_lines(m, "program"))[0], device);
    }
    // Common words: the whole family, in the order of the setting `device`.
    let common = tokenize_as(Dialect::Pc1403, "10 PRINT \"HI\":GOTO 10\n").unwrap();
    let family = [Device::Pc1403, Device::Pc1401, Device::Pc1460, Device::Pc1261, Device::Pc1421];
    assert_eq!(new_series_basic_devices(&common), family);
    // CLS is BGNON on the PC-1421; its own `n` and PMT are on no other machine.
    let of = |d, src: &str| new_series_basic_devices(&tokenize_as(d, src).unwrap());
    assert_eq!(of(Dialect::Pc1261, "10 CLS\n"), [Device::Pc1261, Device::Pc1421]);
    assert_eq!(of(Dialect::Pc1421, "10 n=12:PRINT PMT\n"), [Device::Pc1421]);
}

/// An alias is its main name everywhere: `-d` and the setting `device` take it, and so does
/// `.machine`.
#[test]
fn aliases() {
    for (alias, name) in [
        ("pc1261", ["pc1260", "pc1262"].as_slice()),
        ("pc1401", &["pc1402", "el5500ii"]),
        ("pc1403", &["pc1403h", "el5500iii"]),
        ("pc1421", &["el5510"]),
        ("pc1460", &[]),
    ]
    .map(|(name, aliases)| (aliases, name))
    {
        let of: Vec<&str> = ALIASES.iter().filter(|(_, of)| *of == name).map(|(a, _)| *a).collect();
        assert_eq!(of.len(), alias.len(), "{name}: {of:?}");
        for a in alias {
            assert!(of.contains(a), "{a}");
            assert!(computer_from_key(a).is_some());
            assert_eq!(computer_from_key(a), computer_from_key(name), "{a}");
            assert_eq!(computer_of_machine(a), computer_of_machine(name), "{a}");
        }
    }
    assert_eq!(computer_of_machine("pc1600emul"), None);
}
