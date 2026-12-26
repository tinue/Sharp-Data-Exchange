//! C ABI over the pure core, for embedding in C / C++ / Swift.
//!
//! Contract:
//! * every entry point returns `int32_t`: `0` = OK, negative = error.
//! * on error, `sde_last_error()` returns a thread-local, NUL-terminated message,
//!   valid until the next `sde_*` call on the same thread, and `sde_last_error_code()` the
//!   name of its code.
//! * `*out` / `*out_len` receive a Rust-allocated buffer the caller must release with
//!   `sde_buf_free`.
//! * panics never cross the boundary (`catch_unwind`).

use std::cell::RefCell;
use std::ffi::{c_char, c_int, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use sharpdx::detect::Content;
use sharpdx::detokenize::LineEnding;
use sharpdx::registry::Device;
use sharpdx::scanner::SegmentMarker;
use sharpdx::{msg, Message};

pub const SDE_OK: i32 = 0;
pub const SDE_ERR: i32 = -1;
pub const SDE_ERR_PANIC: i32 = -2;
pub const SDE_ERR_ARGS: i32 = -3;

mod disk;
pub use disk::*;
mod info;
pub use info::*;
mod wav;
pub use wav::*;
#[cfg(feature = "asm")]
mod asm;
#[cfg(feature = "asm")]
pub use asm::*;
#[cfg(feature = "io")]
mod io;
#[cfg(feature = "io")]
mod settings;
#[cfg(feature = "io")]
mod transfer;
#[cfg(feature = "io")]
mod places;
#[cfg(feature = "io")]
mod pocket;
#[cfg(feature = "io")]
mod serve;
#[cfg(feature = "io")]
mod message_json;
#[cfg(feature = "io")]
pub use io::*;

#[cfg(test)]
mod tests;

/// Target machine family.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum SdeDevice {
    Pc1500 = 0,
    Pc1600 = 1,
    /// PC-1403 / PC-1403H: its own tokens and line rules; the header is a tape image
    /// (`.tap`).
    Pc1403 = 2,
    /// PC-1401 / PC-1402: the PC-1403's line rules and tape images, its own keywords
    /// and characters.
    Pc1401 = 3,
    /// PC-1360 / PC-1365: `FE xx` tokens and compiled line numbers; the header is a tape
    /// image (`.tap`, `CSAVE` ID 72).
    Pc1360 = 4,
    /// PC-1360K / PC-1365K: the PC-1360, its tokenizer also knowing the kanji words.
    Pc1360k = 5,
    /// PC-1421: the PC-1401 with financial BASIC (its keywords, `n` and `i`).
    Pc1421 = 6,
    /// PC-1460: the PC-1403 with more keywords, in the same tape images and disk files.
    Pc1460 = 7,
    /// PC-1260 / PC-1261 / PC-1262: the PC-1403's line rules and tape images, its own
    /// keywords and characters.
    Pc1261 = 8,
    /// PC-1450: the PC-1403's line rules and tape images, its own keywords.
    Pc1450 = 9,
    /// PC-1350: the PC-1403's line rules and tape images, its own keywords, in capitals only.
    Pc1350 = 10,
    /// PC-2500: the PC-1350's keywords and `TEST`; small letters make keywords too.
    Pc2500 = 11,
    /// PC-1425: the PC-1403 with more keywords, in the same tape images and disk files.
    Pc1425 = 12,
    /// PC-1475: the PC-1360's line rules, tape images and disk files, its own keywords.
    Pc1475 = 13,
    /// PC-1250 / PC-1251 / PC-1255: a character code, line rules and tape images of its own.
    Pc1250 = 14,
    /// PC-1245: the PC-1250 without `SETCOM`.
    Pc1245 = 15,
    /// PC-1252 / PC-1253: the PC-1250 without `ERROR`; they only run programs.
    Pc1253 = 16,
}

/// Detected input content kind.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum SdeContent {
    Unknown = 0,
    AsciiBasic = 1,
    Ce158Basic = 2,
    Pc1600Basic = 3,
    /// Plain text that is not a BASIC listing (every character in the Sharp set).
    Text = 4,
    /// Tokenized BASIC in a PC-1403 tape image (`.tap`).
    Pc1403Basic = 5,
    /// Tokenized BASIC in a PC-1360 tape image (`.tap`, ID 72 or 73) or disk file.
    Pc1360Basic = 6,
    /// Tokenized BASIC in a PC-1245 or PC-125x tape image (`.tap`, ID 20 or 21).
    Pc1250Basic = 7,
}

