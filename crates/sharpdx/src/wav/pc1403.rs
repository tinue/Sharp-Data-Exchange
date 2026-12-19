//! PC-1403 / PC-1403H tape format (CE-126P and the other new-series cassette interfaces),
//! as the PC-1403 ROM writes it (PC-1403-Ref `Shared/Tape-Format.md`).
//!
//! * Bits of 2 ms: "1" = 8 cycles of 4000 Hz, "0" = 4 cycles of 2000 Hz — the PC-1500
//!   scheme at 1.6 times the speed, so the same run-length demodulator reads both.
//! * Nibble frame: start "0", 4 data bits LSB first, then stop "1"s; a stop bit is the
//!   4 kHz tone held until the next start bit, so a reader accepts any number.
//! * A byte is two nibbles. The image (`.tap`, [`crate::pc1403::tape`]) keeps them in the
//!   order they come: first nibble in the high half. So a decoder needs no knowledge of
//!   which fields go low nibble first, and the bytes it reads *are* the `.tap` image.
//! * The ROM's stop bits after the second nibble of a byte (one after the first): 5 for
//!   the ID, name, password, header and their checksums; 2 for the body of `CSAVE` /
//!   `CSAVE M`; 4 for `PRINT#` data, which also has a 2 s leader before each block, one
//!   more "1" before each label, and 100 more before the `F0` after fixed variables.
//! * Leader ≈ 8 s of "1"s before the ID; `CLOAD` needs only 128 cycles of it.

use crate::bail;
use crate::message::{Message, msg, Result};
use super::encode::Synth;
use super::pc1500::{decode_runs, Bit, RunFormat};
use super::{Leader, TapeFile, TapeFormat, TapeIssue, TapeKind};
use crate::pc1403::tape::{self as image, TapeType};

const F1: f64 = 4000.0;
const F0: f64 = 2000.0;
pub(super) const BIT_SECS: f64 = 8.0 / F1;
/// The longest "1" half period accepted as a leader: 4000 Hz down to 25 % slow (see
/// [`super::pc1500::MIN_LEADER_HALF`] for the PC-1500's window).
const MAX_LEADER_HALF: f64 = 1.0 / (2.0 * 2900.0);
/// A run of at least this many "1"s before a byte is a leader or a block gap: where a
/// file (or a `PRINT#` block) may start.
const GAP_BITS: usize = 50;

/// A byte read off the tape, with the "1"s that came before its first nibble.
struct TapeByte {
    v: u8,
    ones_before: usize,
    t: f64,
}

pub(super) const RUNS: RunFormat = RunFormat {
    bit_secs: BIT_SECS,
    leader_ok,
    nominal_speed,
    parse_bits,
};

pub(super) fn decode(edges: &[f64]) -> (Vec<TapeFile>, Vec<TapeIssue>) {
    decode_runs(edges, &RUNS)
}

/// A steady tone of half period `short` can be this format's leader.
pub(super) fn leader_ok(short: f64) -> bool {
    short <= MAX_LEADER_HALF
}

/// Nominal "1" half period over the measured one.
pub(super) fn nominal_speed(short: f64) -> f64 {
    (0.5 / F1) / short
}

/// The files in one stream of bits that began on a leader of half period `short`.
pub(super) fn parse_bits(bits: &[Bit], short: f64) -> (Vec<TapeFile>, Vec<TapeIssue>) {
    let (mut files, mut issues) = (Vec::new(), Vec::new());
    parse_stream(
        &read_bytes(bits),
        nominal_speed(short),
        &mut files,
        &mut issues,
    );
    (files, issues)
}

/// Bits → bytes: nibble frames (any number of stop "1"s, start "0", 4 bits LSB first),
/// paired in arrival order. A frame cut off by the end of the stream ends it.
fn read_bytes(bits: &[Bit]) -> Vec<TapeByte> {
    let mut out = Vec::new();
    let mut k = 0;
    let nibble = |k: &mut usize| -> Option<(u8, usize, f64)> {
        let mut ones = 0;
        while *k < bits.len() && bits[*k].v == 1 {
            ones += 1;
            *k += 1;
        }
        let b = bits.get(*k + 1..*k + 5)?;
        let t = bits[*k].t;
        *k += 5;
        Some((b[0].v | b[1].v << 1 | b[2].v << 2 | b[3].v << 3, ones, t))
    };
    while let Some((hi, ones_before, t)) = nibble(&mut k) {
        let Some((lo, _, _)) = nibble(&mut k) else {
            break;
        };
        out.push(TapeByte {
            v: hi << 4 | lo,
            ones_before,
            t,
        });
    }
    out
}

