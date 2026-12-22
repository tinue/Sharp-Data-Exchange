//! `sde convert X.asm` and `sde put X.asm`: assembled by the cuasm library, the plain bytes
//! wrapped in the header the `.machine` loads. Drives the real binary in a scratch directory
//! (also its `HOME`).
#![cfg(feature = "cli")]

use sharpdx_io::cuasm;
use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sde_asm_{test}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inc")).unwrap();
    std::fs::write(dir.join("inc/rom.inc"), "VAL = 0x41\n").unwrap();
    std::fs::write(dir.join("prog.asm"), PC1500).unwrap();
    std::fs::write(
        dir.join("bad.asm"),
        ".cpu sc61860\n.machine pc1403\n.org 0x8030\nlia UNDEFINED\n",
    )
    .unwrap();
    dir
}

const PC1500: &str = ".cpu lh5801\n.machine pc1500\n.include \"rom.inc\"\n.entry GO\n.org 0x40C5\nGO: lda (x)\nlda (VAL)\nrtn\n";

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

/// The CE-158 file of `prog.asm`: cuasm's plain bytes of its one output behind the header
/// with this name, its `.org` as the start and its `.entry` (`GO`, the `.org`) as the run
/// address (cuasm 0.9.0's `-f load` wrote the same bytes).
fn ce158_of_prog(dir: &Path, name: &str) -> Vec<u8> {
    struct Disk(PathBuf);
    impl cuasm::Resolver for Disk {
        fn load(&mut self, _: Option<&str>, path: &str) -> Result<cuasm::SourceText, String> {
            let p = if path.ends_with(".inc") {
                self.0.join("inc").join(path)
            } else {
                self.0.join(path)
            };
            let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
            Ok(cuasm::SourceText {
                path: path.to_string(),
                text,
            })
        }
        fn load_binary(
            &mut self,
            _: Option<&str>,
            path: &str,
        ) -> Result<(String, Vec<u8>), String> {
            Err(format!("{path}: no binaries here"))
        }
    }
    let asm = cuasm::assemble(
        "prog.asm",
        &mut Disk(dir.to_path_buf()),
        &cuasm::Options::default(),
    );
    assert!(asm.ok(), "{}", asm.render_diagnostics());
    let code = &asm.outputs[0].bytes;
    let mut bytes = sharpdx::header::build_header(sharpdx::header::BuildHeader {
        device: sharpdx::registry::Device::Pc1500,
        file_type: sharpdx::header::FileType::Machine,
        name: Some(name),
        payload_len: code.len(),
        start_addr: 0x40C5,
        run_addr: 0x40C5,
    });
    bytes.extend_from_slice(code);
    bytes
}

#[test]
fn convert_writes_cuasms_loadable_file() {
    let dir = scratch("convert");
    let (ok, out, err) = sde(
        &dir,
        &["convert", "-I", "inc", "--name", "demo", "prog.asm"],
    );
    assert!(ok, "{err}");
    assert!(out.contains("prog.ce158.bin"), "{out}");
    let bytes = std::fs::read(dir.join("prog.ce158.bin")).unwrap();
    assert_eq!(bytes, ce158_of_prog(&dir, "DEMO"));
    let h = sharpdx::header::find(&bytes).unwrap();
    assert_eq!((h.start_addr, h.run_addr), (0x40C5, 0x40C5));

    // An output file of its own.
    let (ok, _, err) = sde(&dir, &["convert", "-I", "inc", "prog.asm", "out.bin"]);
    assert!(ok, "{err}");
    assert_eq!(
        std::fs::read(dir.join("out.bin")).unwrap(),
        ce158_of_prog(&dir, "PROG")
    );
}

#[test]
fn convert_errors_print_cuasms_diagnostics_and_write_nothing() {
    let dir = scratch("errors");
    let (ok, _, err) = sde(&dir, &["convert", "bad.asm"]);
    assert!(!ok);
    assert!(
        err.starts_with("bad.asm:4:5: error: undefined symbol `UNDEFINED`"),
        "{err}"
    );
    assert!(
        err.ends_with("error: bad.asm: 1 error; nothing written\n"),
        "{err}"
    );
    assert!(!dir.join("bad.tap").exists());

    // The include not found without -I.
    let (ok, _, err) = sde(&dir, &["convert", "prog.asm"]);
    assert!(!ok && err.contains("cannot include rom.inc"), "{err}");
    assert!(!dir.join("prog.ce158.bin").exists());

    // Options that do not apply.
    let (ok, _, err) = sde(&dir, &["convert", "-d", "pc1600", "-I", "inc", "prog.asm"]);
    assert!(
        !ok && err.contains("-d does not apply to an assembly source"),
        "{err}"
    );
    let (ok, _, err) = sde(&dir, &["convert", "-I", "inc", "x.bas"]);
    assert!(!ok && err.contains("-I only applies"), "{err}");
}

