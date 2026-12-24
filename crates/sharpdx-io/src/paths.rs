//! CLI-only filesystem glue for the `convert` verb: extension rules, output-path
//! derivation, file read/write, the machine-code header add/strip.
//! Not reachable from the library.

use std::path::{Path, PathBuf};

use sharpdx::{bail, msg, Message, Result};

use crate::monitor::Monitor;
use crate::plan::{Plan, Write};
use crate::settings::MachineFiles;
use sharpdx::detect::Content;
use sharpdx::detokenize::LineEnding;
use sharpdx::header;
use sharpdx::registry::Device;
use sharpdx::scanner::SegmentMarker;

use sharpdx::filename::{
    base_stem, BASIC_ASCII_EXT as ASCII_EXT, BASIC_BINARY_EXT as TOKENIZED_EXT, CE140F_TAG, CE158_TAG,
    IMG_EXT, MACHINE_EXT, PC1600_TAG, PURE_TAG, TAP_EXT,
};

/// Options for [`plan_convert`].
pub struct ConvertOptions<'a> {
    /// Keyword table + header flavor when tokenizing or adding a machine header.
    pub device: Device,
    /// `-d`, as given.
    pub typed: Option<Device>,
    /// Line ending of a de-tokenized listing.
    pub eol: LineEnding,
    /// `--start-address`: treat the (headerless) input as machine code and add a
    /// MACHINE header with this load address.
    pub start_address: Option<u32>,
    /// `--run-address`: auto-start address for the added header.
    pub run_address: Option<u32>,
    /// `-f img`: tokenize without a header (bare program lines, `.img`).
    pub bare: bool,
    /// `-f ascii` / `-f binary`: a file that could be text or bytes without a header is
    /// text / bytes.
    pub text_or_bytes: Option<sharpdx::transfer::Format>,
    /// What step ① of the decision chain found the input to be (with `device` from step
    /// ②). `None`: decided from the content alone.
    pub kind: Option<sharpdx::decide::Kind>,
    /// Which file SC61860 machine code becomes.
    pub machine_files: MachineFiles<'a>,
}

