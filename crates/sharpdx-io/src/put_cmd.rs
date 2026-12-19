//! `put` orchestration. Reads a file, resolves the effective device, builds the exact
//! byte sequence to transmit, and sends it — or, under `--dry-run`, reports what would
//! have been sent without opening the port.

use sharpdx::{bail, msg, Message, Result};

use crate::monitor::Monitor;
use crate::pocket_device::PocketDevice;
use crate::sender;
use crate::serial;
use sharpdx::detect::{self, Content};
use sharpdx::header::{self, ParsedHeader};
use sharpdx::transfer::{self, PutBytes, PutKind, PutSpec};

pub use sharpdx::transfer::Format;

pub struct PutOptions {
    pub device: Option<PocketDevice>,
    /// The serial port or the emulator's socket.
    pub port: String,
    pub format: Option<Format>,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    pub raw: bool,
    pub dry_run: bool,
    /// `--no-flowcontrol`: no RTS/CTS handshaking on a real PC-1600; pace instead.
    pub no_flow_control: bool,
    pub input_file: String,
    /// What step ① found the input to be; `None`: from its content alone.
    pub content: Option<Content>,
}

/// Resolve the effective device (header vs. `--device`):
/// - No header: the explicit `--device`, defaulting to `pc1500`.
/// - Header present, PC-1500 family: an explicit PC-1600-family `--device` is a
///   mismatch error; otherwise the explicit device (if PC-1500-family) or `pc1500`.
/// - Header present, PC-1600 family: the file can only be meant for a PC-1600, so the
///   device is `pc1600` — an explicit PC-1500-family `--device` is overridden (the
///   caller warns), not an error. An explicit `pc1600emul` is kept (the header can't
///   tell real hardware from the emulator; real hardware is the default).
pub fn resolve_effective_device(
    explicit: Option<PocketDevice>,
    header: Option<&ParsedHeader>,
) -> Result<PocketDevice> {
    let Some(h) = header else {
        return Ok(explicit.unwrap_or(PocketDevice::Pc1500));
    };
    match h.device {
        sharpdx::registry::Device::Pc1500 => match explicit {
            Some(d) if d.is_pc1600_family() => {
                bail!(msg::put_other_computer(d))
            }
            Some(d) => Ok(d),
            None => Ok(PocketDevice::Pc1500),
        },
        sharpdx::registry::Device::Pc1600 => match explicit {
            Some(PocketDevice::Pc1600Emul) => Ok(PocketDevice::Pc1600Emul),
            _ => Ok(PocketDevice::Pc1600),
        },
        _ => unreachable!("header::find returns only CE-158 and PC-1600 headers"),
    }
}

/// The serial [`PutSpec`] for `opts` on `device`.
fn put_spec(opts: &PutOptions, device: PocketDevice) -> PutSpec<'_> {
    PutSpec {
        source_name: &opts.input_file,
        device: device.to_registry_device(),
        format: opts.format,
        start_address: opts.start_address,
        run_address: opts.run_address,
        raw: opts.raw,
        endpoint: transfer::Endpoint::Serial,
    }
}

/// Build the exact byte sequence to transmit (see [`transfer::build_put`]). Returns
/// `(bytes, header_len)`: `header_len` is the leading slice a paced send treats as "the
/// header" (sent at full speed, then paused); `0` for a headerless send.
pub fn build_put_bytes(
    raw: &[u8],
    header: Option<&ParsedHeader>,
    content: Content,
    opts: &PutOptions,
    device: PocketDevice,
) -> Result<(Vec<u8>, usize)> {
    let out = transfer::build_put(raw, header, content, &put_spec(opts, device))?;
    Ok((out.bytes, out.header_len))
}

