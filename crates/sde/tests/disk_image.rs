//! End-to-end `sde dir/convert/del` on Calc-U floppy images and host drives, driving the real binary
//! against copies of the fixtures in `crates/sharpdx/tests/fixtures/floppy/`.
#![cfg(feature = "cli")]

use std::path::{Path, PathBuf};
use std::process::Command;

use sharpdx::diskfs::{FileName, Volume};
use sharpdx::floppy_image::{self, Side};
use sharpdx::registry::{self, Device};
use sharpdx::{detokenize, header, LineEnding, SegmentMarker};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sharpdx/tests/fixtures")
}

/// A fresh scratch directory holding copies of the floppy fixtures.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sde_disk_{test}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "blank.floppy.yaml",
        "formatted.floppy.yaml",
        "dw.floppy.yaml",
    ] {
        std::fs::copy(fixture_dir().join("floppy").join(f), dir.join(f)).unwrap();
    }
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

/// What a file keeps of its name and its missing run address on the way off a drive.
#[test]
fn names_and_addresses_off_a_drive() {
    let d = scratch("off");
    std::fs::create_dir(d.join("hd")).unwrap();
    std::fs::write(d.join("c.bin"), [1, 2, 3]).unwrap();
    std::fs::write(d.join("note.txt"), "hello\n").unwrap();
    ok(&d, &["convert", "-d", "pc1403", "c.bin", "host:hd:", "--start-address", "E030"]);
    ok(&d, &["convert", "-d", "pc1600", "note.txt", "host:hd:"]);

    let dir = ok(&d, &["dir", "host:hd:"]);
    assert!(dir.contains("machine, load 00E030\n"), "{dir}");
    // The tape file is named after the file on the drive.
    ok(&d, &["convert", "host:hd:C.BIN", "c.wav", "-f", "wav"]);
    let info = ok(&d, &["info", "c.wav"]);
    assert!(info.contains("\"C\""), "{info}");
    // A name without an extension stays as given.
    ok(&d, &["convert", "host:hd:NOTE.TXT", "note"]);
    // By the folder's entries: to Windows, `note.` and `note` are the same file.
    let names: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(names.iter().any(|n| n == "note"), "{names:?}");
    assert!(!names.iter().any(|n| n == "note."), "{names:?}");
}