#[test]
fn put_sends_the_loadable_file_from_memory() {
    let dir = scratch("put");
    let (ok, out, err) = sde(
        &dir,
        &[
            "put",
            "--dry-run",
            "-d",
            "pc1500emul",
            "-I",
            "inc",
            "prog.asm",
        ],
    );
    assert!(ok, "{err}");
    assert!(err.contains("prog.asm: assembled by cuasm"), "{err}");
    assert!(
        err.contains("prog.ce158.bin: machine code, CE-158 header → PC-1500"),
        "{err}"
    );
    let n = ce158_of_prog(&dir, "PROG").len();
    assert!(out.contains(&format!("would send {n} bytes")), "{out}");
    assert!(!dir.join("prog.ce158.bin").exists(), "put writes no file");

    let (ok, out, err) = sde(&dir, &["put", "--dry-run", "-d", "pc1500emul", "bad.asm"]);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(
        err.contains("bad.asm:4:5: error:") && err.ends_with("1 error; nothing sent\n"),
        "{err}"
    );
}

/// `sde put X.asm` for a PC-1403: the source's `.entry` names the start in the hint; the
/// tape has no run address.
#[test]
fn put_pc1403_source_with_entry_gives_the_call_hint() {
    let dir = scratch("put1403");
    let body = ".org 0x8030\nlia 0x41\nGO: rtn\n";
    std::fs::write(
        dir.join("a.asm"),
        format!(".cpu sc61860\n.machine pc1403\n{body}"),
    )
    .unwrap();
    std::fs::write(
        dir.join("b.asm"),
        format!(".cpu sc61860\n.machine pc1403\n.entry GO\n{body}"),
    )
    .unwrap();
    let (ok, without, err) = sde(
        &dir,
        &[
            "put",
            "--dry-run",
            "-d",
            "pc1403",
            "-f",
            "wav",
            "--name",
            "p",
            "a.asm",
        ],
    );
    assert!(ok && !err.contains("CALL"), "{err}");
    let (ok, with, err) = sde(
        &dir,
        &[
            "put",
            "--dry-run",
            "-d",
            "pc1403",
            "-f",
            "wav",
            "--name",
            "p",
            "b.asm",
        ],
    );
    assert!(ok, "{err}");
    assert!(err.contains("To start it, type CALL &8032"), "{err}");
    assert_eq!(with.replace("b.tap", "a.tap"), without, "the same tape");
}

/// `.usage` lines are shown after the put, values filled in, on any computer; on a PC-1403
/// in place of the CALL line. `--no-hints` drops them. The put names the load address.
#[test]
fn put_shows_the_usage_and_the_load_address() {
    let dir = scratch("usage");
    let src = "ENTRY = 0x40C5\n.cpu lh5801\n.machine pc1500\n.usage \"X=[number of passes]: CALL &{ENTRY},X\"\n\
               .org ENTRY\nrtn\n";
    std::fs::write(dir.join("u.asm"), src).unwrap();
    let (ok, out, err) = sde(&dir, &["put", "--dry-run", "-d", "pc1500emul", "u.asm"]);
    assert!(ok, "{err}");
    assert!(out.contains(", loaded at &40C5;"), "{out}");
    assert!(
        err.ends_with("To start it:\n  X=[number of passes]: CALL &40C5,X\n"),
        "{err}"
    );
    let (ok, _, err) = sde(
        &dir,
        &[
            "put",
            "--dry-run",
            "--no-hints",
            "-d",
            "pc1500emul",
            "u.asm",
        ],
    );
    assert!(ok && !err.contains("To start it"), "{err}");

    let src = ".cpu sc61860\n.machine pc1403\n.entry GO\n.usage \"CALL &{GO}, then press DEF A\"\n\
               .org 0x8030\nlia 0x41\nGO: rtn\n";
    std::fs::write(dir.join("t.asm"), src).unwrap();
    let (ok, out, err) = sde(
        &dir,
        &[
            "put",
            "--dry-run",
            "-d",
            "pc1403",
            "-f",
            "wav",
            "--name",
            "p",
            "t.asm",
        ],
    );
    assert!(ok, "{err}");
    assert!(out.contains("machine code, 3 bytes, at &8030"), "{out}");
    assert!(
        err.contains("To start it:\n  CALL &8032, then press DEF A") && !err.contains("type CALL"),
        "{err}"
    );
}

