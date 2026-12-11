//! `cuasm_decode`, `cuasm_assemble` / `cuasm_free` and `cuasm_version` through their C
//! signatures.

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

use super::*;
use crate::sde_last_error;

fn blank() -> cuasm_insn {
    cuasm_insn {
        len: 0,
        flow: cuasm_flow::None,
        target: 0,
        has_target: false,
        undoc: false,
        data: false,
        text: [0x55; CUASM_TEXT_SIZE],
    }
}

fn decode_with(
    cpu: &str,
    addr: u16,
    bytes: &[u8],
    name: cuasm_name_fn,
    ctx: *mut c_void,
) -> Result<cuasm_insn, i32> {
    let cpu = CString::new(cpu).unwrap();
    let mut out = blank();
    let rc = unsafe {
        cuasm_decode(
            cpu.as_ptr(),
            addr,
            bytes.as_ptr(),
            bytes.len(),
            name,
            ctx,
            &mut out,
        )
    };
    if rc == 0 {
        Ok(out)
    } else {
        Err(rc)
    }
}

fn decode(cpu: &str, addr: u16, bytes: &[u8]) -> cuasm_insn {
    decode_with(cpu, addr, bytes, None, ptr::null_mut())
        .unwrap_or_else(|rc| panic!("{cpu} {bytes:02X?}: {rc}"))
}

fn text(i: &cuasm_insn) -> String {
    unsafe { CStr::from_ptr(i.text.as_ptr()) }
        .to_str()
        .unwrap()
        .to_string()
}

fn last_error() -> String {
    unsafe { CStr::from_ptr(sde_last_error()) }
        .to_string_lossy()
        .into_owned()
}

/// (len, flow, target, undoc, data, text)
type Summary = (u8, cuasm_flow, Option<u16>, bool, bool, String);

fn summary(i: &cuasm_insn) -> Summary {
    (
        i.len,
        i.flow,
        i.has_target.then_some(i.target),
        i.undoc,
        i.data,
        text(i),
    )
}

#[test]
fn version_is_the_crates() {
    let v = unsafe { CStr::from_ptr(cuasm_version()) }.to_str().unwrap();
    assert_eq!(v, cuasm::VERSION);
}

#[test]
fn known_instructions() {
    use cuasm_flow::*;
    let s = |t: &str| t.to_string();
    let cases: &[(&str, u16, &[u8], Summary)] = &[
        (
            "sc61860",
            0x4000,
            &[0x02, 0x12],
            (2, None, Option::None, false, false, s("lia 0x12")),
        ),
        (
            "sc61860",
            0x4002,
            &[0x78, 0x40, 0x10],
            (3, Call, Some(0x4010), false, false, s("call 0x4010")),
        ),
        (
            "lh5801",
            0x4000,
            &[0xBE, 0x12, 0x34],
            (3, Call, Some(0x1234), false, false, s("sjp 0x1234")),
        ),
        (
            "lh5801",
            0x4003,
            &[0xCD, 0xC0],
            (2, Vector, Some(0xFFC0), false, false, s("vmj 0xC0")),
        ),
        (
            "lh5801",
            0x4005,
            &[0x9A],
            (1, Return, Option::None, false, false, s("rtn")),
        ),
        (
            "lh5801",
            0x4006,
            &[0xF8],
            (1, Vector, Some(0xFFF8), true, false, s("vej 0xF8")),
        ),
        (
            "lh5803",
            0x4000,
            &[0xFD, 0x81],
            (2, None, Option::None, false, false, s("sie")),
        ),
        (
            "lh5801",
            0x4000,
            &[0xFD, 0xE9, 0x12, 0x34, 0x56],
            (
                5,
                None,
                Option::None,
                false,
                false,
                s("ani #(0x1234), 0x56"),
            ),
        ),
        (
            "z80",
            0x4000,
            &[0xCD, 0x34, 0x12],
            (3, Call, Some(0x1234), false, false, s("call 0x1234")),
        ),
        (
            "z80",
            0x4000,
            &[0xC9],
            (1, Return, Option::None, false, false, s("ret")),
        ),
        (
            "z80",
            0x4000,
            &[0xE9],
            (1, Indirect, Option::None, false, false, s("jp (hl)")),
        ),
        (
            "z80u",
            0x4000,
            &[0xDD, 0x7C],
            (2, None, Option::None, true, false, s("ld a, ixh")),
        ),
        (
            "z80u",
            0x4000,
            &[0xDD, 0xCB, 0x12, 0x46],
            (4, None, Option::None, false, false, s("bit 0, (ix + 0x12)")),
        ),
        // the CPU name in any case
        (
            "Z80",
            0x4000,
            &[0x76],
            (1, Halt, Option::None, false, false, s("halt")),
        ),
    ];
    for (cpu, addr, bytes, want) in cases {
        assert_eq!(
            &summary(&decode(cpu, *addr, bytes)),
            want,
            "{cpu} {bytes:02X?}"
        );
    }
}