/// One `convert`: read `infile`, convert, and plan the derived (or given) output file.
///
/// * ASCII BASIC -> tokenized (`.bbas`); tokenized BASIC -> listing (`.bas`). Tokenized
///   BASIC named `.bas` (as on a PC-1600 disk) whose listing would overwrite it is
///   renamed to `.bbas` first.
/// * Machine code with a header -> the bare payload (`NAME.pure.bin`).
/// * Headerless input with `--start-address` -> machine code behind an added header
///   (`NAME.ce158.bin` / `NAME.pc1600.bin`).
///
/// The input is recognized by content; its extension is only narrated when it disagrees.
/// The output never overwrites the input file.
pub fn plan_convert(
    infile: &str,
    dest: &Dest,
    opts: &ConvertOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    let in_path = Path::new(infile);
    let raw = read_input(in_path)?;
    mon.note(msg::file_was_read(raw.len(), in_path));

    let (content, bare_lines) = match &opts.kind {
        Some(k) => (k.content, k.bare_basic),
        None => (sharpdx::detect::detect(&raw), false),
    };
    mon.note(msg::convert_content(content.term()));
    if let Some((ext, says)) = opts.kind.as_ref().and_then(|k| k.ext_ignored.as_ref()) {
        mon.note(msg::convert_extension_ignored(ext, says.term(), content.term()));
    }

    if let Some(start) = opts.start_address {
        return add_header(in_path, dest, &raw, content, start, opts, mon);
    }

    if opts.bare && content != Content::AsciiBasic {
        bail!(msg::convert_bare_needs_listing(in_path, content.term()));
    }
    // Headerless program lines (PocketTools' .img): the dialect is the computer of step
    // ②, found from the token format of the lines.
    if bare_lines {
        mon.note(msg::convert_detokenizing_bare(format!("{:?}", opts.device)));
        let listing = sharpdx::convert::detokenize_payload(&raw, opts.device, opts.eol)?;
        let out_path = derive_convert_output(dest, in_path, ASCII_EXT)?;
        return one_file(in_path, &out_path, listing.into_bytes(), msg::form_listing(), Some(opts.device),
            converted(in_path, &out_path, msg::how_bare_lines(format!("{:?}", opts.device))));
    }
    let (target_ext, tokenizing) = match content {
        Content::AsciiBasic if opts.bare => (IMG_EXT, true),
        Content::AsciiBasic if opts.device.is_sc61860() => (TAP_EXT, true),
        Content::AsciiBasic => (TOKENIZED_EXT, true),
        c if c.is_basic() => (ASCII_EXT, false),
        Content::Ce158Machine | Content::Pc1600Machine => {
            return strip_header(in_path, dest, &raw, mon);
        }
        Content::Pc1403Machine | Content::Pc1360Machine | Content::Pc1250Machine => return strip_tape(in_path, dest, &raw, opts, mon),
        Content::Pc1403Data | Content::Pc1250Data => bail!(msg::convert_variables(in_path)),
        Content::Text | Content::Unknown => return convert_text(in_path, dest, &raw, content, opts, mon),
        _ => bail!(msg::convert_only_basic_and_machine(content.term())),
    };

    let name = in_path.file_stem().and_then(|s| s.to_str());
    if tokenizing && opts.bare {
        mon.note(msg::convert_tokenizing_bare(format!("{:?}", opts.device)));
    } else if let Some(series) = opts.device.tape_series().filter(|_| tokenizing) {
        let name = sharpdx::decide::computer_name(opts.device);
        let id = sharpdx::pc1403::tape::TapeType::Basic.id_for(series);
        mon.note(msg::convert_tokenizing_tape(name, id));
    } else if tokenizing {
        mon.note(msg::convert_tokenizing(format!("{:?}", opts.device), opts.device.header_name()));
    } else {
        mon.note(msg::convert_detokenizing());
    }
    let outcome = if tokenizing {
        // The listing as step ① found it (a loose listing under .bas, too).
        let bytes = sharpdx::convert::tokenize_listing(
            &raw,
            opts.device,
            name,
            !opts.bare,
            SegmentMarker::Wire,
        )?;
        sharpdx::convert::ConvertOutcome {
            bytes,
            content,
            device: opts.device,
        }
    } else {
        sharpdx::convert::convert_with(
            &raw,
            opts.device,
            name,
            !opts.bare,
            opts.eol,
            SegmentMarker::Wire,
        )?
    };
    let out_path = derive_convert_output(dest, in_path, target_ext)?;
    // Tokenized `PROG.BAS` (a PC-1600 disk's naming): its listing's default name is the
    // input itself, so the input moves aside to `PROG.bbas`, sde's name for it.
    let aside = if !tokenizing && dest.is_dir() && same_file(in_path, &out_path) {
        Some(name_aside(in_path, mon)?)
    } else {
        None
    };
    let (what, device, how) = if tokenizing {
        (msg::form_tokenized(), opts.device, msg::how_tokenized(format!("{:?}", opts.device)))
    } else {
        let computer = format!("{:?}", outcome.device);
        let how = match &aside {
            Some(a) => msg::how_listing_renamed(computer, a),
            None => msg::how_listing(computer),
        };
        (msg::form_listing(), outcome.device, how)
    };
    let summary = vec![converted(in_path, &out_path, how)];
    let plan = Plan {
        writes: vec![Write::new(out_path, outcome.bytes, what, Some(device))],
        rename: aside.map(|a| (in_path.to_path_buf(), a)),
        input: Some(in_path.to_path_buf()),
        note_writes: true,
        summary,
        ..Plan::default()
    };
    if plan.rename.is_none() {
        plan.check_input(in_path)?;
    }
    Ok(plan)
}

/// `Converted A -> B (how)`.
fn converted(in_path: &Path, out_path: &Path, how: Message) -> Message {
    msg::convert_done(in_path, out_path, how)
}

