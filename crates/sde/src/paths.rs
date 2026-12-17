//! CLI-only filesystem glue for the `convert` verb: extension rules, output-path
//! derivation, file read/write, the machine-code header add/strip.
//! Not reachable from the library.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::verbosity::narrate;
use sharpdx::detect::Content;
use sharpdx::detokenize::LineEnding;
use sharpdx::header;
use sharpdx::registry::Device;
use sharpdx::scanner::SegmentMarker;

use sharpdx::filename::{
    BASIC_ASCII_EXT as ASCII_EXT, BASIC_BINARY_EXT as TOKENIZED_EXT, MACHINE_EXT,
};
/// Output tags for a machine-code convert: `NAME.pure.bin` (header stripped),
/// `NAME.ce158.bin` / `NAME.pc1600.bin` (header added).
const PURE_TAG: &str = "pure";
const CE158_TAG: &str = "ce158";
const PC1600_TAG: &str = "pc1600";
/// Machine code with the CE-140F header of `SAVE M` (PC-1403, PC-1360): `NAME.ce140f.bin`.
pub const CE140F_TAG: &str = "ce140f";
/// A PC-1403 tape image (BASIC or machine code): `NAME.tap`.
const TAP_EXT: &str = "tap";
/// Bare program lines, no header (PocketTools' `.img`).
const IMG_EXT: &str = "img";

/// Options for [`run_convert`].
pub struct ConvertOptions {
    /// Keyword table + header flavor when tokenizing or adding a machine header.
    pub device: Device,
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
    pub verbose: bool,
    /// What step ① of the decision chain found the input to be (with `device` from step
    /// ②). `None`: decided from the content alone.
    pub kind: Option<sharpdx::decide::Kind>,
}