#[test]
fn convert_takes_cuasms_built_in_include() {
    let dir = scratch("builtin");
    let src = ".cpu z80\n.machine pc1600\n.include \"PC1600.inc\"\n.org 0xC0C5\n.entry GO\nGO: call CLS\nret\n";
    std::fs::write(dir.join("p.asm"), src).unwrap();
    let (ok, out, err) = sde(&dir, &["convert", "p.asm", "p.bin"]);
    assert!(ok, "{out}{err}");
    let file = std::fs::read(dir.join("p.bin")).unwrap();
    assert!(file.ends_with(&[0xCD, 0x12, 0x01, 0xC9]), "{file:02X?}"); // call CLS (0112H), ret
}

fn source(dir: &Path, name: &str, machine: &str, cpu: &str, org: &str) {
    let op = if cpu == "z80" { "ret" } else { "rtn" };
    let text = format!(".cpu {cpu}\n.machine {machine}\n.entry GO\n.org {org}\n{op}\nGO: {op}\n{op}\n");
    std::fs::write(dir.join(name), text).unwrap();
}

fn good(dir: &Path, args: &[&str]) -> String {
    let (ok, out, err) = sde(dir, args);
    assert!(ok, "{args:?}: {err}");
    out
}

fn bad(dir: &Path, args: &[&str]) -> String {
    let (ok, out, err) = sde(dir, args);
    assert!(!ok, "{args:?}: {out}");
    err
}

/// `--start-address` and `--run-address` change the header, each on its own, not the code.
#[test]
fn addresses_go_into_the_header() {
    use sharpdx::pc1403::disk::{parse, DiskFile};
    let dir = scratch("addresses");
    source(&dir, "p.asm", "pc1500", "lh5801", "0x40C5");
    let header = |args: &[&str]| {
        good(&dir, &[&["convert", "p.asm"], args].concat());
        let b = std::fs::read(dir.join("p.ce158.bin")).unwrap();
        let h = sharpdx::header::find(&b).unwrap();
        (h.start_addr, h.run_addr, b[h.header_len..].to_vec())
    };
    let (start, run, code) = header(&[]);
    assert_eq!((start, run), (0x40C5, 0x40C6));
    assert_eq!(header(&["--start-address", "5000"]), (0x5000, 0x40C6, code.clone()));
    assert_eq!(header(&["--run-address", "40C7"]), (0x40C5, 0x40C7, code));
    assert!(bad(&dir, &["convert", "p.asm", "--start-address", "140C5"]).contains("is past FFFF"));
    // On the way to the computer too.
    let (ok, out, err) = sde(&dir, &["put", "--dry-run", "-d", "pc1500emul", "p.asm", "--start-address", "5000"]);
    assert!(ok && out.contains("loaded at &5000"), "{out}{err}");

    // PC-1600: the bank in the top byte.
    source(&dir, "z.asm", "pc1600", "z80", "0xC000");
    good(&dir, &["convert", "z.asm", "--start-address", "1C000", "--run-address", "2C001"]);
    let h = sharpdx::header::find(&std::fs::read(dir.join("z.pc1600.bin")).unwrap()).unwrap();
    assert_eq!((h.start_addr, h.run_addr), (0x1C000, 0x2C001));

    // PC-1403: the file holds a run address, the tape doesn't.
    source(&dir, "s.asm", "pc1403", "sc61860", "0x8030");
    good(&dir, &["convert", "s.asm", "--start-address", "9000", "--run-address", "9002"]);
    let file = parse(&std::fs::read(dir.join("s.ce140f.bin")).unwrap()).unwrap();
    assert!(matches!(file, DiskFile::Machine { start: 0x9000, entry: Some(0x9002), .. }));
    let e = bad(&dir, &["convert", "s.asm", "-f", "wav", "--run-address", "9002"]);
    assert!(e.contains("doesn't fit a PC-1403 tape"), "{e}");
    let e = bad(&dir, &["put", "--dry-run", "s.asm", "--run-address", "9002"]);
    assert!(e.contains("doesn't fit a PC-1403 tape"), "{e}");

    // Bytes still need both.
    std::fs::write(dir.join("b.bin"), [0xFD, 0xA8]).unwrap();
    let e = bad(&dir, &["convert", "b.bin", "--run-address", "9002"]);
    assert!(e.contains("--run-address needs --start-address"), "{e}");
}

