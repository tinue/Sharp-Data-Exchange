//! CLI-only: the cassette-WAV forms of `get`, `put` and `convert`.
//!
//! Glue only: the codec is [`sharpdx::wav`], every conversion [`sharpdx::transfer`] — a tape
//! file is turned into the same serial image (header + payload) that `get` receives and
//! `put` sends, so the rules are the ones serial and disk transfers use.

use std::path::{Path, PathBuf};

use sharpdx::message::Context as _;
use sharpdx::{bail, msg, Message, Result};

#[cfg(feature = "audio")]
use crate::monitor::Event;
use crate::monitor::Monitor;
use crate::plan::{Plan, Write};
use crate::settings::MachineFiles;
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
pub fn parse_leader(s: &str) -> Result<Leader> {
    match s.trim().to_ascii_lowercase().as_str() {
        "rom" => Ok(Leader::Rom),
        "default" => Ok(Leader::Default),
        v => match v.trim_end_matches('s').parse::<f32>() {
            Ok(x) if x > 0.0 && x <= 600.0 => Ok(Leader::Seconds(x)),
            _ => bail!(msg::tape_bad_leader(s)),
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

/// Larger files are no tape image and no file of a pocket computer: not worth reading whole.
pub(crate) const MAX_IMAGE: u64 = 4 << 20;

/// Whether `p` is a recording: a WAV file, or a tape image (read whole only when it is
/// small enough to be one; a tape holds at most a few hundred KB).
pub fn is_recording_file(p: &Path) -> bool {
    is_wav_file(p)
        || (std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE)
            && std::fs::read(p).is_ok_and(|d| wav::is_recording(&d)))
}

/// One-line description of a tape file.
pub fn describe(f: &TapeFile) -> Message {
    let name = if f.name.is_empty() {
        msg::tape_no_name()
    } else {
        msg::tape_name(&f.name)
    };
    if f.format == wav::TapeFormat::Pc1403Ce126p && f.kind == wav::TapeKind::Data {
        // A PRINT# file has blocks (one per variable or array), no payload.
        let blocks = sharpdx::pc1403::tape::parse(&f.header).map_or(0, |t| t.blocks.len());
        return msg::tape_data_file(name, blocks);
    }
    if f.kind == wav::TapeKind::Machine {
        return msg::tape_machine_file(name, f.kind.term(), f.payload.len(), crate::hints::address(f.load));
    }
    msg::tape_file(name, f.kind.term(), f.payload.len())
}

/// Decode a recording: every safely decoded file, or the one `:NAME` picks. Files of a
/// WAV that failed their checks are reported on stderr; a tape image must pass whole.
pub fn decode_source(src: &TapeSource, mon: &mut dyn Monitor) -> Result<Vec<TapeFile>> {
    decode_files(src, &crate::paths::read_input(&src.path)?, mon)
}

/// [`decode_source`] of `data`, the bytes of the file `src` names.
pub(crate) fn decode_files(src: &TapeSource, data: &[u8], mon: &mut dyn Monitor) -> Result<Vec<TapeFile>> {
    if !wav::is_wav(data) {
        let files = wav::decode_tap(data, None).with_context(|| msg::file_in(&src.path))?;
        mon.note(msg::tape_image_read(&src.path, files[0].describe_tape(), files.len()));
        let files = pick(src, files)?;
        for f in &files {
            mon.detail(describe(f));
        }
        return Ok(files);
    }
    let r = wav::decode(data).with_context(|| msg::file_in(&src.path))?;
    mon.note(msg::tape_recording(&src.path, r.sample_rate, r.bits, r.duration, r.files.len()));
    for i in &r.issues {
        mon.warn(msg::file_about(&src.path, i.message()));
    }
    if r.files.is_empty() {
        let why = if r.issues.is_empty() { msg::tape_no_signal() } else { msg::tape_none_safe() };
        bail!(msg::file_in(&src.path).because(why));
    }
    let files = pick(src, r.files)?;
    for f in &files {
        let speed = format!("{:+.1}", f.speed_percent());
        mon.detail(msg::tape_found(describe(f), f.start_time, f.describe_tape(), speed));
    }
    Ok(files)
}

/// The files of `src`, or the one its `:NAME` picks.
fn pick(src: &TapeSource, mut files: Vec<TapeFile>) -> Result<Vec<TapeFile>> {
    if let Some(want) = &src.name {
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        files.retain(|f| f.name.eq_ignore_ascii_case(want));
        if files.is_empty() {
            bail!(msg::tape_no_file(&src.path, want, names));
        }
    }
    Ok(files)
}

/// An input of `put`, or of `convert` onto a drive, read and (a recording) decoded once.
pub struct Source {
    /// The input as typed, or an assembled source's loadable file.
    pub name: String,
    /// The file: `name` without a recording's `:NAME`.
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    /// The files of a recording, or the one its `:NAME` picks; `None` for any other input.
    pub files: Option<Vec<TapeFile>>,
}

impl Source {
    pub fn read(arg: &str, mon: &mut dyn Monitor) -> Result<Source> {
        let src = tape_source(arg);
        let path = src.as_ref().map_or_else(|| PathBuf::from(arg), |s| s.path.clone());
        let bytes =
            std::fs::read(&path).map_err(|e| msg::file_read(&path, e))?;
        let files = src.map(|s| decode_files(&s, &bytes, mon)).transpose()?;
        Ok(Source {
            name: arg.to_string(),
            path,
            bytes,
            files,
        })
    }

    /// The bytes to send or store: a recording becomes the serial image of its one file, plus
    /// the tape name to use as the source name; anything else is kept unchanged.
    pub fn into_image(self, mon: &mut dyn Monitor) -> Result<(Vec<u8>, Option<String>)> {
        let Some(files) = self.files else {
            return Ok((self.bytes, None));
        };
        let arg = self.name;
        let [f] = files.as_slice() else {
            let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
            bail!(msg::tape_pick_one(&arg, files.len(), &self.path, names));
        };
        let image = wav::to_image(f).with_context(|| msg::file_about(&arg, describe(f)))?;
        mon.note(msg::tape_using(&arg, describe(f), f.device().header_name()));
        let name = if f.name.is_empty() { "UNNAMED" } else { &f.name };
        Ok((image, Some(name.to_string())))
    }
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
    if sharpdx::pc1403::disk::series(raw).is_some() {
        if start.is_some() {
            bail!(msg::tape_has_header(source_name));
        }
        let tap = ce140f_to_tap(raw, source_name, opts.name.as_deref(), device)?;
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
            bail!(msg::tape_not_for_tape(source_name, content.term()))
        }
        PutKind::Variables => bail!(msg::tape_no_variables(source_name)),
        _ => {}
    }
    let mut f = wav::from_image(&out.bytes, opts.name.as_deref())?;
    if f.name.is_empty() {
        // The PC-1600 serial header has no name field.
        f.name = filename::synth_basename(source_name);
    }
    Ok(vec![f])
}

/// The name for a tape, before a format cuts it: `--name`, else the file's.
pub(crate) fn wanted_tape_name(name: Option<&str>, source_name: &str) -> String {
    name.map_or_else(|| filename::synth_basename(source_name), str::to_string)
}

/// The tape image of a CE-140F file, whose header has no name: it gets [`wanted_tape_name`].
/// Machine code for a `device` of the old series goes into a tape file of that series.
pub(crate) fn ce140f_to_tap(raw: &[u8], source_name: &str, name: Option<&str>, device: Device) -> Result<Vec<u8>> {
    use sharpdx::pc1403::{disk, tape::Series};
    let file = disk::parse(raw).with_context(|| msg::file_in(source_name))?;
    let series = match file {
        disk::DiskFile::Machine { .. } if device.is_old_series() => Series::Old,
        _ => disk::series(raw).unwrap_or_default(),
    };
    Ok(disk::to_tap(&file, &wanted_tape_name(name, source_name), series)?.0)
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
        bail!(msg::tape_other_header(source_name, h.device.header_name(), computer));
    }
    let name = wanted_tape_name(opts.name.as_deref(), source_name);
    let content = sharpdx::detect::detect(raw);
    let tap = match start {
        Some(start) => sharpdx::convert::add_machine_header(raw, device, Some(&name), start, run)?,
        None if run.is_some() => bail!(msg::address_run_without_start()),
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
        None => bail!(msg::tape_not_for_computer(source_name, content.term(), computer)),
    };
    wav::from_image(&tap, None)
}

