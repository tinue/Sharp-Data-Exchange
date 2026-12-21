//! The decision line for the manual's examples, each with `--dry-run` and its own
//! `HOME`. What is plugged in differs from machine to machine, so only the
//! part of the line it doesn't change is compared.
#![cfg(feature = "cli")]

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sde_decide_{test}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("globe.bas"),
        "10 PSET (1,2)\n20 LLINE (0,0)-(5,5)\n30 PRINT TIME$\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("charset.bas"),
        "10 FOR I=0 TO 7\n20 PRINT DECI 255\n30 NEXT I\n",
    )
    .unwrap();
    std::fs::write(dir.join("hello.bas"), "10 PRINT \"HELLO\"\n20 GOTO 10\n").unwrap();
    dir
}

/// Whether `sde` succeeded, its stdout and its stderr.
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

/// stdout and stderr of a successful `sde`.
fn ok(dir: &Path, args: &[&str]) -> (String, String) {
    let (success, stdout, stderr) = sde(dir, args);
    assert!(success, "sde {args:?} failed: {stderr}");
    (stdout, stderr)
}

/// stderr of a failing `sde`.
fn fails(dir: &Path, args: &[&str]) -> String {
    let (success, _, stderr) = sde(dir, args);
    assert!(!success, "sde {args:?} should have failed");
    stderr
}

/// `link = serial` is no way to a computer that only has the cassette interface.
#[test]
fn a_link_the_computer_does_not_have() {
    let d = scratch("nolink");
    let serial = ["--set", "link=serial"];
    let put = ["put", "hello.bas", "-d", "pc1403", "--dry-run"];
    for args in [&put[..], &["get", "-d", "pc1403", "--dry-run"]] {
        let err = fails(&d, &[args, &serial[..]].concat());
        assert!(err.contains("the PC-1403 has no serial link"), "{err}");
    }
    // A tape needs no link setting.
    ok(&d, &[&put[..], &["-f", "wav"], &serial[..]].concat());
}

/// `convert` reads the file that was named, whatever it becomes.
#[test]
fn an_input_without_an_extension() {
    let d = scratch("noext");
    std::fs::write(d.join("noext"), "10 PRINT 1\n").unwrap();
    std::fs::write(d.join("noext.bas"), "10 PRINT \"THE OTHER FILE\"\n").unwrap();
    ok(&d, &["convert", "-d", "pc1500", "noext", "a.bbas"]);
    ok(&d, &["convert", "-d", "pc1500", "noext", "b.wav", "-f", "wav"]);
    assert!(std::fs::read(d.join("a.bbas")).unwrap().len() < 40);
    let (info, _) = ok(&d, &["info", "b.wav"]);
    assert!(!info.contains("OTHER"), "{info}");
    let err = fails(&d, &["convert", "-d", "pc1500", "hello"]);
    assert!(err.contains("hello"), "{err}");
}

/// A setting for one computer counts when sde finds that computer itself, not only with -d.
#[test]
fn settings_of_the_decided_computer() {
    let d = scratch("scoped");
    let set = ["--set", "pc1600.format=ascii"];
    let (out, _) = ok(&d, &[&["put", "globe.bas", "--dry-run"], &set[..]].concat());
    assert!(out.contains("3 ASCII lines"), "{out}");
    let (out, _) = ok(&d, &[&["put", "hello.bas", "--dry-run"], &set[..]].concat());
    assert!(!out.contains("ASCII lines"), "{out}");
}

#[test]
fn keywords_decide_the_computer() {
    let d = scratch("keywords");
    let (out, err) = ok(&d, &["put", "globe.bas", "--dry-run"]);
    assert!(
        err.starts_with("globe.bas: BASIC listing → PC-1600 (keywords: PSET, LLINE, TIME$) → "),
        "{err}"
    );
    assert!(out.contains("Dry run: would send"), "{out}");
    let (out, err) = ok(&d, &["put", "charset.bas", "--dry-run", "--set", "pc1403.link=audio"]);
    assert!(
        err.starts_with("charset.bas: BASIC listing → PC-1403 (setting device) → tape via \""),
        "{err}"
    );
    assert!(
        out.contains("PC-1403 (CE-126P) tape") && out.contains("nothing played"),
        "{out}"
    );
}

#[test]
fn the_setting_device_breaks_a_tie() {
    let d = scratch("tie");
    // Without the ports clue, nothing in hello.bas tells the computers apart.
    let (_, err) = ok(
        &d,
        &[
            "put",
            "hello.bas",
            "--dry-run",
            "--set",
            "detect.device=keywords",
        ],
    );
    assert!(
        err.starts_with("hello.bas: BASIC listing → PC-1500 (setting device) → serial "),
        "{err}"
    );
    let (_, err) = ok(
        &d,
        &[
            "put",
            "hello.bas",
            "--dry-run",
            "--set",
            "detect.device=keywords",
            "--set",
            "device=pc1403,pc1600",
            "--set",
            "pc1403.link=audio",
        ],
    );
    assert!(
        err.starts_with("hello.bas: BASIC listing → PC-1403 (setting device) → tape via"),
        "{err}"
    );
}

#[test]
fn an_extension_that_does_not_fit() {
    let d = scratch("ext");
    let code = sharpdx::convert::add_machine_header(
        &[0x9A],
        sharpdx::registry::Device::Pc1500,
        Some("P"),
        0x4000,
        None,
    )
    .unwrap();
    std::fs::write(d.join("prog.bas"), code).unwrap();
    let (_, err) = ok(&d, &["put", "prog.bas", "--dry-run"]);
    assert!(
        err.starts_with(
            "prog.bas: machine code, CE-158 header (extension .bas ignored) → PC-1500 → serial"
        ),
        "{err}"
    );
    let (out, _) = ok(&d, &["info", "prog.bas"]);
    assert!(
        out.contains("extension:")
            && out.contains(
                ".bas suggests BASIC; content is machine code, CE-158 header, so it was ignored"
            ),
        "{out}"
    );
}

#[test]
fn links_and_outputs() {
    let d = scratch("links");
    // The PC-1600 as a tape (pc1600.link = audio); pc1600emul is the emulator link.
    let (_, err) = ok(
        &d,
        &[
            "put",
            "globe.bas",
            "--dry-run",
            "--set",
            "pc1600.link=audio",
        ],
    );
    assert!(
        err.contains("→ PC-1600 (keywords: PSET, LLINE, TIME$) → tape via"),
        "{err}"
    );
    let (_, err) = ok(
        &d,
        &[
            "put",
            "globe.bas",
            "-d",
            "pc1600emul",
            "--dry-run",
            "--set",
            "emulator.dir=/nowhere",
        ],
    );
    assert!(
        // windows: ok, the emulator's link is always joined with /
        err.contains("→ PC-1600 (-d) → emulator /nowhere/calcu1600-rs232c.serial"),
        "{err}"
    );
    // A text file stays text, whatever it looks like.
    std::fs::copy(d.join("globe.bas"), d.join("globe.txt")).unwrap();
    let (_, err) = ok(&d, &["put", "globe.txt", "-d", "pc1600", "--dry-run"]);
    assert!(err.starts_with("globe.txt: text → PC-1600 (-d)"), "{err}");
}