/// Run one `convert`: read `infile`, convert, write the derived (or given) output file.
/// Returns a one-line human summary.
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
pub fn run_convert(infile: &str, dest: &Dest, opts: &ConvertOptions) -> Result<String> {
    let in_path = append_bas_if_missing(infile);
    let raw =
        std::fs::read(&in_path).with_context(|| format!("cannot read {}", in_path.display()))?;
    if raw.is_empty() {
        bail!("{} is empty", in_path.display());
    }
    narrate(
        opts.verbose,
        format!("Read {} bytes from {}", raw.len(), in_path.display()),
    );

    let (content, bare_lines) = match &opts.kind {
        Some(k) => (k.content, k.bare_basic),
        None => (sharpdx::detect::detect(&raw), false),
    };
    narrate(
        opts.verbose,
        format!("Detected content: {}", content.describe()),
    );
    if let Some((ext, says)) = opts.kind.as_ref().and_then(|k| k.ext_ignored.as_ref()) {
        narrate(
            opts.verbose,
            format!(
                ".{ext} suggests {}; the content is {}, so the extension was ignored",
                says.describe(),
                content.describe()
            ),
        );
    }

    if let Some(start) = opts.start_address {
        return add_header(&in_path, dest, &raw, content, start, opts);
    }

    if opts.bare && content != Content::AsciiBasic {
        bail!(
            "-f img tokenizes a BASIC listing; {} is {}",
            in_path.display(),
            content.describe()
        );
    }
    // Headerless program lines (PocketTools' .img): the dialect is the computer of step
    // ②, found from the token format of the lines.
    if bare_lines {
        narrate(
            opts.verbose,
            format!(
                "Headerless program lines; de-tokenizing as {:?} BASIC",
                opts.device
            ),
        );
        let listing = sharpdx::convert::detokenize_payload(&raw, opts.device, opts.eol)?;
        let out_path = derive_convert_output(dest, &in_path, ASCII_EXT)?;
        write_output(&in_path, &out_path, listing.as_bytes(), opts.verbose)?;
        return Ok(format!(
            "Converted {} -> {} (ASCII, {:?}, from bare program lines)",
            in_path.display(),
            out_path.display(),
            opts.device
        ));
    }
    let (target_ext, tokenizing) = match content {
        Content::AsciiBasic if opts.bare => (IMG_EXT, true),
        Content::AsciiBasic if opts.device.is_sc61860() => (TAP_EXT, true),
        Content::AsciiBasic => (TOKENIZED_EXT, true),
        Content::Ce158Basic | Content::Pc1600Basic | Content::Pc1403Basic | Content::Pc1360Basic => {
            (ASCII_EXT, false)
        }
        Content::Ce158Machine | Content::Pc1600Machine => {
            return strip_header(&in_path, dest, &raw, opts);
        }
        Content::Pc1403Machine | Content::Pc1360Machine => return strip_tape(&in_path, dest, &raw, opts),
        Content::Pc1403Data => bail!(
            "{} holds variables saved by PRINT# (PC-1403 tape ID 74); there is nothing to convert them to. \
             `sde info` lists them",
            in_path.display()
        ),
        Content::Text | Content::Unknown => return convert_text(&in_path, dest, &raw, content, opts),
        Content::Ce158Reserve | Content::Ce158Variables => bail!(
            "convert handles BASIC and machine language only; got {}",
            content.describe()
        ),
    };

    let name = in_path.file_stem().and_then(|s| s.to_str());
    if tokenizing && opts.bare {
        narrate(
            opts.verbose,
            format!(
                "Tokenizing with the {:?} keyword table, no header (bare program lines)",
                opts.device
            ),
        );
    } else if let Some(series) = opts.device.tape_series().filter(|_| tokenizing) {
        let name = sharpdx::decide::computer_name(opts.device);
        let id = sharpdx::pc1403::tape::TapeType::Basic.id_for(series);
        narrate(
            opts.verbose,
            format!("Tokenizing with the {name} keyword table, writing a {name} tape image (CSAVE, ID {id:02X})"),
        );
    } else if tokenizing {
        narrate(
            opts.verbose,
            format!(
                "Tokenizing with the {:?} keyword table, adding a {} BASIC header",
                opts.device,
                opts.device.header_name()
            ),
        );
    } else {
        narrate(
            opts.verbose,
            "De-tokenizing; keyword table taken from the header",
        );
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
    let out_path = derive_convert_output(dest, &in_path, target_ext)?;
    // Tokenized `PROG.BAS` (a PC-1600 disk's naming): its listing's default name is the
    // input itself, so the input moves aside to `PROG.bbas`, sde's name for it.
    let renamed = if !tokenizing && dest.is_dir() && same_file(&in_path, &out_path) {
        let aside = in_path.with_extension(TOKENIZED_EXT);
        if aside.exists() {
            bail!(
                "{} holds tokenized BASIC, and its listing would overwrite it; {} exists, so it \
                 can't be renamed there. Give a file name",
                in_path.display(),
                aside.display()
            );
        }
        narrate(
            opts.verbose,
            format!(
                "{} holds tokenized BASIC under .{ASCII_EXT} (as a PC-1600 disk stores it); renaming it \
                 to {} so the listing can take its name",
                in_path.display(),
                aside.display()
            ),
        );
        std::fs::rename(&in_path, &aside).with_context(|| {
            format!("cannot rename {} to {}", in_path.display(), aside.display())
        })?;
        Some(aside)
    } else {
        None
    };
    if let Err(e) = write_output(
        renamed.as_deref().unwrap_or(&in_path),
        &out_path,
        &outcome.bytes,
        opts.verbose,
    ) {
        if let Some(aside) = &renamed {
            let _ = std::fs::rename(aside, &in_path);
        }
        return Err(e);
    }

    Ok(if tokenizing {
        format!(
            "Converted {} -> {} (tokenized, {:?})",
            in_path.display(),
            out_path.display(),
            opts.device
        )
    } else {
        let note = renamed
            .map(|a| format!("; input renamed to {}", a.display()))
            .unwrap_or_default();
        format!(
            "Converted {} -> {} (ASCII, {:?}{note})",
            in_path.display(),
            out_path.display(),
            outcome.device
        )
    })
}

/// A text file, or bytes without a header: text in the Sharp form (CR LF, a final `1A`)
/// becomes text in your computer's form; text already in that form has nothing to become.
fn convert_text(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    content: Content,
    opts: &ConvertOptions,
) -> Result<String> {
    use sharpdx::text::TextForm;
    use sharpdx::transfer::Format;
    let form = sharpdx::text::text_form(raw);
    let as_text = match (form, opts.text_or_bytes) {
        (_, Some(Format::Binary)) => false,
        (TextForm::Sharp, _) | (TextForm::Either, Some(Format::Ascii)) => true,
        (TextForm::Host, _) => bail!(
            "{} is already text in your computer's form; nothing to convert. To store it as the \
             pocket computer saves it, give a floppy side or a host drive as the location",
            in_path.display()
        ),
        (TextForm::Either, _) => bail!(
            "{} could be text or bytes without a header: give -f ascii or -f binary",
            in_path.display()
        ),
        (TextForm::NotText, _) => false,
    };
    if !as_text {
        bail!(
            "{} has no header and is not a BASIC listing ({}). To add a machine-language \
             header, give --start-address (and optionally --run-address)",
            in_path.display(),
            content.describe()
        );
    }
    narrate(
        opts.verbose,
        "Text in the Sharp form; writing it in your computer's form",
    );
    let text = sharpdx::transfer::decode_device_text(raw, opts.eol);
    let name = in_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("text.txt");
    let out_path = match dest {
        Dest::File(p) => p.clone(),
        Dest::Dir(_) => dest.path(name, ""),
    };
    write_output(in_path, &out_path, text.as_bytes(), opts.verbose)?;
    Ok(format!(
        "Converted {} -> {} (text in your computer's form)",
        in_path.display(),
        out_path.display()
    ))
}

/// Headerless input + `--start-address`: wrap it in a MACHINE header.
fn add_header(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    content: Content,
    start: u32,
    opts: &ConvertOptions,
) -> Result<String> {
    if matches!(
        content,
        Content::Pc1403Basic
            | Content::Pc1403Machine
            | Content::Pc1360Basic
            | Content::Pc1360Machine
    ) {
        bail!(
            "{} is already a {}; convert it without --start-address first to strip it",
            in_path.display(),
            content.describe()
        );
    }
    if let Some(h) = header::find(raw) {
        bail!(
            "{} already has a {} header; convert it without --start-address first to strip it",
            in_path.display(),
            h.device.header_name()
        );
    }
    if content == Content::AsciiBasic {
        narrate(opts.verbose, "Input looks like a BASIC listing; treating it as machine code anyway (--start-address)");
    } else {
        narrate(
            opts.verbose,
            "No header; treating the input as machine code (--start-address)",
        );
    }

    let device = opts.device;
    let name = base_stem(in_path).to_ascii_uppercase();
    if let Some(series) = device.tape_series() {
        // The PC-1403 and the PC-1360 have no serial header: their machine code gets the
        // header their ROM writes to a CE-140F floppy with SAVE M, run address included.
        let start16 = u16::try_from(start)
            .map_err(|_| anyhow::anyhow!("--start-address {start:X} is past FFFF"))?;
        let run16 = opts
            .run_address
            .map(|r| u16::try_from(r).map_err(|_| anyhow::anyhow!("--run-address {r:X} is past FFFF")))
            .transpose()?;
        let bytes = sharpdx::pc1403::disk::build_machine_for(series, raw, start16, run16)?;
        let run_note = run16.map(|r| format!(" run=0x{r:04X}")).unwrap_or_default();
        narrate(
            opts.verbose,
            format!(
                "Adding the {} CE-140F header (SAVE M): load=0x{start:04X}{run_note}, {} bytes",
                sharpdx::decide::computer_name(device),
                raw.len()
            ),
        );
        let out_path = derive_machine_output(dest, in_path, Some(CE140F_TAG), MACHINE_EXT)?;
        write_output(in_path, &out_path, &bytes, opts.verbose)?;
        return Ok(format!(
            "Converted {} -> {} (CE-140F header added, load=0x{start:04X}{run_note})",
            in_path.display(),
            out_path.display(),
        ));
    }
    let bytes =
        sharpdx::convert::add_machine_header(raw, device, Some(&name), start, opts.run_address)?;
    let h = header::find(&bytes).expect("add_machine_header writes a header");
    let w = device.addr_hex_width();
    let run_note = if opts.run_address.is_some() {
        ""
    } else {
        " (no auto-start)"
    };
    narrate(
        opts.verbose,
        format!(
            "Adding {} MACHINE header ({} bytes): {}load=0x{:0w$X} run=0x{:0w$X}{run_note}, payload {} bytes",
            device.header_name(),
            h.header_len,
            if device == Device::Pc1500 { format!("name={name} ") } else { String::new() },
            h.start_addr,
            h.run_addr,
            raw.len(),
        ),
    );

    let out_path = derive_machine_output(dest, in_path, Some(header_tag(device)), MACHINE_EXT)?;
    write_output(in_path, &out_path, &bytes, opts.verbose)?;
    Ok(format!(
        "Converted {} -> {} ({} header added, load=0x{:0w$X})",
        in_path.display(),
        out_path.display(),
        device.header_name(),
        h.start_addr
    ))
}

/// Machine code with a header: write the bare payload.
fn strip_header(
    in_path: &Path,
    dest: &Dest,
    raw: &[u8],
    opts: &ConvertOptions,
) -> Result<String> {
    let s = sharpdx::convert::strip_machine_header(raw)?;
    let h = &s.header;
    let w = h.device.addr_hex_width();
    narrate(
        opts.verbose,
        format!(
            "Found {} MACHINE header at offset {} ({} bytes): {}load=0x{:0w$X} run=0x{:0w$X}, payload {} bytes",
            h.device.header_name(),
            h.offset,
            h.header_len,
            h.filename.as_ref().map(|n| format!("name={n} ")).unwrap_or_default(),
            h.start_addr,
            h.run_addr,
            h.length,
        ),
    );
    narrate(
        opts.verbose,
        "Stripping the header (load/run addresses are not kept)",
    );
    if s.trailing > 0 {
        narrate(
            opts.verbose,
            format!("Dropping {} trailing bytes past the payload", s.trailing),
        );
    }

    let out_path = derive_machine_output(dest, in_path, Some(PURE_TAG), MACHINE_EXT)?;
    write_output(in_path, &out_path, s.payload, opts.verbose)?;
    Ok(format!(
        "Converted {} -> {} ({} header stripped, load=0x{:0w$X} run=0x{:0w$X})",
        in_path.display(),
        out_path.display(),
        h.device.header_name(),
        h.start_addr,
        h.run_addr
    ))
}

/// PC-1403 or PC-1360 machine code: a `.ce140f.bin` (CE-140F header) gives the bare bytes;
/// a `CSAVE M` tape image gives the `.ce140f.bin`, without a run address (a tape has none).
fn strip_tape(in_path: &Path, dest: &Dest, raw: &[u8], opts: &ConvertOptions) -> Result<String> {
    use sharpdx::pc1403::disk::{self, DiskFile};
    if let Ok(DiskFile::Machine { code, start, entry }) = disk::parse(raw) {
        narrate(
            opts.verbose,
            "Stripping the CE-140F header (load/run addresses are not kept)",
        );
        let out_path = derive_machine_output(dest, in_path, Some(PURE_TAG), MACHINE_EXT)?;
        write_output(in_path, &out_path, &code, opts.verbose)?;
        let run = entry.map(|e| format!(" run=0x{e:04X}")).unwrap_or_default();
        return Ok(format!(
            "Converted {} -> {} (CE-140F header stripped, load=0x{start:04X}{run})",
            in_path.display(),
            out_path.display(),
        ));
    }
    let f = sharpdx::pc1403::tape::parse(raw).expect("detect() found a PC-1403 file");
    if let Some(p) = f.problems.first() {
        bail!("{} is a damaged PC-1403 tape image: {p}", in_path.display());
    }
    let h = f.machine.expect("a CSAVE M image has a header");
    narrate(
        opts.verbose,
        format!(
            "CSAVE M tape image: name={:?} start=0x{:04X}, {} bytes; header bytes 1-4: {:02X?}",
            f.name, h.start, h.length, h.reserved
        ),
    );
    if f.trailing > 0 {
        narrate(
            opts.verbose,
            format!("Dropping {} trailing bytes past the tape file", f.trailing),
        );
    }
    // A CSAVE M tape is the same on both computers: the one of step ② gets the file.
    let series = opts.device.tape_series().unwrap_or_default();
    let bytes = disk::from_tap(raw, series)?;
    let out_path = derive_machine_output(dest, in_path, Some(CE140F_TAG), MACHINE_EXT)?;
    write_output(in_path, &out_path, &bytes, opts.verbose)?;
    Ok(format!(
        "Converted {} -> {} (CE-140F header added, load=0x{:04X})",
        in_path.display(),
        out_path.display(),
        h.start
    ))
}

/// Where a file is written, by the shell's rules: a folder (an existing one, or a name
/// ending in `/`), else a file in a folder that must exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dest {
    Dir(PathBuf),
    File(PathBuf),
}