/// Encode `files` as one WAV, to write to `out`.
pub fn plan_tape(
    files: &[TapeFile],
    out: &Path,
    opts: &TapeOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    let bytes = wav::encode(
        files,
        &EncodeOptions {
            sample_rate: opts.sample_rate,
            leader: opts.leader,
        },
    )?;
    // 16-bit mono behind a 44-byte header.
    let secs = (bytes.len() - 44) as f64 / 2.0 / opts.sample_rate as f64;
    let what: Vec<Message> = files.iter().map(describe).collect();
    let fmt = files.first().map(|f| f.describe_tape()).unwrap_or_default();
    for f in files {
        mon.note(msg::tape_encoding(describe(f), fmt));
    }
    let device = files.first().map(|f| f.device_for(None));
    let mut write = Write::new(out.to_path_buf(), bytes, msg::form_tape(fmt, secs), device);
    write.dry = msg::tape_would_write(what.clone(), out, fmt, secs);
    Ok(Plan {
        writes: vec![write],
        summary: vec![msg::tape_made(what, out, fmt, secs, opts.sample_rate)],
        ..Plan::default()
    })
}

// ── get / convert from a WAV ──────────────────────────────────────────────

pub struct WavGetOptions<'a> {
    /// `convert`: which file SC61860 machine code becomes; `None` for `get`, which keeps the
    /// tape image (`.tap`).
    pub machine_files: Option<MachineFiles<'a>>,
    /// `-d`: the computer the files are for, among those that could have written them.
    pub device: Option<Device>,
    pub format: Option<Format>,
    pub skip_header: bool,
    pub eol: LineEnding,
}

