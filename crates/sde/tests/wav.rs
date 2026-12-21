//! Cassette WAV files: the checked-in recordings decode exactly, and the `sde` verbs
//! read and write them (`get`, `put`, `convert`, `info`) without changing any default.

use std::path::{Path, PathBuf};

use sharpdx::wav::{self, TapeFormat, TapeKind};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sharpdx/tests/fixtures")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join(name)).unwrap()
}

/// `10 PRINT "Hi"` as tokenized by bas2img (PC-1500 and PC-1600 tokens agree here).
const SIMPLE: [u8; 10] = [0x00, 0x0A, 0x07, 0xF0, 0x97, 0x22, 0x48, 0x69, 0x22, 0x0D];

#[test]
fn bin2wav_recordings() {
    for (f, format) in [
        ("wav/simple-1500-bin2wav.wav", TapeFormat::Pc1500Ce150),
        ("wav/simple-1600-bin2wav.wav", TapeFormat::Pc1600Ce1600p),
    ] {
        let files = wav::decode_files(&fixture(f)).unwrap();
        assert_eq!(files.len(), 1, "{f}");
        let t = &files[0];
        assert_eq!(
            (t.format, t.kind, t.name.as_str()),
            (format, TapeKind::Basic, "SIMPLE.BAS"),
            "{f}"
        );
        assert_eq!(t.payload, SIMPLE, "{f}");
    }
}

#[test]
fn rom_csave_m_recordings() {
    // `CSAVE M` of one poked byte (0B) by the emulated CE-150 / CE-1600P ROM
    // (Calc-U-1600), leaders trimmed.
    let f = &wav::decode_files(&fixture("wav/ml1-1500-rom.wav")).unwrap()[0];
    assert_eq!(
        (f.format, f.kind, f.name.as_str()),
        (TapeFormat::Pc1500Ce150, TapeKind::Machine, "ML1")
    );
    assert_eq!(
        (f.load, f.entry, f.payload.as_slice()),
        (0x7C01, 0xFFFF, &[0x0B][..])
    );
    let f = &wav::decode_files(&fixture("wav/ml1-1600-rom.wav")).unwrap()[0];
    assert_eq!(
        (f.format, f.kind, f.name.as_str()),
        (TapeFormat::Pc1600Ce1600p, TapeKind::Machine, "ML1")
    );
    assert_eq!((f.load, f.payload.as_slice()), (0xD000, &[0x0B][..]));
    assert!(!f.autorun());
}

/// Re-encoding a decoded ROM recording gives back the same file.
#[test]
fn reencode_rom_recordings() {
    for name in ["wav/ml1-1500-rom.wav", "wav/ml1-1600-rom.wav"] {
        let a = wav::decode_files(&fixture(name)).unwrap();
        let b = wav::decode_files(&wav::encode(&a, &Default::default()).unwrap()).unwrap();
        assert_eq!(a[0].header, b[0].header, "{name}");
        assert_eq!(a[0].payload, b[0].payload, "{name}");
    }
}

/// Every WAV of the local research corpus, when it is there:
/// `cargo test --test wav -- --ignored`.
#[test]
#[ignore]
fn corpus_sweep() {
    let home = std::env::var("HOME").unwrap();
    let dirs = [
        format!("{home}/Development/sharp/PC-1600/PC-1500-Material/Downloaded"),
        format!("{home}/Development/calc-u/Calc-U-1600/headless/tape-matrix"),
        format!("{home}/Development/sharp/common/Sharp-WAV-Analysis"),
    ];
    let mut wavs = Vec::new();
    for d in &dirs {
        collect(Path::new(d), &mut wavs);
    }
    let (mut ok, mut empty) = (0, 0);
    for p in &wavs {
        let r = wav::decode(&std::fs::read(p).unwrap()).unwrap();
        if r.duration < 0.1 {
            empty += 1; // failed emulator runs leave empty files
            continue;
        }
        assert!(r.issues.is_empty(), "{}: {:?}", p.display(), r.issues);
        assert!(!r.files.is_empty(), "{}: nothing decoded", p.display());
        ok += 1;
    }
    eprintln!("{ok} WAV files decoded, {empty} empty skipped");
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue; // e.g. a Python .venv with library test files
        }
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")) {
            out.push(p);
        }
    }
}