/// An address with `width` digits, for the messages.
fn load(start: u32, width: usize) -> Message {
    msg::address_load(format!("{start:0width$X}"))
}

pub(crate) fn load_run(start: u32, run: u32, width: usize) -> Message {
    msg::address_load_run(format!("{start:0width$X}"), format!("{run:0width$X}"))
}

/// The addresses of a PC-1403 or PC-1360 program, which may have no run address.
fn load_maybe_run(start: u16, run: Option<u16>) -> Message {
    match run {
        Some(r) => load_run(start.into(), r.into(), 4),
        None => load(start.into(), 4),
    }
}

/// A plan of one file made from `in_path`, which it must not overwrite.
fn one_file(
    in_path: &Path,
    out_path: &Path,
    bytes: Vec<u8>,
    what: Message,
    device: Option<Device>,
    summary: Message,
) -> Result<Plan> {
    refuse_overwrite(in_path, out_path)?;
    Ok(Plan {
        writes: vec![Write::new(out_path.to_path_buf(), bytes, what, device)],
        input: Some(in_path.to_path_buf()),
        note_writes: true,
        summary: vec![summary],
        ..Plan::default()
    })
}

/// The `.bbas` name `in_path` moves aside to, so that its listing can take the `.bas` name.
fn name_aside(in_path: &Path, mon: &mut dyn Monitor) -> Result<PathBuf> {
    let aside = in_path.with_extension(TOKENIZED_EXT);
    if aside.exists() {
        bail!(msg::convert_aside_exists(in_path, &aside));
    }
    mon.note(msg::convert_renaming_aside(in_path, ASCII_EXT, &aside));
    Ok(aside)
}

/// A text file, or bytes without a header: text in the Sharp form (CR LF, a final `1A`)
/// becomes text in your computer's form; text already in that form has nothing to become.
fn convert_text(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    content: Content,
    opts: &ConvertOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    use sharpdx::text::TextForm;
    use sharpdx::transfer::Format;
    let form = sharpdx::text::text_form(raw);
    match (form, opts.text_or_bytes) {
        (TextForm::NotText, _) | (_, Some(Format::Binary)) => bail!(msg::convert_no_header(in_path, content.term())),
        (TextForm::Sharp, _) | (TextForm::Either, Some(Format::Ascii)) => {}
        (TextForm::Host, _) => bail!(msg::convert_already_host_text(in_path)),
        (TextForm::Either, _) => bail!(msg::convert_text_or_bytes(in_path)),
    }
    mon.note(msg::convert_sharp_text());
    let text = sharpdx::transfer::decode_device_text(raw, opts.eol);
    let name = in_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("text.txt");
    let out_path = dest.path(name, "");
    one_file(in_path, &out_path, text.into_bytes(), msg::form_host_text(), None,
        converted(in_path, &out_path, msg::form_host_text()))
}

