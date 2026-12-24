//! Pure, content-driven conversion — the shared core behind the CLI and the C ABI.
//! No filesystem access. Mirrors `SharpDataExchange.runConvert` / `encodeAsciiBasic`.

use crate::bail;
use crate::message::{msg, Message, Result};

use crate::detect::{self, Content};
use crate::detokenize::LineEnding;
use crate::registry::{Device, Registry};
use crate::scanner::SegmentMarker;
use crate::{abbrev, detokenize, header, pc1250, pc1360, pc1403, scanner, text};

/// Result of a conversion.
#[derive(Debug)]
pub struct ConvertOutcome {
    /// The output bytes: a header + tokenized payload when tokenizing (unless
    /// `with_header` was false), or a UTF-8 ASCII listing when de-tokenizing.
    pub bytes: Vec<u8>,
    /// What the input was detected as.
    pub content: Content,
    /// The device actually used (taken from the input header when de-tokenizing).
    pub device: Device,
}

/// Convert `input`, choosing direction from its detected content.
///
/// * ASCII BASIC in  -> tokenized payload out (prefixed with the CE-158 / PC-1600
///   serial header when `with_header`). `device` selects the keyword table + header;
///   `name` supplies the CE-158 filename.
/// * Tokenized BASIC in (with a CE-158 / PC-1600 header) -> ASCII listing out. The
///   device is taken from the header; `device` and `name` are ignored.
///
/// A de-tokenized listing is terminated with the host-default line ending (`\r\n` on
/// Windows, `\n` elsewhere); use [`convert_with`] to override it. `CR` / `CRLF` input to
/// a tokenize is always accepted regardless of platform.
///
/// A `#SEGMENT` marker line tokenizes to its wire form ([`SegmentMarker::Wire`]) --
/// what an actual `SAVE "COM1:"` transmits. Use [`convert_with`] for
/// [`SegmentMarker::Memory`] when building bytes to poke directly into RAM instead.
pub fn convert(
    input: &[u8],
    device: Device,
    name: Option<&str>,
    with_header: bool,
) -> Result<ConvertOutcome> {
    convert_with(
        input,
        device,
        name,
        with_header,
        LineEnding::Platform,
        SegmentMarker::Wire,
    )
}

/// Tokenize `input` as an ASCII BASIC listing without first detecting its content --
/// for a caller that knows better than [`crate::detect`] (e.g. `put -f binary` on input
/// that looked like plain text). A line that is not valid BASIC is an error.
pub fn tokenize_listing(
    input: &[u8],
    device: Device,
    name: Option<&str>,
    with_header: bool,
    segment_marker: SegmentMarker,
) -> Result<Vec<u8>> {
    let listing = text::decode_bas_listing(input);
    if let Some(series) = device.tape_series() {
        let payload = tokenize_lines(device, &listing)?;
        return if with_header {
            pc1403::basic_tape_for(series, &payload, name)
        } else {
            Ok(payload)
        };
    }
    text::require_ascii_for_pc1500(&listing, device)?;
    let reg = Registry::for_device(device);
    let expanded = expand_all(&listing, reg);
    let payload = scanner::tokenize(&expanded, reg, segment_marker)?;
    Ok(if with_header {
        let mut out = header::build(device, name, payload.len());
        out.extend_from_slice(&payload);
        out
    } else {
        payload
    })
}

/// Which module stores an SC61860 computer's BASIC.
enum Sc61860Basic {
    /// The PC-1245 and PC-125x.
    Old,
    New(pc1403::basic::Dialect),
    /// Keywords of two bytes, `FE` first.
    Pc1360(pc1360::basic::Model),
}

impl Sc61860Basic {
    fn of(device: Device) -> Option<Self> {
        if device.is_old_series() {
            return Some(Self::Old);
        }
        let new = pc1403::basic::Dialect::of(device).map(Self::New);
        new.or_else(|| pc1360::basic::Model::of(device).map(Self::Pc1360))
    }
}

/// The program lines an SC61860 computer ([`Device::is_sc61860`]) stores for `listing`, without
/// the markers around them.
pub fn tokenize_lines(device: Device, listing: &str) -> Result<Vec<u8>> {
    match Sc61860Basic::of(device).expect("an SC61860 computer") {
        Sc61860Basic::Old => pc1250::basic::tokenize_as(device, listing),
        Sc61860Basic::New(dialect) => pc1403::basic::tokenize_as(dialect, listing),
        Sc61860Basic::Pc1360(model) => pc1360::basic::tokenize_as(model, listing),
    }
}