/// Tape files written as `get` writes received files: into a folder named after each
/// tape file, or the only one to a file. `source` names the tape in errors.
pub fn plan_tape_files(
    files: &[TapeFile],
    source: Message,
    dest: &crate::paths::Dest,
    o: &WavGetOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    dest.require_folder_for(files.len(), msg::tape_the_tape())?;
    let plan = plan_each(files, |f| plan_tape_file(f, dest, o, mon))?;
    if plan.writes.is_empty() {
        bail!(msg::tape_nothing_converted(source));
    }
    Ok(plan)
}

/// The plan of several tape files, `one` giving each one's file (or none) and its line of
/// the report. An error ends it: what comes before is still written.
fn plan_each(
    files: &[TapeFile],
    mut one: impl FnMut(&TapeFile) -> Result<Option<Write>>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut lines = Vec::new();
    for f in files {
        match one(f) {
            Ok(None) => {}
            Ok(Some(w)) => {
                lines.push(msg::tape_converted(describe(f), &w.path, w.what.clone(), w.bytes.len()));
                plan.writes.push(w);
            }
            Err(e) if plan.writes.is_empty() => return Err(e),
            Err(e) => {
                plan.error = Some(e);
                break;
            }
        }
    }
    plan.summary = lines;
    Ok(plan)
}

/// One file of a tape, as `get` writes it; `None` for one that can't be a file (a warning).
fn plan_tape_file(
    f: &TapeFile,
    dest: &crate::paths::Dest,
    o: &WavGetOptions,
    mon: &mut dyn Monitor,
) -> Result<Option<Write>> {
    let image = match wav::to_image(f) {
        Ok(i) => i,
        Err(e) => {
            mon.warn(msg::tape_skipping(describe(f), e));
            return Ok(None);
        }
    };
    let device = f.device_for(o.device);
    if o.machine_files.is_some_and(|m| !m.is_tap(device))
        && f.kind == wav::TapeKind::Machine
        && f.format == wav::TapeFormat::Pc1403Ce126p
    {
        let series = device.tape_series().unwrap_or_default();
        let bytes =
            sharpdx::pc1403::disk::from_tap(&image, series).with_context(|| describe(f))?;
        let name = format!("{}.{}.{}", file_stem(&f.name), filename::CE140F_TAG, filename::MACHINE_EXT);
        let computer = sharpdx::decide::computer_name(device);
        return Ok(Some(Write::new(
            dest.path(&name, filename::MACHINE_EXT),
            bytes,
            msg::form_machine_ce140f(computer),
            Some(device),
        )));
    }
    let spec = GetSpec {
        format: o.format,
        skip_header: o.skip_header,
        eol: o.eol,
    };
    let x = transfer::extract_for(&image, &spec, Some(device)).with_context(|| describe(f))?;
    for note in &x.notes {
        mon.warn(msg::tape_about(describe(f), note.clone()));
    }
    let path = dest.path(&host_name(f, &x), x.ext);
    Ok(Some(Write::new(path, x.bytes, x.content.term(), Some(device))))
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

/// What `convert -f wav` and `-f tap` write, and where.
pub struct ToTape<'a> {
    pub infile: &'a str,
    /// The files that go on the tape, when they are made already (an assembly source's).
    pub files: Option<Vec<TapeFile>>,
    pub dest: &'a crate::paths::Dest,
    pub device: Device,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    pub tape: &'a TapeOptions,
}

