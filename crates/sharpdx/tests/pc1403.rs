//! PC-1403 tokenizer against the real ROM: the `*.ram.bin` fixtures are the program areas
//! Calc-U-1403 (PC-1403H ROM) stored after the matching `*.bas` lines were typed (see
//! `tests/fixtures/pc1403/README.md`). sde must store the same bytes.

use sharpdx::keywords::PC1403_SET;
use sharpdx::pc1403::basic::{detokenize_to_text, tokenize};
use sharpdx::LineEnding;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/pc1403/{name}",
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

const TYPED: [&str; 4] = ["keywords", "abbrev", "quirks", "program"];

/// What `lowercase.keys` types (SML for lower case, the √ key, SHIFT EXP for π).
const LOWERCASE: &str = "10 A$=\"Ab\":b=1\n20 REMab\n30 print x\n40 A=√4\n50 A=π\n60 A$=\"√\"\n";

#[test]
fn tokenize_matches_the_rom() {
    for stem in TYPED {
        let bas = String::from_utf8(fixture(&format!("{stem}.bas"))).unwrap();
        assert_same(stem, &tokenize(&bas).unwrap(), &ram_lines(stem));
    }
    assert_same(
        "lowercase",
        &tokenize(LOWERCASE).unwrap(),
        &ram_lines("lowercase"),
    );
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
        assert_eq!(
            one(&kw.name.to_ascii_lowercase()),
            want,
            "{} in lower case",
            kw.name
        );
        if kw.abbrev != kw.name {
            // The table's abbreviation gives the keyword; one letter less gives another.
            assert_eq!(one(&format!("{}.", kw.abbrev)), want, "{}.", kw.abbrev);
            let shorter = &kw.abbrev[..kw.abbrev.len() - 1];
            if !shorter.is_empty() {
                assert_ne!(
                    one(&format!("{shorter}.")),
                    want,
                    "{shorter}. should not be {}",
                    kw.name
                );
            }
        } else if kw.name.len() > 1 {
            // No abbreviation: no prefix with a dot gives this keyword.
            for l in 1..kw.name.len() {
                assert_ne!(
                    one(&format!("{}.", &kw.name[..l])),
                    want,
                    "{}.",
                    &kw.name[..l]
                );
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
        assert_same(
            stem,
            &tokenize(&bas.replace("REM ", "REM")).unwrap(),
            &f.payload,
        );
        assert_ne!(tokenize(&bas).unwrap(), f.payload);
        // Written back byte for byte.
        assert_eq!(
            build(TapeType::Basic, &f.name, None, None, &f.payload).unwrap(),
            img,
            "{stem}"
        );
    }
    assert_eq!(parse(&fixture("tap/CHRONO.tap")).unwrap().name, "CHRONO");
}

/// The files of a `.tap` that holds several, one after the other.
fn split_taps(mut img: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    while !img.is_empty() {
        let f = sharpdx::pc1403::tape::parse(img).expect("a tape image");
        let used = img.len() - f.trailing;
        out.push(img[..used].to_vec());
        img = &img[used..];
    }
    out
}

/// Every recording the ROM made in the emulator decodes to exactly the bytes the ROM
/// sent (`.tap`, read at its byte writer), and nothing else is on it.
#[test]
fn rom_recordings_decode_to_the_rom_bytes() {
    use sharpdx::wav::{decode, to_image, TapeFormat};
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pc1403/wav");
    let mut seen = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("wav") {
            continue;
        }
        let r = decode(&std::fs::read(&p).unwrap()).unwrap();
        assert!(r.issues.is_empty(), "{p:?}: {:?}", r.issues);
        assert!(
            r.files.iter().all(|f| f.format == TapeFormat::Pc1403Ce126p),
            "{p:?}"
        );
        let got: Vec<Vec<u8>> = r.files.iter().map(|f| to_image(f).unwrap()).collect();
        assert_eq!(
            got,
            split_taps(&std::fs::read(p.with_extension("tap")).unwrap()),
            "{p:?}"
        );
        seen += 1;
    }
    assert!(seen >= 12);
}

/// A real PC-1403H + CE-126P recording (about −26 dBFS) decodes with every checksum right.
#[test]
fn real_recording_decodes() {
    let r = sharpdx::wav::decode(&fixture("wav/real/cal-csave.wav")).unwrap();
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    assert_eq!(r.files.len(), 1);
    let f = &r.files[0];
    assert_eq!(
        (f.name.as_str(), f.kind),
        ("CAL", sharpdx::wav::TapeKind::Basic)
    );
    let text = detokenize_to_text(&f.payload, LineEnding::Lf).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 20);
    assert_eq!(lines[0], "10 REMCE-126P CHARACTER TABLE, PC-1403");
    assert_eq!(lines[19], "550 DATA 82,55,120,74,123,55,120,74,19,55");
}

/// Writes every fixture tape as sde encodes it into `$SDE_PC1403_ENCODED`, for
/// `make_wav_fixtures.py --check` to load on the ROM in Calc-U-1403.
#[test]
#[ignore]
fn write_encoded_fixture_tapes() {
    use sharpdx::wav::{encode, from_image, EncodeOptions};
    let out =
        std::path::PathBuf::from(std::env::var("SDE_PC1403_ENCODED").expect("SDE_PC1403_ENCODED"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pc1403/wav");
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("tap") {
            continue;
        }
        let files: Vec<_> = split_taps(&std::fs::read(&p).unwrap())
            .iter()
            .map(|t| from_image(t, None).unwrap())
            .collect();
        let wav = encode(&files, &EncodeOptions::default()).unwrap();
        std::fs::write(out.join(p.with_extension("wav").file_name().unwrap()), wav).unwrap();
    }
}
