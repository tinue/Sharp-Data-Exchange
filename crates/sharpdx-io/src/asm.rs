//! Assembly sources (`.asm`) for `convert` and `put`: assembled by the cuasm library, whose
//! plain bytes sharpdx wraps into the loadable file of the source's `.machine`
//! ([`sharpdx::loadable`]: the CE-140F file of the PC-1403, the CE-158 file of the PC-1500, the
//! PC-1600 file; a tape is made from it). Only `-I` reaches the
//! assembler, and `--name` the header; listings, debug info and every other option stay with
//! the `cuasm` program.
//!
//! The diagnostics are reported as cuasm prints them ([`Event::Diagnostics`]). On an error nothing is
//! written or sent.

use std::path::Path;

use sharpdx::message::Context as _;
use sharpdx::{bail, msg, Message, Result};
use crate::monitor::{Event, Monitor};
use crate::plan::{Plan, Write};
use crate::settings::{MachineFiles, Output, Settings};
use crate::wav_cmd;
use cuasm::{FileOptions, FilesError, Options, Resolver, SourceText, Span};
use sharpdx::config::Config;
use sharpdx::decide::computer_name;
use sharpdx::filename;
use sharpdx::registry::Device;

/// What the assembler gets from the command line.
#[derive(Clone, Debug, Default)]
pub struct AsmOptions {
    /// `-I DIR`: where includes are looked for after the including file's directory.
    pub include_dirs: Vec<String>,
    /// `--name NAME`: the name in the loadable file's header (default: the source's stem).
    pub name: Option<String>,
    /// `--start-address`, `--run-address`: the addresses in the loadable file's header, in
    /// place of `.org` and `.entry` (a PC-1600 file: 24 bits, the bank in the top byte). The
    /// code is not assembled for them. Only for a source with one output.
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    /// `-d`: whose file, among the computers of `.machine`.
    pub target: Option<Device>,
}

/// One loadable file: where it is written (beside the source, the plain file's name with the
/// format's extension), and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loadable {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Whether `path` names an assembly source: the extension `.asm`, in any case.
pub fn is_source(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("asm"))
}

/// The files, read from the disk; the search order is cuasm's, its built-in includes last
/// (`PC1600.inc` and the other machines' ROM names: no `-I` needed for them).
struct FsResolver {
    include_dirs: Vec<String>,
}

impl FsResolver {
    fn find(&self, from: Option<&str>, path: &str) -> Result<String, String> {
        let candidates = cuasm::search_paths(from, path, &self.include_dirs);
        match candidates.iter().find(|c| Path::new(c).is_file()) {
            Some(c) => Ok(cuasm::normalize_path(c)),
            None => Err(format!("not found (tried {})", candidates.join(", "))),
        }
    }
}

impl Resolver for FsResolver {
    fn load(&mut self, from: Option<&str>, path: &str) -> Result<SourceText, String> {
        let (found, bytes) = match self.load_binary(from, path) {
            Ok(found) => found,
            Err(e) => return from.and_then(|_| cuasm::builtin_include(path)).ok_or(e),
        };
        let text = String::from_utf8(bytes).map_err(|_| format!("{found} is not UTF-8 text"))?;
        Ok(SourceText { path: found, text })
    }

    fn load_binary(&mut self, from: Option<&str>, path: &str) -> Result<(String, Vec<u8>), String> {
        let found = self.find(from, path)?;
        let bytes = std::fs::read(&found).map_err(|e| e.to_string())?;
        Ok((found, bytes))
    }
}

/// Where in the sources `span` is: `file:line:column`, as cuasm writes it.
fn place(asm: &cuasm::Assembly, span: Option<Span>, source: &str) -> String {
    match span.and_then(|s| Some((s, asm.sources.get(s.source as usize)?))) {
        Some((s, file)) => format!("{}:{}:{}", file.path, s.line, s.col),
        None => source.to_string(),
    }
}

/// What a source says about starting its program, for the hint after a `put`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartInfo {
    /// `--name`, for a tape made from a file whose header has no name.
    pub name: Option<String>,
    /// `.entry`, or `--run-address` (on a PC-1403 only the start for the hint: its tape has
    /// no run address).
    pub entry: Option<u32>,
    /// `.usage`: how to start it, one line each, values filled in.
    pub usage: Vec<String>,
    /// The computers of `.machine`, in its order.
    pub devices: Vec<Device>,
    /// The load and run address of the header, a PC-1600's bank in the top byte; `None` for
    /// a source with several outputs, where each has its own.
    pub addresses: Option<(u32, Option<u32>)>,
}

