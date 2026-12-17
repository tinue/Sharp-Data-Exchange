//! CLI-only: the cassette-WAV forms of `get`, `put` and `convert`.
//!
//! Glue only: the codec is [`sharpdx::wav`], every conversion [`sharpdx::transfer`] — a tape
//! file is turned into the same serial image (header + payload) that `get` receives and
//! `put` sends, so the rules are the ones serial and disk transfers use.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::verbosity::narrate;
use sharpdx::detokenize::LineEnding;
use sharpdx::filename;
use sharpdx::header;
use sharpdx::registry::Device;
use sharpdx::transfer::{self, Endpoint, Format, GetSpec, PutKind, PutSpec};
use sharpdx::wav::{self, EncodeOptions, Leader, TapeFile};

/// `--name`, `--sample-rate`, `--leader`: how a tape is written.
#[derive(Clone, Debug)]
pub struct TapeOptions {
    /// File name on the tape (default: the header's name, else the input file's stem).
    pub name: Option<String>,
    pub sample_rate: u32,
    pub leader: Leader,
}

pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

/// `--leader`: `rom`, `default`, or a length in seconds.
pub fn parse_leader(s: &str) -> Result<Leader, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "rom" => Ok(Leader::Rom),
        "default" => Ok(Leader::Default),
        v => match v.trim_end_matches('s').parse::<f32>() {
            Ok(x) if x > 0.0 && x <= 600.0 => Ok(Leader::Seconds(x)),
            _ => Err(format!(
                "{s:?}: give seconds (e.g. 5 or 0.5, at most 600), `default` or `rom`"
            )),
        },
    }
}

/// A recording named on the command line, optionally with `:NAME` picking one file on
/// it: a cassette WAV, or a PC-1500 or PC-1600 tape image ([`wav::is_recording`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapeSource {
    pub path: PathBuf,
    pub name: Option<String>,
}

/// `<file>` or `<file>:<NAME>` where `<file>` exists and is a recording (by content, not
/// by extension). `None` for anything else.
pub fn tape_source(arg: &str) -> Option<TapeSource> {
    if is_recording_file(Path::new(arg)) {
        return Some(TapeSource {
            path: arg.into(),
            name: None,
        });
    }
    let (path, name) = arg.rsplit_once(':')?;
    (!name.is_empty() && is_recording_file(Path::new(path))).then(|| TapeSource {
        path: path.into(),
        name: Some(name.to_string()),
    })
}

/// Whether `p` is a WAV file, from its first 12 bytes.
pub fn is_wav_file(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 12];
    p.is_file()
        && std::fs::File::open(p)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_ok()
        && wav::is_wav(&head)
}

/// Whether `p` is a recording: a WAV file, or a tape image (read whole only when it is
/// small enough to be one; a tape holds at most a few hundred KB).
pub fn is_recording_file(p: &Path) -> bool {
    const MAX_IMAGE: u64 = 4 << 20;
    is_wav_file(p)
        || (std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE)
            && std::fs::read(p).is_ok_and(|d| wav::is_recording(&d)))
}

/// One-line description of a tape file.
pub fn describe(f: &TapeFile) -> String {
    let name = if f.name.is_empty() {
        "(no name)".to_string()
    } else {
        format!("\"{}\"", f.name)
    };
    if f.format == wav::TapeFormat::Pc1403Ce126p && f.kind == wav::TapeKind::Data {
        // A PRINT# file has blocks (one per variable or array), no payload.
        let blocks = sharpdx::pc1403::tape::parse(&f.header).map_or(0, |t| t.blocks.len());
        return format!(
            "{name} (PRINT# data, {blocks} block{})",
            if blocks == 1 { "" } else { "s" }
        );
    }
    let at = if f.kind == wav::TapeKind::Machine {
        format!(", at {}", crate::put_cmd::address(f.load))
    } else {
        String::new()
    };
    format!(
        "{name} ({}, {} bytes{at})",
        f.kind.describe(),
        f.payload.len()
    )
}