/// Line ending for a de-tokenized listing (`sde_detokenize` / `sde_convert`).
/// Ignored when tokenizing — `CR` and `CRLF` input are always accepted.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum SdeLineEnding {
    /// Host default: `\r\n` on Windows, `\n` elsewhere.
    Platform = 0,
    /// `\n` (LF).
    Lf = 1,
    /// `\r\n` (CRLF).
    CrLf = 2,
    /// `\r` (CR) — the PC-1500's own line terminator.
    Cr = 3,
}

impl From<SdeLineEnding> for LineEnding {
    fn from(e: SdeLineEnding) -> Self {
        match e {
            SdeLineEnding::Platform => LineEnding::Platform,
            SdeLineEnding::Lf => LineEnding::Lf,
            SdeLineEnding::CrLf => LineEnding::CrLf,
            SdeLineEnding::Cr => LineEnding::Cr,
        }
    }
}

/// How a `#SEGMENT` marker line tokenizes (`sde_tokenize` only; a device saving
/// multiple GOSUB "LABEL" program segments together). `Wire` is the 3-byte sequence
/// `0xFF 0x00 0x00` actually sent over `SAVE "COM1:"`. `Memory` is the bare `0xFF`
/// the ROM's own serial receiver actually stores into the program area -- use this
/// when building bytes for a direct RAM poke rather than a real/emulated serial
/// transfer (confirmed against a real PC-1600's `LOAD "COM1:"` pointers: BASPRG_END
/// comes out exactly 2 bytes short of the `Wire` form, once per marker).
#[repr(C)]
#[derive(Clone, Copy)]
pub enum SdeSegmentMarker {
    Wire = 0,
    Memory = 1,
}

impl From<SdeSegmentMarker> for SegmentMarker {
    fn from(m: SdeSegmentMarker) -> Self {
        match m {
            SdeSegmentMarker::Wire => SegmentMarker::Wire,
            SdeSegmentMarker::Memory => SegmentMarker::Memory,
        }
    }
}

impl From<SdeDevice> for Device {
    fn from(d: SdeDevice) -> Self {
        match d {
            SdeDevice::Pc1500 => Device::Pc1500,
            SdeDevice::Pc1600 => Device::Pc1600,
            SdeDevice::Pc1403 => Device::Pc1403,
            SdeDevice::Pc1401 => Device::Pc1401,
            SdeDevice::Pc1360 => Device::Pc1360,
            SdeDevice::Pc1360k => Device::Pc1360K,
            SdeDevice::Pc1421 => Device::Pc1421,
            SdeDevice::Pc1460 => Device::Pc1460,
            SdeDevice::Pc1261 => Device::Pc1261,
            SdeDevice::Pc1450 => Device::Pc1450,
            SdeDevice::Pc1350 => Device::Pc1350,
            SdeDevice::Pc2500 => Device::Pc2500,
            SdeDevice::Pc1425 => Device::Pc1425,
            SdeDevice::Pc1475 => Device::Pc1475,
            SdeDevice::Pc1250 => Device::Pc1250,
            SdeDevice::Pc1245 => Device::Pc1245,
            SdeDevice::Pc1253 => Device::Pc1253,
        }
    }
}

impl From<Content> for SdeContent {
    fn from(c: Content) -> Self {
        match c {
            Content::AsciiBasic => SdeContent::AsciiBasic,
            Content::Ce158Basic => SdeContent::Ce158Basic,
            Content::Pc1600Basic => SdeContent::Pc1600Basic,
            Content::Pc1403Basic => SdeContent::Pc1403Basic,
            Content::Pc1360Basic => SdeContent::Pc1360Basic,
            Content::Pc1250Basic => SdeContent::Pc1250Basic,
            // Machine language, Reserve Area, and Variables are all outside the C
            // ABI's scope (tokenize/de-tokenize BASIC only): reported as Unknown.
            Content::Ce158Machine
            | Content::Pc1600Machine
            | Content::Pc1403Machine
            | Content::Pc1403Data
            | Content::Pc1360Machine
            | Content::Pc1250Machine
            | Content::Pc1250Data
            | Content::Ce158Reserve
            | Content::Ce158Variables
            | Content::Unknown => SdeContent::Unknown,
            Content::Text => SdeContent::Text,
        }
    }
}