impl StartInfo {
    /// The computer of the first `.machine`.
    pub fn device(&self) -> Option<Device> {
        self.devices.first().copied()
    }

    /// Whose disk file the program gets: the first computer of `.machine` with a drive.
    pub fn drive(&self) -> Option<Device> {
        self.devices.iter().copied().find(|d| d.has_disk_drive())
    }
}

/// Assemble `source` into its loadable files, one per output, and what it says about
/// starting the program. Diagnostics are reported in cuasm's form; a problem with a header is
/// a message that names the output's `.org`. `nothing` ends the error message
/// (`asm.nothing-written`, `asm.nothing-sent`).
pub fn assemble(
    source: &str,
    o: &AsmOptions,
    nothing: Message,
    mon: &mut dyn Monitor,
) -> Result<(Vec<Loadable>, StartInfo)> {
    let mut resolver = FsResolver {
        include_dirs: o.include_dirs.clone(),
    };
    let asm = cuasm::assemble(source, &mut resolver, &Options::default());
    let diagnostics = asm.render_diagnostics();
    if !diagnostics.is_empty() {
        mon.event(Event::Diagnostics(diagnostics));
    }
    if !asm.ok() {
        bail!(msg::asm_failed(source, asm.error_count(), nothing));
    }
    let Some(cpu) = asm.cpu.as_deref().filter(|_| !asm.machines.is_empty()) else {
        bail!(msg::asm_no_machine(source, nothing));
    };
    let cwd = std::env::current_dir().map_err(msg::file_working_directory)?;
    let cwd = cwd.to_string_lossy().replace('\\', "/");
    let plain = match asm.files(source, &cwd, &FileOptions::default()) {
        Ok(f) => f.files,
        Err(FilesError::Usage(e)) => bail!(msg::asm_files(source, e, nothing)),
    };
    let entry = asm.entry.map(|(a, _)| a);
    // Only a PC-1600 file's addresses have a bank.
    let banked = cpu.starts_with("z80");
    for (address, given) in [(msg::address_start(), o.start_address), (msg::address_run(), o.run_address)] {
        let Some(a) = given else { continue };
        if asm.outputs.len() != 1 {
            bail!(msg::asm_address_needs_one(source, asm.outputs.len(), address));
        }
        let max = if banked { 0xFF_FFFF } else { 0xFFFF };
        if a > max {
            bail!(msg::address_past(address, a, max));
        }
        mon.note(msg::asm_address_replaced(address, a));
    }
    let bank = |a: u32| banked.then_some(i64::from(a >> 16));
    let is_target = |m: &str| o.target.is_some() && sharpdx::decide::computer_of_machine(m) == o.target;
    let mut machines: Vec<&str> = asm.machines.iter().map(String::as_str).collect();
    if machines.iter().any(|m| is_target(m)) {
        machines.retain(|m| is_target(m));
    }
    let program = sharpdx::loadable::Program {
        machines,
        cpu,
        entry: o.run_address.map(|a| a & 0xFFFF).or(entry),
        entry_bank: o.run_address.map_or(asm.entry_bank, bank),
        outputs: asm
            .outputs
            .iter()
            .map(|out| sharpdx::loadable::Output {
                start: o.start_address.map_or(out.start, |a| a & 0xFFFF),
                number: o.start_address.map_or(out.number, bank),
                bytes: &out.bytes,
            })
            .collect(),
    };
    let name = o.name.clone().unwrap_or_else(|| asm.stem());
    let mut files = Vec::new();
    // The plain files come first, one per output (cuasm's Assembly::files).
    for (i, (out, file)) in asm.outputs.iter().zip(&plain).enumerate() {
        let l = match program.loadable(i, &name) {
            Ok(l) => l,
            Err(e) => bail!(msg::asm_header(place(&asm, out.origin, source), e, nothing)),
        };
        if let Some(w) = &l.name_warning {
            mon.warn(msg::asm_header_warning(place(&asm, out.origin, source), w.clone()));
        }
        files.push(Loadable {
            path: sharpdx::loadable::with_extension(&file.path, l.extension),
            bytes: l.bytes,
        });
    }
    let with_bank = |a: u32, bank: Option<i64>| a | bank.map_or(0, |b| (b as u32 & 0xFF) << 16);
    let addresses = match program.outputs.as_slice() {
        [out] => Some((
            with_bank(out.start, out.number.filter(|_| banked)),
            program.entry.map(|e| with_bank(e, program.entry_bank.filter(|_| banked))),
        )),
        _ => None,
    };
    let start = StartInfo {
        name: o.name.clone(),
        addresses,
        entry: o.run_address.or(entry),
        usage: asm.usage.into_iter().map(|(l, _)| l).collect(),
        devices: asm
            .machines
            .iter()
            .filter_map(|m| sharpdx::decide::computer_of_machine(m))
            .collect(),
    };
    Ok((files, start))
}