#[test]
fn data_cases() {
    use cuasm_flow::None;
    let s = |t: &str| t.to_string();
    let cases: &[(&str, &[u8], Summary)] = &[
        // an alternative opcode of a mnemonic
        (
            "sc61860",
            &[0xCD],
            (1, None, Option::None, true, true, s(".db 0xCD ; nopw")),
        ),
        // a duplicate opcode; an undocumented one under .cpu z80
        (
            "z80",
            &[0xED, 0x4C],
            (2, None, Option::None, true, true, s(".db 0xED, 0x4C ; neg")),
        ),
        (
            "z80",
            &[0xDD, 0x7C],
            (
                2,
                None,
                Option::None,
                true,
                true,
                s(".db 0xDD, 0x7C ; ld a, ixh"),
            ),
        ),
        (
            "none",
            &[0x00, 0x01],
            (
                1,
                None,
                Option::None,
                false,
                true,
                s(".db 0x00 ; unknown opcode"),
            ),
        ),
    ];
    for (cpu, bytes, want) in cases {
        assert_eq!(&summary(&decode(cpu, 0, bytes)), want, "{cpu} {bytes:02X?}");
    }
    // an LH5801 opcode it does not know
    let i = decode("lh5801", 0, &[0xFD, 0x00]);
    assert!(
        i.data && text(&i).ends_with("; unknown opcode"),
        "{}",
        text(&i)
    );
}

#[test]
fn too_few_bytes_says_how_many() {
    for (cpu, bytes, need) in [
        ("sc61860", &[0x78, 0x40][..], 3),
        ("lh5801", &[0xBE][..], 3),
        ("lh5803", &[0xFD][..], 2),
        ("lh5801", &[0xFD, 0xE9, 0x12, 0x34][..], 5),
        ("z80", &[0xCD][..], 3),
        ("z80u", &[0xDD, 0xCB][..], 4),
        ("z80", &[][..], 1),
    ] {
        assert_eq!(
            decode_with(cpu, 0, bytes, None, ptr::null_mut()).err(),
            Some(need),
            "{cpu} {bytes:02X?}"
        );
    }
    // *out stays untouched; NULL bytes with n == 0 is an empty buffer, not an error
    let c = CString::new("z80").unwrap();
    let mut out = blank();
    assert_eq!(
        unsafe {
            cuasm_decode(
                c.as_ptr(),
                0,
                ptr::null(),
                0,
                None,
                ptr::null_mut(),
                &mut out,
            )
        },
        1
    );
    assert_eq!(out.len, 0);
}

/// The callback's context: names for some addresses, and the addresses it was asked.
struct Ctx {
    names: Vec<(u16, CString)>,
    asked: Vec<u16>,
}

unsafe extern "C" fn lookup(ctx: *mut c_void, addr: u16) -> *const c_char {
    let ctx = &mut *(ctx as *mut Ctx);
    ctx.asked.push(addr);
    ctx.names
        .iter()
        .find(|(a, _)| *a == addr)
        .map_or(ptr::null(), |(_, n)| n.as_ptr())
}