/// Files in one stream of bytes. A file starts after a gap, with a known ID and a name
/// block whose checksum matches; it runs to the next such start (a `PRINT#` file has
/// gaps of its own between blocks) or the end of the stream. The image parser checks
/// every checksum; a file with any problem is an issue, never a file.
fn parse_stream(
    bytes: &[TapeByte],
    speed: f64,
    files: &mut Vec<TapeFile>,
    issues: &mut Vec<TapeIssue>,
) {
    let raw: Vec<u8> = bytes.iter().map(|b| b.v).collect();
    let starts: Vec<usize> = (0..raw.len())
        .filter(|&i| {
            (i == 0 || bytes[i].ones_before >= GAP_BITS) && image::looks_like_tape(&raw[i..])
        })
        .collect();
    for (n, &s) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(raw.len());
        let chunk = &raw[s..end];
        let Some(f) = image::parse(chunk) else {
            continue;
        };
        let kind = tape_kind(f.kind);
        let used = chunk.len() - f.trailing;
        let end_time = bytes
            .get(s + used)
            .map_or_else(|| bytes[end - 1].t, |b| b.t);
        if let Some(p) = f.problems.first() {
            issues.push(TapeIssue {
                format: TapeFormat::Pc1403Ce126p,
                time: bytes[s].t,
                name: (!f.name.is_empty()).then(|| f.name.clone()),
                kind: Some(kind),
                problem: p.message(),
                truncated: *p == image::TapeProblem::Truncated,
                bytes: f.payload.len() + f.blocks.iter().map(|b| b.data.len()).sum::<usize>(),
            });
            continue;
        }
        files.push(TapeFile {
            format: TapeFormat::Pc1403Ce126p,
            kind,
            name: f.name.clone(),
            load: f.machine.map_or(0, |h| h.start as u32),
            entry: 0xFFFF,
            payload: f.payload.clone(),
            header: chunk[..used].to_vec(),
            start_time: bytes[s].t,
            end_time,
            speed,
        });
    }
}

/// A tape file from a `.tap` image. `name` (made a PC-1403 tape name by the caller, up
/// to 7 characters) replaces the image's.
pub(super) fn from_tap(raw: &[u8], name: Option<&str>) -> Result<TapeFile> {
    let bad = |why: Message| msg::tape_unsupported().because(msg::tape_image("PC-1403").because(why));
    let f = image::parse(raw).ok_or_else(|| bad(msg::tape_not_an_image()))?;
    if let Some(p) = f.problems.first() {
        bail!(bad(p.message()));
    }
    let used = &raw[..raw.len() - f.trailing];
    let tap = match name {
        Some(n) if n != f.name => match f.kind {
            TapeType::Data => image::build_data(n, &f.blocks),
            k => image::build_for(f.series, k, n, f.password.as_deref(), f.machine, &f.payload),
        }
        .map_err(|e| bad(e.into()))?,
        _ => used.to_vec(),
    };
    Ok(TapeFile {
        format: TapeFormat::Pc1403Ce126p,
        kind: tape_kind(f.kind),
        name: name.map_or(f.name.clone(), str::to_string),
        load: f.machine.map_or(0, |h| h.start as u32),
        entry: 0xFFFF,
        payload: f.payload,
        header: tap,
        start_time: 0.0,
        end_time: 0.0,
        speed: 1.0,
    })
}

pub(super) fn tape_kind(t: TapeType) -> TapeKind {
    match t {
        TapeType::Basic | TapeType::BasicPassword => TapeKind::Basic,
        TapeType::Data => TapeKind::Data,
        TapeType::Machine => TapeKind::Machine,
    }
}

#[cfg(test)]
pub(super) fn debug_gaps(wav: &[u8]) -> Vec<(u8, usize)> {
    let pcm = super::riff::read(wav).unwrap();
    let e = super::demod::edges(|| pcm.samples(), pcm.sample_rate);
    let d: Vec<f64> = e.times.windows(2).map(|w| w[1] - w[0]).collect();
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some((start, short)) = super::find_steady(&d, pos, 256) {
        let (bits, end) = super::pc1500::demodulate(&d, &e.times, start, short, BIT_SECS);
        out.extend(read_bytes(&bits).iter().map(|b| (b.v, b.ones_before)));
        let tail = bits.iter().rev().take_while(|b| b.v == 1).count();
        out.push((0xEE, tail));
        pos = end.max(start + 1);
    }
    out
}

/// "1"s the ROM writes before the ID: ≈ 8 s.
const ROM_LEADER_BITS: usize = 4000;
const DEFAULT_LEADER_SECS: f64 = 2.0;
/// "1"s between `PRINT#` blocks, the next label's extra "1" included (≈ 2 s).
const DATA_GAP_BITS: usize = 1007;
/// "1"s before the `F0` after a block of fixed variables.
const FIXED_END_BITS: usize = 101;