/// `-f wav` and `-f tap` make the tape `put` would play.
#[test]
fn a_source_becomes_a_tape() {
    let dir = scratch("tape");
    for (machine, cpu, org) in
        [("pc1500", "lh5801", "0x40C5"), ("pc1600", "z80", "0xC000"), ("pc1360", "sc61860", "0x8030")]
    {
        source(&dir, "t.asm", machine, cpu, org);
        good(&dir, &["convert", "t.asm", "-f", "tap"]);
        good(&dir, &["convert", "t.asm", "-f", "wav"]);
        // The WAV holds the same file.
        good(&dir, &["convert", "t.wav", "back.tap", "-f", "tap"]);
        let tap = std::fs::read(dir.join("t.tap")).unwrap();
        assert_eq!(tap, std::fs::read(dir.join("back.tap")).unwrap(), "{machine}");
        // So does the program file of the source.
        good(&dir, &["convert", "t.asm", "file.bin"]);
        good(&dir, &["convert", "file.bin", "file.tap", "-f", "tap", "--name", "T"]);
        assert_eq!(tap, std::fs::read(dir.join("file.tap")).unwrap(), "{machine}");
    }
    assert!(bad(&dir, &["convert", "t.asm", "-f", "img"]).contains("-f takes binary, wav or tap"));
}

/// Onto a drive a source is text; `-f binary` stores the program.
#[test]
fn a_source_onto_a_drive() {
    let dir = scratch("drive");
    source(&dir, "s.asm", "pc1403, pc1360", "sc61860", "0x8030");
    source(&dir, "z.asm", "pc1600", "z80", "0xC000");
    good(&dir, &["convert", "-d", "pc1403", "s.asm", "host:inc:"]);
    assert!(dir.join("inc/S.ASM").exists());
    good(&dir, &["convert", "-f", "binary", "s.asm", "z.asm", "host:inc:"]);
    good(&dir, &["convert", "s.asm", "z.asm", "./"]);
    let read = |p: &str| std::fs::read(dir.join(p)).unwrap();
    assert_eq!(read("inc/S.BIN"), read("s.ce140f.bin"));
    assert_eq!(read("inc/Z.BIN"), read("z.pc1600.bin"));
    // -d picks among the source's computers.
    good(&dir, &["convert", "-f", "binary", "-d", "pc1360", "s.asm", "host:inc:T.BIN"]);
    assert_eq!(
        sharpdx::pc1403::disk::series(&read("inc/T.BIN")),
        Some(sharpdx::pc1403::tape::Series::Pc1360)
    );
    let e = bad(&dir, &["convert", "-f", "binary", "-d", "pc1600", "s.asm", "host:inc:U.BIN"]);
    assert!(e.contains(".machine does not name the PC-1600"), "{e}");
    let e = bad(&dir, &["convert", "--start-address", "9000", "s.asm", "host:inc:U.BIN"]);
    assert!(e.contains("add -f binary to assemble it"), "{e}");
    good(&dir, &["convert", "-f", "binary", "-I", "inc", "s.asm", "host:inc:V.BIN"]);
    source(&dir, "n.asm", "pc1401", "sc61860", "0x4030");
    let e = bad(&dir, &["convert", "-f", "binary", "n.asm", "host:inc:"]);
    assert!(e.contains("the PC-1401 has no disk drive"), "{e}");
    let e = bad(&dir, &["convert", "-f", "binary", "-I", "inc", "prog.asm", "host:inc:"]);
    assert!(e.contains("the PC-1500 has no disk drive"), "{e}");
}