#[test]
fn names_through_the_callback() {
    let mut ctx = Ctx {
        names: vec![
            (0x1234, CString::new("MAIN").unwrap()),
            (0x7A00, CString::new("BUF").unwrap()),
            (0x0015, CString::new("").unwrap()), // "" is no name
            (0x0040, CString::new("PORT").unwrap()),
        ],
        asked: Vec::new(),
    };
    let p = &mut ctx as *mut Ctx as *mut c_void;
    let t =
        |cpu: &str, bytes: &[u8]| text(&decode_with(cpu, 0x4000, bytes, Some(lookup), p).unwrap());
    assert_eq!(t("z80", &[0xCD, 0x34, 0x12]), "call MAIN");
    assert_eq!(t("z80", &[0x3A, 0x00, 0x7A]), "ld a, (BUF)");
    assert_eq!(t("z80", &[0x21, 0x15, 0x00]), "ld hl, 0x0015");
    assert_eq!(t("lh5801", &[0xBE, 0x12, 0x34]), "sjp MAIN");
    assert_eq!(t("sc61860", &[0x78, 0x12, 0x34]), "call MAIN");
    // bytes and ports are never named
    assert_eq!(t("z80", &[0x3E, 0x40]), "ld a, 0x40");
    assert_eq!(t("z80", &[0xD3, 0x40]), "out (0x40), a");
    // .db: the comment's instruction is named as well
    assert_eq!(
        t("z80", &[0xED, 0x63, 0x34, 0x12]),
        ".db 0xED, 0x63, 0x34, 0x12 ; ld (MAIN), hl"
    );
    assert_eq!(ctx.asked, [0x1234, 0x7A00, 0x0015, 0x1234, 0x1234, 0x1234]);
}

#[test]
fn null_callback_prints_numbers() {
    let i = decode_with("z80", 0, &[0xCD, 0x34, 0x12], None, ptr::null_mut()).unwrap();
    assert_eq!(text(&i), "call 0x1234");
}

#[test]
fn long_names_are_cut_at_a_character_boundary() {
    // "call " and 30 two-byte characters: 65 bytes; 63 would end inside the 30th.
    let mut ctx = Ctx {
        names: vec![(0x1234, CString::new("é".repeat(30)).unwrap())],
        asked: Vec::new(),
    };
    let p = &mut ctx as *mut Ctx as *mut c_void;
    let i = decode_with("z80", 0, &[0xCD, 0x34, 0x12], Some(lookup), p).unwrap();
    assert_eq!(text(&i), format!("call {}", "é".repeat(29)));
    assert_eq!(i.text[63], 0);
}

#[test]
fn bad_arguments() {
    let mut out = blank();
    let bytes = [0u8];
    let c = CString::new("pdp11").unwrap();
    let rc = unsafe {
        cuasm_decode(
            c.as_ptr(),
            0,
            bytes.as_ptr(),
            1,
            None,
            ptr::null_mut(),
            &mut out,
        )
    };
    assert_eq!(rc, SDE_ERR);
    assert_eq!(last_error(), "unknown CPU 'pdp11'");
    assert_eq!(out.len, 0, "*out untouched");

    let z = CString::new("z80").unwrap();
    for rc in unsafe {
        [
            cuasm_decode(
                ptr::null(),
                0,
                bytes.as_ptr(),
                1,
                None,
                ptr::null_mut(),
                &mut out,
            ),
            cuasm_decode(
                z.as_ptr(),
                0,
                bytes.as_ptr(),
                1,
                None,
                ptr::null_mut(),
                ptr::null_mut(),
            ),
            cuasm_decode(
                z.as_ptr(),
                0,
                ptr::null(),
                1,
                None,
                ptr::null_mut(),
                &mut out,
            ),
        ]
    } {
        assert_eq!(rc, SDE_ERR_ARGS);
    }
    // a good call clears the last error
    assert!(decode_with("z80", 0, &bytes, None, ptr::null_mut()).is_ok());
    assert_eq!(last_error(), "");
}

/// No instruction's text without names comes near 63 bytes, and none is longer than 5
/// bytes: every first and second byte, with a few bytes after them, for every CPU.
#[test]
fn texts_fit_without_names() {
    let mut longest = (0, String::new());
    for cpu in ["sc61860", "lh5801", "lh5803", "z80", "z80u", "none"] {
        for b0 in 0..=255u8 {
            for b1 in 0..=255u8 {
                for (b2, b3) in [(0x00, 0x00), (0xFF, 0xFF), (0x80, 0x46)] {
                    let i = decode(cpu, 0xFFFE, &[b0, b1, b2, b3, 0x12]);
                    assert!(i.len <= 5);
                    let t = text(&i);
                    if t.len() > longest.0 {
                        longest = (t.len(), format!("{cpu}: {t}"));
                    }
                }
            }
        }
    }
    eprintln!("longest text: {longest:?}");
    assert!(longest.0 <= 50, "{longest:?}");
}

// ── cuasm_assemble ──────────────────────────────────────────────────────────

/// The files a C caller serves, and the buffer it lends `cuasm_assemble` until the next
/// call (as `cuasm_read_fn` allows).
struct Disk {
    files: Vec<(&'static str, &'static str)>,
    lent: Vec<u8>,
    asked: Vec<String>,
}