/// Decode a recording: every safely decoded file, or the one `:NAME` picks. Files of a
/// WAV that failed their checks are reported on stderr; a tape image must pass whole.
pub fn decode_source(src: &TapeSource, verbose: bool) -> Result<Vec<TapeFile>> {
    let data =
        std::fs::read(&src.path).with_context(|| format!("cannot read {}", src.path.display()))?;
    if !wav::is_wav(&data) {
        let files = wav::decode_tap(&data, None).with_context(|| src.path.display().to_string())?;
        narrate(
            verbose,
            format!(
                "{}: {} tape image, {} file(s)",
                src.path.display(),
                files[0].describe_tape(),
                files.len()
            ),
        );
        let files = pick(src, files)?;
        for f in &files {
            narrate(verbose, format!("  {}", describe(f)));
        }
        return Ok(files);
    }
    let r = wav::decode(&data).with_context(|| src.path.display().to_string())?;
    narrate(
        verbose,
        format!(
            "{}: {} Hz {}-bit, {:.1} s, {} file(s) decoded",
            src.path.display(),
            r.sample_rate,
            r.bits,
            r.duration,
            r.files.len()
        ),
    );
    for i in &r.issues {
        eprintln!("WARNING: {}: {}", src.path.display(), wav::issue_text(i));
    }
    if r.files.is_empty() {
        bail!(
            "{}: {}",
            src.path.display(),
            if r.issues.is_empty() {
                wav::TapeError::NoSignal.to_string()
            } else {
                "no file could be decoded safely".into()
            }
        );
    }
    let files = pick(src, r.files)?;
    for f in &files {
        narrate(
            verbose,
            format!(
                "  {} at {:.1} s, {}, speed {:+.1} %",
                describe(f),
                f.start_time,
                f.describe_tape(),
                f.speed_percent()
            ),
        );
    }
    Ok(files)
}

/// The files of `src`, or the one its `:NAME` picks.
fn pick(src: &TapeSource, mut files: Vec<TapeFile>) -> Result<Vec<TapeFile>> {
    if let Some(want) = &src.name {
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        files.retain(|f| f.name.eq_ignore_ascii_case(want));
        if files.is_empty() {
            bail!(
                "{}: no file {want:?} on the tape (it holds: {})",
                src.path.display(),
                names.join(", ")
            );
        }
    }
    Ok(files)
}

/// Read a `put` input. A WAV (`tape.wav` or `tape.wav:NAME`) becomes the serial image
/// of its one file, plus the tape name to use as the source name; anything else is read
/// unchanged.
pub fn read_put_input(arg: &str, verbose: bool) -> Result<(Vec<u8>, Option<String>)> {
    let Some(src) = tape_source(arg) else {
        return Ok((
            crate::asm::read(Path::new(arg)).with_context(|| format!("cannot read {arg}"))?,
            None,
        ));
    };
    let files = decode_source(&src, verbose)?;
    if files.len() > 1 {
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        bail!(
            "{arg} holds {} files; pick one with {}:NAME ({})",
            files.len(),
            src.path.display(),
            names.join(", ")
        );
    }
    let f = &files[0];
    let image = wav::to_image(f).with_context(|| format!("{arg}: {}", describe(f)))?;
    narrate(
        verbose,
        format!(
            "{arg}: using {} as a {} image",
            describe(f),
            f.device().header_name()
        ),
    );
    Ok((
        image,
        Some(if f.name.is_empty() {
            "UNNAMED".into()
        } else {
            f.name.clone()
        }),
    ))
}

