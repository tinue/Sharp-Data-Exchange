//! `get` orchestration. Receives a transfer from the Pocket Computer and writes it to a
//! file — or, under `--dry-run`, still performs the real receive but skips the
//! filesystem write.

use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::monitor::{Event, Monitor};
use crate::pocket_device::PocketDevice;
use crate::receiver;
use crate::serial;
use sharpdx::detokenize::LineEnding;
use sharpdx::filename;
use sharpdx::header::{self, ParsedHeader};
use sharpdx::transfer::{self, GetSpec};

pub use sharpdx::transfer::Format;

pub struct GetOptions {
    pub device: PocketDevice,
    /// The serial port or the emulator's socket.
    pub port: String,
    /// `None`: per content (BASIC and text as listings, machine code as binary).
    pub format: Option<Format>,
    /// `-f wav`: write the received file as a cassette WAV instead.
    pub tape: Option<crate::wav_cmd::TapeOptions>,
    pub skip_header: bool,
    /// Line ending for listings / text written to the host file.
    pub eol: LineEnding,
    pub raw: bool,
    pub dry_run: bool,
    /// `--no-flowcontrol`: no RTS/CTS handshaking on a real PC-1600; pace instead.
    pub no_flow_control: bool,
    pub output_file: Option<String>,
}

/// Outcome of processing a received transfer: what to write, where, and whether a
/// header was stripped along the way. Pure/testable — no filesystem or serial I/O.
#[derive(Debug)]
pub struct Outcome {
    pub path: String,
    pub bytes: Vec<u8>,
    /// Human-readable one-line summary, printed regardless of verbosity.
    pub summary: String,
}

pub fn run_get(opts: &GetOptions, mon: &mut dyn Monitor) -> Result<String> {
    let dest = crate::paths::Dest::of(opts.output_file.as_deref())?;
    if opts.raw && dest.is_dir() {
        bail!("--raw requires an explicit output file");
    }

    opts.device.check_no_flow_control(opts.no_flow_control)?;
    let port_name = opts.port.clone();
    mon.note(format!("Using port {port_name}"));
    let mut transport = serial::open_transport(&port_name, opts.device, opts.no_flow_control)?;
    let idle_timeout = Duration::from_millis(opts.device.idle_timeout_ms());
    let raw = receiver::receive_until_done(&mut transport, idle_timeout, opts.raw, mon)?;
    mon.note(format!("Received {} bytes", raw.len()));

    if let Some(tape) = &opts.tape {
        return write_received_tape(&raw, opts, tape, mon);
    }

    let outcome = if opts.raw {
        process_raw(&raw, opts, mon)?
    } else {
        process_normal(&raw, opts, mon)?
    };

    if opts.dry_run {
        return Ok(format!(
            "Dry run: would write {} bytes to {} ({})",
            outcome.bytes.len(),
            outcome.path,
            outcome.summary
        ));
    }

    std::fs::write(&outcome.path, &outcome.bytes)
        .with_context(|| format!("cannot write {}", outcome.path))?;
    Ok(format!("Saving to {}", outcome.path))
}

/// `-f wav`: the received file as a cassette WAV, named like a normal `get` names it.
fn write_received_tape(
    raw: &[u8],
    opts: &GetOptions,
    tape: &crate::wav_cmd::TapeOptions,
    mon: &mut dyn Monitor,
) -> Result<String> {
    let device = opts.device.to_registry_device();
    let files = crate::wav_cmd::tape_files_from(raw, "unnamed", device, None, None, tape)?;
    let header = header::find(raw);
    let dest = crate::paths::Dest::of(opts.output_file.as_deref())?;
    let path = resolve_output_path(&dest, header.as_ref(), "wav", mon);
    crate::wav_cmd::write_tape(
        &files,
        std::path::Path::new(&path),
        tape,
        opts.dry_run,
        mon,
    )
}

/// `--raw` mode: strip a same-family header if found, leave a wrong-family one in
/// place, then report byte count + 16-bit checksum. Requires an explicit output file
/// (checked by the caller before the port is even opened).
fn process_raw(raw: &[u8], opts: &GetOptions, mon: &mut dyn Monitor) -> Result<Outcome> {
    let path = opts.output_file.clone().expect("checked by caller");
    let mut bytes = raw.to_vec();

    if let Some(h) = header::find(raw) {
        let same_family = h.device == opts.device.to_registry_device();
        if same_family {
            mon.note("Stripping detected header");
            bytes = [&raw[..h.offset], &raw[h.payload_start()..]].concat();
        } else {
            mon.note(format!(
                    "Not stripping {} header, as device is {}",
                    h.device.header_name(),
                    opts.device
                ),
            );
        }
    }

    let checksum: u16 = bytes
        .iter()
        .fold(0u16, |acc, &b| acc.wrapping_add(b as u16));
    // Wording avoids claiming anything was saved -- under --dry-run nothing is written
    // to disk; the caller's final message ("Saving to ..." / "Dry run: would write ...")
    // is what actually reports the save/no-save outcome.
    mon.event(Event::Result(format!("Received {} bytes (target: {path})", bytes.len())));
    mon.event(Event::Result(format!("Checksum (16-bit sum): 0x{checksum:04X}")));

    Ok(Outcome {
        path,
        bytes,
        summary: format!("checksum 0x{checksum:04X}"),
    })
}

