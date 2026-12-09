//! cuasm (Calc-U-Asm) through the C ABI: feature `asm`. The disassembler
//! (`cuasm_decode`) and the assembler by request (`cuasm_assemble`, JSON in and out).
//!
//! The header always declares these functions; the library has them only when built
//! with `--features asm` (library.md, "Disassembler" and "Assembler").

// The C names of the types follow cuasm's (`cuasm_insn`, not `SdeInsn`).
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use cuasm::disasm::{self, Flow, Names};

use super::info::c_name;
use super::{guard, opt_str, set_error, slice, SDE_ERR, SDE_ERR_ARGS};

/// Bytes in `cuasm_insn::text`: up to 63 bytes of UTF-8 text, plus the NUL.
pub const CUASM_TEXT_SIZE: usize = 64;

/// What an instruction does to the program counter (cuasm's `disasm::Flow`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum cuasm_flow {
    /// Falls through to the next instruction.
    None = 0,
    /// Unconditional transfer to `target`.
    Jump = 1,
    /// Conditional transfer (branch, loop) or fall through.
    CondJump = 2,
    /// Pushes a return address, then transfers (`sjp`, `call`, `cal`, `rst`).
    Call = 3,
    /// A conditional call (`call nz, …`; the LH5801's `vcr` … `vvs`, whose `target` is
    /// the vector's address, FFxx).
    CondCall = 4,
    /// LH5801 `vej`/`vmj`: a call through the vector at `target` (FFxx); the caller
    /// reads the handler's address there.
    Vector = 5,
    /// Pops the return address.
    Return = 6,
    /// `ret cc`.
    CondReturn = 7,
    /// Stops until an interrupt (`halt`, `hlt`, `off`).
    Halt = 8,
    /// A transfer with no static target: `jp (hl)`, LH5801 `stx p`, SC61860 `dtc`.
    Indirect = 9,
}

impl From<Flow> for cuasm_flow {
    fn from(f: Flow) -> Self {
        match f {
            Flow::None => cuasm_flow::None,
            Flow::Jump => cuasm_flow::Jump,
            Flow::CondJump => cuasm_flow::CondJump,
            Flow::Call => cuasm_flow::Call,
            Flow::CondCall => cuasm_flow::CondCall,
            Flow::Vector => cuasm_flow::Vector,
            Flow::Return => cuasm_flow::Return,
            Flow::CondReturn => cuasm_flow::CondReturn,
            Flow::Halt => cuasm_flow::Halt,
            Flow::Indirect => cuasm_flow::Indirect,
        }
    }
}

/// One decoded instruction (`cuasm_decode`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct cuasm_insn {
    /// Its length in bytes, 1 to 5 (the LH5801's longest; the Z80's is 4, the SC61860's 3).
    pub len: u8,
    pub flow: cuasm_flow,
    /// The static target of a jump or call, or the vector's address (FFxx) for the
    /// LH5801's vector calls; valid when `has_target`.
    pub target: u16,
    pub has_target: bool,
    /// An undocumented opcode (it runs, but no manual lists it).
    pub undoc: bool,
    /// `text` is `.db` of the bytes, with the instruction (or `unknown opcode`) in a
    /// comment: the instruction would not assemble to these bytes under this CPU.
    pub data: bool,
    /// The instruction in cuasm syntax (`call 0x1234`, `.db 0xED, 0x4C ; neg`), UTF-8,
    /// NUL-terminated; cut at a character boundary if longer than 63 bytes.
    pub text: [c_char; CUASM_TEXT_SIZE],
}

/// The name of the address `addr`, for `cuasm_decode`: a NUL-terminated UTF-8 string,
/// or NULL (or "") for none. The string must stay valid until the callback is called
/// again or `cuasm_decode` returns. It must not unwind (throw). The pointer itself may
/// be NULL: no names.
pub type cuasm_name_fn = Option<unsafe extern "C" fn(ctx: *mut c_void, addr: u16) -> *const c_char>;

/// The C callback as cuasm's `Names` (words only: Z80 ports stay numbers).
struct CNames {
    name: cuasm_name_fn,
    ctx: *mut c_void,
}

impl Names for CNames {
    fn name(&self, addr: u16) -> Option<String> {
        let f = self.name?;
        // SAFETY: the caller's contract (cuasm_name_fn).
        let s = unsafe { opt_str(f(self.ctx, addr)) }?;
        (!s.is_empty()).then(|| s.to_string())
    }
}

static VERSION: [u8; cuasm::VERSION.len() + 1] = {
    let v = cuasm::VERSION.as_bytes();
    let mut b = [0u8; cuasm::VERSION.len() + 1];
    let mut i = 0;
    while i < v.len() {
        b[i] = v[i];
        i += 1;
    }
    b
};

/// The version of the cuasm crate this library was built with ("0.9.0"): static,
/// NUL-terminated. Only in a library built with the feature `asm`.
#[no_mangle]
pub extern "C" fn cuasm_version() -> *const c_char {
    VERSION.as_ptr() as *const c_char
}