/// Headerless input + `--start-address`: wrap it in a MACHINE header.
fn add_header(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    content: Content,
    start: u32,
    opts: &ConvertOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    if content.tape_series().is_some() && !content.is_tape_data() {
        bail!(msg::convert_already_a_tape(in_path, content.term()));
    }
    if let Some(h) = header::find(raw) {
        bail!(msg::convert_has_header(in_path, h.device.header_name()));
    }
    if content == Content::AsciiBasic {
        mon.note(msg::convert_listing_as_machine());
    } else {
        mon.note(msg::convert_as_machine());
    }

    let device = opts.device;
    let name = base_stem(in_path).to_ascii_uppercase();
    if opts.machine_files.is_tap(device) {
        crate::wav_cmd::check_run_address_fits(device, opts.run_address)?;
        let bytes = sharpdx::convert::add_machine_header(raw, device, Some(&name), start, None)?;
        let computer = sharpdx::decide::computer_name(device);
        let out_path = machine_output(dest, &format!("{}.{TAP_EXT}", base_stem(in_path)), TAP_EXT)?;
        return one_file(in_path, &out_path, bytes, msg::tape_image(computer), Some(device),
            converted(in_path, &out_path, msg::how_tape_image(computer, load(start, 4))));
    }
    if let Some(series) = device.tape_series() {
        // These computers have no serial header: their machine code gets the header the
        // PC-1403's or PC-1360's ROM writes to a CE-140F floppy with SAVE M, run address included.
        let start16 = u16::try_from(start)
            .map_err(|_| msg::address_past(msg::address_start(), start, 0xFFFF_u32))?;
        let run16 = opts
            .run_address
            .map(|r| u16::try_from(r).map_err(|_| msg::address_past(msg::address_run(), r, 0xFFFF_u32)))
            .transpose()?;
        let bytes = sharpdx::pc1403::disk::build_machine_for(series, raw, start16, run16)?;
        let addresses = load_maybe_run(start16, run16);
        let computer = sharpdx::decide::computer_name(device);
        mon.note(msg::convert_adding_ce140f(computer, addresses.clone(), raw.len()));
        let out_path = derive_machine_output(dest, in_path, CE140F_TAG)?;
        return one_file(in_path, &out_path, bytes, msg::form_header_added("CE-140F"), Some(device),
            converted(in_path, &out_path, msg::how_header_added("CE-140F", addresses)));
    }
    let bytes =
        sharpdx::convert::add_machine_header(raw, device, Some(&name), start, opts.run_address)?;
    let h = header::find(&bytes).expect("add_machine_header writes a header");
    let w = device.addr_hex_width();
    let mut fields = Vec::new();
    if device == Device::Pc1500 {
        fields.push(msg::header_name(&name));
    }
    fields.push(load_run(h.start_addr, h.run_addr, w));
    if opts.run_address.is_none() {
        fields.push(msg::header_no_auto_start());
    }
    mon.note(msg::convert_adding_header(device.header_name(), h.header_len, fields, raw.len()));

    let tag = if device == Device::Pc1600 { PC1600_TAG } else { CE158_TAG };
    let out_path = derive_machine_output(dest, in_path, tag)?;
    one_file(in_path, &out_path, bytes, msg::form_header_added(device.header_name()), Some(device),
        converted(in_path, &out_path, msg::how_header_added(device.header_name(), load(h.start_addr, w))))
}

/// Machine code with a header: write the bare payload.
fn strip_header(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    let s = sharpdx::convert::strip_machine_header(raw)?;
    let h = &s.header;
    let w = h.device.addr_hex_width();
    let addresses = load_run(h.start_addr, h.run_addr, w);
    let mut fields: Vec<Message> = h.filename.iter().map(msg::header_name).collect();
    fields.push(addresses.clone());
    mon.note(msg::convert_header_found(h.device.header_name(), h.offset, h.header_len, fields, h.length));
    mon.note(msg::convert_stripping());
    if s.trailing > 0 {
        mon.note(msg::convert_trailing(s.trailing));
    }

    let out_path = derive_machine_output(dest, in_path, PURE_TAG)?;
    one_file(in_path, &out_path, s.payload.to_vec(), msg::form_header_stripped(), Some(h.device),
        converted(in_path, &out_path, msg::how_header_stripped(h.device.header_name(), addresses)))
}