/// What goes on a tape for `raw`: the files of a WAV, or the one file `put` would send
/// for any other input (BASIC listing, tokenized BASIC, machine code with a header, or
/// headerless machine code with `start`).
pub fn tape_files_from(
    raw: &[u8],
    source_name: &str,
    device: Device,
    start: Option<u32>,
    run: Option<u32>,
    opts: &TapeOptions,
) -> Result<Vec<TapeFile>> {
    if wav::is_recording(raw) {
        let mut files = wav::recorded_files(raw)?;
        if let (Some(n), [f]) = (&opts.name, files.as_mut_slice()) {
            if f.format == wav::TapeFormat::Pc1403Ce126p {
                // The name is part of the PC-1403 tape image: rebuild it.
                *f = wav::from_image(&wav::to_image(f)?, Some(n))?;
            } else {
                f.name = n.clone();
            }
        }
        return Ok(files);
    }
    // A PC-1403 tape image goes on tape as it is, for any --device.
    if sharpdx::pc1403::tape::looks_like_tape(raw) {
        return Ok(vec![wav::from_image(raw, opts.name.as_deref())?]);
    }
    // A CE-140F file (`.ce140f.bin`, a SAVE file) goes on tape as CSAVE M or CSAVE writes
    // it; the run address has no place there.
    if let Some(series) = sharpdx::pc1403::disk::series(raw) {
        if start.is_some() {
            bail!("{source_name} already has a CE-140F header: leave out --start-address");
        }
        let file = sharpdx::pc1403::disk::parse(raw).with_context(|| source_name.to_string())?;
        let name = opts.name.clone().unwrap_or_else(|| {
            // `p.ce140f.bin` is named P on the tape, as `p.bin` is.
            let lower = source_name.to_ascii_lowercase();
            let untagged = match lower.rfind(".ce140f.") {
                Some(i) => format!("{}{}", &source_name[..i], &source_name[i + 7..]),
                None => source_name.to_string(),
            };
            sharpdx::filename::synth_basename(&untagged)
        });
        let name = sharpdx::pc1403::tape_name(Some(&name));
        let (tap, _) = sharpdx::pc1403::disk::to_tap(&file, &name, series)?;
        return Ok(vec![wav::from_image(&tap, None)?]);
    }
    if device.is_sc61860() {
        return Ok(vec![pc1403_tape_file(
            raw,
            source_name,
            start,
            run,
            opts,
            device,
        )?]);
    }
    let h = header::find(raw);
    let content = sharpdx::detect::detect_from_header(h.as_ref(), raw);
    let spec = PutSpec {
        source_name,
        device,
        format: None,
        start_address: start,
        run_address: run,
        raw: false,
        endpoint: Endpoint::Serial,
    };
    let out = transfer::build_put(raw, h.as_ref(), content, &spec)?;
    match out.kind {
        PutKind::Text | PutKind::Raw | PutKind::AsciiListing => {
            bail!("{source_name}: {} can't be put on tape", content.describe())
        }
        PutKind::Variables => bail!("{source_name}: variables can't be put on tape"),
        _ => {}
    }
    let mut f = wav::from_image(&out.bytes, opts.name.as_deref())?;
    if f.name.is_empty() {
        // The PC-1600 serial header has no name field.
        f.name = sharpdx::filename::synth_basename(source_name);
    }
    Ok(vec![f])
}

/// A PC-1403 or PC-1360 tape file from a listing (tokenized for `device`), bare program
/// lines (`.img`), or headerless machine code with `start` (`CSAVE M`).
fn pc1403_tape_file(
    raw: &[u8],
    source_name: &str,
    start: Option<u32>,
    run: Option<u32>,
    opts: &TapeOptions,
    device: Device,
) -> Result<TapeFile> {
    let computer = sharpdx::decide::computer_name(device);
    let series = device.tape_series().unwrap_or_default();
    if let Some(h) = header::find(raw) {
        bail!(
            "{source_name} has a {} header: it is not a {computer} file",
            h.device.header_name()
        );
    }
    let name = opts
        .name
        .clone()
        .unwrap_or_else(|| sharpdx::filename::synth_basename(source_name));
    let content = sharpdx::detect::detect(raw);
    let tap = match start {
        Some(start) => sharpdx::convert::add_machine_header(raw, device, Some(&name), start, run)?,
        None if run.is_some() => bail!("--run-address needs --start-address"),
        None if content == sharpdx::detect::Content::AsciiBasic => {
            sharpdx::convert::tokenize_listing(
                raw,
                device,
                Some(&name),
                true,
                sharpdx::scanner::SegmentMarker::Wire,
            )?
        }
        None if sharpdx::pc1403::is_bare_program_for(series, raw) => {
            sharpdx::pc1403::basic_tape_for(series, raw, Some(&name))?
        }
        None => bail!(
            "{source_name}: {} can't be put on a {computer} tape (machine code needs --start-address)",
            content.describe()
        ),
    };
    Ok(wav::from_image(&tap, None)?)
}

/// Encode `files` and write them as one WAV.
pub fn write_tape(
    files: &[TapeFile],
    out: &Path,
    opts: &TapeOptions,
    dry_run: bool,
    verbose: bool,
) -> Result<String> {
    let bytes = wav::encode(
        files,
        &EncodeOptions {
            sample_rate: opts.sample_rate,
            leader: opts.leader,
        },
    )?;
    // 16-bit mono behind a 44-byte header.
    let secs = (bytes.len() - 44) as f64 / 2.0 / opts.sample_rate as f64;
    let what = files.iter().map(describe).collect::<Vec<_>>().join(", ");
    let fmt = files.first().map(|f| f.describe_tape()).unwrap_or_default();
    for f in files {
        narrate(verbose, format!("Encoding {} as a {fmt} tape", describe(f)));
    }
    if dry_run {
        return Ok(format!(
            "Dry run: would write {what} to {} ({fmt} tape, {secs:.1} s)",
            out.display()
        ));
    }
    std::fs::write(out, &bytes).with_context(|| format!("cannot write {}", out.display()))?;
    Ok(format!(
        "{what} -> {} ({fmt} tape, {secs:.1} s, {} Hz)",
        out.display(),
        opts.sample_rate
    ))
}