impl Dest {
    /// The destination an argument names; none is the current folder.
    pub fn of(arg: Option<&str>) -> Result<Dest> {
        let Some(arg) = arg else {
            return Ok(Dest::Dir(PathBuf::from(".")));
        };
        let p = PathBuf::from(arg);
        if arg.ends_with('/') || arg.ends_with(std::path::MAIN_SEPARATOR) {
            // A name ending in `/` is a folder, made when it isn't there yet.
            std::fs::create_dir_all(&p).with_context(|| format!("{arg}: cannot create the folder"))?;
            return Ok(Dest::Dir(p));
        }
        if p.is_dir() {
            return Ok(Dest::Dir(p));
        }
        if let Some(parent) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            if !parent.is_dir() {
                bail!("{arg}: the folder {} doesn't exist", parent.display());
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

    pub fn is_dir(&self) -> bool {
        matches!(self, Dest::Dir(_))
    }
}

fn write_output(in_path: &Path, out_path: &Path, bytes: &[u8], verbose: bool) -> Result<()> {
    if same_file(in_path, out_path) {
        bail!(
            "output {} would overwrite the input file; give a different output file",
            out_path.display()
        );
    }
    std::fs::write(out_path, bytes)
        .with_context(|| format!("cannot write {}", out_path.display()))?;
    narrate(
        verbose,
        format!("Wrote {} bytes to {}", bytes.len(), out_path.display()),
    );
    Ok(())
}

/// Write one file got from a disk image or tape (`label` names it there), or under
/// `dry_run` only say what would be written. Returns the line to report.
pub(crate) fn write_got_file(
    label: &str,
    path: &Path,
    bytes: &[u8],
    what: &str,
    dry_run: bool,
) -> Result<String> {
    if dry_run {
        return Ok(format!(
            "Dry run: would write {} bytes to {} ({what})",
            bytes.len(),
            path.display()
        ));
    }
    std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(format!(
        "{label} -> {} ({what}, {} bytes)",
        path.display(),
        bytes.len()
    ))
}

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn header_tag(device: Device) -> &'static str {
    match device {
        Device::Pc1500 => CE158_TAG,
        Device::Pc1600 => PC1600_TAG,
        Device::Pc1403 | Device::Pc1401 | Device::Pc1421 | Device::Pc1360 | Device::Pc1360K => CE140F_TAG,
    }
}

/// The input's file stem without a header tag this verb adds (`prog.pure.bin`,
/// `prog.ce158.bin` -> `prog`), so add/strip round-trips don't stack tags.
fn base_stem(p: &Path) -> &str {
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    for tag in [PURE_TAG, CE158_TAG, PC1600_TAG, CE140F_TAG] {
        if let Some((base, t)) = stem.rsplit_once('.') {
            if t.eq_ignore_ascii_case(tag) && !base.is_empty() {
                return base;
            }
        }
    }
    stem
}

/// Output for a machine-code add/strip: the given file (`.<ext>` appended if it has no
/// extension; `.bas`/`.bbas` rejected), else `<folder>/<base>.<tag>.<ext>` (`<base>.<ext>`
/// without a tag, e.g. a PC-1403 `.tap`).
fn derive_machine_output(
    dest: &Dest,
    in_path: &Path,
    tag: Option<&str>,
    ext: &str,
) -> Result<PathBuf> {
    match dest {
        Dest::File(given) => {
            let p = PathBuf::from(sharpdx::filename::append_ext_if_missing(
                &given.to_string_lossy(),
                ext,
            ));
            if let Some(e @ (ASCII_EXT | TOKENIZED_EXT)) = ext_of(&p).as_deref() {
                bail!(
                    "output {} has extension .{e}, which is for BASIC",
                    p.display()
                );
            }
            Ok(p)
        }
        Dest::Dir(_) => {
            let base = base_stem(in_path);
            let name = match tag {
                Some(tag) => format!("{base}.{tag}.{ext}"),
                None => format!("{base}.{ext}"),
            };
            Ok(dest.path(&name, ext))
        }
    }
}

/// If the final path segment has no `.`, append `.bas`.
/// The input file `convert` reads for `file`: `.bas` is appended when it has no extension.
pub fn append_bas_if_missing(file: &str) -> PathBuf {
    PathBuf::from(sharpdx::filename::append_ext_if_missing(file, ASCII_EXT))
}

fn ext_of(p: &Path) -> Option<String> {
    p.extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn derive_convert_output(dest: &Dest, in_path: &Path, target_ext: &str) -> Result<PathBuf> {
    match dest {
        Dest::File(p) => {
            let given = p.to_string_lossy();
            if p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| !n.contains('.'))
            {
                return Ok(PathBuf::from(sharpdx::filename::append_ext_if_missing(
                    &given, target_ext,
                )));
            }
            match ext_of(p).as_deref() {
                Some(e @ (ASCII_EXT | TOKENIZED_EXT)) if e != target_ext => bail!(
                    "output {} has extension .{e} but this conversion produces .{target_ext}",
                    p.display()
                ),
                _ => Ok(p.to_path_buf()),
            }
        }
        Dest::Dir(_) => {
            let stem = in_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            Ok(dest.path(&format!("{stem}.{target_ext}"), target_ext))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_bas() {
        assert_eq!(append_bas_if_missing("prog"), Path::new("prog.bas"));
        assert_eq!(append_bas_if_missing("prog.bbas"), Path::new("prog.bbas"));
        assert_eq!(append_bas_if_missing("dir/prog"), Path::new("dir/prog.bas"));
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
            derive_machine_output(&Dest::Dir("a".into()), Path::new(f), Some(tag), MACHINE_EXT).unwrap()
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
            |f: &str| derive_machine_output(&Dest::File(f.into()), Path::new("prog.bin"), Some(PURE_TAG), MACHINE_EXT);
        assert_eq!(given("out").unwrap(), Path::new("out.bin"));
        assert_eq!(given("out.x").unwrap(), Path::new("out.x"));
        assert!(given("out.bas").is_err());
        assert!(given("out.bbas").is_err());
        assert_eq!(
            derive_machine_output(&Dest::Dir(".".into()), Path::new("a/prog.bin"), None, TAP_EXT).unwrap(),
            Path::new("prog.tap")
        );
    }

    fn opts(start_address: Option<u32>) -> ConvertOptions {
        ConvertOptions {
            device: Device::Pc1500,
            eol: LineEnding::Lf,
            start_address,
            run_address: None,
            bare: false,
            text_or_bytes: None,
            verbose: false,
            kind: None,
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

        run_convert(bin.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(Some(0x38C5))).unwrap();
        let wrapped = std::fs::read(d.join("prog.ce158.bin")).unwrap();
        let h = header::find(&wrapped).unwrap();
        assert_eq!(
            (h.file_type, h.start_addr, h.run_addr),
            (header::FileType::Machine, 0x38C5, 0xFFFF)
        );
        assert_eq!(h.filename.as_deref(), Some("PROG"));

        run_convert(d.join("prog.ce158.bin").to_str().unwrap(), &Dest::Dir(d.clone()),
            &opts(None),
        )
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
        let e = run_convert(bin, &Dest::Dir(d.clone()), &opts(None)).unwrap_err().to_string();
        assert!(e.contains("--start-address"), "{e}");
        // Output naming the input file.
        assert!(run_convert(bin, &Dest::File(bin.into()), &opts(Some(0x1000))).is_err());
        assert_eq!(std::fs::read(bin).unwrap(), [0xFD, 0xA8, 0x00]);
        // Header already present.
        run_convert(bin, &Dest::Dir(d.clone()), &opts(Some(0x1000))).unwrap();
        let wrapped = d.join("prog.ce158.bin");
        assert!(run_convert(wrapped.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(Some(0x1000))).is_err());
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
        run_convert(bas.to_str().unwrap(), &Dest::Dir(d.clone()), &o(false, None)).unwrap();
        let tap = std::fs::read(d.join("prog.tap")).unwrap();
        assert_eq!(&tap[..1], [0x70]);
        run_convert(bas.to_str().unwrap(), &Dest::Dir(d.clone()), &o(true, None)).unwrap();
        let img = std::fs::read(d.join("prog.img")).unwrap();
        assert_eq!(
            img,
            [0, 10, 6, 0xDE, b'"', b'H', b'I', b'"', 13, 0, 20, 4, 0xC6, b'1', b'0', 13]
        );
        // Back: the tape image by content; the bare image as step ① finds it (bare lines),
        // in the dialect of step ②.
        std::fs::remove_file(&bas).unwrap();
        run_convert(d.join("prog.tap").to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None)).unwrap();
        assert_eq!(
            std::fs::read_to_string(&bas).unwrap(),
            "10 PRINT \"HI\"\n20 GOTO 10\n"
        );
        let img_path = d.join("prog.img");
        let e = run_convert(
            img_path.to_str().unwrap(),
            &Dest::File(d.join("x.bas")),
            &opts(None),
        )
        .unwrap_err();
        assert!(e.to_string().contains("not a BASIC listing"), "{e}");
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
            &with_kind,
        )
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
        run_convert(bin.to_str().unwrap(), &Dest::Dir(d.clone()), &with_run).unwrap();
        let file = d.join("code.ce140f.bin");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            [0xFF, 0x20, 0, 0, 0x10, 3, 0, 0, 0x30, 0xE0, 0, 0x31, 0xE0, 0, 0, 0x0F, 1, 2, 3]
        );
        assert!(run_convert(file.to_str().unwrap(), &Dest::Dir(d.clone()), &o(false, Some(0xE030))).is_err());
        let msg = run_convert(file.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None)).unwrap();
        assert!(msg.contains("load=0xE030 run=0xE031"), "{msg}");
        assert_eq!(std::fs::read(d.join("code.pure.bin")).unwrap(), [1, 2, 3]);
        // A CSAVE M tape image becomes the CE-140F file, without a run address.
        let tap = sharpdx::pc1403::machine_tape(&[1, 2, 3], Some("CODE"), 0xE030, None).unwrap();
        std::fs::write(d.join("m.tap"), tap).unwrap();
        run_convert(d.join("m.tap").to_str().unwrap(), &Dest::Dir(d.clone()), &o(false, None)).unwrap();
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
        run_convert(listing.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None)).unwrap();
        // Tokenized BASIC under .bas, as a PC-1600 disk names it (lower-case, so the
        // listing's default name is this file on case-sensitive file systems too).
        let tokenized = listing;
        std::fs::rename(d.join("prog.bbas"), &tokenized).unwrap();
        let tokens = std::fs::read(&tokenized).unwrap();

        let msg = run_convert(tokenized.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None)).unwrap();
        assert!(msg.contains("input renamed to"), "{msg}");
        assert_eq!(std::fs::read(d.join("prog.bbas")).unwrap(), tokens);
        assert_eq!(
            std::fs::read_to_string(d.join("prog.bas")).unwrap(),
            "10 PRINT 1\n"
        );

        // With the .bbas name taken, it is an error and nothing changes.
        std::fs::write(&tokenized, &tokens).unwrap();
        assert!(run_convert(tokenized.to_str().unwrap(), &Dest::Dir(d.clone()), &opts(None)).is_err());
        assert_eq!(std::fs::read(&tokenized).unwrap(), tokens);
        let _ = std::fs::remove_dir_all(&d);
    }
}