/// `sde convert <input> [output] -f wav`.
pub fn plan_convert_to_wav(c: &ToTape, mon: &mut dyn Monitor) -> Result<Plan> {
    let (is_wav, files) = c.input()?;
    let in_path = Path::new(c.infile);
    let clean = if is_wav { "-clean" } else { "" };
    let out = c.dest.path(&format!("{}{clean}.wav", input_stem(in_path)), "wav");
    crate::paths::refuse_overwrite(in_path, &out)?;
    let mut plan = plan_tape(&files, &out, c.tape, mon)?;
    plan.input = Some(in_path.to_path_buf());
    for w in &mut plan.writes {
        w.device = Some(c.device_of(&files[0]));
    }
    Ok(plan)
}

fn input_stem(p: &Path) -> &str {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("tape")
}

impl ToTape<'_> {
    /// The computer of a file that goes on the tape.
    fn device_of(&self, f: &TapeFile) -> Device {
        f.device_for(Some(self.device))
    }

    /// Whether the input is a WAV, and the files that go on the tape.
    fn input(&self) -> Result<(bool, Vec<TapeFile>)> {
        if let Some(files) = &self.files {
            return Ok((false, files.clone()));
        }
        let raw = crate::paths::read_input(Path::new(self.infile))?;
        let files = tape_files_from(&raw, self.infile, self.device, self.start_address, self.run_address, self.tape)?;
        Ok((wav::is_wav(&raw), files))
    }
}

/// `sde convert <input> [output] -f tap`: the tape image of each file that `-f wav` would
/// record. One file is named after the input; several go into a folder, named after their
/// tape names.
pub fn plan_convert_to_tap(c: &ToTape, mon: &mut dyn Monitor) -> Result<Plan> {
    let (_, files) = c.input()?;
    let in_path = Path::new(c.infile);
    c.dest.require_folder_for(files.len(), msg::file_in(c.infile))?;
    let mut plan = plan_each(&files, |f| {
        let image = wav::to_tap(f).with_context(|| describe(f))?;
        let stem = if files.len() > 1 {
            file_stem(&f.name)
        } else {
            input_stem(in_path).to_string()
        };
        let mut out = c.dest.path(&format!("{stem}.{}", filename::TAP_EXT), filename::TAP_EXT);
        if c.dest.is_dir() && crate::paths::same_file(in_path, &out) {
            out = c.dest.path(&format!("{stem}-clean.{}", filename::TAP_EXT), filename::TAP_EXT);
        }
        crate::paths::refuse_overwrite(in_path, &out)?;
        let tape = f.describe_tape();
        mon.note(msg::tape_writing_image(describe(f), tape));
        Ok(Some(Write::new(out, image, msg::tape_image(tape), Some(c.device_of(f)))))
    })?;
    plan.input = Some(in_path.to_path_buf());
    Ok(plan)
}

// ── put -f wav: play through the audio output ─────────────────────────────

/// A run address on a tape: an SC61860 computer's tape has no place for one, so
/// `--run-address` there is an error that says to add the CE-140F header with `convert`.
pub fn check_run_address_fits(device: Device, run_address: Option<u32>) -> Result<()> {
    if run_address.is_some() && device.is_sc61860() {
        use sharpdx::decide::{base_computer, computer_key, computer_name};
        let d = base_computer(device);
        bail!(msg::tape_run_address_no_place(computer_name(d), computer_key(d)));
    }
    Ok(())
}

/// A tape to play.
#[cfg(feature = "audio")]
pub struct PlayOptions {
    /// What goes on the tape, at least one file.
    pub files: Vec<TapeFile>,
    /// The audio output, by name; `None` for the system default.
    pub output: Option<String>,
    pub tape: TapeOptions,
}

#[cfg(feature = "audio")]
impl PlayOptions {
    fn names(&self) -> Vec<Message> {
        self.files.iter().map(describe).collect()
    }

    /// The sound at `rate`, and its length in seconds.
    fn samples(&self, rate: u32) -> Result<(Vec<f32>, f64)> {
        let opts = EncodeOptions {
            sample_rate: rate,
            leader: self.tape.leader,
        };
        let samples = wav::encode_samples(&self.files, &opts)?;
        let secs = wav::duration(&samples, rate);
        Ok((samples, secs))
    }
}

/// The report of a dry run of [`run_play`].
#[cfg(feature = "audio")]
pub fn describe_play(o: &PlayOptions) -> Result<Message> {
    let (_, secs) = o.samples(o.tape.sample_rate)?;
    let through = o
        .output
        .as_ref()
        .map_or_else(msg::audio_default_output, msg::tape_name);
    Ok(msg::tape_would_play(o.names(), o.files[0].describe_tape(), secs, through))
}