/// Output path for a WAV: the given one (`.wav` appended if it has no extension), else
/// `default`.
pub fn wav_output(given: Option<&str>, default: PathBuf) -> PathBuf {
    match given {
        Some(g) => PathBuf::from(sharpdx::filename::append_ext_if_missing(g, "wav")),
        None => default,
    }
}

// ── get / convert from a WAV ──────────────────────────────────────────────

pub struct WavGetOptions {
    /// `convert`: PC-1403 and PC-1360 machine code becomes a `.ce140f.bin`; `get` keeps the
    /// tape image (`.tap`).
    pub machine_as_ce140f: bool,
    /// `-d`: the computer the files are for, among those that could have written them.
    pub device: Option<Device>,
    pub format: Option<Format>,
    pub skip_header: bool,
    pub eol: LineEnding,
    pub dry_run: bool,
    pub verbose: bool,
}

/// `sde convert <tape.wav>[:NAME] [output]`: each file on the tape, written as `get`
/// writes a received file.
pub fn run_get_wav(src: &TapeSource, dest: &crate::paths::Dest, o: &WavGetOptions) -> Result<String> {
    let files = decode_source(src, o.verbose)?;
    write_tape_files(&files, &src.path.display().to_string(), dest, o)
}

/// Tape files written as `get` writes received files: into a folder named after each
/// tape file, or the only one to a file. `source` names the tape in errors.
pub fn write_tape_files(
    files: &[TapeFile],
    source: &str,
    dest: &crate::paths::Dest,
    o: &WavGetOptions,
) -> Result<String> {
    if let (crate::paths::Dest::File(p), true) = (dest, files.len() > 1) {
        bail!(
            "{}: the tape holds {} files, so the output must be a folder",
            p.display(),
            files.len()
        );
    }
    let mut msgs = Vec::new();
    for f in files {
        let image = match wav::to_image(f) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("WARNING: skipping {}: {e}", describe(f));
                continue;
            }
        };
        let spec = GetSpec {
            format: o.format,
            skip_header: o.skip_header,
            eol: o.eol,
        };
        let all = f.devices();
        let device = o
            .device
            .filter(|d| all.contains(&sharpdx::decide::base_computer(*d)))
            .unwrap_or(all[0]);
        // Only the computers with the CE-140F's port load a `.ce140f.bin`.
        let has_drive = matches!(device, Device::Pc1403 | Device::Pc1360 | Device::Pc1360K);
        if o.machine_as_ce140f
            && has_drive
            && f.kind == wav::TapeKind::Machine
            && f.format == wav::TapeFormat::Pc1403Ce126p
        {
            let series = device.tape_series().unwrap_or_default();
            let bytes = sharpdx::pc1403::disk::from_tap(&image, series)
                .with_context(|| describe(f))?;
            let name = format!("{}.{}.{}", file_stem(&f.name), crate::paths::CE140F_TAG, filename::MACHINE_EXT);
            let path = dest.path(&name, filename::MACHINE_EXT);
            msgs.push(crate::paths::write_got_file(
                &describe(f),
                &path,
                &bytes,
                &format!("machine language ({}), CE-140F header", sharpdx::decide::computer_name(device)),
                o.dry_run,
            )?);
            continue;
        }
        let x = transfer::extract_for(&image, &spec, Some(device)).with_context(|| describe(f))?;
        for note in &x.notes {
            eprintln!("WARNING: {}: {note}", describe(f));
        }
        let path = dest.path(&host_name(f, &x), x.ext);
        msgs.push(crate::paths::write_got_file(
            &describe(f),
            &path,
            &x.bytes,
            x.content.describe(),
            o.dry_run,
        )?);
    }
    if msgs.is_empty() {
        bail!("{source}: nothing on the tape could be converted");
    }
    Ok(msgs.join("\n"))
}

