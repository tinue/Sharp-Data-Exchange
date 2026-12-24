//! The PC-1360 tokenizer and de-tokenizer against the real ROM: every fixture in
//! `tests/fixtures/pc1360/` was made by the PC-1360 ROM in Calc-U-1403 (see its README).

use sharpdx::pc1360::basic::{detokenize_to_text, rom_listing, tokenize};
use sharpdx::LineEnding;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pc1360/");

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{DIR}{name}")).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The program lines of a `.ram.bin` (without the two `FF` markers).
fn lines(stem: &str) -> Vec<u8> {
    let ram = fixture(&format!("{stem}.ram.bin"));
    assert_eq!((ram[0], ram[ram.len() - 1]), (0xFF, 0xFF), "{stem}");
    ram[1..ram.len() - 1].to_vec()
}

const TYPED: [&str; 6] = ["keywords", "abbrev", "quirks", "program", "chars", "kanji"];
const ALL: [&str; 7] = ["keywords", "abbrev", "quirks", "program", "chars", "kanji", "lowercase"];

#[test]
fn tokenizes_as_the_rom() {
    for stem in TYPED {
        let src = String::from_utf8(fixture(&format!("{stem}.bas"))).unwrap();
        let ours = tokenize(&src).unwrap();
        let rom = lines(stem);
        if ours != rom {
            let rom_text = detokenize_to_text(&rom, LineEnding::Lf).unwrap();
            let our_text = detokenize_to_text(&ours, LineEnding::Lf).unwrap();
            for (r, o) in rom_text.lines().zip(our_text.lines()) {
                assert_eq!(o, r, "{stem}: first differing line");
            }
            panic!("{stem}: {} bytes from the ROM, {} from sde", rom.len(), ours.len());
        }
    }
}

#[test]
fn lists_as_the_rom() {
    for stem in ALL {
        let rom = fixture(&format!("{stem}.lst"));
        let ours = rom_listing(&lines(stem)).unwrap();
        assert_eq!(String::from_utf8_lossy(&ours), String::from_utf8_lossy(&rom), "{stem}");
    }
}