/// The ROM's framing of a tape image: each byte with the "1"s before its first nibble
/// (the stop bits of the byte before it, or a leader), and the "1"s after the last byte.
/// Measured on the ROM's own recordings (Calc-U-1403); `tests` compares them.
fn schedule(tap: &[u8], leader_bits: usize) -> Result<(Vec<(u8, usize)>, usize)> {
    let f = image::parse(tap)
        .ok_or_else(|| msg::tape_unsupported().because(msg::tape_not_pc1403()))?;
    if let Some(p) = f.problems.first() {
        bail!(msg::tape_unsupported().because(msg::tape_image("PC-1403").because(p.message())));
    }
    let tap = &tap[..tap.len() - f.trailing];
    let mut out = Vec::with_capacity(tap.len());
    let mut push = |range: std::ops::Range<usize>, first: usize, rest: usize| {
        for (k, &b) in tap[range].iter().enumerate() {
            out.push((b, if k == 0 { first } else { rest }));
        }
    };
    if f.kind != TapeType::Data {
        // ID, name, password / header and their checksums 1/5; the body 1/2.
        let head = match f.kind {
            TapeType::Basic => 10,
            _ => 19,
        };
        push(0..1, leader_bits, 0);
        push(1..head, 5, 5);
        push(head..tap.len(), 5, 2);
        return Ok((out, 5));
    }
    // PRINT#: the ID 1/4, the name 1/5, everything after it 1/4; one more "1" before each
    // label, ≈ 2 s before every label but the first, 101 "1"s before each F0.
    push(0..1, leader_bits, 0);
    push(1..10, 4, 5);
    let mut pos = 10;
    for (n, b) in f.blocks.iter().enumerate() {
        push(pos..pos + 6, if n == 0 { 6 } else { DATA_GAP_BITS }, 4);
        pos += 6;
        let groups = if b.is_fixed() {
            b.data.len() / 8 * 9
        } else {
            b.data.len() + b.data.len().div_ceil(8)
        };
        push(pos..pos + groups, 4, 4);
        pos += groups;
        if b.end_code {
            push(pos..pos + 1, FIXED_END_BITS, 0);
            pos += 1;
        }
    }
    Ok((out, 6))
}

pub(super) fn encode(s: &mut Synth, f: &TapeFile, leader: Leader) -> Result<()> {
    let leader_bits = leader.bits(DEFAULT_LEADER_SECS, ROM_LEADER_BITS, BIT_SECS);
    let (bytes, tail) = schedule(&f.header, leader_bits)?;
    let bit = |s: &mut Synth, v: u8| {
        if v == 1 {
            s.tone(F1, 8.0)
        } else {
            s.tone(F0, 4.0)
        }
    };
    let nibble = |s: &mut Synth, n: u8| {
        bit(s, 0);
        for i in 0..4 {
            bit(s, n >> i & 1);
        }
    };
    s.silence(0.5);
    for (b, ones) in bytes {
        for _ in 0..ones {
            bit(s, 1);
        }
        nibble(s, b >> 4);
        bit(s, 1);
        nibble(s, b & 0x0F);
    }
    for _ in 0..tail {
        bit(s, 1);
    }
    s.silence(0.5);
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The encoder frames every tape the PC-1403 and the PC-1360 ROMs made exactly as the
    /// ROM did: the same bytes with the same "1"s before each, leaders and block gaps aside
    /// (the fixtures' are cut) and the tone after the last byte, which runs until the
    /// remote stops the motor.
    #[test]
    fn framing_matches_the_rom() {
        let dirs = ["pc1403", "pc1360"]
            .map(|m| format!("{}/tests/fixtures/{m}/wav/", env!("CARGO_MANIFEST_DIR")));
        let mut seen = 0;
        for e in dirs.iter().flat_map(|d| std::fs::read_dir(d).unwrap()) {
            let p = e.unwrap().path();
            if p.extension().and_then(|x| x.to_str()) != Some("tap") || p.ends_with("two-files.tap")
            {
                continue;
            }
            let rom = super::debug_gaps(&std::fs::read(p.with_extension("wav")).unwrap());
            let (mut ours, tail) = super::schedule(&std::fs::read(&p).unwrap(), 4000).unwrap();
            ours.push((0xEE, tail));
            assert_eq!(rom.len(), ours.len(), "{p:?}");
            // The "1"s after the last byte last until the motor stops: not compared.
            for (k, (r, o)) in rom.iter().zip(&ours).enumerate().take(ours.len() - 1) {
                let long = |n: usize| n >= super::GAP_BITS;
                assert!(
                    r.0 == o.0 && (r.1 == o.1 || long(r.1) && long(o.1)),
                    "{p:?} byte {k}: ROM {r:?}, ours {o:?}"
                );
            }
            seen += 1;
        }
        assert!(seen >= 20);
    }
}