pub fn run_put(
    source: crate::wav_cmd::Source,
    opts: &PutOptions,
    mon: &mut dyn Monitor,
) -> Result<Message> {
    // A cassette WAV becomes the serial image of the file on it.
    let (raw, _) = source.into_image(mon)?;

    let header = header::find(&raw);
    let content = opts
        .content
        .unwrap_or_else(|| detect::detect_from_header(header.as_ref(), &raw));

    if let Some(h) = &header {
        mon.note(msg::put_header(format!("{:?}", h.file_type), h.offset));
    } else {
        mon.note(msg::put_no_header(content.term()));
    }

    let device = resolve_effective_device(opts.device, header.as_ref())?;
    if let Some(explicit) = opts.device.filter(|d| *d != device) {
        mon.warn(msg::put_header_decides(device, explicit));
    }
    device.check_no_flow_control(opts.no_flow_control)?;
    mon.note(msg::put_device(device));

    // An explicit `--format ascii` on headerless ASCII BASIC input
    // sends it line-by-line, untokenized, instead of the normal tokenized-binary path.
    // Reserve Area and Variables input has no equivalent "send as literal text" mode
    // (the device has no matching load command for either), so they always go through
    // tokenizing path below regardless of `--format`.
    if header.is_none() && content == Content::AsciiBasic && opts.format == Some(Format::Ascii) {
        return run_put_ascii_lines(&raw, opts, device, mon);
    }

    let PutBytes {
        bytes,
        header_len,
        kind,
    } = transfer::build_put(&raw, header.as_ref(), content, &put_spec(opts, device))?;

    match kind {
        PutKind::AsIs => {}
        PutKind::MachineWrapped => {
            if let Some(h) = header::find(&bytes) {
                let w = device.addr_hex_width();
                mon.note(msg::put_adding_header(crate::paths::load_run(h.start_addr, h.run_addr, w)));
            }
        }
        PutKind::Reserve => {
            mon.note(msg::put_tokenized_reserve())
        }
        PutKind::Variables => {
            mon.note(msg::put_tokenized_variables())
        }
        PutKind::TokenizedBasic => {
            mon.note(msg::put_tokenized_basic())
        }
        PutKind::Text | PutKind::AsciiListing => mon.note(msg::put_converted_text()),
        PutKind::Raw => mon.note(msg::put_unchanged()),
    }

    let address = load_address(&bytes);
    if opts.dry_run {
        let (n, input) = (bytes.len(), &opts.input_file);
        return Ok(match address {
            Some(a) => msg::put_would_send_at(n, input, header_len, device, a),
            None => msg::put_would_send(n, input, header_len, device),
        });
    }

    let port_name = opts.port.clone();
    mon.note(msg::port_using(&port_name));
    let mut transport = serial::open_transport(&port_name, device, opts.no_flow_control)?;
    sender::send_data(
        &mut transport,
        device,
        header_len,
        &bytes,
        opts.no_flow_control,
        mon,
    )?;

    Ok(match address {
        Some(a) => msg::put_sent_at(bytes.len(), port_name, device, a),
        None => msg::put_sent(bytes.len(), port_name, device),
    })
}

/// Where machine code goes (`&40C5`), from the header of the bytes sent; `None` for anything else.
fn load_address(bytes: &[u8]) -> Option<String> {
    header::find(bytes)
        .filter(|h| h.file_type == header::FileType::Machine)
        .map(|h| crate::hints::address(h.start_addr))
}