/// Decode the instruction at `addr` from `bytes` (`n` of them, starting at `addr`) for
/// `cpu`: `"sc61860"`, `"lh5801"`, `"lh5803"`, `"z80"`, `"z80u"` (the Z80 with its
/// undocumented instructions) or `"none"` (every byte `.db`), in any case. Five bytes
/// are always enough (the LH5801 has 5-byte ones: `ani #(0x7A00), 0x0F`). Only in a
/// library built with the feature `asm`.
///
/// `name` (may be NULL) names the words of the text: jump and call targets, 16-bit
/// immediates and absolute addresses; byte operands, Z80 ports and the LH5801's ME1
/// addresses stay numbers. A name is printed as given: if it is not a symbol the
/// assembling source defines, the text no longer assembles. `ctx` is passed to it.
///
/// Returns `0` with `*out` written; a number above 0 when `bytes` ends before the
/// instruction does: the bytes it needs from `addr` (`*out` untouched; call again with
/// that many); below 0 on an error, with `sde_last_error()` saying which (`*out`
/// untouched): `SDE_ERR` an unknown CPU name, `SDE_ERR_ARGS` `cpu` or `out` NULL or
/// `bytes` NULL with `n` above 0, `SDE_ERR_PANIC` a panic.
///
/// # Safety
/// `cpu` is NULL or a NUL-terminated string; `bytes`/`n` describe a readable buffer;
/// `out` is NULL or writable; `name` follows `cuasm_name_fn`.
#[no_mangle]
pub unsafe extern "C" fn cuasm_decode(
    cpu: *const c_char,
    addr: u16,
    bytes: *const u8,
    n: usize,
    name: cuasm_name_fn,
    ctx: *mut c_void,
    out: *mut cuasm_insn,
) -> i32 {
    guard(|| {
        let Some(data) = slice(bytes, n) else {
            return SDE_ERR_ARGS;
        };
        if cpu.is_null() || out.is_null() {
            return SDE_ERR_ARGS;
        }
        let cpu_name = CStr::from_ptr(cpu).to_string_lossy();
        let Some(c) = cuasm::cpu::by_name(&cpu_name) else {
            set_error(&format!("unknown CPU '{cpu_name}'"));
            return SDE_ERR;
        };
        let insn = match disasm::decode(c, addr, data) {
            Ok(i) => i,
            Err(disasm::Need(k)) => return k as i32,
        };
        *out = cuasm_insn {
            len: insn.len as u8,
            flow: insn.flow.into(),
            target: insn.target.unwrap_or(0),
            has_target: insn.target.is_some(),
            undoc: insn.undoc,
            data: insn.data,
            text: c_name(&disasm::render(c, &insn, &CNames { name, ctx })),
        };
        0
    })
}

/// Reads a source for `cuasm_assemble`: `path` is absolute, NUL-terminated UTF-8 with `/`
/// separators. Returns the file's bytes with their number in `*len`, or NULL when there is
/// no such file. The buffer belongs to the caller and must stay valid until `read` is
/// called again or `cuasm_assemble` returns (the library copies it). An empty file is a
/// non-NULL pointer with `*len` 0. It must not unwind (throw). The pointer itself may be
/// NULL: no file is found.
pub type cuasm_read_fn = Option<
    unsafe extern "C" fn(ctx: *mut c_void, path: *const c_char, len: *mut usize) -> *const u8,
>;

/// The answer to a request cuasm never saw (NULL, not UTF-8, a panic): the shape of
/// cuasm's own "bad request" answer, exit 2.
fn bad_request(msg: &str) -> String {
    let m = msg.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "{{\"ok\":false,\"exit\":2,\"error\":\"{m}\",\"diagnostics\":[],\"rendered\":\"cuasm: error: {m}\\n\",\
         \"sources\":[],\"files\":[],\"program\":null,\"symbols\":[],\"references\":[],\"includes\":[]}}"
    )
}

/// Assemble as the `cuasm` program would, by request: `request_json` is a JSON request,
/// the result its JSON answer (cuasm's `request` module, library.md "Assembler"): the
/// diagnostics, their rendered text, and the files the program would write (loadable
/// files, `.bin`, listing, symbols, debug info) as base64. Nothing is written. cuasm writes
/// the plain bytes; the loadable files (`"formats"`, `"name"`) are made here
/// (`asm/loadable.rs`). Only in a library built with the feature `asm`.
///
/// Sources and `.incbin` files come through `read` (see `cuasm_read_fn`); `ctx` is passed
/// to it. A NULL or non-UTF-8 request, or a panic, answers `"exit": 2` with `"error"`.
///
/// Returns a NUL-terminated UTF-8 string, never NULL: release it with `cuasm_free`.
///
/// # Safety
/// `request_json` is NULL or a NUL-terminated string; `read` follows `cuasm_read_fn`.
#[no_mangle]
pub unsafe extern "C" fn cuasm_assemble(
    request_json: *const c_char,
    read: cuasm_read_fn,
    ctx: *mut c_void,
) -> *mut c_char {
    let answer = catch_unwind(AssertUnwindSafe(|| {
        if request_json.is_null() {
            return bad_request("request: NULL");
        }
        let Ok(request) = CStr::from_ptr(request_json).to_str() else {
            return bad_request("request: not UTF-8");
        };
        let mut from_c = |path: &str| -> Option<Vec<u8>> {
            let f = read?;
            let path = CString::new(path).ok()?;
            let mut len = 0usize;
            // SAFETY: the caller's contract (cuasm_read_fn).
            let p = f(ctx, path.as_ptr(), &mut len);
            if p.is_null() {
                None
            } else {
                slice(p, len).map(<[u8]>::to_vec)
            }
        };
        loadable::run(request, &mut from_c)
    }))
    .unwrap_or_else(|_| bad_request("panic in cuasm_assemble"));
    // JSON escapes a NUL, so the fallback is never taken.
    CString::new(answer)
        .unwrap_or_else(|_| CString::new(bad_request("the answer holds a NUL")).expect("no NUL"))
        .into_raw()
}

/// Release an answer of `cuasm_assemble`. NULL is ignored. Only in a library built with
/// the feature `asm`.
///
/// # Safety
/// `answer` is NULL or what `cuasm_assemble` returned, released once.
#[no_mangle]
pub unsafe extern "C" fn cuasm_free(answer: *mut c_char) {
    if !answer.is_null() {
        drop(CString::from_raw(answer));
    }
}

mod loadable;

#[cfg(test)]
mod tests;