/// Host file name for a tape file: its tape name (characters a file system can't take
/// replaced by `_`), plus the extension of what is written, unless the name already
/// ends in it (`SIMPLE.BAS`). Tokenized BASIC replaces a `.BAS` the name ends in
/// (`SIMPLE.BAS` -> `SIMPLE.bbas`).
fn host_name(f: &TapeFile, x: &transfer::Extracted) -> String {
    let ext = x.ext;
    let stem = file_stem(&f.name);
    match Path::new(&stem).extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case(ext) => stem,
        Some(e)
            if e.eq_ignore_ascii_case(filename::BASIC_ASCII_EXT)
                && ext == filename::BASIC_BINARY_EXT =>
        {
            format!("{}.{ext}", &stem[..stem.len() - e.len() - 1])
        }
        _ => format!("{stem}.{ext}"),
    }
}

// ── convert to a WAV ──────────────────────────────────────────────────────

/// `sde convert <input> [output] -f wav`.
pub fn run_convert_to_wav(
    infile: &str,
    dest: &crate::paths::Dest,
    device: Device,
    start: Option<u32>,
    run: Option<u32>,
    opts: &TapeOptions,
    verbose: bool,
) -> Result<String> {
    let (in_path, raw, files) = convert_input(infile, device, start, run, opts)?;
    let stem = in_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("tape");
    let name = if wav::is_wav(&raw) {
        format!("{stem}-clean.wav")
    } else {
        format!("{stem}.wav")
    };
    let out = dest.path(&name, "wav");
    if crate::paths::same_file(&in_path, &out) {
        bail!(
            "output {} would overwrite the input file; give a different output file",
            out.display()
        );
    }
    write_tape(&files, &out, opts, false, verbose)
}

/// The input of `convert -f wav` / `-f tap`: its path, its bytes, and the files that go on
/// the tape (an input name without an extension is read as `NAME.bas`).
fn convert_input(
    infile: &str,
    device: Device,
    start: Option<u32>,
    run: Option<u32>,
    opts: &TapeOptions,
) -> Result<(PathBuf, Vec<u8>, Vec<TapeFile>)> {
    let in_path = PathBuf::from(if Path::new(infile).exists() {
        infile.to_string()
    } else {
        sharpdx::filename::append_ext_if_missing(infile, "bas")
    });
    let raw =
        std::fs::read(&in_path).with_context(|| format!("cannot read {}", in_path.display()))?;
    if raw.is_empty() {
        bail!("{} is empty", in_path.display());
    }
    let name = in_path.to_string_lossy().to_string();
    let files = tape_files_from(&raw, &name, device, start, run, opts)?;
    Ok((in_path, raw, files))
}

/// `sde convert <input> [output] -f tap`: the tape image of each file that `-f wav` would
/// record. One file goes to `output` or next to the input as `.tap`; several go into
/// `output` (an existing directory) or next to the input, named after their tape names.
pub fn run_convert_to_tap(
    infile: &str,
    dest: &crate::paths::Dest,
    device: Device,
    start: Option<u32>,
    run: Option<u32>,
    opts: &TapeOptions,
    verbose: bool,
) -> Result<String> {
    let (in_path, _, files) = convert_input(infile, device, start, run, opts)?;
    if let (crate::paths::Dest::File(p), true) = (dest, files.len() > 1) {
        bail!(
            "{}: {} holds {} files, so the output must be a folder",
            p.display(),
            in_path.display(),
            files.len()
        );
    }
    let mut msgs = Vec::new();
    for f in &files {
        let image = wav::to_tap(f).with_context(|| describe(f))?;
        let stem = if files.len() > 1 {
            file_stem(&f.name)
        } else {
            in_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("tape")
                .to_string()
        };
        let mut out = dest.path(&format!("{stem}.{TAP_EXT}"), TAP_EXT);
        if crate::paths::same_file(&in_path, &out) {
            if !dest.is_dir() {
                bail!(
                    "output {} would overwrite the input file; give a different output file",
                    out.display()
                );
            }
            out = dest.path(&format!("{stem}-clean.{TAP_EXT}"), TAP_EXT);
        }
        narrate(
            verbose,
            format!(
                "Writing {} as a {} tape image",
                describe(f),
                f.describe_tape()
            ),
        );
        msgs.push(crate::paths::write_got_file(
            &describe(f),
            &out,
            &image,
            &format!("{} tape image", f.describe_tape()),
            false,
        )?);
    }
    Ok(msgs.join("\n"))
}

const TAP_EXT: &str = "tap";

// ── put -f wav: play through the audio output ─────────────────────────────