/// The image text without its `saved:` line.
fn without_saved(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("saved:"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn dir_lists_both_sides() {
    let dir = scratch("dir");
    let out = ok(&dir, &["dir", "dw.floppy.yaml"]);
    assert!(out.contains("GLOBUS.BAS"), "{out}");
    assert!(out.contains("BIO.BAS"), "{out}");
    assert!(out.contains("2 files, 53760 bytes free"), "{out}");
    assert!(out.contains("side 1\n  not formatted"), "{out}");
    let out = ok(&dir, &["dir", "formatted.floppy.yaml:1:"]);
    assert!(out.contains("0 files, 62464 bytes free"), "{out}");
    let out = ok(&dir, &["dir", "dw.floppy.yaml:0:G*.*"]);
    assert!(
        out.contains("GLOBUS.BAS") && !out.contains("BIO.BAS"),
        "{out}"
    );
}

/// A program the PC-1600 ROM saved re-tokenizes to exactly the stored bytes.
#[test]
fn rom_saved_basic_retokenizes_identically() {
    let img = floppy_image::read_path(&fixture_dir().join("floppy/dw.floppy.yaml")).unwrap();
    let vol = Volume::open_floppy_side(img.side(Side::A)).unwrap();
    let stored = vol
        .read(&vol.find(&FileName::parse("BIO.BAS").unwrap()).unwrap())
        .unwrap();
    let h = header::find(&stored).unwrap();
    let listing = detokenize::detokenize_to_text(
        &stored[h.payload_start()..],
        registry::pc1600(),
        LineEnding::Lf,
    )
    .unwrap();
    let again = sharpdx::convert_with(
        listing.as_bytes(),
        Device::Pc1600,
        None,
        true,
        LineEnding::Lf,
        SegmentMarker::Memory,
    )
    .unwrap();
    assert_eq!(again.bytes, stored);
}

#[test]
fn convert_onto_and_off_a_floppy() {
    let dir = scratch("roundtrip");
    std::fs::copy(
        fixture_dir().join("printtest-1600.bas"),
        dir.join("print.bas"),
    )
    .unwrap();
    std::fs::copy(
        fixture_dir().join("depreciation-tokenized-pc1600header.bin"),
        dir.join("dep.bin"),
    )
    .unwrap();
    std::fs::write(dir.join("notes.txt"), "Grüße, Ärger\n\tindented\n").unwrap();
    std::fs::write(dir.join("mc.bin"), [0x3E, 0x01, 0xC9]).unwrap();

    ok(
        &dir,
        &[
            "convert",
            "print.bas",
            "dep.bin",
            "notes.txt",
            "formatted.floppy.yaml:0:",
        ],
    );
    ok(
        &dir,
        &[
            "convert",
            "mc.bin",
            "formatted.floppy.yaml:1:",
            "--start-address",
            "0x2C000",
        ],
    );
    let listing = ok(&dir, &["dir", "formatted.floppy.yaml"]);
    assert!(
        listing.contains("PRINT.BAS")
            && listing.contains("DEP.BAS")
            && listing.contains("NOTES.TXT"),
        "{listing}"
    );
    assert!(listing.contains("machine, load 02C000"), "{listing}");

    std::fs::create_dir(dir.join("out")).unwrap();
    ok(
        &dir,
        &["convert", "formatted.floppy.yaml:0:*", "out", "--eol", "lf"],
    );
    // BASIC listing: a fixed point of tokenize/de-tokenize, so compare with sde's own view.
    let want = sharpdx::convert_with(
        &std::fs::read(dir.join("print.bas")).unwrap(),
        Device::Pc1600,
        None,
        true,
        LineEnding::Lf,
        SegmentMarker::Memory,
    )
    .unwrap();
    let got = std::fs::read(dir.join("out/PRINT.bas")).unwrap();
    let back = sharpdx::convert_with(
        &got,
        Device::Pc1600,
        None,
        true,
        LineEnding::Lf,
        SegmentMarker::Memory,
    )
    .unwrap();
    assert_eq!(back.bytes, want.bytes);
    // A file with a PC-1600 header is stored unchanged and comes back identical in binary.
    ok(
        &dir,
        &[
            "convert",
            "formatted.floppy.yaml:0:DEP.BAS",
            "dep2.bin",
            "-f",
            "binary",
        ],
    );
    assert_eq!(
        std::fs::read(dir.join("dep2.bin")).unwrap(),
        std::fs::read(dir.join("dep.bin")).unwrap()
    );
    // Text round-trips exactly (UTF-8 -> CP437 -> UTF-8).
    assert_eq!(
        std::fs::read_to_string(dir.join("out/NOTES.TXT")).unwrap(),
        "Grüße, Ärger\n\tindented\n"
    );
    // Machine code keeps its header.
    ok(
        &dir,
        &[
            "convert",
            "formatted.floppy.yaml:1:MC.BIN",
            "mc2.bin",
        ],
    );
    let mc = std::fs::read(dir.join("mc2.bin")).unwrap();
    let h = header::find(&mc).unwrap();
    assert_eq!(&mc[h.payload_start()..], [0x3E, 0x01, 0xC9]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn convert_then_del_restores_image() {
    let dir = scratch("putdel");
    let img = dir.join("dw.floppy.yaml");
    let before = without_saved(&img);
    std::fs::write(dir.join("a.asm"), "LD A,0\n").unwrap();
    std::fs::write(dir.join("b.cfg"), "X=1\n").unwrap();
    ok(&dir, &["convert", "a.asm", "b.cfg", "dw.floppy.yaml:0:"]);
    assert_ne!(without_saved(&img), before);
    ok(
        &dir,
        &["del", "dw.floppy.yaml:0:A.ASM", "dw.floppy.yaml:0:B.CFG"],
    );
    // Deleted entries are marked E5 rather than restored to 00, so compare the files.
    let vol_img = floppy_image::read_path(&img).unwrap();
    let vol = Volume::open_floppy_side(vol_img.side(Side::A)).unwrap();
    let names: Vec<String> = vol.list().iter().map(|e| e.name.to_string()).collect();
    assert_eq!(names, vec!["GLOBUS.BAS", "BIO.BAS"]);
    assert_eq!(vol.free_bytes(), 53760);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failures_leave_the_image_unchanged() {
    let dir = scratch("failures");
    let img = dir.join("dw.floppy.yaml");
    let before = std::fs::read(&img).unwrap();
    std::fs::write(dir.join("ok.txt"), "fine\n").unwrap();
    std::fs::write(dir.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
    std::fs::write(dir.join("globus.bas"), "10 END\n").unwrap();

    // Second file fails -> nothing written, not even the first.
    let err = fails(&dir, &["convert", "ok.txt", "blob.bin", "dw.floppy.yaml:0:"]);
    assert!(err.contains("--start-address"), "{err}");
    // Existing file without --force.
    let err = fails(&dir, &["convert", "globus.bas", "dw.floppy.yaml:0:"]);
    assert!(err.contains("already exists"), "{err}");
    // Dry run of del.
    ok(&dir, &["del", "dw.floppy.yaml:0:*.BAS", "--dry-run"]);
    // Delete of a missing file; unformatted side; bad side; put and get point to convert.
    assert!(fails(&dir, &["del", "dw.floppy.yaml:0:NOPE.BAS"]).contains("not found"));
    assert!(fails(&dir, &["convert", "ok.txt", "dw.floppy.yaml:1:"]).contains("not formatted"));
    assert!(fails(&dir, &["convert", "dw.floppy.yaml:C:X"]).contains("0 or 1"));
    assert!(fails(
        &dir,
        &["convert", "ok.txt", "dw.floppy.yaml:0:", "--device", "pc1500"]
    )
    .contains("PC-1600"));
    assert!(fails(&dir, &["put", "ok.txt", "dw.floppy.yaml:0:"])
        .contains("written with convert: sde convert ok.txt dw.floppy.yaml:0:"));
    assert!(fails(&dir, &["get", "dw.floppy.yaml:0:BIO.BAS", "out/"])
        .contains("written with convert: sde convert dw.floppy.yaml:0:BIO.BAS out/"));
    assert!(fails(&dir, &["put", "ok.txt", "globus.bas"]).contains("put takes one file; 2 were given"));
    assert_eq!(std::fs::read(&img).unwrap(), before);

    // --force replaces.
    ok(&dir, &["convert", "globus.bas", "dw.floppy.yaml:0:", "--force"]);
    let out = ok(&dir, &["dir", "dw.floppy.yaml:0:"]);
    assert!(
        out.contains("GLOBUS.BAS") && out.contains("59392 bytes free"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A data file whose first field is a number is text, not BASIC; `-f binary` forces it.
#[test]
fn number_column_data_file_stays_text() {
    let dir = scratch("pun");
    std::fs::copy(
        fixture_dir().join("floppy/ATLANTIS.PUN"),
        dir.join("ATLANTIS.PUN"),
    )
    .unwrap();
    ok(&dir, &["convert", "ATLANTIS.PUN", "formatted.floppy.yaml:0:"]);
    let out = ok(&dir, &["dir", "formatted.floppy.yaml:0:"]);
    assert!(
        out.contains("ATLANTIS.PUN") && out.contains("text"),
        "{out}"
    );
    ok(
        &dir,
        &[
            "convert",
            "formatted.floppy.yaml:0:ATLANTIS.PUN",
            "raw.pun",
            "--raw",
        ],
    );
    assert_eq!(
        std::fs::read(dir.join("raw.pun")).unwrap(),
        std::fs::read(dir.join("ATLANTIS.PUN")).unwrap()
    );
    std::fs::create_dir(dir.join("out")).unwrap();
    let got = ok(
        &dir,
        &["convert", "formatted.floppy.yaml:0:ATLANTIS.PUN", "out"],
    );
    let want = std::path::Path::new("out")
        .join("ATLANTIS.PUN")
        .display()
        .to_string();
    assert!(got.contains(&want) && got.contains("(text"), "{got}");

    ok(
        &dir,
        &[
            "convert",
            "ATLANTIS.PUN",
            "formatted.floppy.yaml:0:",
            "-f",
            "binary",
        ],
    );
    let out = ok(&dir, &["dir", "formatted.floppy.yaml:0:"]);
    assert!(
        out.contains("ATLANTIS.BAS") && out.contains("BASIC"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejects_a_newer_format_version() {
    let dir = scratch("version");
    let text = std::fs::read_to_string(dir.join("blank.floppy.yaml")).unwrap();
    std::fs::write(
        dir.join("v4.floppy.yaml"),
        text.replace("format-version: 3", "format-version: 4"),
    )
    .unwrap();
    assert!(fails(&dir, &["dir", "v4.floppy.yaml"]).contains("unsupported floppy format-version 4"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ── PC-1403 (CE-140F) ──

fn pc1403_fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join("pc1403").join(name)).unwrap()
}

/// stdout and stderr of a successful `sde`.
fn ok2(dir: &Path, args: &[&str]) -> (String, String) {
    let (success, stdout, stderr) = sde(dir, args);
    assert!(success, "sde {args:?} failed: {stderr}");
    (stdout, stderr)
}

/// Each file goes onto the disk for its own computer: the PC-1600's header for globe.bas,
/// the PC-1403's (`SAVE`) for charset.bas. The PC-1500 has no drive.
#[test]
fn pc1403_and_pc1600_files_on_one_floppy() {
    let dir = scratch("mixed");
    std::fs::write(dir.join("globe.bas"), "10 PSET (1,2)\n20 PRINT TIME$\n").unwrap();
    std::fs::write(dir.join("charset.bas"), "10 A=DECI 255\n20 PRINT \"√\";A\n").unwrap();
    let (_, err) = ok2(
        &dir,
        &[
            "convert",
            "globe.bas",
            "charset.bas",
            "formatted.floppy.yaml:0:",
        ],
    );
    assert!(
        err.contains(
            "globe.bas: BASIC listing → PC-1600 (keywords: PSET, TIME$) → floppy formatted.floppy.yaml:0:"
        ),
        "{err}"
    );
    assert!(
        err.contains("charset.bas: BASIC listing → PC-1403 (setting device) → floppy"),
        "{err}"
    );
    let img = floppy_image::read_path(&dir.join("formatted.floppy.yaml")).unwrap();
    let vol = Volume::open_floppy_side(img.side(Side::A)).unwrap();
    let read = |n: &str| {
        vol.read(&vol.find(&FileName::parse(n).unwrap()).unwrap())
            .unwrap()
    };
    assert_eq!(&read("GLOBE.BAS")[..2], [0xFF, 0x10]);
    let charset = read("CHARSET.BAS");
    assert_eq!(&charset[..5], [0xFF, 0x20, 0, 0, 0x21]);
    assert!(
        charset.windows(3).any(|w| w == b"\"\xfc\""),
        "√ is FC on the PC-1403"
    );
    let listing = ok(&dir, &["dir", "formatted.floppy.yaml:0:"]);
    assert!(
        listing.contains("CHARSET.BAS") && listing.contains("GLOBE.BAS"),
        "{listing}"
    );
    // The CE-140F has no clock: no time stamp, as the drive writes it.
    let charset_row = listing.lines().find(|l| l.contains("CHARSET.BAS")).unwrap();
    assert!(charset_row.contains("00-00 00:00:00"), "{charset_row}");

    // Back as listings, each in its own computer's characters.
    std::fs::create_dir(dir.join("out")).unwrap();
    ok(
        &dir,
        &["convert", "formatted.floppy.yaml:0:*.BAS", "out", "--eol", "lf"],
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("out/CHARSET.bas")).unwrap(),
        "10 A=DECI 255\n20 PRINT \"√\";A\n"
    );

    // The PC-1500 has no disk drive: neither -d nor a CE-158 file.
    assert!(fails(
        &dir,
        &[
            "convert",
            "-d",
            "pc1500",
            "globe.bas",
            "formatted.floppy.yaml:0:"
        ]
    )
    .contains("no disk drive"));
    std::fs::copy(
        fixture_dir().join("depreciation-tokenized-ce158header.bin"),
        dir.join("dep.bin"),
    )
    .unwrap();
    assert!(fails(&dir, &["convert", "dep.bin", "formatted.floppy.yaml:0:"])
        .contains("the PC-1500 has no disk drive"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files the PC-1403 ROM saved on Calc-U-1403's host drive (fixtures/pc1403/disk), taken
/// off the folder with `convert host:<folder>:<pattern>`.
#[test]
fn pc1403_rom_files_off_a_host_drive() {
    let dir = scratch("hd1403");
    let hd = dir.join("hd");
    std::fs::create_dir(&hd).unwrap();
    for f in ["CAL.BAS", "CALA.BAS", "AE.BIN", "D.TXT"] {
        std::fs::copy(fixture_dir().join("pc1403/disk").join(f), hd.join(f)).unwrap();
    }
    std::fs::create_dir(dir.join("out")).unwrap();
    let out = ok(&dir, &["convert", "host:hd:*.BAS", "out", "--eol", "lf"]);
    let sep = std::path::MAIN_SEPARATOR;
    assert!(
        out.contains(&format!("CAL.BAS -> out{sep}CAL.bas"))
            && out.contains(&format!("CALA.BAS -> out{sep}CALA.bas")),
        "{out}"
    );
    // The program was typed as `10 REM CAL`; the ROM's own listing (SAVE ,A) puts a space
    // after REM.
    let want = "10 REM CAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n";
    assert_eq!(
        std::fs::read_to_string(dir.join("out/CAL.bas")).unwrap(),
        want
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("out/CALA.bas")).unwrap(),
        want.replace("REM ", "REM  ")
    );
    // -f binary keeps the SAVE file; machine code keeps its header (SAVE M) by default.
    ok(&dir, &["convert", "-f", "binary", "host:hd:cal.bas", "out"]);
    assert_eq!(
        std::fs::read(dir.join("out/CAL.bbas")).unwrap(),
        pc1403_fixture("disk/CAL.BAS")
    );
    ok(&dir, &["convert", "host:hd:AE.BIN", "out"]);
    assert_eq!(
        std::fs::read(dir.join("out/AE.BIN")).unwrap(),
        pc1403_fixture("disk/AE.BIN")
    );
    // Text in the PC-1403's characters with -d pc1403.
    ok(
        &dir,
        &["convert", "-d", "pc1403", "--eol", "lf", "host:hd:D.TXT", "d.txt"],
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("d.txt")).unwrap(),
        "AB√\n 12. \n"
    );
    // info and convert know the disk files.
    let info = ok(&dir, &["info", "hd/AE.BIN"]);
    assert!(
        info.contains("PC-1403 disk file (SAVE M)") && info.contains("0x8102"),
        "{info}"
    );
    ok(&dir, &["convert", "--eol", "lf", "hd/CAL.BAS", "cal.txt"]);
    assert_eq!(std::fs::read_to_string(dir.join("cal.txt")).unwrap(), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// sde stores what the ROM stores: a listing, its tape image and the ROM's own file give
/// the same `SAVE` bytes; `-f ascii` gives `SAVE …,A`; machine code `SAVE M`.
#[test]
fn pc1403_files_stored_match_the_rom() {
    let dir = scratch("put1403");
    let hd = dir.join("hd");
    std::fs::create_dir(&hd).unwrap();
    std::fs::write(
        dir.join("cal.bas"),
        "10 REM CAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n",
    )
    .unwrap();
    // As the ROM lists it.
    std::fs::write(
        dir.join("cala.bas"),
        "10 REM  CAL\n20 INPUT \"A=\";A\n30 PRINT A*A\n40 GOTO 20\n",
    )
    .unwrap();
    std::fs::write(dir.join("ae.bin"), [1, 2, 3, 4]).unwrap();
    std::fs::copy(
        fixture_dir().join("pc1403/wav/csave.tap"),
        dir.join("csave.tap"),
    )
    .unwrap();
    ok(&dir, &["convert", "-d", "pc1403", "cal.bas", "csave.tap", "host:hd:"]);
    assert_eq!(
        std::fs::read(hd.join("CAL.BAS")).unwrap(),
        pc1403_fixture("disk/CAL.BAS")
    );
    assert_eq!(
        std::fs::read(hd.join("CSAVE.BAS")).unwrap(),
        pc1403_fixture("disk/CAL.BAS")
    );
    ok(
        &dir,
        &["convert", "-d", "pc1403", "-f", "ascii", "cala.bas", "host:hd:"],
    );
    assert_eq!(
        std::fs::read(hd.join("CALA.BAS")).unwrap(),
        pc1403_fixture("disk/CALA.BAS")
    );
    ok(
        &dir,
        &[
            "convert",
            "-d",
            "pc1403",
            "--start-address",
            "0x8100",
            "--run-address",
            "0x8102",
            "ae.bin",
            "host:hd:",
        ],
    );
    assert_eq!(
        std::fs::read(hd.join("AE.BIN")).unwrap(),
        pc1403_fixture("disk/AE.BIN")
    );
    // The tape's words are the PC-1403's and the PC-1460's: the setting device decides, no -d needed.
    let (_, err) = ok2(&dir, &["convert", "--force", "csave.tap", "host:hd:"]);
    assert!(
        err.contains("csave.tap: PC-1403 BASIC → PC-1403 (setting device) → host drive hd:"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `host:` alone is the host drive of the settings: `host.ce1600f` for PC-1600 files,
/// `host.ce140f` for PC-1403 ones; unset, the current folder; set but missing, an error.
#[test]
fn the_default_host_drive() {
    let dir = scratch("defaulthost");
    std::fs::create_dir_all(dir.join("pc1600/s3")).unwrap();
    std::fs::create_dir_all(dir.join("pc1403")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/globe.bas"), "10 PSET (1,2)\n").unwrap();
    std::fs::write(dir.join("src/charset.bas"), "10 A=DECI 255\n").unwrap();
    // Unset: the current folder.
    ok(&dir, &["convert", "src/globe.bas", "host:"]);
    assert!(dir.join("GLOBE.BAS").exists());
    // HOME is the scratch folder, so `~` is it.
    ok(&dir, &["config", "set", "host.ce1600f", "~/pc1600/s3"]);
    ok(&dir, &["config", "set", "host.ce140f", "~/pc1403"]);
    ok(&dir, &["convert", "--force", "src/globe.bas", "src/charset.bas", "host:"]);
    assert!(dir.join("pc1600/s3/GLOBE.BAS").exists());
    assert!(dir.join("pc1403/CHARSET.BAS").exists());
    // dir and convert off it: -d picks the drive.
    let listing = ok(&dir, &["dir", "-d", "pc1403", "host:"]);
    assert!(listing.contains("CHARSET.BAS") && !listing.contains("GLOBE"), "{listing}");
    ok(&dir, &["convert", "-d", "pc1600", "--eol", "lf", "host:GLOBE.BAS", "g.bas"]);
    assert_eq!(std::fs::read_to_string(dir.join("g.bas")).unwrap(), "10 PSET (1,2)\n");
    // A host drive written as a path: `~` is expanded there too; the `:` is needed.
    let listing = ok(&dir, &["dir", "host:~/pc1600/s3:"]);
    assert!(listing.contains("GLOBE.BAS"), "{listing}");
    assert!(fails(&dir, &["dir", "host:~/pc1600/s3"]).contains("`:` after the folder is missing"));
    // A setting whose folder is gone stops before anything is written.
    std::fs::remove_dir_all(dir.join("pc1600")).unwrap();
    let e = fails(&dir, &["convert", "--force", "src/charset.bas", "src/globe.bas", "host:"]);
    assert!(e.contains("host.ce1600f: ~/pc1600/s3 doesn't exist"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Several inputs need a folder or a drive as the last argument; one input may name its
/// file; a name ending in `/` is a folder that must exist.
#[test]
fn convert_locations_on_your_computer() {
    let dir = scratch("locations");
    std::fs::write(dir.join("a.bas"), "10 PRINT 1\n").unwrap();
    std::fs::write(dir.join("b.bas"), "10 PRINT 2\n").unwrap();
    std::fs::create_dir(dir.join("sub")).unwrap();
    std::fs::create_dir(dir.join("in")).unwrap();
    std::fs::copy(dir.join("a.bas"), dir.join("in/c.bas")).unwrap();
    // One input: to the current folder, whatever folder it is in.
    ok(&dir, &["convert", "in/c.bas"]);
    assert!(dir.join("c.bbas").exists() && !dir.join("in/c.bbas").exists());
    ok(&dir, &["convert", "a.bas", "b.bas", "sub"]);
    assert!(dir.join("sub/a.bbas").exists() && dir.join("sub/b.bbas").exists());
    let e = fails(&dir, &["convert", "a.bas", "b.bas", "out.bbas"]);
    assert!(e.contains("not a folder"), "{e}");
    // A name ending in `/` is a folder, made if it isn't there.
    ok(&dir, &["convert", "a.bas", "new/"]);
    assert!(dir.join("new/a.bbas").exists());
    ok(&dir, &["convert", "a.bas", "sub/one.bbas"]);
    assert!(dir.join("sub/one.bbas").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dry run names what would be written and replaced, fails where the real run fails, and
/// changes nothing: no file, no folder, no image.
#[test]
fn convert_dry_run_writes_nothing() {
    let dir = scratch("dryrun");
    std::fs::write(dir.join("a.bas"), "10 PRINT 1\n").unwrap();
    let before = std::fs::read_dir(&dir).unwrap().count();
    let image = std::fs::read(dir.join("formatted.floppy.yaml")).unwrap();

    let out = ok(&dir, &["convert", "--dry-run", "-d", "pc1600", "a.bas"]);
    assert!(out.starts_with("Dry run: would write ") && out.contains(" bytes to a.bbas (tokenized BASIC)\n"), "{out}");
    ok(&dir, &["convert", "--dry-run", "a.bas", "new/"]);
    let onto = ["convert", "--dry-run", "-d", "pc1600", "a.bas", "formatted.floppy.yaml:0:"];
    let out = ok(&dir, &onto);
    assert!(out.contains("would store a.bas -> A.BAS") && out.contains("bytes would be free"), "{out}");
    let out = ok(&dir, &["convert", "--dry-run", "-d", "pc1600", "a.bas", "host:.:B.BAS"]);
    assert!(out.contains("-> B.BAS") && !out.contains("replacing"), "{out}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
    assert_eq!(std::fs::read(dir.join("formatted.floppy.yaml")).unwrap(), image);

    // With the files there.
    ok(&dir, &["convert", "-d", "pc1600", "a.bas"]);
    ok(&dir, &["convert", "-d", "pc1600", "a.bas", "formatted.floppy.yaml:0:"]);
    let out = ok(&dir, &["convert", "--dry-run", "-d", "pc1600", "a.bas"]);
    assert!(out.contains("(tokenized BASIC), replacing the file there"), "{out}");
    fails(&dir, &onto);
    let out = ok(&dir, &[&onto[..], &["--force"]].concat());
    assert!(out.contains("replacing the file there"), "{out}");

    // Tokenized PROG.bas: the input moves aside, so its listing replaces nothing.
    std::fs::rename(dir.join("a.bbas"), dir.join("prog.bas")).unwrap();
    let out = ok(&dir, &["convert", "--dry-run", "prog.bas"]);
    assert!(out.starts_with("Dry run: would rename prog.bas to prog.bbas\n"), "{out}");
    assert!(!out.contains("replacing"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A text file has two forms: on your computer and on a disk. convert turns the disk form
/// into yours, refuses yours alone, and asks when it can't tell text from bytes.
#[test]
fn text_in_two_forms() {
    let dir = scratch("text");
    std::fs::create_dir(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/EOFT4.DAT"), b" 0.\r\n 1.\r\n 2.\r\n\x1A").unwrap();
    ok(&dir, &["convert", "--eol", "lf", "in/EOFT4.DAT"]);
    assert_eq!(std::fs::read(dir.join("EOFT4.DAT")).unwrap(), b" 0.\n 1.\n 2.\n");
    let e = fails(&dir, &["convert", "EOFT4.DAT"]);
    assert!(e.contains("already text in your computer's form"), "{e}");
    // And back onto a host drive as the PC-1600 wrote it.
    std::fs::create_dir(dir.join("hd")).unwrap();
    ok(&dir, &["convert", "-d", "pc1600", "EOFT4.DAT", "host:hd:"]);
    assert_eq!(std::fs::read(dir.join("hd/EOFT4.DAT")).unwrap(), b" 0.\r\n 1.\r\n 2.\r\n\x1A");
    // CP437 bytes with line ends, no 1A: text or bytes?
    std::fs::write(dir.join("in/x.dat"), b"A\x84\r\nB\r\n").unwrap();
    let e = fails(&dir, &["convert", "in/x.dat"]);
    assert!(e.contains("could be text or bytes without a header: give -f ascii or -f binary"), "{e}");
    ok(&dir, &["convert", "-f", "ascii", "--eol", "lf", "in/x.dat"]);
    assert_eq!(std::fs::read_to_string(dir.join("x.dat")).unwrap(), "Aä\nB\n");
    assert!(fails(&dir, &["convert", "-f", "binary", "in/x.dat", "y.dat"]).contains("--start-address"));
    let _ = std::fs::remove_dir_all(&dir);
}
