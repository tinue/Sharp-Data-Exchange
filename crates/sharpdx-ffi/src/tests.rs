//! Exercises the `extern "C"` surface from Rust, plus the generated-file drift guards.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;

use crate::*;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sharpdx/tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn take_buf(ptr: *mut u8, len: usize) -> Vec<u8> {
    assert!(!ptr.is_null());
    let v = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
    unsafe { sde_buf_free(ptr, len) };
    v
}

fn last_error() -> String {
    unsafe { CStr::from_ptr(sde_last_error()) }
        .to_string_lossy()
        .into_owned()
}

#[test]
fn tokenize_matches_ce158_payload() {
    let src = fixture("depreciation.bas");
    let name = CString::new("depreciation").unwrap();
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let rc = unsafe {
        sde_tokenize(
            SdeDevice::Pc1500,
            1,
            SdeSegmentMarker::Wire,
            name.as_ptr(),
            src.as_ptr(),
            src.len(),
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    let got = take_buf(out, out_len);
    let want = fixture("depreciation-tokenized-ce158header.bin");
    assert_eq!(&got[27..], &want[27..], "payload");
    assert_eq!(&got[..5], &want[..5]);
}

#[test]
fn tokenize_segment_marker_wire_vs_memory() {
    let src = b"5 \"A\"\n10 END\n#SEGMENT\n5 \"B\"\n10 END\n";
    let name = CString::new("split").unwrap();

    let mut wire = ptr::null_mut();
    let mut wire_len = 0usize;
    let rc = unsafe {
        sde_tokenize(
            SdeDevice::Pc1600,
            0,
            SdeSegmentMarker::Wire,
            name.as_ptr(),
            src.as_ptr(),
            src.len(),
            &mut wire,
            &mut wire_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    let wire_bytes = take_buf(wire, wire_len);

    let mut mem = ptr::null_mut();
    let mut mem_len = 0usize;
    let rc = unsafe {
        sde_tokenize(
            SdeDevice::Pc1600,
            0,
            SdeSegmentMarker::Memory,
            name.as_ptr(),
            src.as_ptr(),
            src.len(),
            &mut mem,
            &mut mem_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    let mem_bytes = take_buf(mem, mem_len);

    assert_eq!(
        wire_bytes.len(),
        mem_bytes.len() + 2,
        "Memory drops the 2 pacing bytes"
    );
    assert!(wire_bytes.windows(3).any(|w| w == [0xFF, 0x00, 0x00]));
    assert!(!mem_bytes.windows(3).any(|w| w == [0xFF, 0x00, 0x00]));
    assert!(mem_bytes.contains(&0xFF));
}

#[test]
fn detokenize_roundtrips_pc1600_fixture() {
    let data = fixture("depreciation-tokenized-pc1600header.bin");
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let rc = unsafe {
        sde_detokenize(
            SdeDevice::Pc1600,
            data.as_ptr(),
            data.len(),
            SdeLineEnding::Platform,
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    let listing = take_buf(out, out_len);

    // Feed it back through sde_convert (content-driven) and expect the same payload.
    let name = CString::new("depreciation").unwrap();
    let mut b = ptr::null_mut();
    let mut b_len = 0usize;
    let mut kind = SdeContent::Unknown;
    let rc = unsafe {
        sde_convert(
            SdeDevice::Pc1600,
            name.as_ptr(),
            listing.as_ptr(),
            listing.len(),
            SdeLineEnding::Platform,
            &mut b,
            &mut b_len,
            &mut kind,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    assert!(matches!(kind, SdeContent::AsciiBasic));
    let retok = take_buf(b, b_len);
    assert_eq!(&retok[16..], &data[16..]);
}

#[test]
fn detect_reports_kinds() {
    let mut kind = SdeContent::Unknown;
    let ascii = b"10 PRINT 1\n20 END\n";
    assert_eq!(
        unsafe { sde_detect(ascii.as_ptr(), ascii.len(), &mut kind) },
        SDE_OK
    );
    assert!(matches!(kind, SdeContent::AsciiBasic));

    let ce = fixture("depreciation-tokenized-ce158header.bin");
    assert_eq!(
        unsafe { sde_detect(ce.as_ptr(), ce.len(), &mut kind) },
        SDE_OK
    );
    assert!(matches!(kind, SdeContent::Ce158Basic));
}

#[test]
fn headerless_blob_via_convert_is_an_error_with_message() {
    let blob = [0x00u8, 0x0A, 0x07, 0x22, 0x41, 0x22, 0xF1, 0xB3, 0x30, 0x0D];
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let mut kind = SdeContent::Unknown;
    let rc = unsafe {
        sde_convert(
            SdeDevice::Pc1500,
            ptr::null(),
            blob.as_ptr(),
            blob.len(),
            SdeLineEnding::Platform,
            &mut out,
            &mut out_len,
            &mut kind,
        )
    };
    assert_eq!(rc, SDE_ERR);
    assert!(!last_error().is_empty());
    // ...but sde_detokenize accepts it as a bare payload.
    let rc = unsafe {
        sde_detokenize(
            SdeDevice::Pc1500,
            blob.as_ptr(),
            blob.len(),
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    let listing = take_buf(out, out_len);
    assert_eq!(listing, b"10 \"A\"WAIT 0\n");

    // Same payload, explicit CRLF override.
    let rc = unsafe {
        sde_detokenize(
            SdeDevice::Pc1500,
            blob.as_ptr(),
            blob.len(),
            SdeLineEnding::CrLf,
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    assert_eq!(take_buf(out, out_len), b"10 \"A\"WAIT 0\r\n");
}

#[test]
fn malformed_payload_returns_error_not_panic() {
    let bad = [0x00u8, 0x0A, 0x40, 0x0D]; // length 0x40 but nothing follows
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let rc = unsafe {
        sde_detokenize(
            SdeDevice::Pc1500,
            bad.as_ptr(),
            bad.len(),
            SdeLineEnding::Platform,
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_ERR);
    assert!(last_error().contains("malformed") || last_error().contains("length"));
}

#[test]
fn null_args_rejected() {
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let rc = unsafe {
        sde_tokenize(
            SdeDevice::Pc1500,
            0,
            SdeSegmentMarker::Wire,
            ptr::null(),
            ptr::null(),
            5,
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_ERR_ARGS);
}

// ---- disk sides ------------------------------------------------------------------

fn floppy_side(fixture: &str, side: sharpdx::floppy_image::Side) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sharpdx/tests/fixtures/floppy")
        .join(fixture);
    sharpdx::floppy_image::read_path(&p)
        .unwrap()
        .side(side)
        .to_vec()
}

fn list(side: &[u8]) -> (Vec<(String, SdeDiskKind, u32)>, u32) {
    let mut entries = [SdeDirEntry {
        name: [0; 13],
        attr: 0,
        month: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        size: 0,
        kind: SdeDiskKind::Unknown,
        load_addr: 0,
        run_addr: 0,
    }; SDE_DISK_MAX_ENTRIES];
    let (mut count, mut free) = (0usize, 0u32);
    let rc = unsafe {
        sde_disk_list(
            side.as_ptr(),
            side.len(),
            entries.as_mut_ptr(),
            entries.len(),
            &mut count,
            &mut free,
        )
    };
    assert_eq!(rc, SDE_OK, "{}", last_error());
    let out = entries[..count]
        .iter()
        .map(|e| {
            let name = unsafe { CStr::from_ptr(e.name.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            (name, e.kind, e.size)
        })
        .collect();
    (out, free)
}

#[test]
fn disk_list_and_get() {
    use sharpdx::floppy_image::Side;
    let side = floppy_side("dw.floppy.yaml", Side::A);
    let (files, free) = list(&side);
    assert_eq!(
        files,
        vec![
            ("GLOBUS.BAS".to_string(), SdeDiskKind::Basic, 5967),
            ("BIO.BAS".to_string(), SdeDiskKind::Basic, 2059)
        ]
    );
    assert_eq!(free, 53760);

    let name = CString::new("bio.bas").unwrap();
    let (mut out, mut out_len, mut kind) = (ptr::null_mut(), 0usize, SdeDiskKind::Unknown);
    let rc = unsafe {
        sde_disk_get(
            side.as_ptr(),
            side.len(),
            name.as_ptr(),
            SdeDiskGetMode::Auto,
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
            &mut kind,
        )
    };
    assert_eq!(rc, SDE_OK, "{}", last_error());
    assert_eq!(kind, SdeDiskKind::Basic);
    let listing = String::from_utf8(take_buf(out, out_len)).unwrap();
    assert!(
        listing
            .lines()
            .next()
            .unwrap()
            .chars()
            .next()
            .unwrap()
            .is_ascii_digit(),
        "{listing}"
    );

    let rc = unsafe {
        sde_disk_get(
            side.as_ptr(),
            side.len(),
            name.as_ptr(),
            SdeDiskGetMode::Payload,
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, SDE_OK);
    assert_eq!(take_buf(out, out_len).len(), 2059 - 16);

    let missing = CString::new("NOPE.BAS").unwrap();
    let rc = unsafe {
        sde_disk_get(
            side.as_ptr(),
            side.len(),
            missing.as_ptr(),
            SdeDiskGetMode::Raw,
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, SDE_ERR_NOT_FOUND);
    assert_eq!(last_error(), "file not found: NOPE.BAS");
    assert_eq!(unsafe { CStr::from_ptr(sde_last_error_code()) }, c"disk.not-found");

    let blank = floppy_side("dw.floppy.yaml", Side::B);
    let mut count = 0usize;
    let rc = unsafe {
        sde_disk_list(
            blank.as_ptr(),
            blank.len(),
            ptr::null_mut(),
            0,
            &mut count,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, SDE_ERR_NOT_FORMATTED);
    let rc = unsafe {
        sde_disk_list(
            blank.as_ptr(),
            100,
            ptr::null_mut(),
            0,
            &mut count,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, SDE_ERR_ARGS);
}

#[test]
fn disk_put_and_delete() {
    use sharpdx::floppy_image::Side;
    let mut side = floppy_side("formatted.floppy.yaml", Side::A);
    let when = SdeDiskTime {
        month: 9,
        day: 22,
        hour: 12,
        minute: 0,
        second: 0,
    };
    let put = |side: &mut Vec<u8>, name: &str, data: &[u8], mode, start, run, flags| {
        let n = CString::new(name).unwrap();
        unsafe {
            sde_disk_put(
                side.as_mut_ptr(),
                side.len(),
                n.as_ptr(),
                data.as_ptr(),
                data.len(),
                mode,
                start,
                run,
                flags,
                &when,
            )
        }
    };
    let listing = b"10 PRINT \"HI\"\n20 END\n";
    assert_eq!(
        put(&mut side, "HI.BAS", listing, SdeDiskPutMode::Auto, 0, 0, 0),
        SDE_OK,
        "{}",
        last_error()
    );
    assert_eq!(
        put(
            &mut side,
            "HIA.BAS",
            listing,
            SdeDiskPutMode::AsciiListing,
            0,
            0,
            0
        ),
        SDE_OK
    );
    assert_eq!(
        put(
            &mut side,
            "NOTE.TXT",
            "Grüße\n".as_bytes(),
            SdeDiskPutMode::Auto,
            0,
            0,
            0
        ),
        SDE_OK
    );
    assert_eq!(
        put(
            &mut side,
            "MC.BIN",
            &[0xC9],
            SdeDiskPutMode::Machine,
            0x01C000,
            SDE_DISK_NO_RUN,
            0
        ),
        SDE_OK
    );
    let pun = b"                 50                     1 MARTIN\r\n\x1A";
    assert_eq!(
        put(&mut side, "SCORE.PUN", pun, SdeDiskPutMode::Auto, 0, 0, 0),
        SDE_OK
    );
    assert_eq!(
        put(
            &mut side,
            "SCORE.BAS",
            pun,
            SdeDiskPutMode::Tokenize,
            0,
            0,
            0
        ),
        SDE_OK,
        "{}",
        last_error()
    );
    let before = side.clone();
    assert_eq!(
        put(&mut side, "HI.BAS", listing, SdeDiskPutMode::Auto, 0, 0, 0),
        SDE_ERR_EXISTS
    );
    assert_eq!(
        put(&mut side, "BLOB", &[0, 1, 2], SdeDiskPutMode::Auto, 0, 0, 0),
        SDE_ERR
    );
    assert_eq!(
        put(
            &mut side,
            "BAD NAME",
            listing,
            SdeDiskPutMode::Auto,
            0,
            0,
            0
        ),
        SDE_ERR_BAD_NAME
    );
    assert_eq!(
        put(
            &mut side,
            "BIG",
            &vec![1u8; 70000],
            SdeDiskPutMode::Raw,
            0,
            0,
            0
        ),
        SDE_ERR_DISK_FULL
    );
    assert_eq!(side, before, "a failed put must not change the side");
    assert_eq!(
        put(
            &mut side,
            "HI.BAS",
            b"10 END\n",
            SdeDiskPutMode::Auto,
            0,
            0,
            SDE_DISK_FORCE
        ),
        SDE_OK
    );

    let (files, _) = list(&side);
    let kinds: Vec<(&str, SdeDiskKind)> = files.iter().map(|(n, k, _)| (n.as_str(), *k)).collect();
    assert_eq!(
        kinds,
        vec![
            ("HI.BAS", SdeDiskKind::Basic),
            ("HIA.BAS", SdeDiskKind::AsciiBasic),
            ("NOTE.TXT", SdeDiskKind::Text),
            ("MC.BIN", SdeDiskKind::Machine),
            ("SCORE.PUN", SdeDiskKind::Text),
            ("SCORE.BAS", SdeDiskKind::Basic)
        ]
    );

    let pat = CString::new("HI*.BAS").unwrap();
    let mut deleted = 0usize;
    let rc =
        unsafe { sde_disk_delete(side.as_mut_ptr(), side.len(), pat.as_ptr(), 0, &mut deleted) };
    assert_eq!((rc, deleted), (SDE_OK, 2));
    let rc =
        unsafe { sde_disk_delete(side.as_mut_ptr(), side.len(), pat.as_ptr(), 0, &mut deleted) };
    assert_eq!(rc, SDE_ERR_NOT_FOUND);
    assert_eq!(list(&side).0.len(), 4);
}

// The CE-140F's needs: a PC-1403 file kept raw with no timestamp, NAME, SET "P"/" "
// and INIT.
#[test]
fn disk_rename_set_attr_format_and_untimed_raw_put() {
    use sharpdx::floppy_image::Side;
    let mut side = floppy_side("formatted.floppy.yaml", Side::A);
    let pc1403 = [
        0xFF, 0x20, 0x00, 0x00, 0x21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x0F, 0xFF, 0x00, 0x0A, 0x05,
        0xDE, 0x37, 0x0D, 0xFF,
    ];
    let n = CString::new("T.BAS").unwrap();
    let rc = unsafe {
        sde_disk_put(
            side.as_mut_ptr(),
            side.len(),
            n.as_ptr(),
            pc1403.as_ptr(),
            pc1403.len(),
            SdeDiskPutMode::Raw,
            0,
            0,
            SDE_DISK_NO_TIME,
            ptr::null(),
        )
    };
    assert_eq!(rc, SDE_OK, "{}", last_error());
    // The directory entry's time and date are zero; the bytes come back as stored.
    assert_eq!(&side[0x600 + 0x16..0x600 + 0x1A], &[0, 0, 0, 0]);
    let (mut out, mut out_len) = (ptr::null_mut(), 0usize);
    let rc = unsafe {
        sde_disk_get(
            side.as_ptr(),
            side.len(),
            n.as_ptr(),
            SdeDiskGetMode::Raw,
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
            ptr::null_mut(),
        )
    };
    assert_eq!(rc, SDE_OK);
    assert_eq!(take_buf(out, out_len), pc1403);

    let (from, to, other) = (
        CString::new("t.bas").unwrap(),
        CString::new("U.BAS").unwrap(),
        CString::new("V.BAS").unwrap(),
    );
    assert_eq!(
        unsafe { sde_disk_rename(side.as_mut_ptr(), side.len(), from.as_ptr(), to.as_ptr()) },
        SDE_OK
    );
    assert_eq!(list(&side).0[0].0, "U.BAS");
    assert_eq!(
        unsafe { sde_disk_rename(side.as_mut_ptr(), side.len(), from.as_ptr(), other.as_ptr()) },
        SDE_ERR_NOT_FOUND
    );

    let mut count = 0usize;
    let pat = CString::new("*.BAS").unwrap();
    assert_eq!(
        unsafe {
            sde_disk_set_attr(
                side.as_mut_ptr(),
                side.len(),
                pat.as_ptr(),
                0x01,
                0,
                &mut count,
            )
        },
        SDE_OK
    );
    assert_eq!((count, side[0x600 + 0x0B]), (1, 0x21));
    assert_eq!(
        unsafe { sde_disk_rename(side.as_mut_ptr(), side.len(), to.as_ptr(), other.as_ptr()) },
        SDE_ERR_PROTECTED
    );
    assert_eq!(
        unsafe {
            sde_disk_set_attr(
                side.as_mut_ptr(),
                side.len(),
                to.as_ptr(),
                0,
                0x01,
                ptr::null_mut(),
            )
        },
        SDE_OK
    );
    assert_eq!(side[0x600 + 0x0B], 0x20);
    let none = CString::new("*.TXT").unwrap();
    assert_eq!(
        unsafe {
            sde_disk_set_attr(
                side.as_mut_ptr(),
                side.len(),
                none.as_ptr(),
                0x01,
                0,
                ptr::null_mut(),
            )
        },
        SDE_ERR_NOT_FOUND
    );

    assert_eq!(
        unsafe { sde_disk_format(side.as_mut_ptr(), side.len()) },
        SDE_OK
    );
    assert_eq!(side, floppy_side("formatted.floppy.yaml", Side::A));
    assert_eq!(
        unsafe { sde_disk_format(side.as_mut_ptr(), 100) },
        SDE_ERR_ARGS
    );
}

// ---- file kind ---------------------------------------------------------------------

fn file_kind(data: &[u8]) -> String {
    let mut kind = ptr::null();
    assert_eq!(
        unsafe { sde_file_kind(data.as_ptr(), data.len(), &mut kind) },
        SDE_OK
    );
    unsafe { CStr::from_ptr(kind) }.to_str().unwrap().to_owned()
}

fn file_info(data: &[u8]) -> SdeFileInfo {
    let mut info = std::mem::MaybeUninit::<SdeFileInfo>::uninit();
    assert_eq!(
        unsafe { sde_file_info(data.as_ptr(), data.len(), info.as_mut_ptr()) },
        SDE_OK
    );
    unsafe { info.assume_init() }
}

fn cstr(p: *const std::ffi::c_char) -> String {
    unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned()
}

fn ml_file(device: sharpdx::Device, name: Option<&str>, start: u32, run: Option<u32>) -> Vec<u8> {
    sharpdx::convert::add_machine_header(&[0xFD, 0xA8, 0x9A], device, name, start, run).unwrap()
}

#[test]
fn file_kind_tokens() {
    assert_eq!(file_kind(&fixture("depreciation.bas")), "basic-ascii");
    assert_eq!(
        file_kind(&fixture("depreciation-tokenized-ce158header.bin")),
        "basic-pc1500"
    );
    assert_eq!(
        file_kind(&fixture("depreciation-tokenized-pc1600header.bin")),
        "basic-pc1600"
    );
    assert_eq!(
        file_kind(&ml_file(sharpdx::Device::Pc1500, None, 0x4000, None)),
        "ml-lh5801"
    );
    assert_eq!(
        file_kind(&ml_file(sharpdx::Device::Pc1600, None, 0x4000, None)),
        "ml-z80"
    );
    assert_eq!(file_kind(b"just some text\n"), "text");
    assert_eq!(file_kind(&[0x00, 0x01, 0x02]), "raw");
    // An empty buffer may come with a NULL pointer.
    let mut kind = ptr::null();
    assert_eq!(unsafe { sde_file_kind(ptr::null(), 0, &mut kind) }, SDE_OK);
    assert_eq!(cstr(kind), "empty");
}

#[test]
fn file_kind_reports_damaged_but_info_keeps_the_kind() {
    let ml = ml_file(sharpdx::Device::Pc1500, None, 0x4000, None);
    let cut = &ml[..ml.len() - 1];
    assert_eq!(file_kind(cut), "damaged");
    let info = file_info(cut);
    assert_eq!(cstr(info.kind), "ml-lh5801");
    assert_eq!(info.problems, SDE_PROBLEM_TRUNCATED);
    assert_ne!(info.problems & SDE_PROBLEM_FATAL, 0);
    // Trailing bytes are not fatal.
    let mut long = ml.clone();
    long.push(0);
    assert_eq!(file_kind(&long), "ml-lh5801");
    assert_eq!(file_info(&long).problems, SDE_PROBLEM_TRAILING);
}

#[test]
fn file_info_loader_fields() {
    let info = file_info(&ml_file(
        sharpdx::Device::Pc1500,
        Some("prog"),
        0x38C5,
        None,
    ));
    assert_eq!(cstr(info.kind), "ml-lh5801");
    assert_eq!(
        (
            info.problems,
            info.payload_offset,
            info.payload_len,
            info.load_addr,
            info.run_addr,
            info.autorun
        ),
        (0, 27, 3, 0x38C5, 0xFFFF, 0)
    );
    assert_eq!(cstr(info.name.as_ptr()), "PROG");

    let info = file_info(&ml_file(
        sharpdx::Device::Pc1600,
        None,
        0x01_C000,
        Some(0x01_C000),
    ));
    assert_eq!(cstr(info.kind), "ml-z80");
    assert_eq!(
        (
            info.payload_offset,
            info.payload_len,
            info.load_addr,
            info.run_addr,
            info.autorun
        ),
        (16, 3, 0x01_C000, 0x01_C000, 1)
    );
    assert_eq!(cstr(info.name.as_ptr()), "");

    let bas = fixture("depreciation-tokenized-ce158header.bin");
    let info = file_info(&bas);
    assert_eq!(cstr(info.kind), "basic-pc1500");
    assert_eq!(
        (info.payload_offset, info.payload_len, info.load_addr),
        (27, bas.len() - 27, 0)
    );
    assert_eq!(cstr(info.name.as_ptr()), "depreciation");
}

#[test]
fn file_kind_null_arguments() {
    let data = [1u8, 2, 3];
    assert_eq!(
        unsafe { sde_file_kind(data.as_ptr(), data.len(), ptr::null_mut()) },
        SDE_ERR_ARGS
    );
    let mut kind = ptr::null();
    assert_eq!(
        unsafe { sde_file_kind(ptr::null(), 3, &mut kind) },
        SDE_ERR_ARGS
    );
    assert_eq!(
        unsafe { sde_file_info(data.as_ptr(), data.len(), ptr::null_mut()) },
        SDE_ERR_ARGS
    );
}

// ---- generated-file drift guards -------------------------------------------------

fn wav_encode(image: &[u8], leader_ms: u32, name: Option<&str>) -> Vec<u8> {
    let name = name.map(|n| CString::new(n).unwrap());
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let rc = unsafe {
        sde_wav_encode(
            image.as_ptr(),
            image.len(),
            22050,
            leader_ms,
            name.as_ref().map_or(ptr::null(), |n| n.as_ptr()),
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    take_buf(out, out_len)
}

#[test]
fn wav_round_trip_both_formats() {
    for fixture_name in [
        "depreciation-tokenized-ce158header.bin",
        "depreciation-tokenized-pc1600header.bin",
    ] {
        let image = fixture(fixture_name);
        let wav = wav_encode(&image, 500, Some("DEPR"));
        assert_eq!(
            file_kind(&wav),
            if fixture_name.contains("ce158") {
                "wav-pc1500"
            } else {
                "wav-pc1600"
            }
        );

        let (mut count, mut issues) = (0usize, 0usize);
        assert_eq!(
            unsafe { sde_wav_count(wav.as_ptr(), wav.len(), &mut count, &mut issues) },
            SDE_OK
        );
        assert_eq!((count, issues), (1, 0));

        let mut out = ptr::null_mut();
        let mut out_len = 0usize;
        let mut f = std::mem::MaybeUninit::<SdeWavFile>::uninit();
        let rc = unsafe {
            sde_wav_decode(
                wav.as_ptr(),
                wav.len(),
                0,
                &mut out,
                &mut out_len,
                f.as_mut_ptr(),
            )
        };
        assert_eq!(rc, SDE_OK, "err: {}", last_error());
        let got = take_buf(out, out_len);
        let f = unsafe { f.assume_init() };
        assert_eq!(cstr(f.name.as_ptr()), "DEPR");
        assert_eq!(f.kind, SdeTapeKind::Basic);
        // Same payload; the CE-158 name field now says DEPR.
        assert_eq!(
            got[got.len() - f.payload_len..],
            image[image.len() - f.payload_len..]
        );
        assert_eq!(file_info(&got).payload_len, f.payload_len);

        // Past the last file: an argument error.
        let rc = unsafe {
            sde_wav_decode(
                wav.as_ptr(),
                wav.len(),
                1,
                &mut out,
                &mut out_len,
                ptr::null_mut(),
            )
        };
        assert_eq!(rc, SDE_ERR_ARGS);
    }
}

/// A PC-1403 tape image in, a PC-1403 tape out; decoding gives the tape image back, with
/// the new name.
#[test]
fn wav_round_trip_pc1403() {
    let tap = fixture("pc1403/tap/CHRONO.tap");
    let wav = wav_encode(&tap, 500, Some("clock"));
    assert_eq!(file_kind(&wav), "wav-pc1403");
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let mut f = std::mem::MaybeUninit::<SdeWavFile>::uninit();
    let rc = unsafe {
        sde_wav_decode(
            wav.as_ptr(),
            wav.len(),
            0,
            &mut out,
            &mut out_len,
            f.as_mut_ptr(),
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    let got = take_buf(out, out_len);
    let f = unsafe { f.assume_init() };
    assert_eq!(
        (f.format, f.kind, cstr(f.name.as_ptr()).as_str()),
        (SdeTapeFormat::Pc1403Ce126p, SdeTapeKind::Basic, "CLOCK")
    );
    let (a, b) = (
        sharpdx::pc1403::tape::parse(&got).unwrap(),
        sharpdx::pc1403::tape::parse(&tap).unwrap(),
    );
    assert_eq!(
        (a.name.as_str(), &a.payload, a.problems.len()),
        ("CLOCK", &b.payload, 0)
    );
    assert_eq!(f.payload_len, b.payload.len());
    assert_eq!(file_kind(&got), "basic-pc1403");
}

#[test]
fn wav_errors() {
    let mut count = 0usize;
    let not_wav = b"10 PRINT 1\n";
    assert_eq!(
        unsafe { sde_wav_count(not_wav.as_ptr(), not_wav.len(), &mut count, ptr::null_mut()) },
        SDE_ERR_WAV_FORMAT
    );
    // A valid WAV of silence: no signal.
    let mut silent = wav_encode(
        &fixture("depreciation-tokenized-ce158header.bin"),
        500,
        None,
    );
    silent[44..].fill(0);
    assert_eq!(
        unsafe { sde_wav_count(silent.as_ptr(), silent.len(), &mut count, ptr::null_mut()) },
        SDE_ERR_WAV_NO_SIGNAL
    );
    assert_eq!(file_kind(&silent), "damaged");
    // A headerless input can't be encoded.
    let mut out = ptr::null_mut();
    let mut out_len = 0usize;
    let raw = [1u8, 2, 3];
    let rc = unsafe {
        sde_wav_encode(
            raw.as_ptr(),
            raw.len(),
            48000,
            0,
            ptr::null(),
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_ERR_WAV_UNSUPPORTED);
    assert!(last_error().contains("header"), "{}", last_error());
    // Too low a sample rate for a tape to load.
    let image = fixture("depreciation-tokenized-ce158header.bin");
    let rc = unsafe {
        sde_wav_encode(
            image.as_ptr(),
            image.len(),
            8000,
            0,
            ptr::null(),
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_ERR_WAV_UNSUPPORTED);
}

#[test]
fn header_is_current() {
    // build.rs regenerates include/sharpdx.h on every build; just assert it is non-empty
    // and mentions the entry points (a stale header would still list the old signatures,
    // but at minimum this catches a missing regeneration).
    let h = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../include/sharpdx.h"),
    )
    .unwrap();
    for sym in [
        "sde_tokenize",
        "sde_detokenize",
        "sde_convert",
        "sde_detect",
        "SdeDevice",
        "SdeLineEnding",
        "SdeSegmentMarker",
        "sde_disk_list",
        "sde_disk_get",
        "sde_disk_put",
        "sde_disk_delete",
        "SdeDirEntry",
        "sde_file_kind",
        "sde_file_info",
        "SdeFileInfo",
        "SDE_PROBLEM_FATAL",
        // declared with or without the feature `asm`
        "cuasm_decode",
        "cuasm_version",
        "cuasm_insn",
        "cuasm_name_fn",
        "cuasm_assemble",
        "cuasm_free",
        "cuasm_read_fn",
        // declared with or without the feature `io`
        "sde_io_plan",
        "sde_io_run",
        "sde_io_plan_free",
        "sde_io_free",
        "sde_io_canceller_new",
        "sde_io_cancel",
        "sde_io_canceller_free",
        "sde_io_event_fn",
        "CUASM_FLOW_VECTOR",
    ] {
        assert!(h.contains(sym), "generated header missing {sym}");
    }
}

fn ffi_tokenize(device: SdeDevice, with_header: i32, name: Option<&str>, src: &[u8]) -> Vec<u8> {
    let name = name.map(|n| CString::new(n).unwrap());
    let (mut out, mut out_len) = (ptr::null_mut(), 0usize);
    let rc = unsafe {
        sde_tokenize(
            device,
            with_header,
            SdeSegmentMarker::Memory,
            name.as_ref().map_or(ptr::null(), |n| n.as_ptr()),
            src.as_ptr(),
            src.len(),
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    take_buf(out, out_len)
}

fn ffi_detokenize(device: SdeDevice, data: &[u8]) -> String {
    let (mut out, mut out_len) = (ptr::null_mut(), 0usize);
    let rc = unsafe {
        sde_detokenize(
            device,
            data.as_ptr(),
            data.len(),
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
        )
    };
    assert_eq!(rc, SDE_OK, "err: {}", last_error());
    String::from_utf8(take_buf(out, out_len)).unwrap()
}

fn ffi_payload(data: &[u8]) -> Result<Vec<u8>, String> {
    let (mut out, mut out_len) = (ptr::null_mut(), 0usize);
    match unsafe { sde_payload(data.as_ptr(), data.len(), &mut out, &mut out_len) } {
        SDE_OK => Ok(take_buf(out, out_len)),
        _ => Err(last_error()),
    }
}

#[test]
fn pc1403_tokenize_detokenize_and_tape_image() {
    let src = fixture("pc1403/program.bas");
    let ram = fixture("pc1403/program.ram.bin");
    // Bare: the program area's lines, as the ROM stores them (no FF markers).
    let bare = ffi_tokenize(SdeDevice::Pc1403, 0, None, &src);
    assert_eq!(bare, &ram[1..ram.len() - 1]);
    // With the header: a CSAVE tape image.
    let tap = ffi_tokenize(SdeDevice::Pc1403, 1, Some("prog"), &src);
    assert_eq!(file_kind(&tap), "basic-pc1403");
    let fi = file_info(&tap);
    assert_eq!(
        (fi.payload_offset, fi.payload_len, fi.problems),
        (0, bare.len(), 0)
    );
    assert_eq!(cstr(fi.name.as_ptr()), "PROG");
    assert_eq!(ffi_payload(&tap).unwrap(), bare);
    // Both de-tokenize to the same listing; the bare form needs the device, and may be
    // the whole program area with its markers.
    let listing = ffi_detokenize(SdeDevice::Pc1500, &tap);
    assert_eq!(ffi_detokenize(SdeDevice::Pc1403, &bare), listing);
    assert_eq!(ffi_detokenize(SdeDevice::Pc1403, &ram), listing);
    assert!(
        listing.starts_with("10 \"A\":CLEAR:WAIT 0:USING\n"),
        "{listing}"
    );
    // sde_convert de-tokenizes a tape image and reports its content.
    let (mut out, mut out_len, mut kind) = (ptr::null_mut(), 0usize, SdeContent::Unknown);
    let rc = unsafe {
        sde_convert(
            SdeDevice::Pc1500,
            ptr::null(),
            tap.as_ptr(),
            tap.len(),
            SdeLineEnding::Lf,
            &mut out,
            &mut out_len,
            &mut kind,
        )
    };
    assert_eq!(rc, SDE_OK);
    assert_eq!(String::from_utf8(take_buf(out, out_len)).unwrap(), listing);
    assert!(matches!(kind, SdeContent::Pc1403Basic));
}

#[test]
fn pc1360_tokenize_detokenize_and_tape_image() {
    let src = fixture("pc1360/program.bas");
    let ram = fixture("pc1360/program.ram.bin");
    // Bare: the program area's lines, as the PC-1360 ROM stores them (no FF markers).
    let bare = ffi_tokenize(SdeDevice::Pc1360, 0, None, &src);
    assert_eq!(bare, &ram[1..ram.len() - 1]);
    // With the header: a PC-1360 CSAVE tape image (ID 72).
    let tap = ffi_tokenize(SdeDevice::Pc1360, 1, Some("prog"), &src);
    assert_eq!((tap[0], file_kind(&tap).as_str()), (0x72, "basic-pc1360"));
    assert_eq!(ffi_payload(&tap).unwrap(), bare);
    // The tape image names its computer, whatever device is passed; the bare lines need it.
    let listing = ffi_detokenize(SdeDevice::Pc1403, &tap);
    assert_eq!(ffi_detokenize(SdeDevice::Pc1360, &bare), listing);
    assert_eq!(ffi_detokenize(SdeDevice::Pc1360k, &ram), listing);
    assert!(
        listing.starts_with("10 REMPC-1360 TEST\n20 CLEAR:DIM A$(10)*16\n"),
        "{listing}"
    );
    let mut kind = SdeContent::Unknown;
    assert_eq!(
        unsafe { sde_detect(tap.as_ptr(), tap.len(), &mut kind) },
        SDE_OK
    );
    assert!(matches!(kind, SdeContent::Pc1360Basic));
    // The kanji words are tokens only for the PC-1360K.
    let k = b"10 A=KLEN(\"X\")\n";
    assert_eq!(
        &ffi_tokenize(SdeDevice::Pc1360k, 0, None, k)[5..7],
        &[0xFE, 0xD3]
    );
    assert_eq!(
        &ffi_tokenize(SdeDevice::Pc1360, 0, None, k)[5..8],
        &[b'K', 0xFE, 0xD2]
    );
}

#[test]
fn pc1403_tape_image_info() {
    let tap = fixture("pc1403/tap/CHRONO.tap");
    let mut t: SdeTapeImage = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { sde_tape_image_info(tap.as_ptr(), tap.len(), &mut t) },
        SDE_OK
    );
    assert_eq!((t.tape_id, t.payload_len, t.problems), (0x70, 236, 0));
    assert_eq!(cstr(t.name.as_ptr()), "CHRONO");
    assert_eq!(cstr(t.password.as_ptr()), "");

    let code = sharpdx::convert::add_machine_header(
        &[1, 2, 3, 4],
        sharpdx::Device::Pc1403,
        Some("AB"),
        0x8100,
        None,
    )
    .unwrap();
    assert_eq!(file_kind(&code), "ml-sc61860");
    let fi = file_info(&code);
    assert_eq!(
        (fi.load_addr, fi.run_addr, fi.autorun, fi.payload_len),
        (0x8100, 0, 0, 4)
    );
    assert_eq!(
        unsafe { sde_tape_image_info(code.as_ptr(), code.len(), &mut t) },
        SDE_OK
    );
    assert_eq!(
        (t.tape_id, t.start_addr, t.reserved, t.payload_len),
        (0x76, 0x8100, [0; 4], 4)
    );
    assert_eq!(ffi_payload(&code).unwrap(), [1, 2, 3, 4]);

    // A flipped data byte: still read, but damaged.
    let mut bad = code.clone();
    bad[20] ^= 1;
    assert_eq!(file_kind(&bad), "damaged");
    assert_eq!(
        unsafe { sde_tape_image_info(bad.as_ptr(), bad.len(), &mut t) },
        SDE_OK
    );
    assert_ne!(t.problems & SDE_PROBLEM_BAD_PAYLOAD, 0);
    assert!(ffi_payload(&bad).unwrap_err().contains("checksum"));

    assert_eq!(
        unsafe { sde_tape_image_info(b"10 END\n".as_ptr(), 7, &mut t) },
        SDE_ERR
    );
    assert!(ffi_payload(b"10 END\n").is_err());
    // The other headers' payloads.
    let ce = fixture("depreciation-tokenized-ce158header.bin");
    assert_eq!(ffi_payload(&ce).unwrap(), &ce[27..]);
}