/// `sde convert X.asm [OUT]`: the loadable files, to write into a folder (the current one by
/// default), or the only one to a file.
pub fn plan_convert(
    source: &str,
    dest: &crate::paths::Dest,
    o: &AsmOptions,
    machine_files: MachineFiles,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    use crate::paths::Dest;
    let (mut files, start) = assemble(source, o, msg::asm_nothing_written(), mon)?;
    if let Some(d) = start.drive().or(start.device()).filter(|&d| machine_files.is_tap(d)) {
        wav_cmd::check_run_address_fits(d, o.run_address)?;
        if let Some(e) = start.entry {
            mon.note(msg::asm_no_entry_on_tape(e));
        }
        for f in &files {
            warn_short_tape_name(source, f, o, Some(d), mon);
        }
        files = files.into_iter().map(|f| tape_image(f, o)).collect::<Result<_>>()?;
    }
    let n = files.len();
    let targets: Vec<(String, Vec<u8>)> = match dest {
        Dest::File(out) if n == 1 => files
            .into_iter()
            .map(|f| (out.to_string_lossy().into_owned(), f.bytes))
            .collect(),
        Dest::File(_) => bail!(msg::asm_needs_folder(source, n)),
        Dest::Dir(_) => files
            .into_iter()
            .map(|f| {
                let name = Path::new(&f.path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| f.path.clone());
                (dest.path(&name, "").to_string_lossy().into_owned(), f.bytes)
            })
            .collect(),
    };
    let written: Vec<Message> = targets
        .iter()
        .map(|(path, bytes)| msg::asm_written(path, bytes.len()))
        .collect();
    let plan = Plan {
        writes: targets
            .into_iter()
            .map(|(path, bytes)| Write::new(path.into(), bytes, msg::form_machine(), start.drive().or(start.device())))
            .collect(),
        input: Some(source.into()),
        summary: vec![msg::asm_assembled(source, written)],
        ..Plan::default()
    };
    plan.check_input(Path::new(source))?;
    Ok(plan)
}

/// `f`, a CE-140F file, as the `CSAVE M` tape image `X.tap`, named `--name` or as the file.
fn tape_image(f: Loadable, o: &AsmOptions) -> Result<Loadable> {
    use sharpdx::pc1403::{disk, tape_name};
    let series = disk::series(&f.bytes).unwrap_or_default();
    let name = tape_name(Some(&wanted_tape_name(&f, o)));
    let (bytes, _) = disk::to_tap(&disk::parse(&f.bytes)?, &name, series)?;
    let stem = f.path.strip_suffix(&format!(".{}.{}", filename::CE140F_TAG, filename::MACHINE_EXT)).unwrap_or(&f.path);
    Ok(Loadable { path: format!("{stem}.{}", filename::TAP_EXT), bytes })
}

fn wanted_tape_name(f: &Loadable, o: &AsmOptions) -> String {
    o.name.clone().unwrap_or_else(|| filename::base_stem(Path::new(&f.path)).to_string()).to_uppercase()
}

/// An SC61860 computer's tape shortens the name; the file it is made from has none.
fn warn_short_tape_name(source: &str, f: &Loadable, o: &AsmOptions, device: Option<Device>, mon: &mut dyn Monitor) {
    let wanted = wanted_tape_name(f, o);
    let name = sharpdx::pc1403::tape_name(Some(&wanted));
    if device.is_some_and(Device::is_sc61860) && name != wanted {
        mon.warn(msg::asm_header_warning(source.to_string(), msg::loadable_tape_name(&name)));
    }
}

/// The only file of `files`; `instead` says what to do about several.
fn only(source: &str, mut files: Vec<Loadable>, instead: Message) -> Result<Loadable> {
    if files.len() != 1 {
        let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        bail!(msg::asm_several_outputs(source, files.len(), names, instead));
    }
    Ok(files.remove(0))
}