unsafe extern "C" fn disk_read(
    ctx: *mut c_void,
    path: *const c_char,
    len: *mut usize,
) -> *const u8 {
    let disk = &mut *(ctx as *mut Disk);
    let path = CStr::from_ptr(path).to_str().unwrap().to_string();
    disk.asked.push(path.clone());
    match disk.files.iter().find(|(p, _)| *p == path) {
        Some((_, text)) => {
            disk.lent = text.as_bytes().to_vec();
            *len = disk.lent.len();
            disk.lent.as_ptr()
        }
        None => ptr::null(),
    }
}

/// An answer of `cuasm_assemble` as text, released.
fn take(p: *mut c_char) -> String {
    assert!(!p.is_null());
    let answer = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    unsafe { cuasm_free(p) };
    answer
}

/// The answer of `cuasm_assemble` for `request`, as text; and what `cuasm::request::run`
/// answers for the same request and files.
fn assemble(request: &str, files: &[(&'static str, &'static str)]) -> (String, String) {
    let mut disk = Disk {
        files: files.to_vec(),
        lent: Vec::new(),
        asked: Vec::new(),
    };
    let req = CString::new(request).unwrap();
    let p = unsafe {
        cuasm_assemble(
            req.as_ptr(),
            Some(disk_read),
            &mut disk as *mut Disk as *mut c_void,
        )
    };
    let answer = take(p);
    let mut read = |path: &str| {
        files
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, t)| t.as_bytes().to_vec())
    };
    (answer, cuasm::request::run(request, &mut read))
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap()
}

const INC: (&str, &str) = ("/w/x.inc", "X = 0x41\n");