/// What the last call on this thread failed with.
#[derive(Default)]
struct LastError {
    text: CString,
    code: CString,
}

thread_local! {
    static LAST_ERROR: RefCell<LastError> = RefCell::default();
}

/// The text of a message for a program that is not `sde`.
fn message_text(m: &Message) -> String {
    sharpdx_messages::text(m, sharpdx_messages::Reader::Gui)
}

fn set_error(m: &Message) {
    let c = |s: &str| CString::new(s.replace('\0', " ")).unwrap_or_default();
    let error = LastError { text: c(&message_text(m)), code: c(m.code().name()) };
    LAST_ERROR.with(|e| *e.borrow_mut() = error);
}

fn clear_error() {
    LAST_ERROR.with(|e| *e.borrow_mut() = LastError::default());
}

/// Crate version, static NUL-terminated string.
#[no_mangle]
pub extern "C" fn sde_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// Last error message on this thread. Never NULL; empty string if no error.
#[no_mangle]
pub extern "C" fn sde_last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().text.as_ptr())
}

/// The code of the last error on this thread, e.g. `"disk.not-found"`: what to react to,
/// where the message is what to show. Codes stay the same between versions, and more may
/// come. Never NULL; empty string if no error. Valid until the next call on this thread.
#[no_mangle]
pub extern "C" fn sde_last_error_code() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().code.as_ptr())
}

/// Release a buffer returned via an `out` / `out_len` pair.
///
/// # Safety
/// `ptr`/`len` must be exactly what a prior `sde_*` call wrote, and must be freed once.
#[no_mangle]
pub unsafe extern "C" fn sde_buf_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

unsafe fn slice<'a>(p: *const u8, len: usize) -> Option<&'a [u8]> {
    if p.is_null() {
        (len == 0).then(|| &[][..])
    } else {
        Some(std::slice::from_raw_parts(p, len))
    }
}

unsafe fn opt_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        None
    } else {
        CStr::from_ptr(p).to_str().ok()
    }
}

unsafe fn write_buf(bytes: Vec<u8>, out: *mut *mut u8, out_len: *mut usize) -> Result<(), i32> {
    if out.is_null() || out_len.is_null() {
        return Err(SDE_ERR_ARGS);
    }
    let mut boxed = bytes.into_boxed_slice();
    let ptr = boxed.as_mut_ptr();
    let len = boxed.len();
    std::mem::forget(boxed);
    *out = ptr;
    *out_len = len;
    Ok(())
}

unsafe fn finish_bytes(
    result: sharpdx::Result<Vec<u8>>,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    match result {
        Ok(bytes) => match write_buf(bytes, out, out_len) {
            Ok(()) => SDE_OK,
            Err(c) => c,
        },
        Err(e) => {
            set_error(e.message());
            SDE_ERR
        }
    }
}

/// Run an entry point's body: clears the last error first and turns a panic into
/// `SDE_ERR_PANIC`.
fn guard(f: impl FnOnce() -> i32) -> i32 {
    clear_error();
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(code) => code,
        Err(_) => {
            set_error(&msg::library_panic());
            SDE_ERR_PANIC
        }
    }
}

/// Detect the content kind of `in`. Writes `*out_kind`.
///
/// # Safety
/// `in`/`in_len` describe a readable buffer; `out_kind` is a writable `SdeContent`.
#[no_mangle]
pub unsafe extern "C" fn sde_detect(
    input: *const u8,
    in_len: usize,
    out_kind: *mut SdeContent,
) -> i32 {
    guard(|| {
        let Some(data) = slice(input, in_len) else {
            return SDE_ERR_ARGS;
        };
        if out_kind.is_null() {
            return SDE_ERR_ARGS;
        }
        *out_kind = sharpdx::detect::detect(data).into();
        SDE_OK
    })
}