/// The byte an SC61860 computer stores for `c`, or `None` if it has no such character.
pub fn sc61860_char(device: Device, c: char) -> Option<u8> {
    match Sc61860Basic::of(device)? {
        Sc61860Basic::Old => pc1250::basic::char_to_byte(c),
        Sc61860Basic::New(dialect) => dialect.char_to_byte(c),
        Sc61860Basic::Pc1360(model) => model.char_to_byte(c),
    }
}

/// What to tell about a listing that tokenizes well for `device`, but that the computer itself
/// would read differently.
pub fn listing_warnings(input: &[u8], device: Device) -> Vec<Message> {
    let computer = crate::decide::computer_name(device);
    let listing = || text::decode_bas_listing(input);
    let (lines, warning) = if device == Device::Pc1475 {
        let lines = pc1360::basic::read_as_xor(&listing());
        let warning = msg::basic_read_as_xor(&lines, computer);
        (lines, warning)
    } else if device.is_old_series() {
        let lines = pc1250::basic::letter_exponents(device, &listing());
        let warning = msg::basic_letter_exponent(&lines, computer);
        (lines, warning)
    } else {
        return Vec::new();
    };
    if lines.is_empty() { Vec::new() } else { vec![warning] }
}

/// De-tokenize headerless program lines with `device`'s rules into a listing, each line
/// followed by `eol`. A PC-1403, PC-1401 or PC-1360 payload may start with the `FF`
/// start marker and end at an `FF`.
pub fn detokenize_payload(payload: &[u8], device: Device, eol: LineEnding) -> Result<String> {
    match Sc61860Basic::of(device) {
        Some(Sc61860Basic::Old) => pc1250::basic::detokenize_to_text_as(device, payload, eol),
        Some(Sc61860Basic::New(dialect)) => pc1403::basic::detokenize_to_text_as(dialect, payload, eol),
        Some(Sc61860Basic::Pc1360(model)) => pc1360::basic::detokenize_to_text_as(model, payload, eol),
        None => detokenize::detokenize_to_text(payload, Registry::for_device(device), eol),
    }
}

/// As [`convert`], but with an explicit [`LineEnding`] for a de-tokenized listing and
/// an explicit [`SegmentMarker`] style for a `#SEGMENT` line when tokenizing (ignored
/// when de-tokenizing). When tokenizing, `eol` is unused (`CR` / `CRLF` input is
/// always accepted).
pub fn convert_with(
    input: &[u8],
    device: Device,
    name: Option<&str>,
    with_header: bool,
    eol: LineEnding,
    segment_marker: SegmentMarker,
) -> Result<ConvertOutcome> {
    let content = detect::detect(input);
    match content {
        Content::AsciiBasic => {
            let bytes = tokenize_listing(input, device, name, with_header, segment_marker)?;
            Ok(ConvertOutcome { bytes, content, device })
        }
        Content::Ce158Basic | Content::Pc1600Basic => {
            let h = header::find(input).expect("detect() guarantees a header here");
            let payload = &input[h.payload_start()..];
            let listing = detokenize_payload(payload, h.device, eol)?;
            Ok(ConvertOutcome { bytes: listing.into_bytes(), content, device: h.device })
        }
        Content::Pc1403Basic | Content::Pc1360Basic | Content::Pc1250Basic => {
            // The tape image does not say which of the PC-1403 family (a PC-1360 or a
            // PC-1360K) wrote it: the caller's device does, within the file's series.
            let series = content.tape_series().expect("a tape image");
            let device = if device.tape_series() == Some(series) { device } else { series.device() };
            let tap = pc1403::disk::tape_form(input);
            let f = pc1403::tape::read(&tap)?;
            let listing = detokenize_payload(&f.payload, device, eol)?;
            Ok(ConvertOutcome { bytes: listing.into_bytes(), content, device })
        }
        Content::Ce158Machine
        | Content::Pc1600Machine
        | Content::Pc1403Machine
        | Content::Pc1403Data
        | Content::Pc1360Machine
        | Content::Pc1250Machine
        | Content::Pc1250Data
        | Content::Ce158Reserve
        | Content::Ce158Variables
        | Content::Text
        | Content::Unknown => bail!(msg::convert_only_basic(content.term())),
    }
}