/// Normal mode: detect content, convert per `--format`, derive the output filename.
fn process_normal(raw: &[u8], opts: &GetOptions, mon: &mut dyn Monitor) -> Result<Outcome> {
    let header = header::find(raw);

    match &header {
        Some(h) => mon.note(format!("Header found: {:?} ({:?})", h.file_type, h.device),
        ),
        None => mon.note("No header in received data"),
    }
    // The file is written for the computer that sent it; the port only ran at the
    // expected computer's speed.
    if let Some(h) = header
        .as_ref()
        .filter(|h| h.device != opts.device.to_registry_device())
    {
        mon.warn(format!(
            "the file came from a {} ({} header), but the port was opened for the {} ({} baud); \
             if it is garbled, give -d",
            sharpdx::decide::computer_name(h.device),
            h.device.header_name(),
            sharpdx::decide::computer_name(opts.device.to_registry_device()),
            opts.device.baud_rate()
        ));
    }

    let extracted = transfer::extract(
        raw,
        &GetSpec {
            format: opts.format,
            skip_header: opts.skip_header,
            eol: opts.eol,
        },
    )?;
    if header.is_none() && extracted.content == sharpdx::detect::Content::Unknown {
        mon.warn("No recognizable header in received data");
    }
    mon.note(format!("Content: {}", extracted.content.describe()),
    );
    for note in &extracted.notes {
        mon.warn(note.as_str());
    }
    let content = extracted.content;
    let bytes = extracted.bytes;
    let dest = crate::paths::Dest::of(opts.output_file.as_deref())?;
    let path = resolve_output_path(&dest, header.as_ref(), extracted.ext, mon);

    Ok(Outcome {
        path,
        bytes,
        summary: content.describe().to_string(),
    })
}

