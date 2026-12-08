//! The disassembler of cuasm (Calc-U-Asm) through the C ABI: feature `asm`.
//!
//! The header always declares these functions; the library has them only when built
//! with `--features asm` (library.md, "Disassembler").

use std::ffi::{c_char, c_void, CStr};

use cuasm::disasm::{self, Flow, Names};

use super::{guard, set_error, slice, SDE_ERR, SDE_ERR_ARGS};

/// Bytes in `cuasm_insn::text`: up to 63 bytes of UTF-8 text, plus the NUL.
pub const CUASM_TEXT_SIZE: usize = 64;

/// What an instruction does to the program counter (cuasm's `disasm::Flow`).
#[allow(non_camel_case_types)]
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
#[allow(non_camel_case_types)]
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
#[allow(non_camel_case_types)]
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
        let p = unsafe { f(self.ctx, addr) };
        if p.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(p) }.to_str().ok()?;
        (!s.is_empty()).then(|| s.to_string())
    }
}

/// `text` cut to at most `CUASM_TEXT_SIZE - 1` bytes at a character boundary, NUL-terminated.
fn copy_text(text: &str, out: &mut [c_char; CUASM_TEXT_SIZE]) {
    let mut n = text.len().min(CUASM_TEXT_SIZE - 1);
    while !text.is_char_boundary(n) {
        n -= 1;
    }
    for (o, &b) in out.iter_mut().zip(&text.as_bytes()[..n]) {
        *o = b as c_char;
    }
    out[n] = 0;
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

/// The version of the cuasm crate this library was built with ("0.5.0"): static,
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
        let Some(data) = slice(bytes, n) else { return SDE_ERR_ARGS };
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
        let text = disasm::render(c, &insn, &CNames { name, ctx });
        let mut o = cuasm_insn {
            len: insn.len as u8,
            flow: insn.flow.into(),
            target: insn.target.unwrap_or(0),
            has_target: insn.target.is_some(),
            undoc: insn.undoc,
            data: insn.data,
            text: [0; CUASM_TEXT_SIZE],
        };
        copy_text(&text, &mut o.text);
        *out = o;
        0
    })
}

#[cfg(test)]
mod tests;