/// `sde convert X.asm -f wav` and `-f tap`: the tape of the source's one loadable file.
pub fn plan_convert_to_tape(
    source: &str,
    dest: &crate::paths::Dest,
    o: &AsmOptions,
    r: &crate::convert::Request,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    let (files, start) = assemble(source, o, msg::asm_nothing_written(), mon)?;
    let device = start.device().expect("a loadable file has a computer");
    let instead = msg::asm_tape_takes_one(source);
    let f = only(source, files, instead)?;
    wav_cmd::check_run_address_fits(device, o.run_address)?;
    warn_short_tape_name(source, &f, o, Some(device), mon);
    let tape = r.tape.options(&Settings::of(config, device));
    let c = wav_cmd::ToTape {
        infile: source,
        files: Some(wav_cmd::tape_files_from(&f.bytes, &f.path, device, None, None, &tape)?),
        dest,
        device,
        start_address: None,
        run_address: None,
        tape: &tape,
    };
    if r.format == Some(Output::Tap) {
        wav_cmd::plan_convert_to_tap(&c, mon)
    } else {
        wav_cmd::plan_convert_to_wav(&c, mon)
    }
}

/// `sde convert X.asm -f binary` onto a drive: the file as the computer's ROM saves it, and
/// its computer, which `typed` (`-d`) picks among those of `.machine`.
pub fn for_drive(
    source: &str,
    o: &AsmOptions,
    typed: Option<Device>,
    mon: &mut dyn Monitor,
) -> Result<(Vec<u8>, Device)> {
    let o = AsmOptions { target: typed, ..o.clone() };
    let (files, start) = assemble(source, &o, msg::asm_nothing_stored(), mon)?;
    let device = start.device().expect("a loadable file has a computer");
    let drive = match typed {
        Some(t) => *start
            .devices
            .iter()
            .find(|&&d| d == t)
            .ok_or_else(|| msg::asm_not_named(source, computer_name(t)))?,
        None => start.drive().unwrap_or(device),
    };
    crate::location::require_drive(drive).with_context(|| msg::file_in(source))?;
    let instead = msg::asm_only_one_for_a_drive();
    let f = only(source, files, instead)?;
    if sharpdx::header::find(&f.bytes).is_some_and(|h| h.device == Device::Pc1500) {
        bail!(msg::asm_not_from_disk(source));
    }
    Ok((f.bytes, drive))
}