/// Line-by-line ASCII send for headerless ASCII BASIC input, when `--format ascii` is
/// explicitly given — no tokenization, no header.
fn run_put_ascii_lines(
    raw: &[u8],
    opts: &PutOptions,
    device: PocketDevice,
    mon: &mut dyn Monitor,
) -> Result<Message> {
    let text = sharpdx::text::decode_bas_listing(raw);
    sharpdx::text::require_ascii_for_pc1500(&text, device.to_registry_device())?;
    let lines: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    mon.note(msg::put_sending_lines(lines.len()));

    if opts.dry_run {
        return Ok(msg::put_would_send_lines(lines.len(), &opts.input_file, device));
    }

    let port_name = opts.port.clone();
    mon.note(msg::port_using(&port_name));
    let mut transport = serial::open_transport(&port_name, device, opts.no_flow_control)?;
    sender::send_ascii_lines(&mut transport, device, &lines, opts.no_flow_control, mon)?;

    Ok(msg::put_sent_lines(lines.len(), &port_name, device))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;
    use crate::monitor::Silent;
    use sharpdx::header::FileType;
    use sharpdx::registry::Device as RegDevice;

    fn opts(input_file: &str) -> PutOptions {
        PutOptions {
            device: None,
            port: String::new(),
            format: None,
            start_address: None,
            run_address: None,
            raw: false,
            dry_run: false,
            no_flow_control: false,
            input_file: input_file.to_string(),
            content: None,
        }
    }

    #[test]
    fn resolve_device_defaults_to_pc1500_without_header_or_flag() {
        assert_eq!(
            resolve_effective_device(None, None).unwrap(),
            PocketDevice::Pc1500
        );
    }

    #[test]
    fn resolve_device_keeps_explicit_choice_without_header() {
        assert_eq!(
            resolve_effective_device(Some(PocketDevice::Pc1600), None).unwrap(),
            PocketDevice::Pc1600
        );
    }

    #[test]
    fn resolve_device_pc1600_header_defaults_to_pc1600() {
        let h = ParsedHeader {
            device: RegDevice::Pc1600,
            file_type: FileType::Basic,
            offset: 0,
            header_len: 16,
            length: 10,
            start_addr: 0,
            run_addr: 0,
            filename: None,
        };
        assert_eq!(
            resolve_effective_device(None, Some(&h)).unwrap(),
            PocketDevice::Pc1600
        );
        // An explicit PC-1500-family device is overridden, not an error.
        assert_eq!(
            resolve_effective_device(Some(PocketDevice::Pc1500), Some(&h)).unwrap(),
            PocketDevice::Pc1600
        );
    }

    #[test]
    fn resolve_device_pc1600_header_keeps_explicit_emulator_choice() {
        let h = ParsedHeader {
            device: RegDevice::Pc1600,
            file_type: FileType::Basic,
            offset: 0,
            header_len: 16,
            length: 10,
            start_addr: 0,
            run_addr: 0,
            filename: None,
        };
        assert_eq!(
            resolve_effective_device(Some(PocketDevice::Pc1600Emul), Some(&h)).unwrap(),
            PocketDevice::Pc1600Emul
        );
    }

    #[test]
    fn resolve_device_family_mismatch_errors() {
        let h = ParsedHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Basic,
            offset: 0,
            header_len: 27,
            length: 10,
            start_addr: 0,
            run_addr: 0,
            filename: None,
        };
        assert!(resolve_effective_device(Some(PocketDevice::Pc1600), Some(&h)).is_err());
    }

    #[test]
    fn build_put_bytes_sends_existing_header_as_is() {
        let raw = header::build(RegDevice::Pc1500, Some("x"), 4);
        let h = header::find(&raw).unwrap();
        let (bytes, header_len) = build_put_bytes(
            &raw,
            Some(&h),
            Content::Ce158Basic,
            &opts("x.bbas"),
            PocketDevice::Pc1500,
        )
        .unwrap();
        assert_eq!(bytes, raw);
        assert_eq!(header_len, 27);
    }

    #[test]
    fn build_put_bytes_tokenizes_ascii_basic() {
        let raw = b"10 PRINT \"HI\"\n";
        let (bytes, header_len) = build_put_bytes(
            raw,
            None,
            Content::AsciiBasic,
            &opts("prog.bas"),
            PocketDevice::Pc1500,
        )
        .unwrap();
        assert_eq!(header_len, 27);
        let h = header::find(&bytes).unwrap();
        assert_eq!(h.file_type, FileType::Basic);
    }

    #[test]
    fn build_put_bytes_tokenizes_reserve_ascii() {
        let raw = format!(
            "{}1.0 pc1500\n\n[layer 1]\nlabel: MENU\nkey 1: PRINT\n",
            sharpdx::reserve::MARKER
        );
        let (bytes, header_len) = build_put_bytes(
            raw.as_bytes(),
            None,
            Content::Ce158Reserve,
            &opts("prog.sdar"),
            PocketDevice::Pc1500,
        )
        .unwrap();
        let h = header::find(&bytes).unwrap();
        assert_eq!(h.file_type, FileType::Reserve);
        assert_eq!(header_len, h.header_len);
        let reg = sharpdx::registry::Registry::for_device(RegDevice::Pc1500);
        let layout = sharpdx::reserve::decode_payload(&bytes[h.payload_start()..], reg).unwrap();
        assert_eq!(layout.labels[0], "MENU");
        assert_eq!(layout.keys[0][0], "PRINT");
    }

    #[test]
    fn build_put_bytes_tokenizes_variables_ascii() {
        let raw = format!("{}1.0 pc1500\n; Count: 1\n42\n", sharpdx::variables::MARKER);
        let (bytes, header_len) = build_put_bytes(
            raw.as_bytes(),
            None,
            Content::Ce158Variables,
            &opts("prog.sdav"),
            PocketDevice::Pc1500,
        )
        .unwrap();
        let h = header::find(&bytes).unwrap();
        assert_eq!(h.file_type, FileType::Variables);
        assert_eq!(header_len, h.header_len);
        let file = sharpdx::variables::decode_payload(&bytes[h.payload_start()..]).unwrap();
        assert_eq!(
            file.values,
            vec![sharpdx::variables::VarValue::NumericScalar(
                "42".to_string()
            )]
        );
    }

    #[test]
    fn build_put_bytes_sends_existing_reserve_header_as_is() {
        let reg = sharpdx::registry::Registry::for_device(RegDevice::Pc1500);
        let layout = sharpdx::reserve::ReserveLayout::default();
        let payload = sharpdx::reserve::encode_payload(&layout, reg).unwrap();
        let header_bytes = header::build_header(header::BuildHeader {
            device: RegDevice::Pc1500,
            file_type: FileType::Reserve,
            name: Some("x"),
            payload_len: payload.len(),
            start_addr: 0,
            run_addr: 0,
        });
        let mut raw = header_bytes;
        raw.extend_from_slice(&payload);
        let h = header::find(&raw).unwrap();
        let (bytes, header_len) = build_put_bytes(
            &raw,
            Some(&h),
            Content::Ce158Reserve,
            &opts("x.sdar"),
            PocketDevice::Pc1500,
        )
        .unwrap();
        assert_eq!(bytes, raw);
        assert_eq!(header_len, h.header_len);
    }

    #[test]
    fn build_put_bytes_synthesizes_machine_header_with_start_address() {
        let raw = [0x01u8, 0x02, 0x03];
        let mut o = opts("prog.bin");
        o.start_address = Some(0x38C5);
        let (bytes, header_len) =
            build_put_bytes(&raw, None, Content::Unknown, &o, PocketDevice::Pc1500).unwrap();
        let h = header::find(&bytes).unwrap();
        assert_eq!(h.file_type, FileType::Machine);
        assert_eq!(h.start_addr, 0x38C5);
        assert_eq!(h.run_addr, 0xFFFF);
        assert_eq!(header_len, 27);
        assert_eq!(&bytes[header_len..], &raw);
    }

    #[test]
    fn build_put_bytes_raw_override_sends_unmodified_without_start_address() {
        let raw = [0xAAu8, 0xBB];
        let mut o = opts("prog.bin");
        o.raw = true;
        let (bytes, header_len) =
            build_put_bytes(&raw, None, Content::Unknown, &o, PocketDevice::Pc1500).unwrap();
        assert_eq!(bytes, raw);
        assert_eq!(header_len, 0);
    }

    #[test]
    fn build_put_bytes_errors_without_header_start_address_or_raw() {
        let raw = [0xAAu8, 0xBB];
        let o = opts("prog.bin");
        let err =
            build_put_bytes(&raw, None, Content::Unknown, &o, PocketDevice::Pc1500).unwrap_err();
        assert_eq!(err.code(), Code::TransferNoStartAddress);
    }

    #[test]
    fn ascii_format_flag_sends_line_by_line_dry_run() {
        let mut o = opts("prog.bas");
        o.format = Some(Format::Ascii);
        o.dry_run = true;
        let msg =
            run_put_ascii_lines(b"10 PRINT \"HI\"\n20 END\n", &o, PocketDevice::Pc1500, &mut Silent).unwrap();
        assert_eq!(msg, msg::put_would_send_lines(2, "prog.bas", PocketDevice::Pc1500));
    }

    #[test]
    fn run_put_routes_to_ascii_lines_when_format_ascii_given() {
        let dir = std::env::temp_dir().join(format!("sde_put_ascii_test_{}", std::process::id()));
        std::fs::write(&dir, "10 PRINT \"HI\"\n20 END\n").unwrap();
        let mut o = opts(dir.to_str().unwrap());
        o.format = Some(Format::Ascii);
        o.dry_run = true;
        let source = crate::wav_cmd::Source::read(&o.input_file, &mut Silent).unwrap();
        let msg = run_put(source, &o, &mut Silent).unwrap();
        std::fs::remove_file(&dir).ok();
        assert_eq!(msg.code(), Code::PutWouldSendLines);
    }
}