/// PC-1403 or PC-1360 machine code: a `.ce140f.bin` (CE-140F header) gives the bare bytes;
/// a `CSAVE M` tape image gives the `.ce140f.bin`, without a run address (a tape has none).
fn strip_tape(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    opts: &ConvertOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    use sharpdx::pc1403::disk::{self, DiskFile};
    if let Ok(DiskFile::Machine { code, start, entry }) = disk::parse(raw) {
        mon.note(msg::convert_stripping_ce140f());
        let out_path = derive_machine_output(dest, in_path, PURE_TAG)?;
        let addresses = load_maybe_run(start, entry);
        return one_file(in_path, &out_path, code, msg::form_header_stripped(), None,
            converted(in_path, &out_path, msg::how_header_stripped("CE-140F", addresses)));
    }
    let f = sharpdx::pc1403::tape::parse(raw).expect("detect() found a PC-1403 file");
    if let Some(p) = f.problems.first() {
        bail!(msg::convert_damaged_tape(in_path, p.message()));
    }
    let h = f.machine.expect("a CSAVE M image has a header");
    let reserved = format!("{:02X?}", h.reserved);
    mon.note(msg::convert_machine_tape(&f.name, h.start, h.length, reserved));
    if f.trailing > 0 {
        mon.note(msg::convert_trailing_tape(f.trailing));
    }
    // A CSAVE M tape doesn't say which computer it is for: `-d` does, else it is for the one
    // with a drive. Where the tape image is the file with a header, what is left is to strip it.
    let series = opts.device.tape_series().unwrap_or_default();
    let d = opts.typed.filter(|d| d.is_sc61860()).unwrap_or(series.device());
    if opts.machine_files.is_tap(d) {
        let out_path = derive_machine_output(dest, in_path, PURE_TAG)?;
        return one_file(in_path, &out_path, f.payload, msg::form_header_stripped(), Some(d),
            converted(in_path, &out_path, msg::how_unpacked(load(h.start.into(), 4))));
    }
    let bytes = disk::from_tap(raw, series)?;
    let out_path = derive_machine_output(dest, in_path, CE140F_TAG)?;
    one_file(in_path, &out_path, bytes, msg::form_header_added("CE-140F"), Some(d),
        converted(in_path, &out_path, msg::how_header_added("CE-140F", load(h.start.into(), 4))))
}

/// Where a file is written, by the shell's rules: a folder (an existing one, or a name
/// ending in `/`), else a file in a folder that must exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dest {
    Dir(PathBuf),
    File(PathBuf),
}

impl Dest {
    /// The destination an argument names; none is the current folder. A folder that isn't
    /// there yet is made.
    pub fn of(arg: Option<&str>) -> Result<Dest> {
        let dest = Self::named(arg)?;
        if let Dest::Dir(p) = &dest {
            std::fs::create_dir_all(p)
                .map_err(|e| msg::folder_create(p, e))?;
        }
        Ok(dest)
    }

    /// The same, making no folder (a dry run).
    pub fn named(arg: Option<&str>) -> Result<Dest> {
        let Some(arg) = arg else {
            return Ok(Dest::Dir(PathBuf::from(".")));
        };
        let p = PathBuf::from(arg);
        if arg.ends_with('/') || arg.ends_with(std::path::MAIN_SEPARATOR) {
            return Ok(Dest::Dir(p));
        }
        if p.is_dir() {
            return Ok(Dest::Dir(p));
        }
        if let Some(parent) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            if !parent.is_dir() {
                bail!(msg::folder_none(arg, parent));
            }
        }
        Ok(Dest::File(p))
    }

    /// The path for a file named `name` (used in a folder), or the file itself with `ext`
    /// appended when it has no extension.
    pub fn path(&self, name: &str, ext: &str) -> PathBuf {
        match self {
            Dest::Dir(d) if d == Path::new(".") => PathBuf::from(name),
            Dest::Dir(d) => d.join(name),
            Dest::File(f) => PathBuf::from(sharpdx::filename::append_ext_if_missing(
                &f.to_string_lossy(),
                ext,
            )),
        }
    }

    /// An error when `n` files of `what` would go into one file.
    pub fn require_folder_for(&self, n: usize, what: Message) -> Result<()> {
        match self {
            Dest::File(p) if n > 1 => bail!(msg::folder_needed(p, what, n)),
            _ => Ok(()),
        }
    }

    pub fn is_dir(&self) -> bool {
        matches!(self, Dest::Dir(_))
    }
}

/// An error if writing `output` would overwrite `input`.
pub(crate) fn refuse_overwrite(input: &Path, output: &Path) -> Result<()> {
    if same_file(input, output) {
        bail!(msg::file_overwrites_input(output));
    }
    Ok(())
}

