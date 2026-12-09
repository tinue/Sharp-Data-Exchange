//! `sde config` and the settings that commands read (Manual §4), each test with its own
//! `HOME`.
#![cfg(feature = "cli")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn home(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sde_config_{test}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run `sde` in `dir` (which is also `HOME`), with `stdin`; success, stdout, stderr.
fn sde_in(dir: &Path, args: &[&str], stdin: &str) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sde"))
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let (success, stdout, stderr) = sde_in(dir, args, "");
    assert!(success, "sde {args:?} failed: {stderr}");
    stdout
}

fn fails(dir: &Path, args: &[&str]) -> String {
    let (success, _, stderr) = sde_in(dir, args, "");
    assert!(!success, "sde {args:?} should have failed");
    stderr
}

fn rc(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".sderc")).unwrap_or_default()
}

#[test]
fn set_get_unset_list() {
    let d = home("basics");
    std::fs::write(d.join(".sderc"), "# mine\npc1600emul.port = /tmp/emu\n").unwrap();
    assert_eq!(
        ok(&d, &["config", "get", "emulator.dir"])
            .split_whitespace()
            .next(),
        Some("/tmp/emu")
    );

    assert_eq!(
        ok(&d, &["config", "set", "device", "pc1600", "PC1403"]).trim(),
        "device = pc1600, pc1403"
    );
    ok(&d, &["config", "set", "pc1600.eol", "crlf"]);
    assert!(fails(&d, &["config", "set", "eol", "dos"]).contains("one of auto, lf, crlf, cr"));
    assert!(fails(&d, &["config", "set", "start-address", "1000"]).contains("unknown setting"));
    assert!(fails(&d, &["config", "set", "pc1600.verbose", "true"]).contains("unknown setting"));
    assert!(ok(&d, &["config", "get", "pc1600.eol"]).starts_with("crlf"));
    assert!(ok(&d, &["config", "get", "pc1403.eol"]).contains("built-in"));

    // Setting emulator.dir replaces the legacy line; comments stay.
    ok(&d, &["config", "set", "emulator.dir", "/tmp/new"]);
    assert_eq!(
        rc(&d),
        "# mine\nemulator.dir = /tmp/new\ndevice = pc1600, pc1403\npc1600.eol = crlf\n"
    );

    // Alone, `config` is the setup, which needs a terminal.
    assert!(fails(&d, &["config"]).contains("needs a terminal"));
    let list = ok(&d, &["config", "list"]);
    assert!(list.lines().any(|l| l.starts_with("device")
        && l.contains("pc1600, pc1403")
        && l.contains("~/.sderc")));
    assert!(list
        .lines()
        .any(|l| l.starts_with("hints") && l.contains("built-in")));
    assert!(list.lines().any(|l| l.starts_with("pc1600.eol")));

    assert!(ok(&d, &["config", "unset", "pc1600.eol"]).contains("removed"));
    assert!(ok(&d, &["config", "unset", "pc1600.eol"]).contains("was not set"));
}

#[test]
fn bad_lines_are_warned_about_and_can_be_removed() {
    let d = home("bad");
    std::fs::write(d.join(".sderc"), "colour = red\neol = dos\n").unwrap();
    let (success, _, stderr) = sde_in(&d, &["config", "get", "eol"], "");
    assert!(success);
    assert_eq!(stderr.matches("WARNING").count(), 2, "{stderr}");
    ok(&d, &["config", "unset", "colour"]);
    ok(&d, &["config", "unset", "eol"]);
    assert_eq!(rc(&d), "");
}

#[test]
fn pick_from_a_list() {
    let d = home("pick");
    let (success, stdout, stderr) = sde_in(&d, &["config", "pick", "eol"], "3\n");
    assert!(success, "{stderr}");
    assert!(
        stdout.contains("  3  crlf") && stdout.ends_with("eol = crlf\n"),
        "{stdout}"
    );
    let (success, ..) = sde_in(&d, &["config", "pick", "device"], "2, 1\n");
    assert!(success);
    assert!(rc(&d).contains("device = pc1600, pc1500\n"), "{}", rc(&d));
    // A wrong answer is asked again; Enter keeps the value.
    let (success, stdout, _) = sde_in(&d, &["config", "pick", "eol"], "9\n\n");
    assert!(
        success && stdout.contains("from 1 to 4") && stdout.contains("[crlf]"),
        "{stdout}"
    );
    assert!(stdout.ends_with("eol unchanged\n"), "{stdout}");
    let (success, _, stderr) = sde_in(&d, &["config", "pick", "eol"], "");
    assert!(!success && stderr.contains("nothing written"), "{stderr}");
    assert!(fails(&d, &["config", "pick", "leader"]).contains("no fixed choice"));
}

/// The settings reach the commands: `device` picks convert's computer, `eol` the line
/// ends, `--set` beats the file, an option beats both.
#[test]
fn commands_read_the_settings() {
    let d = home("commands");
    std::fs::write(d.join("hi.bas"), "10 PRINT \"HI\"\n").unwrap();
    std::fs::write(d.join(".sderc"), "device = pc1403, pc1500\neol = crlf\n").unwrap();
    ok(&d, &["convert", "hi.bas"]);
    assert!(
        d.join("hi.tap").exists(),
        "device = pc1403 first: a PC-1403 tape image"
    );
    ok(&d, &["convert", "hi.tap", "a.bas"]);
    assert_eq!(
        std::fs::read(d.join("a.bas")).unwrap(),
        b"10 PRINT \"HI\"\r\n"
    );
    ok(&d, &["convert", "hi.tap", "b.bas", "--set", "eol=cr"]);
    assert_eq!(
        std::fs::read(d.join("b.bas")).unwrap(),
        b"10 PRINT \"HI\"\r"
    );
    ok(
        &d,
        &[
            "convert", "hi.tap", "c.bas", "--set", "eol=cr", "--eol", "lf",
        ],
    );
    assert_eq!(
        std::fs::read(d.join("c.bas")).unwrap(),
        b"10 PRINT \"HI\"\n"
    );
    // Per computer: the PC-1403's key wins over the key for all.
    ok(
        &d,
        &["convert", "hi.tap", "e.bas", "--set", "pc1403.eol=lf"],
    );
    assert_eq!(
        std::fs::read(d.join("e.bas")).unwrap(),
        b"10 PRINT \"HI\"\n"
    );
    assert!(fails(&d, &["convert", "hi.bas", "--set", "eol"]).contains("key=value"));
    // `leader` and `sample-rate` shape a written tape.
    ok(
        &d,
        &[
            "convert",
            "hi.bas",
            "t.wav",
            "-f",
            "wav",
            "--set",
            "sample-rate=22050",
            "--set",
            "pc1403.leader=0.5",
        ],
    );
    let w = std::fs::read(d.join("t.wav")).unwrap();
    assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 22050);
    let secs = (w.len() - 44) as f64 / 2.0 / 22050.0;
    assert!(secs < 3.0, "a 0.5 s leader: {secs:.1} s");
    // dry-run as a setting: nothing written.
    ok(
        &d,
        &[
            "put",
            "hi.bas",
            "-d",
            "pc1403",
            "-f",
            "wav",
            "--set",
            "pc1403.dry-run=true",
        ],
    );
}