/// The PC-1401, PC-1402, PC-1421 and PC-1261 have no drive: their machine code is a tape image, unless
/// `-f binary` or the setting asks for the file that keeps the run address.
#[test]
fn computers_without_a_drive_get_a_tape_image() {
    let dir = scratch("nodrive");
    for m in ["pc1401", "pc1402", "pc1421", "pc1261", "pc1260", "pc1262"] {
        source(&dir, "n.asm", m, "sc61860", "0x4030");
        assert!(good(&dir, &["convert", "n.asm"]).contains("-> n.tap "));
        let tap = std::fs::read(dir.join("n.tap")).unwrap();
        // The same from bytes, and the bytes again from the image.
        good(&dir, &["convert", "-d", m, "n.tap"]);
        std::fs::remove_file(dir.join("n.tap")).unwrap();
        good(&dir, &["convert", "-d", m, "n.pure.bin", "--start-address", "4030"]);
        assert_eq!(std::fs::read(dir.join("n.tap")).unwrap(), tap, "{m}");
        for input in [&["n.asm"][..], &["n.pure.bin", "-d", m, "--start-address", "4030"]] {
            let e = bad(&dir, &[&["convert", "--run-address", "4031"], input].concat());
            assert!(e.contains("-f binary first"), "{e}");
        }
    }
    assert!(!dir.join("n.ce140f.bin").exists());
    // A tape doesn't say whose it is: only -d makes it theirs.
    good(&dir, &["convert", "n.asm", "-f", "wav"]);
    std::fs::remove_file(dir.join("n.tap")).unwrap();
    assert!(good(&dir, &["convert", "-d", "pc1401", "n.wav"]).contains("-> N.tap "));
    assert!(good(&dir, &["convert", "n.wav"]).contains("-> N.ce140f.bin "));
    // The PC-1460 has one.
    source(&dir, "d.asm", "pc1460", "sc61860", "0x8030");
    assert!(good(&dir, &["convert", "d.asm"]).contains("-> d.ce140f.bin "));
    // A source that is also for a computer with a drive.
    source(&dir, "b.asm", "pc1401, pc1403", "sc61860", "0x8030");
    assert!(good(&dir, &["convert", "b.asm"]).contains("-> b.ce140f.bin "));

    // The file with both addresses, from the source and from bytes.
    let addressed = |path: &str| {
        let bytes = std::fs::read(dir.join(path)).unwrap();
        std::fs::remove_file(dir.join(path)).unwrap();
        let s = sharpdx::info::classify(&bytes);
        (s.load_addr, s.autorun.then_some(s.run_addr))
    };
    let set = ["--set", "pc1401.machine-file=ce140f"];
    source(&dir, "n.asm", "pc1401", "sc61860", "0x4030");
    let run = ["--run-address", "4031"];
    for how in [&["-f", "binary"][..], &set] {
        good(&dir, &[&["convert", "n.asm"], how, &run].concat());
        assert_eq!(addressed("n.ce140f.bin"), (0x4030, Some(0x4031)));
        good(&dir, &[&["convert", "n.pure.bin", "-d", "pc1401", "--start-address", "4030"], how, &run].concat());
        assert_eq!(addressed("n.ce140f.bin"), (0x4030, Some(0x4031)));
        good(&dir, &[&["convert", "-d", "pc1401", "N.tap"], how].concat());
        assert_eq!(addressed("N.ce140f.bin"), (0x4030, None));
    }
    good(&dir, &[&["convert", "-d", "pc1401", "n.wav"][..], &set].concat());
    assert_eq!(addressed("N.ce140f.bin"), (0x4030, None));
    // The setting works the other way round, too; -f goes before it.
    let tap = ["--set", "machine-file=tap"];
    assert!(good(&dir, &[&["convert", "b.asm"][..], &tap].concat()).contains("-> b.tap "));
    assert!(good(&dir, &[&["convert", "b.asm", "-f", "binary"][..], &tap].concat()).contains("-> b.ce140f.bin "));
}

/// A tape has 7 characters for the name; the file it is made from has none.
#[test]
fn a_long_name_is_cut_on_the_tape_only() {
    let dir = scratch("longname");
    source(&dir, "toolongname.asm", "pc1403", "sc61860", "0x8030");
    let warns = |args: &[&str]| {
        let (ok, out, err) = sde(&dir, args);
        assert!(ok, "{args:?}: {err}");
        format!("{out}{err}").contains("7 characters")
    };
    assert!(!warns(&["convert", "toolongname.asm"]));
    assert!(warns(&["convert", "toolongname.asm", "-f", "tap"]));
    assert!(!warns(&["convert", "toolongname.asm", "-f", "tap", "--name", "SHORT"]));
}