/// Wrap a headerless machine-language `payload` in a CE-158 (PC-1500 family) or
/// PC-1600 MACHINE header. `name` supplies the CE-158 filename (unused for PC-1600).
///
/// Addresses are 16-bit for the PC-1500 and 24-bit (bank in the top byte) for the
/// PC-1600. Without `run_addr` the file does not auto-start: `0xFFFF` on the PC-1500,
/// the load address's bank with `FFFF` on the PC-1600 (what `BSAVE` writes).
pub fn add_machine_header(
    payload: &[u8],
    device: Device,
    name: Option<&str>,
    start_addr: u32,
    run_addr: Option<u32>,
) -> Result<Vec<u8>> {
    if payload.is_empty() {
        bail!(msg::machine_empty_payload());
    }
    // (address limit, its description, run address for "no auto-start", length limit)
    let (max, what, no_autorun, max_len) = match device {
        Device::Pc1500 => (0xFFFF, msg::machine_bits16(), 0xFFFF, 0x1_0000),
        Device::Pc1600 => (
            0xFF_FFFF,
            msg::machine_bits24(),
            (start_addr & 0xFF_0000) | crate::transfer::PC1600_NO_AUTORUN,
            0xFF_FFFF,
        ),
        _ => {
            let series = device.tape_series().unwrap_or_default();
            return pc1403::machine_tape_for(series, payload, name, start_addr, run_addr);
        }
    };
    let run_addr = run_addr.unwrap_or(no_autorun);
    if start_addr > max {
        bail!(msg::machine_start_fits(start_addr, what));
    }
    if run_addr > max {
        bail!(msg::machine_run_fits(run_addr, what));
    }
    if payload.len() > max_len {
        bail!(msg::machine_too_large(payload.len(), format!("{:?}", device)));
    }
    let mut out = header::build_header(header::BuildHeader {
        device,
        file_type: header::FileType::Machine,
        name,
        payload_len: payload.len(),
        start_addr,
        run_addr,
    });
    out.extend_from_slice(payload);
    Ok(out)
}

/// A machine-language file split into its header and payload by [`strip_machine_header`].
#[derive(Debug)]
pub struct StrippedMachine<'a> {
    pub header: header::ParsedHeader,
    /// The `header.length` payload bytes.
    pub payload: &'a [u8],
    /// Bytes after the payload (e.g. capture noise); dropped from `payload`.
    pub trailing: usize,
}

/// Split `input`, which must carry a CE-158 or PC-1600 MACHINE header, into header and
/// payload. A file shorter than the header's recorded length is an error.
pub fn strip_machine_header(input: &[u8]) -> Result<StrippedMachine<'_>> {
    let Some(h) = header::find(input) else {
        bail!(msg::header_none());
    };
    if h.file_type != header::FileType::Machine {
        bail!(msg::header_not_machine(format!("{:?}", h.file_type)));
    }
    let start = h.payload_start();
    let end = start + h.length;
    if end > input.len() {
        bail!(msg::header_cut(h.length, input.len() - start.min(input.len())));
    }
    Ok(StrippedMachine {
        payload: &input[start..end],
        trailing: input.len() - end,
        header: h,
    })
}