/// For `put`: assemble `source` into its one loadable file, which `put` then sends
/// from memory, under its path beside the source; nothing is written. Returns it and what
/// the source says about starting it (`.usage`, `.entry`). A source
/// with several outputs is refused: `put` sends one file.
pub fn stand_in(source: &str, o: &AsmOptions, mon: &mut dyn Monitor) -> Result<(Loadable, StartInfo)> {
    let (files, start) = assemble(source, o, msg::asm_nothing_sent(), mon)?;
    let instead = msg::asm_put_sends_one(source);
    let f = only(source, files, instead)?;
    if let Some(d) = start.device() {
        wav_cmd::check_run_address_fits(d, o.run_address)?;
    }
    warn_short_tape_name(source, &f, o, start.device(), mon);
    mon.status(msg::asm_in_memory(source, cuasm::VERSION, &f.path, f.bytes.len()));
    Ok((f, start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpdx::Code;
    use crate::monitor::Silent;

    fn run_convert(source: &str, dest: &crate::paths::Dest, o: &AsmOptions, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
        let config = Config::from_text("");
        plan_convert(source, dest, o, MachineFiles { config: &config, format: None }, mon)?.run(true, mon)
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sde-asm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    const PC1403: &str =
        ".cpu sc61860\n.machine pc1403\n.include \"x.inc\"\n.org 0x8030\nlia X\nrtn\n";

    #[test]
    fn asm_is_the_extension() {
        assert!(is_source("a/b.asm") && is_source("B.ASM"));
        assert!(!is_source("b.bas") && !is_source("asm") && !is_source("b.asm.bin"));
    }

    #[test]
    fn convert_writes_the_file_to_the_folder() {
        let d = dir("tap");
        std::fs::create_dir_all(d.join("inc")).unwrap();
        std::fs::write(d.join("inc/x.inc"), "X = 0x41\n").unwrap();
        std::fs::write(d.join("prog.asm"), PC1403).unwrap();
        let src = s(&d.join("prog.asm"));
        // Without -I the include is not found: an error, nothing written.
        let e = run_convert(&src, &crate::paths::Dest::Dir(d.clone()), &AsmOptions::default(), &mut Silent).unwrap_err();
        assert_eq!(e.code(), Code::AsmFailed);
        assert_eq!(e.message().get("outcome"), Some(&msg::asm_nothing_written().into()));
        assert!(!d.join("prog.ce140f.bin").exists());

        let o = AsmOptions {
            include_dirs: vec![s(&d.join("inc"))],
            name: Some("demo".into()),
            ..AsmOptions::default()
        };
        let msg = run_convert(&src, &crate::paths::Dest::Dir(d.clone()), &o, &mut Silent).unwrap();
        assert!(msg[0].to_string().contains("prog.ce140f.bin"), "{msg:?}");
        let tap = std::fs::read(d.join("prog.ce140f.bin")).unwrap();
        // cuasm's plain bytes behind the PC-1403's CE-140F header (SAVE M), no .entry.
        assert_eq!(
            tap,
            sharpdx::pc1403::disk::build_machine_for(
                sharpdx::pc1403::tape::Series::New,
                &[0x02, 0x41, 0x37],
                0x8030,
                None
            )
            .unwrap()
        );

        // An output file of its own; the input is never overwritten.
        let out = s(&d.join("other.bin"));
        run_convert(&src, &crate::paths::Dest::File(out.clone().into()), &o, &mut Silent).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), tap);
        assert!(run_convert(&src, &crate::paths::Dest::File(src.clone().into()), &o, &mut Silent).is_err());
        assert_eq!(std::fs::read_to_string(&src).unwrap(), PC1403);
    }

    #[test]
    fn a_source_without_machine_is_refused() {
        let d = dir("nomachine");
        std::fs::write(d.join("p.asm"), ".cpu sc61860\n.org 0x8030\nrtn\n").unwrap();
        let e = run_convert(&s(&d.join("p.asm")), &crate::paths::Dest::Dir(d.clone()), &AsmOptions::default(), &mut Silent).unwrap_err();
        assert_eq!(e.code(), Code::AsmNoMachine);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }

    #[test]
    fn put_reads_the_stand_in() {
        let d = dir("put");
        std::fs::write(d.join("x.inc"), "X = 0x41\n").unwrap();
        std::fs::write(d.join("p.asm"), PC1403).unwrap();
        let (file, start) = stand_in(&s(&d.join("p.asm")), &AsmOptions::default(), &mut Silent).unwrap();
        // windows: ok, cuasm's paths have / everywhere
        assert!(file.path.ends_with("/p.ce140f.bin"), "{}", file.path);
        assert_eq!(
            start,
            StartInfo {
                devices: vec![Device::Pc1403],
                addresses: Some((0x8030, None)),
                ..StartInfo::default()
            }
        );
        assert!(!Path::new(&file.path).exists(), "nothing written");
        assert_eq!(
            sharpdx::pc1403::disk::parse(&file.bytes).unwrap(),
            sharpdx::pc1403::disk::DiskFile::Machine { code: vec![0x02, 0x41, 0x37], start: 0x8030, entry: None }
        );

        // `.entry` and `.usage` come back with the path (here a CE-158 file's run address).
        let src = ".cpu lh5801\n.machine pc1500\n.entry GO\n.usage \"CALL &{GO}\"\n.org 0x40C5\nrtn\nGO: rtn\n";
        std::fs::write(d.join("e.asm"), src).unwrap();
        let start = stand_in(&s(&d.join("e.asm")), &AsmOptions::default(), &mut Silent)
            .unwrap()
            .1;
        assert_eq!(
            start,
            StartInfo {
                name: None,
                entry: Some(0x40C6),
                usage: vec!["CALL &40C6".into()],
                devices: vec![Device::Pc1500],
                addresses: Some((0x40C5, Some(0x40C6))),
            }
        );

        std::fs::write(
            d.join("bad.asm"),
            ".cpu sc61860\n.machine pc1403\n.org 0x8030\nlia Y\n",
        )
        .unwrap();
        let e = stand_in(&s(&d.join("bad.asm")), &AsmOptions::default(), &mut Silent).unwrap_err();
        assert_eq!(*e.message(), msg::asm_failed(s(&d.join("bad.asm")), 1, msg::asm_nothing_sent()));
    }
}