#[test]
fn assemble_reads_an_include_through_the_callback() {
    let src = ".cpu sc61860\n.include \"x.inc\"\n.org 0x8030\nlia X\nrtn\n";
    let (c, rust) = assemble(r#"{"source": "/w/main.asm"}"#, &[("/w/main.asm", src), INC]);
    assert_eq!(c, rust);
    let a = json(&c);
    assert_eq!(a["exit"], 0, "{a}");
    assert_eq!(a["sources"], serde_json::json!(["/w/main.asm", "/w/x.inc"]));
    assert_eq!(a["files"][0]["path"], "/w/main.bin");
    assert_eq!(a["files"][0]["base64"], "AkE3"); // 02 41 37: lia 0x41, rtn
}

#[test]
fn assemble_answers_a_missing_file() {
    let src = ".cpu sc61860\n.include \"gone.inc\"\n";
    let (c, rust) = assemble(r#"{"source": "/w/main.asm"}"#, &[("/w/main.asm", src)]);
    assert_eq!(c, rust);
    let a = json(&c);
    assert_eq!(
        (a["exit"].as_i64(), a["ok"].as_bool()),
        (Some(1), Some(false)),
        "{a}"
    );
    assert!(
        a["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("not found"),
        "{a}"
    );
    // The main source itself missing.
    let (c, rust) = assemble(r#"{"source": "/w/none.asm"}"#, &[]);
    assert_eq!(c, rust);
    assert_eq!(json(&c)["exit"], 1);
}

#[test]
fn assemble_reports_an_error_diagnostic() {
    let src = ".cpu sc61860\n.org 0x8030\nlia Y\n";
    let (c, rust) = assemble(r#"{"source": "/w/main.asm"}"#, &[("/w/main.asm", src)]);
    assert_eq!(c, rust);
    let a = json(&c);
    assert_eq!(a["exit"], 1);
    let d = &a["diagnostics"][0];
    assert_eq!(
        (
            d["severity"].as_str(),
            d["file"].as_str(),
            d["line"].as_i64()
        ),
        (Some("error"), Some("/w/main.asm"), Some(3))
    );
    assert!(
        a["rendered"].as_str().unwrap().contains("main.asm:3:"),
        "{a}"
    );
    assert_eq!(a["files"], serde_json::json!([]));
}

/// The paths of an answer's files.
fn paths(a: &serde_json::Value) -> Vec<String> {
    a["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_string())
        .collect()
}

/// A file of an answer, decoded.
fn file(a: &serde_json::Value, path: &str) -> Vec<u8> {
    let f = a["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .unwrap();
    super::loadable::base64_decode(f["base64"].as_str().unwrap()).unwrap()
}

/// cuasm writes the plain bytes; libsharpdx adds the tape, as `cuasm -f load` did up to
/// cuasm 0.9.0.
#[test]
fn assemble_writes_the_loadable_tape() {
    let src = ".cpu sc61860\n.machine pc1403\n.include \"x.inc\"\n.org 0x8030\nlia X\nrtn\n";
    let (c, _) = assemble(
        r#"{"source": "/w/main.asm", "name": "demo"}"#,
        &[("/w/main.asm", src), INC],
    );
    let a = json(&c);
    assert_eq!(a["exit"], 0, "{a}");
    assert_eq!(paths(&a), ["/w/main.tap"]);
    let tape =
        sharpdx::pc1403::machine_tape(&[0x02, 0x41, 0x37], Some("DEMO"), 0x8030, None).unwrap();
    assert_eq!(file(&a, "/w/main.tap"), tape);

    // The default name is the source's; `bin,load` gives both, `bin` the plain file only.
    let (c, _) = assemble(
        r#"{"source": "/w/main.asm", "formats": "bin,load"}"#,
        &[("/w/main.asm", src), INC],
    );
    let a = json(&c);
    assert_eq!(paths(&a), ["/w/main.tap", "/w/main.bin"]);
    assert_eq!(
        file(&a, "/w/main.tap"),
        sharpdx::pc1403::machine_tape(&[0x02, 0x41, 0x37], Some("MAIN"), 0x8030, None).unwrap()
    );
    let (c, rust) = assemble(
        r#"{"source": "/w/main.asm", "formats": "bin"}"#,
        &[("/w/main.asm", src), INC],
    );
    assert_eq!(paths(&json(&c)), ["/w/main.bin"]);
    assert_eq!(json(&c)["files"], json(&rust)["files"]);

    // A shortened name is a warning.
    let (c, _) = assemble(
        r#"{"source": "/w/main.asm", "name": "toolongname"}"#,
        &[("/w/main.asm", src), INC],
    );
    let a = json(&c);
    assert_eq!(
        (a["exit"].as_i64(), a["diagnostics"][0]["severity"].as_str()),
        (Some(0), Some("warning")),
        "{a}"
    );
    assert!(
        a["rendered"]
            .as_str()
            .unwrap()
            .contains("at most 7 characters"),
        "{a}"
    );
}

/// What Calc-U's loaders ask: `load` with the debug info, whose outputs name the loadable
/// file beside the plain one.
#[test]
fn assemble_load_with_debug_names_the_loadable_file() {
    let src = ".cpu lh5801\n.machine pc1500\n.entry GO\n.org 0x40C5\nGO: rtn\n";
    let (c, _) = assemble(
        r#"{"source": "/w/p.asm", "formats": "load", "debug": true}"#,
        &[("/w/p.asm", src)],
    );
    let a = json(&c);
    assert_eq!(
        paths(&a),
        ["/w/p.ce158.bin", "/w/p.bin", "/w/p.dbg.json"],
        "{a}"
    );
    let h = sharpdx::header::find(&file(&a, "/w/p.ce158.bin")).unwrap();
    assert_eq!((h.start_addr, h.run_addr), (0x40C5, 0x40C5));
    let dbg: serde_json::Value = serde_json::from_slice(&file(&a, "/w/p.dbg.json")).unwrap();
    assert_eq!(dbg["outputs"][0]["file"], "p.bin");
    assert_eq!(
        dbg["outputs"][0]["loadable"],
        serde_json::json!({"file": "p.ce158.bin", "format": "ce158", "header_len": 27})
    );
}

/// Several machines and a module: one CE-158 file; the answer and the debug info keep the
/// names for the loader (Calc-U checks its model against them).
#[test]
fn assemble_load_keeps_the_machines_and_modules() {
    let src = ".cpu lh5801\n.machine pc1500, pc1500a\n.mem ce161\n.org 0x00C5\nrtn\n";
    let (c, _) = assemble(
        r#"{"source": "/w/p.asm", "formats": "load", "debug": true}"#,
        &[("/w/p.asm", src)],
    );
    let a = json(&c);
    assert_eq!(
        paths(&a),
        ["/w/p.ce158.bin", "/w/p.bin", "/w/p.dbg.json"],
        "{a}"
    );
    assert_eq!(
        a["program"]["machines"],
        serde_json::json!(["pc1500", "pc1500a"])
    );
    assert_eq!(a["program"]["mem"], serde_json::json!({"mem": ["ce161"]}));
    let dbg: serde_json::Value = serde_json::from_slice(&file(&a, "/w/p.dbg.json")).unwrap();
    assert_eq!(dbg["machines"], serde_json::json!(["pc1500", "pc1500a"]));
    assert_eq!(dbg["mem"], serde_json::json!({"mem": ["ce161"]}));
}

/// One file per output; a ROM image (`size=`) stays plain by default; the PC-1600 file
/// carries the bank.
#[test]
fn assemble_outputs_and_banks() {
    let src = ".cpu z80\n.machine pc1600\n.org 0x8000\nnop\n.bank B, base=0xC000, number=2\nGO: ret\n.entry GO\n\
               .bank R, base=0x4000, size=2\n.db 1\n";
    let (c, _) = assemble(r#"{"source": "/w/p.asm"}"#, &[("/w/p.asm", src)]);
    let a = json(&c);
    assert_eq!(
        paths(&a),
        ["/w/p.pc1600.bin", "/w/p-B.pc1600.bin", "/w/p-R.bin"],
        "{a}"
    );
    let h = sharpdx::header::find(&file(&a, "/w/p-B.pc1600.bin")).unwrap();
    assert_eq!((h.start_addr, h.run_addr), (0x2_C000, 0x2_C000));
}

#[test]
fn assemble_load_refusals() {
    // No `.machine`: the default is the plain file; asking for `load` is a bad request.
    let src = ".cpu sc61860\n.org 0x8030\nrtn\n";
    let (c, rust) = assemble(r#"{"source": "/w/main.asm"}"#, &[("/w/main.asm", src)]);
    assert_eq!(c, rust);
    let (c, _) = assemble(
        r#"{"source": "/w/main.asm", "formats": "load"}"#,
        &[("/w/main.asm", src)],
    );
    let a = json(&c);
    assert_eq!(a["exit"], 2);
    assert!(
        a["error"].as_str().unwrap().contains("no `.machine`"),
        "{a}"
    );
    let (c, _) = assemble(
        r#"{"source": "/w/main.asm", "formats": "elf"}"#,
        &[("/w/main.asm", src)],
    );
    assert_eq!(
        json(&c)["error"],
        "-f elf: unknown format `elf`; known: bin, load"
    );
    // A header that cannot be written: an error, no file.
    let src = ".cpu lh5801\n.machine pc1500\n.org 0x40C5\nrtn\n";
    let (c, _) = assemble(
        r#"{"source": "/w/main.asm", "name": "é"}"#,
        &[("/w/main.asm", src)],
    );
    let a = json(&c);
    assert_eq!(
        (a["exit"].as_i64(), a["files"].as_array().unwrap().len()),
        (Some(1), 0),
        "{a}"
    );
    assert!(
        a["rendered"]
            .as_str()
            .unwrap()
            .ends_with("1 error; nothing written\n"),
        "{a}"
    );
}

#[test]
fn assemble_bad_requests_have_cuasms_shape() {
    let keys = |v: &serde_json::Value| {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };
    // cuasm's own bad request, for the shape.
    let (c, rust) = assemble(r#"{"source": ""}"#, &[]);
    assert_eq!(c, rust);
    let theirs = json(&c);
    assert_eq!(theirs["exit"], 2);

    let p = unsafe { cuasm_assemble(ptr::null(), Some(disk_read), ptr::null_mut()) };
    let null = json(&take(p));
    let bad = [0x7B_u8, 0xFF, 0x7D, 0]; // "{\xFF}"
    let p = unsafe { cuasm_assemble(bad.as_ptr() as *const c_char, None, ptr::null_mut()) };
    let utf8 = json(&take(p));
    for (a, msg) in [(&null, "request: NULL"), (&utf8, "request: not UTF-8")] {
        assert_eq!(keys(a), keys(&theirs));
        assert_eq!(
            (a["ok"].as_bool(), a["exit"].as_i64(), a["error"].as_str()),
            (Some(false), Some(2), Some(msg))
        );
        assert_eq!(
            a["rendered"].as_str().unwrap(),
            format!("cuasm: error: {msg}\n")
        );
    }
    unsafe { cuasm_free(ptr::null_mut()) }; // ignored
}

#[test]
fn assemble_without_a_callback_finds_no_file() {
    let req = CString::new(r#"{"source": "/w/main.asm"}"#).unwrap();
    let p = unsafe { cuasm_assemble(req.as_ptr(), None, ptr::null_mut()) };
    let a = json(&take(p));
    assert_eq!(a["exit"], 1, "{a}");
}
