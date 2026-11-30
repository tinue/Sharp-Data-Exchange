//! PC-1403 tokenizer against the real ROM: the `*.ram.bin` fixtures are the program areas
//! Calc-U-1403 (PC-1403H ROM) stored after the matching `*.bas` lines were typed (see
//! `tests/fixtures/pc1403/README.md`). sde must store the same bytes.

use sharpdx::keywords::PC1403_SET;
use sharpdx::pc1403::basic::{detokenize_to_text, tokenize};
use sharpdx::LineEnding;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/pc1403/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// The program lines of a fixture's program area, without the `FF` markers.
fn ram_lines(stem: &str) -> Vec<u8> {
    let ram = fixture(&format!("{stem}.ram.bin"));
    assert_eq!((ram[0], ram[ram.len() - 1]), (0xFF, 0xFF), "{stem}: markers");
    ram[1..ram.len() - 1].to_vec()
}

fn assert_same(stem: &str, got: &[u8], want: &[u8]) {
    if got != want {
        let at = got.iter().zip(want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
        let from = at.saturating_sub(8);
        panic!(
            "{stem}: sde differs from the ROM at byte {at}\n  sde: {:02X?}\n  ROM: {:02X?}",
            &got[from..(at + 8).min(got.len())],
            &want[from..(at + 8).min(want.len())]
        );
    }
}

const TYPED: [&str; 4] = ["keywords", "abbrev", "quirks", "program"];

/// What `lowercase.keys` types (SML for lower case, the √ key, SHIFT EXP for π).
const LOWERCASE: &str = "10 A$=\"Ab\":b=1\n20 REMab\n30 print x\n40 A=√4\n50 A=π\n60 A$=\"√\"\n";

#[test]
fn tokenize_matches_the_rom() {
    for stem in TYPED {
        let bas = String::from_utf8(fixture(&format!("{stem}.bas"))).unwrap();
        assert_same(stem, &tokenize(&bas).unwrap(), &ram_lines(stem));
    }
    assert_same("lowercase", &tokenize(LOWERCASE).unwrap(), &ram_lines("lowercase"));
}

#[test]
fn detokenized_rom_programs_tokenize_back() {
    for stem in TYPED.into_iter().chain(["lowercase"]) {
        let lines = ram_lines(stem);
        let text = detokenize_to_text(&lines, LineEnding::Lf).unwrap();
        assert_same(stem, &tokenize(&text).unwrap(), &lines);
        // The listing is a fixed point.
        let again = detokenize_to_text(&tokenize(&text).unwrap(), LineEnding::Lf).unwrap();
        assert_eq!(again, text, "{stem}");
    }
}

#[test]
fn every_keyword_and_abbreviation_of_the_table() {
    let one = |src: &str| {
        let b = tokenize(&format!("10 {src}\n")).unwrap();
        b[3..b.len() - 1].to_vec()
    };
    for kw in PC1403_SET {
        let mut want = Vec::new();
        kw.write_to(&mut want);
        assert_eq!(one(kw.name), want, "{}", kw.name);
        assert_eq!(one(&kw.name.to_ascii_lowercase()), want, "{} in lower case", kw.name);
        if kw.abbrev != kw.name {
            // The table's abbreviation gives the keyword; one letter less gives another.
            assert_eq!(one(&format!("{}.", kw.abbrev)), want, "{}.", kw.abbrev);
            let shorter = &kw.abbrev[..kw.abbrev.len() - 1];
            if !shorter.is_empty() {
                assert_ne!(one(&format!("{shorter}.")), want, "{shorter}. should not be {}", kw.name);
            }
        } else if kw.name.len() > 1 {
            // No abbreviation: no prefix with a dot gives this keyword.
            for l in 1..kw.name.len() {
                assert_ne!(one(&format!("{}.", &kw.name[..l])), want, "{}.", &kw.name[..l]);
            }
        }
    }
}

/// Real `.tap` files (SharpManager-Updated examples, Apache 2.0; see the fixtures README).
#[test]
fn real_tap_files() {
    use sharpdx::pc1403::tape::{build, parse, TapeType};
    for stem in ["CHRONO", "TEST64", "TEST65"] {
        let img = fixture(&format!("tap/{stem}.tap"));
        let f = parse(&img).unwrap_or_else(|| panic!("{stem}: not recognised"));
        assert_eq!(f.problems, [], "{stem}");
        assert_eq!((f.kind, f.trailing), (TapeType::Basic, 0), "{stem}");
        // The listing it was made from, except that the PC tool that wrote these drops
        // the space after REM, which the ROM keeps (`50 REM PRINT  X` in quirks.bas).
        let bas = String::from_utf8(fixture(&format!("tap/{stem}.bas"))).unwrap();
        assert_same(stem, &tokenize(&bas.replace("REM ", "REM")).unwrap(), &f.payload);
        assert_ne!(tokenize(&bas).unwrap(), f.payload);
        // Written back byte for byte.
        assert_eq!(build(TapeType::Basic, &f.name, None, None, &f.payload).unwrap(), img, "{stem}");
    }
    assert_eq!(parse(&fixture("tap/CHRONO.tap")).unwrap().name, "CHRONO");
}