// ── the `sde` binary ─────────────────────────────────────────────────────

#[cfg(feature = "cli")]
mod cli {
    use std::process::Command;

    use super::*;

    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sde_wav_{test}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["depreciation.bas", "depreciation-tokenized-ce158header.bin"] {
            std::fs::copy(fixture_dir().join(f), dir.join(f)).unwrap();
        }
        std::fs::copy(
            fixture_dir().join("floppy/formatted.floppy.yaml"),
            dir.join("f.floppy.yaml"),
        )
        .unwrap();
        dir
    }

    fn sde(dir: &Path, args: &[&str]) -> (bool, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_sde"))
            .args(args)
            .current_dir(dir)
            .env("HOME", dir)
            .env("USERPROFILE", dir)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn ok(dir: &Path, args: &[&str]) -> String {
        let (success, stdout, stderr) = sde(dir, args);
        assert!(success, "sde {args:?} failed: {stderr}");
        stdout
    }

    fn fails(dir: &Path, args: &[&str]) -> String {
        let (success, _, stderr) = sde(dir, args);
        assert!(!success, "sde {args:?} should have failed");
        stderr
    }

    /// PC-1403: a listing becomes a tape with `-d pc1403 -f wav`, and the tape a listing
    /// again; tape images and PRINT# files go on tape as they are.
    #[test]
    fn pc1403_tapes() {
        let d = scratch("pc1403");
        std::fs::write(
            d.join("cal.bas"),
            "10 REM CAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n",
        )
        .unwrap();
        let pc = fixture_dir().join("pc1403/wav");
        for f in ["csave-m.tap", "print-mixed.tap", "two-files.wav"] {
            std::fs::copy(pc.join(f), d.join(f)).unwrap();
        }
        ok(
            &d,
            &[
                "convert", "cal.bas", "-d", "pc1403", "-f", "wav", "--leader", "0.5",
            ],
        );
        let r = wav::decode(&std::fs::read(d.join("cal.wav")).unwrap()).unwrap();
        assert_eq!(r.files.len(), 1);
        // The tape holds exactly the bytes the ROM's own CSAVE sends for this program.
        assert_eq!(
            wav::to_image(&r.files[0]).unwrap(),
            std::fs::read(pc.join("csave.tap")).unwrap()
        );
        ok(&d, &["convert", "cal.wav", "back.bas"]);
        assert_eq!(
            std::fs::read_to_string(d.join("back.bas"))
                .unwrap()
                .lines()
                .nth(1),
            Some("20 INPUT \"A=\";A")
        );
        // Machine code and PRINT# tape images, named on tape as given.
        ok(
            &d,
            &["convert", "csave-m.tap", "-f", "wav", "--name", "code"],
        );
        let f = &wav::decode_files(&std::fs::read(d.join("csave-m.wav")).unwrap()).unwrap()[0];
        assert_eq!(
            (f.kind, f.name.as_str(), f.load, &f.payload[..]),
            (wav::TapeKind::Machine, "CODE", 0x8100, &[1, 2, 3, 4][..])
        );
        ok(&d, &["convert", "print-mixed.tap", "-f", "wav"]);
        let out = ok(&d, &["convert", "print-mixed.wav"]);
        assert!(out.contains("PRINT# data, 3 blocks"), "{out}");
        assert_eq!(
            std::fs::read(d.join("M.tap")).unwrap(),
            std::fs::read(pc.join("print-mixed.tap")).unwrap()
        );
        // A tape with two files: BASIC as a listing, machine code as a CE-140F file.
        ok(&d, &["convert", "two-files.wav"]);
        assert_eq!(
            std::fs::read_to_string(d.join("P1.bas"))
                .unwrap()
                .trim_end(),
            "10 PRINT 1"
        );
        assert!(std::fs::read(d.join("M1.ce140f.bin"))
            .unwrap()
            .starts_with(&[0xFF, 0x20, 0, 0, 0x10]));
        // info names the format; put -f wav plays it (dry run).
        assert!(ok(&d, &["info", "cal.wav"]).contains("kind:         wav-pc1403"));
        let out = ok(
            &d,
            &["put", "cal.bas", "-d", "pc1403", "-f", "wav", "--dry-run"],
        );
        assert!(out.contains("PC-1403 (CE-126P) tape"), "{out}");
        // The PC-1403's link is audio: no -f wav needed.
        let (success, _, stderr) = sde(&d, &["put", "cal.bas", "-d", "pc1403", "--dry-run", "--set", "pc1403.link=audio"]);
        assert!(
            success && stderr.contains("cal.bas: BASIC listing → PC-1403 (-d) → tape via"),
            "{stderr}"
        );
        // get -d pc1403 records from the audio input: an input that isn't there stops it
        // before anything is opened, and so do serial-only options.
        let e = fails(&d, &["get", "--set", "pc1403.link=audio", "-d", "pc1403", "--port", "no-such-input-xyz"]);
        assert!(
            e.contains("audio input \"no-such-input-xyz\"") && e.contains("not connected"),
            "{e}"
        );
        assert!(fails(&d, &["get", "--set", "pc1403.link=audio", "-d", "pc1403", "--raw", "x.bin"])
            .contains("do not apply to the audio input"));
        // A file with a CE-158 header is not a PC-1403 file.
        assert!(fails(
            &d,
            &[
                "convert",
                "depreciation-tokenized-ce158header.bin",
                "-d",
                "pc1403",
                "-f",
                "wav"
            ]
        )
        .contains("but -d says PC-1403"));
    }

    /// PC-1403 machine code: a tape has no run address, so `--run-address` goes into the
    /// CE-140F header `convert` writes; `put` of that file plays the tape and names the start
    /// in the hint: "To start it, type CALL &XXXX".
    #[test]
    fn pc1403_run_address_goes_into_the_ce140f_file() {
        let d = scratch("pc1403run");
        std::fs::write(d.join("p.bin"), [0x02, 0x41, 0x37]).unwrap();
        let put = [
            "put", "p.bin", "-d", "pc1403", "-f", "wav", "--dry-run", "--start-address", "0x8030",
        ];
        let (success, plain, err) = sde(&d, &put);
        assert!(success && !err.contains("CALL"), "{err}");
        let e = fails(&d, &[&put[..], &["--run-address", "0x8032"]].concat());
        assert!(
            e.contains("--run-address doesn't fit a PC-1403 tape: add the header with sde convert -d pc1403 -f binary first"),
            "{e}"
        );
        for f in ["wav", "tap"] {
            assert!(fails(
                &d,
                &["convert", "p.bin", "-d", "pc1403", "-f", f, "--start-address", "0x8030", "--run-address", "0x8032"]
            )
            .contains("doesn't fit a PC-1403 tape"));
        }
        let out = ok(
            &d,
            &["convert", "-d", "pc1403", "p.bin", "--start-address", "8030", "--run-address", "8032"],
        );
        assert!(
            out.contains("p.bin -> p.ce140f.bin (CE-140F header added, load=0x8030 run=0x8032)"),
            "{out}"
        );
        let (success, out, err) = sde(&d, &["put", "p.ce140f.bin", "-f", "wav", "--dry-run"]);
        assert!(success, "{err}");
        assert!(err.contains("To start it, type CALL &8032"), "{err}");
        assert_eq!(out, plain, "the same tape");
        let (_, _, err) = sde(&d, &["put", "p.ce140f.bin", "-f", "wav", "--dry-run", "--no-hints"]);
        assert!(!err.contains("CALL"), "{err}");
        // Back to the bare bytes, the addresses printed.
        let out = ok(&d, &["convert", "p.ce140f.bin"]);
        assert!(out.contains("p.pure.bin") && out.contains("run=0x8032"), "{out}");
    }

    #[test]
    fn convert_listing_to_wav_and_back() {
        let d = scratch("convert");
        ok(
            &d,
            &[
                "convert",
                "depreciation.bas",
                "-f",
                "wav",
                "--leader",
                "0.5",
            ],
        );
        let w = std::fs::read(d.join("depreciation.wav")).unwrap();
        let f = &wav::decode_files(&w).unwrap()[0];
        assert_eq!(
            (f.format, f.name.as_str()),
            (TapeFormat::Pc1500Ce150, "DEPRECIATION")
        );
        let want = fixture("depreciation-tokenized-ce158header.bin");
        assert_eq!(f.payload, want[27..]);

        // A WAV input converts like a received file: BASIC comes out as a listing,
        // named after the file on the tape.
        ok(&d, &["convert", "depreciation.wav"]);
        let listing = std::fs::read_to_string(d.join("DEPRECIATION.bas")).unwrap();
        assert!(listing.contains("INPUT \"COST?\";A"), "{listing}");

        // PC-1600 format with a name and sample rate.
        ok(
            &d,
            &[
                "convert",
                "depreciation.bas",
                "p16",
                "-f",
                "wav",
                "-d",
                "pc1600",
                "--name",
                "DEP",
                "--sample-rate",
                "22050",
            ],
        );
        let w = std::fs::read(d.join("p16.wav")).unwrap();
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 22050);
        let f = &wav::decode_files(&w).unwrap()[0];
        assert_eq!(
            (f.format, f.name.as_str()),
            (TapeFormat::Pc1600Ce1600p, "DEP")
        );
    }

    #[test]
    fn defaults_are_unchanged() {
        let d = scratch("defaults");
        // convert still tokenizes to .bbas, never writes a WAV unasked.
        ok(&d, &["convert", "depreciation.bas"]);
        assert!(d.join("depreciation.bbas").exists());
        assert!(!d.join("depreciation.wav").exists());
        // The tape options need -f wav.
        assert!(fails(&d, &["convert", "depreciation.bas", "--leader", "3"]).contains("-f wav"));
    }

    #[test]
    fn get_info_put_from_a_wav() {
        let d = scratch("get");
        ok(
            &d,
            &[
                "convert",
                "depreciation-tokenized-ce158header.bin",
                "tape.wav",
                "-f",
                "wav",
                "--leader",
                "0.5",
            ],
        );
        let info = ok(&d, &["info", "tape.wav"]);
        assert!(
            info.starts_with("PC-1500 (CE-150) cassette WAV: BASIC program \"depreciation\""),
            "{info}"
        );
        assert!(
            info.contains("kind:") && info.contains("wav-pc1500"),
            "{info}"
        );

        // convert takes the files off the tape (by content, no option); `get` moves files
        // from the pocket computer and points to convert.
        ok(&d, &["convert", "tape.wav", "--eol", "lf", "out.bas"]);
        let listing = std::fs::read_to_string(d.join("out.bas")).unwrap();
        let want = ok(
            &d,
            &[
                "convert",
                "depreciation-tokenized-ce158header.bin",
                "--eol",
                "lf",
                "want.bas",
            ],
        );
        assert!(want.contains("want.bas"), "{want}");
        assert_eq!(
            listing,
            std::fs::read_to_string(d.join("want.bas")).unwrap()
        );
        let e = fails(&d, &["get", "tape.wav", "x.bas"]);
        assert!(e.contains("sde convert tape.wav x.bas"), "{e}");
        // Picking a file by name, and a wrong name.
        ok(&d, &["convert", "tape.wav:DEPRECIATION", "named.bas"]);
        assert!(d.join("named.bas").exists());
        assert!(fails(&d, &["convert", "tape.wav:NOPE"]).contains("no file \"NOPE\""));

        // put: the WAV is decoded and sent like the image.
        let sent = ok(&d, &["put", "tape.wav", "--dry-run"]);
        assert!(sent.contains("613 bytes"), "{sent}");
        // PC-1500 tapes don't go onto a floppy: the PC-1500 has no disk drive.
        assert!(fails(&d, &["convert", "tape.wav", "f.floppy.yaml:0:"])
            .contains("the PC-1500 has no disk drive"));
    }

    #[test]
    fn wav_off_a_disk_and_onto_a_disk() {
        let d = scratch("disk");
        ok(&d, &["convert", "depreciation.bas", "f.floppy.yaml:0:DEPR.BAS"]);
        ok(
            &d,
            &[
                "convert",
                "f.floppy.yaml:0:DEPR.BAS",
                ".",
                "-f",
                "wav",
                "--leader",
                "0.5",
            ],
        );
        let f = &wav::decode_files(&std::fs::read(d.join("DEPR.wav")).unwrap()).unwrap()[0];
        assert_eq!(
            (f.format, f.name.as_str()),
            (TapeFormat::Pc1600Ce1600p, "DEPR")
        );
        // The tape name names the disk file.
        ok(&d, &["convert", "DEPR.wav", "f.floppy.yaml:1:"]);
        assert!(ok(&d, &["dir", "f.floppy.yaml:1:"]).contains("DEPR.BAS"));
    }

    #[test]
    fn play_dry_run() {
        let d = scratch("play");
        let out = ok(
            &d,
            &[
                "put",
                "depreciation.bas",
                "-f",
                "wav",
                "--dry-run",
                "--leader",
                "rom",
            ],
        );
        assert!(
            out.contains("PC-1500 (CE-150) tape") && out.contains("would play"),
            "{out}"
        );
        assert!(fails(
            &d,
            &["put", "depreciation.bas", "-f", "wav", "f.floppy.yaml:0:"]
        )
        .contains("written with convert"));
        // --clean is gone: a recording is always decoded and played freshly encoded.
        assert!(!sde(&d, &["put", "depreciation.bas", "--clean", "--dry-run"]).0);
        // -y is gone: --no-hints sends at once.
        assert!(fails(
            &d,
            &["put", "depreciation.bas", "-f", "wav", "-y", "--dry-run"]
        )
        .contains("--no-hints"));
        // The hints come with a dry run too, on stderr; --no-hints drops them.
        let both = |args: &[&str]| {
            let o = std::process::Command::new(env!("CARGO_BIN_EXE_sde"))
                .args(args)
                .current_dir(&d)
                .env("HOME", &d)
                .env("USERPROFILE", &d)
                .output()
                .unwrap();
            assert!(o.status.success());
            String::from_utf8(o.stderr).unwrap()
        };
        let err = both(&["put", "depreciation.bas", "-f", "wav", "--dry-run"]);
        assert!(
            err.contains("with a Sharp cassette interface") && err.contains("Type: CLOAD"),
            "{err}"
        );
        assert!(!both(&[
            "put",
            "depreciation.bas",
            "-f",
            "wav",
            "--dry-run",
            "--no-hints"
        ])
        .contains("Type:"));
    }

    /// PC-1500 and PC-1600 tape images: `-f tap` writes the bytes the tape carries, and an
    /// image is read like the recording it stands for.
    #[test]
    fn pc1500_and_pc1600_tape_images() {
        let d = scratch("tap");
        for f in [
            "ml1-1500-rom.wav",
            "ml1-1600-rom.wav",
            "simple-1600-bin2wav.wav",
        ] {
            std::fs::copy(fixture_dir().join("wav").join(f), d.join(f)).unwrap();
        }
        // Of a ROM recording: its bytes, without the sound. PC-1500: one nibble per byte,
        // F0 + the nibble, low nibble first, from the ident nibble A to the end byte 55.
        ok(&d, &["convert", "ml1-1500-rom.wav", "-f", "tap"]);
        let image = std::fs::read(d.join("ml1-1500-rom.tap")).unwrap();
        assert_eq!(image[..5], [0xFA, 0xF0, 0xF1, 0xF1, 0xF1]);
        assert_eq!(
            image[image.len() - 8..],
            [0xFB, 0xF0, 0xF0, 0xF0, 0xFB, 0xF0, 0xF5, 0xF5]
        );
        assert_eq!(image.len(), 1 + 2 * (40 + 2 + 1 + 2 + 1));
        ok(&d, &["convert", "ml1-1600-rom.wav", "-f", "tap"]);
        let image = std::fs::read(d.join("ml1-1600-rom.tap")).unwrap();
        assert_eq!(image.len(), 48 + 2 + 1 + 2);
        assert_eq!(image[48..], [0x00, 0x2C, 0x0B, 0x00, 0x03]);

        // An image converts like the recording: machine code with its header.
        let out = ok(&d, &["convert", "ml1-1600-rom.tap"]);
        assert!(out.contains("ML1.bin"), "{out}");
        let bin = std::fs::read(d.join("ML1.bin")).unwrap();
        assert_eq!(bin[..5], [0xFF, 0x10, 0x00, 0x00, 0x10]);
        assert_eq!(bin[16..], [0x0B]);
        let info = ok(&d, &["info", "ml1-1500-rom.tap"]);
        assert!(
            info.starts_with("PC-1500 (CE-150) tape image: machine code \"ML1\", 1 bytes"),
            "{info}"
        );

        // BASIC: a listing becomes an image, the image a listing and a tape again.
        ok(
            &d,
            &[
                "convert",
                "depreciation.bas",
                "dep.tap",
                "-f",
                "tap",
                "-d",
                "pc1600",
            ],
        );
        ok(&d, &["convert", "dep.tap", "back.bas", "--eol", "lf"]);
        let listing = std::fs::read_to_string(d.join("back.bas")).unwrap();
        assert!(listing.contains("INPUT \"COST?\";A"), "{listing}");
        ok(&d, &["convert", "dep.tap", "-f", "wav", "--leader", "0.5"]);
        let f = &wav::decode_files(&std::fs::read(d.join("dep.wav")).unwrap()).unwrap()[0];
        assert_eq!(
            (f.format, f.name.as_str()),
            (TapeFormat::Pc1600Ce1600p, "DEPRECIATION")
        );
        ok(&d, &["convert", "dep.wav", "again.tap", "-f", "tap"]);
        assert_eq!(
            std::fs::read(d.join("again.tap")).unwrap(),
            std::fs::read(d.join("dep.tap")).unwrap()
        );
        // The same image again does not overwrite its input.
        ok(&d, &["convert", "dep.tap", "-f", "tap"]);
        assert!(d.join("dep-clean.tap").exists());

        // Of a PocketTools recording too.
        ok(
            &d,
            &["convert", "simple-1600-bin2wav.wav", "s.tap", "-f", "tap"],
        );
        let f = &wav::decode_tap(&std::fs::read(d.join("s.tap")).unwrap(), None).unwrap()[0];
        assert_eq!(
            (f.name.as_str(), &f.payload[..]),
            ("SIMPLE.BAS", &SIMPLE[..])
        );

        // `get` points to convert; a PC-1600 image is stored on a disk as SAVE writes it.
        assert!(fails(&d, &["get", "dep.tap"]).contains("sde convert dep.tap"));
        ok(&d, &["convert", "dep.tap", "f.floppy.yaml:0:DEP.BAS"]);
        let dir = ok(&d, &["dir", "f.floppy.yaml:0:"]);
        assert!(dir.contains("DEP") && dir.contains("BAS"), "{dir}");
        // -f tap is a convert output; the sound options don't apply to it.
        assert!(fails(&d, &["put", "dep.tap", "-f", "tap"]).contains("only applies to convert"));
        assert!(
            fails(&d, &["convert", "dep.wav", "-f", "tap", "--leader", "1"])
                .contains("only apply with -f wav")
        );
    }
}