/// A run address on a tape: the PC-1403's and PC-1360's tape has no place for one, so
/// `--run-address` there is an error that says to add the CE-140F header with `convert`.
pub fn check_run_address_fits(device: Device, run_address: Option<u32>) -> Result<()> {
    if run_address.is_some() && device.is_sc61860() {
        let c = sharpdx::decide::computer_name(sharpdx::decide::base_computer(device));
        let key = sharpdx::decide::computer_key(sharpdx::decide::base_computer(device));
        bail!("--run-address doesn't fit a {c} tape: add the header with sde convert -d {key} first");
    }
    Ok(())
}

#[cfg(feature = "audio")]
pub struct PlayOptions {
    /// The computer the tape is for (inputs without a header are tokenized for it).
    pub device: Option<Device>,
    /// The audio output, by name; `None` for the system default.
    pub output: Option<String>,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    pub tape: TapeOptions,
    /// Say what to do on the pocket computer and wait for Enter before playing
    /// (`hints`).
    pub hints: bool,
    /// Where machine code starts, when known: the hint after playing (PC-1403).
    pub entry: Option<u32>,
    /// The source's `.usage` lines: how to start it, shown after playing.
    pub usage: Vec<String>,
    pub dry_run: bool,
    pub verbose: bool,
}

/// `sde put <input> -f wav`: play the input as a cassette tape through the default
/// audio output, for a CE-150 / CE-152 / CE-1600P / CE-126P to `CLOAD`.
#[cfg(feature = "audio")]
pub fn run_play(input: &str, o: &PlayOptions) -> Result<String> {
    use std::io::Write;

    // A recording is decoded and played as a freshly encoded tape, never as recorded: a
    // WAV that doesn't decode is an error that names the damaged place.
    let files = match tape_source(input) {
        Some(src) => decode_source(&src, o.verbose)?,
        None => {
            let raw = crate::asm::read(Path::new(input))
                .with_context(|| format!("cannot read {input}"))?;
            if raw.is_empty() {
                bail!("{input} is empty");
            }
            let device = o.device.unwrap_or(Device::Pc1500);
            tape_files_from(&raw, input, device, o.start_address, o.run_address, &o.tape)?
        }
    };
    let names = if files.is_empty() {
        input.to_string()
    } else {
        files.iter().map(describe).collect::<Vec<_>>().join(", ")
    };
    let fmt = files
        .first()
        .map(|f| f.describe_tape())
        .unwrap_or("unknown");
    let what = match files.first().map(|f| f.kind) {
        Some(wav::TapeKind::Machine) => crate::hints::What::Machine,
        Some(wav::TapeKind::Data) => crate::hints::What::Data,
        Some(_) => crate::hints::What::Basic,
        None => crate::hints::What::Other,
    };
    let device = files
        .first()
        .map(|f| {
            let all = f.devices();
            o.device
                .filter(|d| all.contains(&sharpdx::decide::base_computer(*d)))
                .unwrap_or(all[0])
        })
        .or(o.device)
        .unwrap_or(Device::Pc1500);
    let (hints, after) = if o.hints {
        let before = crate::hints::put(device, crate::link::Link::Audio, what, false);
        (
            before,
            crate::hints::after_put(device, what, o.entry, &o.usage),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let opts = |rate| EncodeOptions {
        sample_rate: rate,
        leader: o.tape.leader,
    };

    if o.dry_run {
        let s = wav::encode_samples(&files, &opts(o.tape.sample_rate))?;
        let secs = wav::duration(&s, o.tape.sample_rate);
        let through = o
            .output
            .as_ref()
            .map_or("the default audio output".to_string(), |n| {
                format!("\"{n}\"")
            });
        crate::hints::show(&hints);
        crate::hints::show(&after);
        return Ok(format!("Dry run: would play {names} ({fmt} tape, {secs:.1} s) through {through}; nothing played"));
    }

    let out = crate::audio_out::Output::open(o.output.as_deref())?;
    let rate = out.sample_rate();
    let samples = wav::encode_samples(&files, &opts(rate))?;
    let secs = wav::duration(&samples, rate);
    eprintln!(
        "Playing {names}: {fmt} tape, {secs:.1} s, on {}.",
        out.name()
    );
    if o.hints {
        crate::hints::show(&hints);
        crate::hints::wait_for_enter();
    }
    let latency = out.play(samples, |p| {
        eprint!("\r  {:3.0} %  {:5.1} / {secs:.1} s", p * 100.0, p * secs);
        std::io::stderr().flush().ok();
    })?;
    eprintln!();
    if o.verbose {
        eprintln!("Output latency: {:.0} ms", latency.as_secs_f64() * 1000.0);
    }
    crate::hints::show(&after);
    Ok(format!("Played {names}"))
}

// ── get through the audio input ───────────────────────────────────────────

/// `sde get -d <computer>` for a computer whose link is audio.
#[cfg(feature = "audio")]
pub struct AudioGetOptions {
    /// What to do on the pocket computer (empty: `--no-hints`).
    pub hints: Vec<String>,
    /// The computer (`-d`) and the tape format to listen for (its).
    pub device: Device,
    pub format: wav::TapeFormat,
    /// The audio input's name; `None` for the system default.
    pub input: Option<String>,
    pub output: Option<String>,
    pub get: WavGetOptions,
    /// `-f wav`: write a cleanly re-encoded tape instead.
    pub tape: Option<TapeOptions>,
}

/// Record from the audio input and decode the tape as it plays; write the file as soon
/// as it is complete, stop at the first checksum error.
#[cfg(feature = "audio")]
pub fn run_get_audio(o: &AudioGetOptions) -> Result<String> {
    use std::io::IsTerminal;
    use std::time::{Duration, Instant};
    use wav::live::{LiveDecoder, Outcome};

    let input = crate::audio_in::Input::open(o.input.as_deref())?;
    let rate = input.sample_rate();
    let computer = sharpdx::decide::computer_name(o.device);
    eprintln!(
        "Waiting for the tape on \"{}\" ({computer}) …",
        input.name()
    );
    crate::hints::show(&o.hints);
    narrate(
        o.get.verbose,
        format!(
            "Recording at {rate} Hz, listening for a {} tape",
            o.format.describe()
        ),
    );
    let tty = std::io::stderr().is_terminal();
    let mut dec = LiveDecoder::new(o.format, rate);
    let mut outcome = None;
    let mut reported = false;
    let mut drawn = Instant::now() - Duration::from_secs(1);
    input.record(|chunk| {
        outcome = dec.push(chunk);
        let p = dec.progress();
        if let (false, Some(lock)) = (reported, &p.lock) {
            reported = true;
            if tty {
                eprint!("\r\x1b[K");
            }
            for line in lock_report(lock, o.get.verbose) {
                eprintln!("{line}");
            }
        }
        if tty && outcome.is_none() && drawn.elapsed() >= Duration::from_millis(200) {
            drawn = Instant::now();
            eprint!("\r{}\x1b[K", status_line(&p));
        }
        outcome.is_none()
    })?;
    if tty {
        eprint!("\r\x1b[K");
    }
    let f = match outcome {
        Some(Outcome::Done(f)) => f,
        Some(Outcome::Failed(m)) => bail!("{m}"),
        None => bail!("recording stopped before a file was received"),
    };
    narrate(
        o.get.verbose,
        format!(
            "Received {} ({:.1} s of tape)",
            describe(&f),
            f.end_time - f.start_time
        ),
    );
    match &o.tape {
        Some(t) => {
            let out = crate::paths::Dest::of(o.output.as_deref())?
                .path(&format!("{}.wav", file_stem(&f.name)), "wav");
            write_tape(
                std::slice::from_ref(&f),
                &out,
                t,
                o.get.dry_run,
                o.get.verbose,
            )
        }
        None => write_tape_files(
            std::slice::from_ref(&f),
            "the tape",
            &crate::paths::Dest::of(o.output.as_deref())?,
            &o.get,
        ),
    }
}

/// What the leader says about the connection: warnings always, the levels with `-v`.
#[cfg(feature = "audio")]
fn lock_report(l: &wav::live::Lock, verbose: bool) -> Vec<String> {
    let mut out = Vec::new();
    if verbose {
        let snr = l
            .snr_db
            .map(|s| format!(", {s:.0} dB above the noise"))
            .unwrap_or_default();
        out.push(format!(
            "Tape found at {:.1} s: level {:.0} dBFS{snr}, speed {:+.1} %",
            l.time,
            l.level_dbfs,
            (l.speed - 1.0) * 100.0
        ));
    }
    if l.clipping {
        out.push(
            "WARNING: the tape signal clips (reaches full scale): turn the input volume down"
                .into(),
        );
    }
    if l.level_dbfs < -60.0 {
        out.push(format!(
            "WARNING: the tape signal is very quiet ({:.0} dBFS): set the input volume to maximum \
             (Audio MIDI Setup on macOS), and check that the MIC plug is in the input",
            l.level_dbfs
        ));
    } else if let Some(s) = l.snr_db.filter(|&s| s < 25.0) {
        out.push(format!(
            "WARNING: the tape signal is only {s:.0} dB above the noise: check the cable, \
             and set the input volume higher"
        ));
    }
    out
}

#[cfg(feature = "audio")]
fn status_line(p: &wav::live::Progress) -> String {
    let level = if p.level_dbfs.is_finite() {
        format!("{:.0} dBFS", p.level_dbfs)
    } else {
        "silence".into()
    };
    if p.lock.is_none() && p.seconds == 0.0 {
        return format!("Listening … (input level {level})");
    }
    let what = match (&p.name, p.kind) {
        (Some(n), Some(k)) => format!("{} \"{n}\"", k.describe()),
        (Some(n), None) => format!("\"{n}\""),
        (None, Some(k)) => k.describe().to_string(),
        (None, None) => "tape".into(),
    };
    let bytes = p
        .bytes
        .map(|n| format!("{} bytes, ", crate::numfmt::thousands(n as u64)))
        .unwrap_or_default();
    format!(
        "Receiving {what} … {bytes}{:.1} s (level {level})",
        p.seconds
    )
}

/// A tape name as a file name: characters a file system can't take become `_`.
fn file_stem(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    if s.is_empty() || s.chars().all(|c| c == '.') {
        "unnamed".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PC-1403 or PC-1360 tape has no run address: `--run-address` is refused there and
    /// kept for the other computers' headers.
    #[test]
    fn run_address_on_a_tape() {
        let e = check_run_address_fits(Device::Pc1403, Some(0x8032)).unwrap_err();
        assert_eq!(
            e.to_string(),
            "--run-address doesn't fit a PC-1403 tape: add the header with sde convert -d pc1403 first"
        );
        assert!(check_run_address_fits(Device::Pc1360K, Some(1))
            .unwrap_err()
            .to_string()
            .contains("PC-1360 tape"));
        assert!(check_run_address_fits(Device::Pc1403, None).is_ok());
        assert!(check_run_address_fits(Device::Pc1500, Some(0x40C5)).is_ok());
    }

    #[test]
    fn leader_values() {
        assert_eq!(parse_leader("rom"), Ok(Leader::Rom));
        assert_eq!(parse_leader("Default"), Ok(Leader::Default));
        assert_eq!(parse_leader("2.5"), Ok(Leader::Seconds(2.5)));
        assert_eq!(parse_leader("8s"), Ok(Leader::Seconds(8.0)));
        assert!(parse_leader("0").is_err());
        assert!(parse_leader("long").is_err());
    }

    use sharpdx::wav::TapeKind;

    fn tape(name: &str, kind: TapeKind) -> TapeFile {
        TapeFile {
            format: wav::TapeFormat::Pc1500Ce150,
            kind,
            name: name.into(),
            load: 0,
            entry: 0xFFFF,
            payload: vec![0, 10, 3, 0xF1, 0x8E, 0x0D],
            header: Vec::new(),
            start_time: 0.0,
            end_time: 0.0,
            speed: 1.0,
        }
    }

    #[test]
    fn host_names() {
        let get = |f: &TapeFile, format| {
            let img = wav::to_image(f).unwrap();
            let x = transfer::extract(
                &img,
                &GetSpec {
                    format,
                    skip_header: false,
                    eol: LineEnding::Lf,
                },
            )
            .unwrap();
            host_name(f, &x)
        };
        assert_eq!(get(&tape("LANDER", TapeKind::Basic), None), "LANDER.bas");
        assert_eq!(
            get(&tape("SIMPLE.BAS", TapeKind::Basic), None),
            "SIMPLE.BAS"
        );
        assert_eq!(
            get(&tape("SIMPLE.BAS", TapeKind::Basic), Some(Format::Binary)),
            "SIMPLE.bbas"
        );
        assert_eq!(
            get(&tape("LANDER", TapeKind::Basic), Some(Format::Binary)),
            "LANDER.bbas"
        );
        assert_eq!(get(&tape("A/B:C", TapeKind::Machine), None), "A_B_C.bin");
        assert_eq!(get(&tape("", TapeKind::Machine), None), "unnamed.bin");
    }
}