/// Read an input file; an empty one is an error.
pub fn read_input(path: &Path) -> Result<Vec<u8>> {
    let data = std::fs::read(path).map_err(|e| msg::file_read(path, e))?;
    if data.is_empty() {
        bail!(msg::file_empty(path));
    }
    Ok(data)
}

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Output for a machine-code add/strip: the given file (`.bin` appended if it has no
/// extension; `.bas`/`.bbas` rejected), else `<folder>/<base>.<tag>.bin`.
fn derive_machine_output(dest: &Dest, in_path: &Path, tag: &str) -> Result<PathBuf> {
    machine_output(dest, &format!("{}.{tag}.{MACHINE_EXT}", base_stem(in_path)), MACHINE_EXT)
}

/// The same for a file called `name` in a folder, and with `ext` appended when a given name
/// has none.
fn machine_output(dest: &Dest, name: &str, ext: &str) -> Result<PathBuf> {
    let p = dest.path(name, ext);
    if let (Dest::File(_), Some(e @ (ASCII_EXT | TOKENIZED_EXT))) = (dest, ext_of(&p).as_deref()) {
        bail!(msg::file_extension_for_basic(&p, e));
    }
    Ok(p)
}

fn ext_of(p: &Path) -> Option<String> {
    p.extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn derive_convert_output(dest: &Dest, in_path: &Path, target_ext: &str) -> Result<PathBuf> {
    let stem = in_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let p = dest.path(&format!("{stem}.{target_ext}"), target_ext);
    match ext_of(&p).as_deref() {
        Some(e @ (ASCII_EXT | TOKENIZED_EXT)) if e != target_ext => bail!(msg::file_extension_wrong(&p, e, target_ext)),
        _ => Ok(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;
    use crate::monitor::Silent;

    fn run_convert(infile: &str, dest: &Dest, opts: &ConvertOptions, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
        plan_convert(infile, dest, opts, mon)?.run(true, mon)
    }

    #[test]
    fn derive_output() {
        let inp = Path::new("a/prog.bas");
        assert_eq!(
            derive_convert_output(&Dest::Dir(".".into()), inp, "bbas").unwrap(),
            Path::new("prog.bbas")
        );
        assert_eq!(
            derive_convert_output(&Dest::Dir("b".into()), inp, "bbas").unwrap(),
            Path::new("b/prog.bbas")
        );
        assert_eq!(
            derive_convert_output(&Dest::File("out".into()), inp, "bbas").unwrap(),
            Path::new("out.bbas")
        );
        assert_eq!(
            derive_convert_output(&Dest::File("out.x".into()), inp, "bbas").unwrap(),
            Path::new("out.x")
        );
        assert!(derive_convert_output(&Dest::File("out.bas".into()), inp, "bbas").is_err());
    }

    #[test]
    fn machine_output_names() {
        let tagged = |f: &str, tag| {
            derive_machine_output(&Dest::Dir("a".into()), Path::new(f), tag).unwrap()
        };
        assert_eq!(
            tagged("x/prog.bin", CE158_TAG),
            Path::new("a/prog.ce158.bin")
        );
        assert_eq!(tagged("prog.bin", PC1600_TAG), Path::new("a/prog.pc1600.bin"));
        assert_eq!(
            tagged("prog.ce158.bin", PURE_TAG),
            Path::new("a/prog.pure.bin")
        );
        assert_eq!(
            tagged("prog.PC1600.bin", PURE_TAG),
            Path::new("a/prog.pure.bin")
        );
        assert_eq!(
            tagged("prog.pure.bin", CE158_TAG),
            Path::new("a/prog.ce158.bin")
        );
        assert_eq!(tagged("prog", PURE_TAG), Path::new("a/prog.pure.bin"));
        let given =
            |f: &str| derive_machine_output(&Dest::File(f.into()), Path::new("prog.bin"), PURE_TAG);
        assert_eq!(given("out").unwrap(), Path::new("out.bin"));
        assert_eq!(given("out.x").unwrap(), Path::new("out.x"));
        assert!(given("out.bas").is_err());
        assert!(given("out.bbas").is_err());
    }

    fn opts(start_address: Option<u32>) -> ConvertOptions<'static> {
        let config = Box::leak(Box::new(sharpdx::config::Config::from_text("")));
        ConvertOptions {
            device: Device::Pc1500,
            typed: None,
            eol: LineEnding::Lf,
            start_address,
            run_address: None,
            bare: false,
            text_or_bytes: None,
            kind: None,
            machine_files: MachineFiles { config, format: None },
        }
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sde-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn machine_header_add_then_strip_roundtrips() {
        let d = scratch_dir("roundtrip");
        let code = [0xFD, 0xA8, 0xB5, 0x41, 0x9A];
        let bin = d.join("prog.bin");
        std::fs::write(&bin, code).unwrap();

        run_convert(bin.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(Some(0x38C5)), &mut Silent).unwrap();
        let wrapped = std::fs::read(d.join("prog.ce158.bin")).unwrap();
        let h = header::find(&wrapped).unwrap();
        assert_eq!(
            (h.file_type, h.start_addr, h.run_addr),
            (header::FileType::Machine, 0x38C5, 0xFFFF)
        );
        assert_eq!(h.filename.as_deref(), Some("PROG"));

        run_convert(d.join("prog.ce158.bin").to_str().unwrap(), &Dest::Dir(d.clone()),
            &opts(None), &mut Silent)
        .unwrap();
        assert_eq!(std::fs::read(d.join("prog.pure.bin")).unwrap(), code);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn machine_convert_errors() {
        let d = scratch_dir("errors");
        let bin = d.join("prog.bin");
        std::fs::write(&bin, [0xFD, 0xA8, 0x00]).unwrap();
        let bin = bin.to_str().unwrap();

        // Headerless without --start-address.
        let e = run_convert(bin, &Dest::Dir(d.clone()), &opts(None), &mut Silent).unwrap_err();
        assert_eq!(e.code(), Code::ConvertNoHeader);
        // Output naming the input file.
        assert!(run_convert(bin, &Dest::File(bin.into()), &opts(Some(0x1000)), &mut Silent).is_err());
        assert_eq!(std::fs::read(bin).unwrap(), [0xFD, 0xA8, 0x00]);
        // Header already present.
        run_convert(bin, &Dest::Dir(d.clone()), &opts(Some(0x1000)), &mut Silent).unwrap();
        let wrapped = d.join("prog.ce158.bin");
        assert!(run_convert(wrapped.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(Some(0x1000)), &mut Silent).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pc1403_tape_and_bare_images() {
        let d = scratch_dir("pc1403");
        let o = |bare, start_address| ConvertOptions {
            device: Device::Pc1403,
            bare,
            ..opts(start_address)
        };
        let bas = d.join("prog.bas");
        std::fs::write(&bas, "10 PRINT \"HI\"\n20 GOTO 10\n").unwrap();
        run_convert(bas.to_str().unwrap(), &Dest::Dir(d.clone()), &o(false, None), &mut Silent).unwrap();
        let tap = std::fs::read(d.join("prog.tap")).unwrap();
        assert_eq!(&tap[..1], [0x70]);
        run_convert(bas.to_str().unwrap(), &Dest::Dir(d.clone()), &o(true, None), &mut Silent).unwrap();
        let img = std::fs::read(d.join("prog.img")).unwrap();
        assert_eq!(
            img,
            [0, 10, 6, 0xDE, b'"', b'H', b'I', b'"', 13, 0, 20, 4, 0xC6, b'1', b'0', 13]
        );
        // Back: the tape image by content; the bare image as step ① finds it (bare lines),
        // in the dialect of step ②.
        std::fs::remove_file(&bas).unwrap();
        run_convert(d.join("prog.tap").to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None), &mut Silent).unwrap();
        assert_eq!(
            std::fs::read_to_string(&bas).unwrap(),
            "10 PRINT \"HI\"\n20 GOTO 10\n"
        );
        let img_path = d.join("prog.img");
        let e = run_convert(
            img_path.to_str().unwrap(),
            &Dest::File(d.join("x.bas")),
            &opts(None), &mut Silent)
        .unwrap_err();
        assert_eq!(e.code(), Code::ConvertNoHeader);
        let kind = sharpdx::decide::kind_of(
            Some(&img_path),
            &img,
            &sharpdx::config::Config::from_text(""),
        );
        assert!(kind.bare_basic);
        let with_kind = ConvertOptions {
            kind: Some(kind),
            ..o(false, None)
        };
        run_convert(
            img_path.to_str().unwrap(),
            &Dest::File(d.join("x.bas")),
            &with_kind, &mut Silent)
        .unwrap();
        assert_eq!(
            std::fs::read(d.join("x.bas")).unwrap(),
            std::fs::read(&bas).unwrap()
        );
        // Machine code: the CE-140F header of SAVE M added, with the run address, and
        // stripped again.
        let bin = d.join("code.bin");
        std::fs::write(&bin, [1, 2, 3]).unwrap();
        let with_run = ConvertOptions {
            run_address: Some(0xE031),
            ..o(false, Some(0xE030))
        };
        run_convert(bin.to_str().unwrap(), &Dest::Dir(d.clone()), &with_run, &mut Silent).unwrap();
        let file = d.join("code.ce140f.bin");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            [0xFF, 0x20, 0, 0, 0x10, 3, 0, 0, 0x30, 0xE0, 0, 0x31, 0xE0, 0, 0, 0x0F, 1, 2, 3]
        );
        assert!(run_convert(file.to_str().unwrap(), &Dest::Dir(d.clone()), &o(false, Some(0xE030)), &mut Silent).is_err());
        let msg = run_convert(file.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None), &mut Silent).unwrap();
        assert!(msg[0].to_string().contains("address.load-run (start=E030, run=E031)"), "{msg:?}");
        assert_eq!(std::fs::read(d.join("code.pure.bin")).unwrap(), [1, 2, 3]);
        // A CSAVE M tape image becomes the CE-140F file, without a run address.
        let tap = sharpdx::pc1403::machine_tape(&[1, 2, 3], Some("CODE"), 0xE030, None).unwrap();
        std::fs::write(d.join("m.tap"), tap).unwrap();
        run_convert(d.join("m.tap").to_str().unwrap(), &Dest::Dir(d.clone()), &o(false, None), &mut Silent).unwrap();
        assert_eq!(
            std::fs::read(d.join("m.ce140f.bin")).unwrap(),
            [0xFF, 0x20, 0, 0, 0x10, 3, 0, 0, 0x30, 0xE0, 0, 0, 0, 0, 0, 0x0F, 1, 2, 3]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tokenized_bas_moves_aside_for_its_listing() {
        let d = scratch_dir("aside");
        let listing = d.join("prog.bas");
        std::fs::write(&listing, "10 PRINT 1\n").unwrap();
        run_convert(listing.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None), &mut Silent).unwrap();
        // Tokenized BASIC under .bas, as a PC-1600 disk names it (lower-case, so the
        // listing's default name is this file on case-sensitive file systems too).
        let tokenized = listing;
        std::fs::rename(d.join("prog.bbas"), &tokenized).unwrap();
        let tokens = std::fs::read(&tokenized).unwrap();

        let msg = run_convert(tokenized.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None), &mut Silent).unwrap();
        assert!(msg[0].to_string().contains("how.listing-renamed"), "{msg:?}");
        assert_eq!(std::fs::read(d.join("prog.bbas")).unwrap(), tokens);
        assert_eq!(
            std::fs::read_to_string(d.join("prog.bas")).unwrap(),
            "10 PRINT 1\n"
        );

        // With the .bbas name taken, it is an error and nothing changes.
        std::fs::write(&tokenized, &tokens).unwrap();
        assert!(run_convert(tokenized.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None), &mut Silent).is_err());
        assert_eq!(std::fs::read(&tokenized).unwrap(), tokens);
        let _ = std::fs::remove_dir_all(&d);
    }
}