/// The output file name: the given file, else in the folder the header's name, else
/// `unnamed`; `ext` is appended when the name has none.
fn resolve_output_path(
    dest: &crate::paths::Dest,
    header: Option<&ParsedHeader>,
    ext: &str,
    mon: &mut dyn Monitor,
) -> String {
    if let crate::paths::Dest::File(_) = dest {
        return dest.path("", ext).to_string_lossy().into_owned();
    }
    let derived = header
        .and_then(|h| h.filename.clone())
        .filter(|n| !n.trim().is_empty());
    let name = match derived {
        Some(name) => filename::append_ext_if_missing(&name, ext),
        None => {
            mon.warn(format!("No filename provided on command line or in header, saving to unnamed.{ext}"));
            format!("unnamed.{ext}")
        }
    };
    dest.path(&name, ext).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;
    use sharpdx::header::FileType;
    use sharpdx::registry::Device as RegDevice;

    fn opts() -> GetOptions {
        GetOptions {
            device: PocketDevice::Pc1500,
            port: String::new(),
            format: Some(Format::Ascii),
            skip_header: false,
            eol: LineEnding::Lf,
            raw: false,
            dry_run: false,
            no_flow_control: false,
            output_file: None,
            tape: None,
        }
    }

    #[test]
    fn machine_ascii_format_is_an_error() {
        let raw = header::build_header(header::BuildHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Machine,
            name: Some("x"),
            payload_len: 4,
            start_addr: 0x8000,
            run_addr: 0xFFFF,
        });
        let mut data = raw;
        data.extend_from_slice(&[1, 2, 3, 4]);
        let err = process_normal(&data, &opts(), &mut Silent).unwrap_err();
        assert!(err.to_string().contains("--format binary"));
    }

    #[test]
    fn machine_binary_format_ok_and_keeps_header_by_default() {
        let header_bytes = header::build_header(header::BuildHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Machine,
            name: Some("x"),
            payload_len: 4,
            start_addr: 0x8000,
            run_addr: 0xFFFF,
        });
        let mut data = header_bytes.clone();
        data.extend_from_slice(&[1, 2, 3, 4]);
        let mut o = opts();
        o.format = Some(Format::Binary);
        let outcome = process_normal(&data, &o, &mut Silent).unwrap();
        assert_eq!(outcome.bytes, data);
        assert!(outcome.path.ends_with(".bin"));
    }

    #[test]
    fn skip_header_strips_header_in_binary_mode() {
        let header_bytes = header::build(RegDevice::Pc1500, Some("x"), 4);
        let mut data = header_bytes.clone();
        data.extend_from_slice(&[1, 2, 3, 4]);
        let mut o = opts();
        o.format = Some(Format::Binary);
        o.skip_header = true;
        let outcome = process_normal(&data, &o, &mut Silent).unwrap();
        assert_eq!(outcome.bytes, vec![1, 2, 3, 4]);
    }

    #[test]
    fn ascii_basic_no_header_is_cleaned_up() {
        let data = b"10 PRINT \"HI\"\r\n20 END\r\n";
        let outcome = process_normal(data, &opts(), &mut Silent).unwrap();
        assert_eq!(outcome.bytes, b"10 PRINT \"HI\"\n20 END\n");
        assert!(outcome.path.ends_with(".bas"));
    }

    #[test]
    fn output_filename_falls_back_to_unnamed_without_header_filename() {
        let path = resolve_output_path(&crate::paths::Dest::Dir(".".into()), None, "bin", &mut Silent);
        assert_eq!(path, "unnamed.bin");
    }

    #[test]
    fn output_filename_uses_header_filename_when_no_cli_arg() {
        let h = ParsedHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Basic,
            offset: 0,
            header_len: 27,
            length: 4,
            start_addr: 0,
            run_addr: 0,
            filename: Some("MYPROG".to_string()),
        };
        let path = resolve_output_path(&crate::paths::Dest::Dir(".".into()), Some(&h), "bas", &mut Silent);
        assert_eq!(path, "MYPROG.bas");
    }

    #[test]
    fn output_filename_cli_arg_wins_and_keeps_existing_extension() {
        let path = resolve_output_path(&crate::paths::Dest::File("out.txt".into()), None, "bas", &mut Silent);
        assert_eq!(path, "out.txt");
    }

    #[test]
    fn raw_mode_strips_same_family_header() {
        let header_bytes = header::build(RegDevice::Pc1500, Some("x"), 2);
        let mut data = header_bytes;
        data.extend_from_slice(&[0xAA, 0xBB]);
        let mut o = opts();
        o.raw = true;
        o.output_file = Some("out.bin".to_string());
        let outcome = process_raw(&data, &o, &mut Silent).unwrap();
        assert_eq!(outcome.bytes, vec![0xAA, 0xBB]);
    }

    #[test]
    fn reserve_ascii_get() {
        let reg = sharpdx::registry::Registry::for_device(RegDevice::Pc1500);
        let mut layout = sharpdx::reserve::ReserveLayout::default();
        layout.labels[0] = "MENU".to_string();
        layout.keys[0][0] = "PRINT".to_string();
        let payload = sharpdx::reserve::encode_payload(&layout, reg).unwrap();
        let header_bytes = header::build_header(header::BuildHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Reserve,
            name: Some("RES"),
            payload_len: payload.len(),
            start_addr: 0,
            run_addr: 0,
        });
        let mut data = header_bytes;
        data.extend_from_slice(&payload);
        let outcome = process_normal(&data, &opts(), &mut Silent).unwrap();
        let text = String::from_utf8(outcome.bytes).unwrap();
        assert!(text.starts_with(sharpdx::reserve::MARKER));
        assert!(text.contains("; Filename: RES"));
        assert!(text.contains("key 1: PRINT"));
        assert!(outcome.path.ends_with(".sdar"));
    }

    #[test]
    fn variables_ascii_get() {
        let values = vec![sharpdx::variables::VarValue::NumericScalar(
            "42".to_string(),
        )];
        let payload = sharpdx::variables::encode_payload(&values).unwrap();
        // build_header always writes wire length 0 for Variables; get_cmd must still
        // decode the full payload by reading to end of buffer.
        let header_bytes = header::build_header(header::BuildHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Variables,
            name: Some("VARS"),
            payload_len: payload.len(),
            start_addr: 0,
            run_addr: 0,
        });
        let mut data = header_bytes;
        data.extend_from_slice(&payload);
        let outcome = process_normal(&data, &opts(), &mut Silent).unwrap();
        let text = String::from_utf8(outcome.bytes).unwrap();
        assert!(text.starts_with(sharpdx::variables::MARKER));
        assert!(text.contains("; Count: 1"));
        assert!(text.contains("42"));
        assert!(outcome.path.ends_with(".sdav"));
    }

    #[test]
    fn reserve_binary_get_roundtrips_with_skip_header() {
        let reg = sharpdx::registry::Registry::for_device(RegDevice::Pc1500);
        let layout = sharpdx::reserve::ReserveLayout::default();
        let payload = sharpdx::reserve::encode_payload(&layout, reg).unwrap();
        let header_bytes = header::build_header(header::BuildHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Reserve,
            name: Some("RES"),
            payload_len: payload.len(),
            start_addr: 0,
            run_addr: 0,
        });
        let mut data = header_bytes;
        data.extend_from_slice(&payload);
        let mut o = opts();
        o.format = Some(Format::Binary);
        o.skip_header = true;
        let outcome = process_normal(&data, &o, &mut Silent).unwrap();
        assert_eq!(outcome.bytes, payload.to_vec());
    }

    #[test]
    fn raw_mode_leaves_wrong_family_header_in_place() {
        let header_bytes = header::build(RegDevice::Pc1600, Some("x"), 2);
        let mut data = header_bytes.clone();
        data.extend_from_slice(&[0xAA, 0xBB]);
        let mut o = opts(); // device: Pc1500
        o.raw = true;
        o.output_file = Some("out.bin".to_string());
        let outcome = process_raw(&data, &o, &mut Silent).unwrap();
        assert_eq!(outcome.bytes, data);
    }
}