#[test]
fn listings_tokenize_back() {
    for stem in ALL {
        let rom = lines(stem);
        let text = detokenize_to_text(&rom, LineEnding::Lf).unwrap();
        assert_eq!(tokenize(&text).unwrap(), rom, "{stem}:\n{text}");
    }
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

/// The tape images sde writes are the bytes the ROM sent to its tape writer: a listing
/// tokenized and saved with `CSAVE` (ID 72), with a password (73), and `CSAVE M` (76).
#[test]
fn tape_images_as_the_rom_writes_them() {
    use sharpdx::pc1403::tape::{build_for, parse, MachineHeader, Series, TapeType};
    let cal = "10 REM CAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n";
    let b120: String = (1..=3).map(|i| format!("{} REM{}\n", 10 * i, "A".repeat(34))).collect();
    for (stem, src, password) in
        [("csave", cal.to_string(), None), ("csave-password", cal.to_string(), Some("PW")), ("csave-120", b120, None)]
    {
        let rom = fixture(&format!("wav/{stem}.tap"));
        let f = parse(&rom).unwrap_or_else(|| panic!("{stem}: not a tape image"));
        assert_eq!((f.series, f.problems.len(), f.trailing), (Series::Pc1360, 0, 0), "{stem}");
        let kind = if password.is_some() { TapeType::BasicPassword } else { TapeType::Basic };
        assert_eq!(f.kind, kind, "{stem}");
        let ours = build_for(Series::Pc1360, kind, &f.name, password, None, &tokenize(&src).unwrap()).unwrap();
        assert_eq!(ours, rom, "{stem}");
    }
    // sde's own CSAVE: the listing's name in upper case.
    let tap = sharpdx::convert::tokenize_listing(
        cal.as_bytes(),
        sharpdx::Device::Pc1360,
        Some("cal"),
        true,
        sharpdx::scanner::SegmentMarker::Wire,
    )
    .unwrap();
    assert_eq!(tap, fixture("wav/csave.tap"));
    // CSAVE M: the same image as the PC-1403's (its four leading header bytes are
    // whatever the ROM's float register held: read back, not rebuilt).
    for stem in ["csave-m", "csave-m-130"] {
        let rom = fixture(&format!("wav/{stem}.tap"));
        let f = parse(&rom).unwrap();
        assert_eq!((f.kind, f.series), (TapeType::Machine, Series::New), "{stem}");
        let h: MachineHeader = f.machine.unwrap();
        assert_eq!(build_for(Series::Pc1360, TapeType::Machine, &f.name, None, Some(h), &f.payload).unwrap(), rom);
    }
    // Two files: a program, then machine code.
    let both = split_taps(&fixture("wav/two-files.tap"));
    assert_eq!(both.len(), 2);
    assert_eq!(both[0][0], 0x72);
    assert_eq!(both[1][0], 0x76);
}

/// A PC-1360 tape image de-tokenizes with the PC-1360's keywords, whatever `-d` says
/// about the PC-1403, and `info` names it.
#[test]
fn tape_images_convert_and_describe() {
    use sharpdx::detect::{detect, Content};
    let tap = fixture("wav/csave.tap");
    assert_eq!(detect(&tap), Content::Pc1360Basic);
    let o = sharpdx::convert::convert_with(
        &tap,
        sharpdx::Device::Pc1403,
        None,
        true,
        LineEnding::Lf,
        sharpdx::scanner::SegmentMarker::Wire,
    )
    .unwrap();
    assert_eq!(o.device, sharpdx::Device::Pc1360);
    assert_eq!(String::from_utf8(o.bytes).unwrap(), "10 REMCAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n");
    assert_eq!(sharpdx::info::classify(&tap).kind, sharpdx::info::FileKind::BasicPc1360);
    assert_eq!(sharpdx::info::describe(&tap).summary, "PC-1360 tokenized BASIC program, PC-1360 tape image");
    assert_eq!(detect(&fixture("wav/csave-m.tap")), Content::Pc1403Machine);
}

/// Every recording the ROM made decodes to exactly the bytes it sent, and a PC-1360
/// BASIC file says it is the PC-1360's.
#[test]
fn rom_recordings_decode_to_the_rom_bytes() {
    use sharpdx::wav::{decode, to_image, TapeFormat};
    use sharpdx::Device;
    let mut seen = 0;
    for e in std::fs::read_dir(format!("{DIR}wav")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("wav") {
            continue;
        }
        let r = decode(&std::fs::read(&p).unwrap()).unwrap();
        assert!(r.issues.is_empty(), "{p:?}: {:?}", r.issues);
        assert!(r.files.iter().all(|f| f.format == TapeFormat::Pc1403Ce126p), "{p:?}");
        let got: Vec<Vec<u8>> = r.files.iter().map(|f| to_image(f).unwrap()).collect();
        assert_eq!(got, split_taps(&std::fs::read(p.with_extension("tap")).unwrap()), "{p:?}");
        for f in &r.files {
            // The PC-1475 has the same IDs, and most of the keywords.
            match f.header[0] {
                0x72 | 0x73 => assert_eq!(f.device(), Device::Pc1360, "{p:?}"),
                _ => assert_eq!(f.devices(), sharpdx::decide::shared_tape(), "{p:?}"),
            }
        }
        seen += 1;
    }
    assert_eq!(seen, 11);
}

/// Writes every fixture tape as sde encodes it into `$SDE_PC1360_ENCODED`, for
/// `make_wav_fixtures.py --check` to load on the ROM in Calc-U-1403.
#[test]
#[ignore]
fn write_encoded_fixture_tapes() {
    use sharpdx::wav::{encode, from_image, EncodeOptions};
    let out = std::path::PathBuf::from(std::env::var("SDE_PC1360_ENCODED").expect("SDE_PC1360_ENCODED"));
    std::fs::create_dir_all(&out).unwrap();
    for e in std::fs::read_dir(format!("{DIR}wav")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("tap") {
            continue;
        }
        let files: Vec<_> =
            split_taps(&std::fs::read(&p).unwrap()).iter().map(|t| from_image(t, None).unwrap()).collect();
        let wav = encode(&files, &EncodeOptions::default()).unwrap();
        std::fs::write(out.join(p.with_extension("wav").file_name().unwrap()), wav).unwrap();
    }
}

/// Bare program lines (`.img`) with `FE xx` tokens are the PC-1360's, or the PC-1475's if they
/// don't hold a word it lacks: then the setting decides. `-d pc1365k` is a PC-1360K.
#[test]
fn bare_lines_and_names_decide_the_pc1360() {
    use sharpdx::decide::{computer_from_key, decide_device, kind_of, COMPUTERS};
    use sharpdx::Device;
    let c = sharpdx::config::Config::from_text("");
    for stem in ["program", "keywords", "quirks"] {
        let img = lines(stem);
        let k = kind_of(Some(std::path::Path::new("p.img")), &img, &c);
        assert!(k.bare_basic, "{stem}");
        let d = decide_device(&k, &img, None, &[], &COMPUTERS, &[], &c).unwrap();
        let want = match stem {
            "quirks" => sharpdx::msg::device_setting("PC-1360"),
            _ => sharpdx::msg::device_clues("PC-1360", [sharpdx::msg::clue_structure()]),
        };
        assert_eq!(d.term(), want, "{stem}");
    }
    assert_eq!(computer_from_key("pc1365"), Some(Device::Pc1360));
    assert_eq!(computer_from_key("pc1365k"), Some(Device::Pc1360K));
    assert_eq!(computer_from_key("pc1360k"), Some(Device::Pc1360K));
}