/// `sde put <input> -f wav`: play the files as a cassette tape through an audio output, for
/// a CE-150 / CE-152 / CE-1600P / CE-126P to `CLOAD`. With `hints`, show them and wait until
/// the computer is ready ([`Monitor::ready`]).
#[cfg(feature = "audio")]
pub fn run_play(
    o: &PlayOptions,
    hints: Option<Vec<String>>,
    mon: &mut dyn Monitor,
) -> Result<Message> {
    let names = o.names();
    let out = crate::audio_out::Output::open(o.output.as_deref())?;
    let (samples, secs) = o.samples(out.sample_rate())?;
    mon.status(msg::tape_playing(names.clone(), o.files[0].describe_tape(), secs, out.name()));
    if let Some(hints) = hints {
        mon.event(Event::Hints(hints));
        mon.ready();
        mon.check_cancelled()?;
    }
    let latency = out.play(samples, mon)?;
    mon.event(Event::Played { latency });
    Ok(msg::tape_played(names))
}

// ── get through the audio input ───────────────────────────────────────────

/// `sde get -d <computer>` for a computer whose link is audio.
#[cfg(feature = "audio")]
pub struct AudioGetOptions {
    /// What to do on the pocket computer (empty: `--no-hints`).
    pub hints: Vec<String>,
    /// The computer (`-d`), whose tape format to listen for.
    pub device: Device,
    /// The audio input's name; `None` for the system default.
    pub input: Option<String>,
    pub output: Option<String>,
    pub get: WavGetOptions<'static>,
    pub dry_run: bool,
    /// `-f wav`: write a cleanly re-encoded tape instead.
    pub tape: Option<TapeOptions>,
}

/// Record from the audio input and decode the tape as it plays; write the file as soon
/// as it is complete, stop at the first checksum error.
#[cfg(feature = "audio")]
pub fn run_get_audio(o: &AudioGetOptions, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
    use wav::live::{LiveDecoder, Outcome};

    let input = crate::audio_in::Input::open(o.input.as_deref())?;
    let rate = input.sample_rate();
    let computer = sharpdx::decide::computer_name(o.device);
    let format = wav::TapeFormat::for_device(o.device);
    mon.status(msg::tape_waiting(input.name(), computer));
    mon.event(Event::Hints(o.hints.clone()));
    mon.note(msg::tape_listening(rate, format.describe()));
    let mut dec = LiveDecoder::new(format, rate);
    let mut outcome = None;
    let mut reported = false;
    let recorded = input.record(mon, |chunk, mon| {
        outcome = dec.push(chunk);
        let p = dec.progress();
        if let (false, Some(lock)) = (reported, &p.lock) {
            reported = true;
            report_lock(lock, mon);
        }
        if outcome.is_none() {
            mon.event(Event::Tape(p));
        }
        outcome.is_none()
    });
    mon.event(Event::TapeEnd);
    recorded?;
    let f = match outcome {
        Some(Outcome::Done(f)) => f,
        Some(Outcome::Failed(m)) => bail!(m),
        None => bail!(msg::tape_stopped()),
    };
    mon.note(msg::tape_received(describe(&f), f.end_time - f.start_time));
    let dest = crate::paths::Dest::of(o.output.as_deref())?;
    let files = std::slice::from_ref(&f);
    let plan = match &o.tape {
        Some(t) => {
            let out = dest.path(&format!("{}.wav", file_stem(&f.name)), "wav");
            plan_tape(files, &out, t, mon)?
        }
        None => plan_tape_files(files, msg::tape_the_tape(), &dest, &o.get, mon)?,
    };
    plan.run_or_say(o.dry_run, mon)
}

/// What the leader says about the connection: the levels as a note, problems as warnings.
#[cfg(feature = "audio")]
fn report_lock(l: &wav::live::Lock, mon: &mut dyn Monitor) {
    let speed = format!("{:+.1}", (l.speed - 1.0) * 100.0);
    mon.note(match l.snr_db {
        Some(snr) => msg::tape_lock_snr(l.time, l.level_dbfs, snr, speed),
        None => msg::tape_lock(l.time, l.level_dbfs, speed),
    });
    if l.clipping {
        mon.warn(msg::tape_clips());
    }
    if l.level_dbfs < -60.0 {
        mon.warn(msg::tape_quiet(l.level_dbfs));
    } else if let Some(s) = l.snr_db.filter(|&s| s < 25.0) {
        mon.warn(msg::tape_noisy(s));
    }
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
        assert_eq!(*e.message(), msg::tape_run_address_no_place("PC-1403", "pc1403"));
        let e = check_run_address_fits(Device::Pc1360K, Some(1)).unwrap_err();
        assert_eq!(*e.message(), msg::tape_run_address_no_place("PC-1360", "pc1360"));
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