/// ASCII BASIC bytes -> tokenized payload. `with_header != 0` prepends the serial
/// header (`SDE_DEVICE_PC1403`: writes a PC-1403 tape image, `CSAVE` ID 70;
/// `SDE_DEVICE_PC1360`: a PC-1360 one, ID 72; without it, the program lines as the
/// computer stores them, no end marker). `segment_marker` selects how a `#SEGMENT` line renders -- see
/// [`SdeSegmentMarker`] (`SDE_SEGMENT_MARKER_WIRE` is what `SAVE "COM1:"` sends).
///
/// # Safety
/// Pointer/length pairs must describe readable buffers; `name` is NULL or a C string;
/// `out`/`out_len` are writable.
#[no_mangle]
pub unsafe extern "C" fn sde_tokenize(
    device: SdeDevice,
    with_header: c_int,
    segment_marker: SdeSegmentMarker,
    name: *const c_char,
    input: *const u8,
    in_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        let Some(data) = slice(input, in_len) else {
            return SDE_ERR_ARGS;
        };
        let nm = opt_str(name);
        match sharpdx::convert::convert_with(
            data,
            device.into(),
            nm,
            with_header != 0,
            LineEnding::Platform,
            segment_marker.into(),
        ) {
            Ok(o) if matches!(o.content, Content::AsciiBasic) => {
                finish_bytes(Ok(o.bytes), out, out_len)
            }
            Ok(_) => {
                set_error(&msg::basic_not_a_listing());
                SDE_ERR
            }
            Err(e) => finish_bytes(Err(e), out, out_len),
        }
    })
}

/// Tokenized bytes -> ASCII BASIC (UTF-8). Accepts a CE-158 / PC-1600 header or a
/// PC-1403 or PC-1360 tape image (device then taken from it; a PC-1403 tape image is read
/// with the PC-1401's keywords when `device` is `SDE_DEVICE_PC1401`) or a bare payload (uses
/// `device`; a bare PC-1403 or PC-1360 payload may start with the `FF` start marker and end
/// at an `FF`). `line_ending` sets the
/// listing's line terminator (`SDE_LINE_ENDING_PLATFORM` = the host default).
///
/// # Safety
/// As `sde_tokenize`.
#[no_mangle]
pub unsafe extern "C" fn sde_detokenize(
    device: SdeDevice,
    input: *const u8,
    in_len: usize,
    line_ending: SdeLineEnding,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        let Some(data) = slice(input, in_len) else {
            return SDE_ERR_ARGS;
        };
        let eol: LineEnding = line_ending.into();

        let result = match sharpdx::detect::detect(data) {
            Content::Ce158Basic
            | Content::Pc1600Basic
            | Content::Pc1403Basic
            | Content::Pc1360Basic
            | Content::Pc1250Basic => sharpdx::convert::convert_with(
                data,
                device.into(),
                None,
                true,
                eol,
                SegmentMarker::Wire,
            )
            .map(|o| o.bytes),
            // Treat as a headerless payload with the caller's device.
            _ => sharpdx::convert::detokenize_payload(data, device.into(), eol)
                .map(String::into_bytes),
        };
        finish_bytes(result, out, out_len)
    })
}

/// Content-driven convert (mirrors the CLI): picks direction from `in`. Writes
/// `*out_kind` with the detected input kind when non-NULL. `line_ending` sets the
/// line terminator of a de-tokenized listing (`SDE_LINE_ENDING_PLATFORM` = the
/// host default); it is ignored when the input is ASCII BASIC.
///
/// # Safety
/// As `sde_tokenize`; `out_kind` is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sde_convert(
    device: SdeDevice,
    name: *const c_char,
    input: *const u8,
    in_len: usize,
    line_ending: SdeLineEnding,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_kind: *mut SdeContent,
) -> i32 {
    guard(|| {
        let Some(data) = slice(input, in_len) else {
            return SDE_ERR_ARGS;
        };
        let nm = opt_str(name);
        match sharpdx::convert::convert_with(
            data,
            device.into(),
            nm,
            true,
            line_ending.into(),
            SegmentMarker::Wire,
        ) {
            Ok(o) => {
                if !out_kind.is_null() {
                    *out_kind = o.content.into();
                }
                finish_bytes(Ok(o.bytes), out, out_len)
            }
            Err(e) => finish_bytes(Err(e), out, out_len),
        }
    })
}