fn expand_all(listing: &str, reg: &Registry) -> String {
    let mut out = String::with_capacity(listing.len());
    for (i, line) in listing.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&abbrev::expand(line, reg));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_to_tokenized_and_back() {
        let src = b"10 \"A\":CLEAR :WAIT\n20 GOTO 10\n";
        let out = convert(src, Device::Pc1500, Some("t"), true).unwrap();
        assert_eq!(out.content, Content::AsciiBasic);
        assert_eq!(&out.bytes[0..5], &[0x01, 0x40, b'C', b'O', b'M']);

        let back = convert_with(
            &out.bytes,
            Device::Pc1500,
            None,
            true,
            LineEnding::Lf,
            SegmentMarker::Wire,
        )
        .unwrap();
        assert_eq!(back.content, Content::Ce158Basic);
        assert_eq!(back.bytes, b"10 \"A\":CLEAR :WAIT\n20 GOTO 10\n");
    }

    #[test]
    fn tokenize_accepts_cr_and_crlf_input_on_any_platform() {
        let lf = convert(
            b"10 \"A\":WAIT\n20 GOTO 10\n",
            Device::Pc1500,
            Some("t"),
            true,
        )
        .unwrap();
        let crlf = convert(
            b"10 \"A\":WAIT\r\n20 GOTO 10\r\n",
            Device::Pc1500,
            Some("t"),
            true,
        )
        .unwrap();
        let cr = convert(
            b"10 \"A\":WAIT\r20 GOTO 10\r",
            Device::Pc1500,
            Some("t"),
            true,
        )
        .unwrap();
        assert_eq!(
            lf.bytes, crlf.bytes,
            "CRLF input must tokenize identically to LF"
        );
        assert_eq!(
            lf.bytes, cr.bytes,
            "bare-CR input must tokenize identically to LF"
        );
    }

    #[test]
    fn detokenize_line_ending_is_overridable() {
        let bbin = convert(b"10 GOTO 10\n20 END\n", Device::Pc1500, Some("t"), true)
            .unwrap()
            .bytes;
        let crlf = convert_with(
            &bbin,
            Device::Pc1500,
            None,
            true,
            LineEnding::CrLf,
            SegmentMarker::Wire,
        )
        .unwrap();
        assert_eq!(crlf.bytes, b"10 GOTO 10\r\n20 END\r\n");
        let cr = convert_with(
            &bbin,
            Device::Pc1500,
            None,
            true,
            LineEnding::Cr,
            SegmentMarker::Wire,
        )
        .unwrap();
        assert_eq!(cr.bytes, b"10 GOTO 10\r20 END\r");
    }

    #[test]
    fn unknown_rejected() {
        assert!(convert(b"just some prose here\n", Device::Pc1500, None, true).is_err());
    }

    #[test]
    fn segment_marker_style_is_threaded_through() {
        let src = b"5 \"A\"\n10 END\n#SEGMENT\n5 \"B\"\n10 END\n";
        let wire = convert_with(
            src,
            Device::Pc1600,
            None,
            false,
            LineEnding::Platform,
            SegmentMarker::Wire,
        )
        .unwrap();
        let mem = convert_with(
            src,
            Device::Pc1600,
            None,
            false,
            LineEnding::Platform,
            SegmentMarker::Memory,
        )
        .unwrap();
        assert_eq!(wire.bytes.len(), mem.bytes.len() + 2);
        assert!(wire.bytes.windows(3).any(|w| w == [0xFF, 0x00, 0x00]));
        assert!(!mem.bytes.windows(3).any(|w| w == [0xFF, 0x00, 0x00]));
    }

    #[test]
    fn pc1500_rejects_non_ascii() {
        let e = convert(
            "10 PRINT \"\u{00dc}\"\n".as_bytes(),
            Device::Pc1500,
            None,
            true,
        )
        .unwrap_err();
        assert_eq!(e.code(), crate::Code::BasicNotAscii);
        // PC-1600 accepts it
        assert!(convert(
            "10 PRINT \"\u{00dc}\"\n".as_bytes(),
            Device::Pc1600,
            None,
            true
        )
        .is_ok());
    }

    #[test]
    fn machine_header_add_and_strip() {
        let code = [0xFD, 0xA8, 0xB5];
        let ce = add_machine_header(&code, Device::Pc1500, Some("PROG"), 0x38C5, None).unwrap();
        assert_eq!(ce.len(), 27 + 3);
        let s = strip_machine_header(&ce).unwrap();
        assert_eq!((s.payload, s.trailing), (&code[..], 0));
        assert_eq!((s.header.start_addr, s.header.run_addr), (0x38C5, 0xFFFF));

        // PC-1600: no-auto-start run address keeps the load address's bank.
        let mut pc = add_machine_header(&code, Device::Pc1600, None, 0x01_C000, None).unwrap();
        pc.push(0x1A);
        let s = strip_machine_header(&pc).unwrap();
        assert_eq!((s.payload, s.trailing), (&code[..], 1));
        assert_eq!(
            (s.header.start_addr, s.header.run_addr),
            (0x01_C000, 0x01_FFFF)
        );

        assert!(add_machine_header(&code, Device::Pc1500, None, 0x1_0000, None).is_err());
        assert!(add_machine_header(&code, Device::Pc1600, None, 0x100_0000, None).is_err());
        assert!(add_machine_header(&code, Device::Pc1500, None, 0x1000, Some(0x1_0000)).is_err());
        assert!(add_machine_header(&[], Device::Pc1500, None, 0x1000, None).is_err());
        assert!(strip_machine_header(&code).is_err());
        assert!(strip_machine_header(&ce[..ce.len() - 1]).is_err());
        let basic = convert(b"10 END\n", Device::Pc1500, None, true)
            .unwrap()
            .bytes;
        assert!(strip_machine_header(&basic).is_err());
    }
}
