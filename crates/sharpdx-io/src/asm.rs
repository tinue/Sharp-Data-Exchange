//! Assembly sources (`.asm`) for `convert` and `put`: assembled by the cuasm library, whose
//! plain bytes sharpdx wraps into the loadable file of the source's `.machine`
//! ([`sharpdx::loadable`]: the `.tap` of the PC-1403, the CE-158 file of the PC-1500, the
//! PC-1600 file; the bytes `cuasm -f load` wrote before cuasm 0.9.0). Only `-I` reaches the
//! assembler, and `--name` the header; listings, debug info and every other option stay with
//! the `cuasm` program.
//!
//! The diagnostics are reported as cuasm prints them ([`Event::Diagnostics`]). On an error nothing is
//! written or sent.

use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use crate::monitor::{Event, Monitor};
use crate::plan::{Plan, Write};
use cuasm::{Diagnostic, FileOptions, FilesError, Options, Resolver, SourceText};
use sharpdx::filename;

/// What the assembler gets from the command line.
#[derive(Clone, Debug, Default)]
pub struct AsmOptions {
    /// `-I DIR`: where includes are looked for after the including file's directory.
    pub include_dirs: Vec<String>,
    /// `--name NAME`: the name in the loadable file's header (default: the source's stem).
    pub name: Option<String>,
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

fn errors(n: usize) -> String {
    format!("{n} error{}", if n == 1 { "" } else { "s" })
}

/// What a source says about starting its program, for the hint after a `put`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartInfo {
    /// `.entry` (on a PC-1403 only the start for the hint: its tape has no run address).
    pub entry: Option<u32>,
    /// `.usage`: how to start it, one line each, values filled in.
    pub usage: Vec<String>,
    /// The PC-1403's or the PC-1360's series, for a source whose `.machine` is one of
    /// theirs (the PC-1401, PC-1402 and PC-1421 get the PC-1403's): the disk file `convert`
    /// writes names it. `None` for the other machines.
    pub series: Option<sharpdx::pc1403::tape::Series>,
    /// The computer of the first `.machine`.
    pub device: Option<sharpdx::registry::Device>,
}

/// Assemble `source` into its loadable files, one per output, and what it says about
/// starting the program. Diagnostics are reported in cuasm's form, those about a header
/// pointing at the output's `.org`. `nothing` ends the error message (`nothing written`,
/// `nothing sent`).
pub fn assemble(
    source: &str,
    o: &AsmOptions,
    nothing: &str,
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
        bail!("{source}: {}; {nothing}", errors(asm.error_count()));
    }
    let Some(cpu) = asm.cpu.as_deref().filter(|_| !asm.machines.is_empty()) else {
        bail!("{source}: the source has no `.machine`, so there is no loadable file to write; {nothing}");
    };
    let cwd = std::env::current_dir().context("cannot read the working directory")?;
    let cwd = cwd.to_string_lossy().replace('\\', "/");
    let plain = match asm.files(source, &cwd, &FileOptions::default()) {
        Ok(f) => f.files,
        Err(FilesError::Usage(e)) => return Err(anyhow!("{source}: {e}; {nothing}")),
    };
    let entry = asm.entry.map(|(a, _)| a);
    let program = sharpdx::loadable::Program {
        machines: asm.machines.iter().map(String::as_str).collect(),
        cpu,
        entry,
        entry_bank: asm.entry_bank,
        outputs: asm
            .outputs
            .iter()
            .map(|o| sharpdx::loadable::Output {
                start: o.start,
                number: o.number,
                bytes: &o.bytes,
            })
            .collect(),
    };
    let name = o.name.clone().unwrap_or_else(|| asm.stem());
    let mut files = Vec::new();
    // The plain files come first, one per output (cuasm's Assembly::files).
    for (i, (out, file)) in asm.outputs.iter().zip(&plain).enumerate() {
        let l = match program.loadable(i, &name) {
            Ok(l) => l,
            Err(e) => {
                let d = Diagnostic::error(out.origin, e).render(&asm.sources);
                mon.event(Event::Diagnostics(d));
                bail!("{source}: {}; {nothing}", errors(1));
            }
        };
        if let Some(w) = &l.name_warning {
            let d = Diagnostic::warning(out.origin, w.clone()).render(&asm.sources);
            mon.event(Event::Diagnostics(d));
        }
        files.push(Loadable {
            path: sharpdx::loadable::with_extension(&file.path, l.extension),
            bytes: l.bytes,
        });
    }
    let device = asm
        .machines
        .first()
        .and_then(|m| sharpdx::decide::computer_of_machine(m));
    let start = StartInfo {
        entry,
        usage: asm.usage.into_iter().map(|(l, _)| l).collect(),
        series: device.and_then(sharpdx::registry::Device::tape_series),
        device,
    };
    Ok((files, start))
}

/// `sde convert X.asm [OUT]`: the loadable files, to write into a folder (the current one by
/// default), or the only one to a file.
pub fn plan_convert(
    source: &str,
    dest: &crate::paths::Dest,
    o: &AsmOptions,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    use crate::paths::Dest;
    let (files, start) = assemble(source, o, "nothing written", mon)?;
    let files: Vec<Loadable> = files
        .into_iter()
        .map(|f| ce140f_file(f, start.entry, start.series))
        .collect::<Result<_>>()?;
    let n = files.len();
    let targets: Vec<(String, Vec<u8>)> = match dest {
        Dest::File(out) if n == 1 => files
            .into_iter()
            .map(|f| (out.to_string_lossy().into_owned(), f.bytes))
            .collect(),
        Dest::File(_) => bail!(
            "{source} has {} outputs, one loadable file each; give a folder instead of a file name",
            n
        ),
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
    let written: Vec<String> = targets
        .iter()
        .map(|(path, bytes)| format!("{path} ({} bytes)", bytes.len()))
        .collect();
    let plan = Plan {
        writes: targets
            .into_iter()
            .map(|(path, bytes)| Write::new(path.into(), bytes, "machine code", start.device))
            .collect(),
        input: Some(source.into()),
        summary: format!("Assembled {source} -> {}", written.join(", ")),
        ..Plan::default()
    };
    plan.check_input(Path::new(source))?;
    Ok(plan)
}

/// A PC-1403's or PC-1360's loadable file, the `CSAVE M` tape image `X.tap`, as the file
/// `convert` writes: `X.ce140f.bin`, the CE-140F header of `SAVE M`, with `.entry` as the run
/// address when it lies in the code. Other files stay as they are. (`put` plays the tape.)
fn ce140f_file(
    f: Loadable,
    entry: Option<u32>,
    series: Option<sharpdx::pc1403::tape::Series>,
) -> Result<Loadable> {
    let (Some(stem), Some(series)) = (f.path.strip_suffix(".tap"), series) else {
        return Ok(f);
    };
    let tape = sharpdx::pc1403::tape::read(&f.bytes)?;
    let start = tape.machine.map_or(0, |h| h.start);
    let end = start as u32 + tape.payload.len() as u32;
    let entry = entry
        .filter(|&e| (start as u32..end).contains(&e))
        .map(|e| e as u16);
    // A CSAVE M tape is the same on both computers; the `.machine` names whose file it is.
    let bytes = sharpdx::pc1403::disk::build_machine_for(series, &tape.payload, start, entry)?;
    Ok(Loadable {
        path: format!("{stem}.{}.{}", filename::CE140F_TAG, filename::MACHINE_EXT),
        bytes,
    })
}

/// For `put`: assemble `source` into its one loadable file, which `put` then sends
/// from memory, under its path beside the source; nothing is written. Returns it and what
/// the source says about starting it (`.usage`, `.entry`). A source
/// with several outputs is refused: `put` sends one file.
pub fn stand_in(source: &str, o: &AsmOptions, mon: &mut dyn Monitor) -> Result<(Loadable, StartInfo)> {
    let (mut files, start) = assemble(source, o, "nothing sent", mon)?;
    if files.len() != 1 {
        let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        bail!(
            "{source} has {} outputs ({}); put sends one file: write them with `sde convert {source}` and put each",
            files.len(),
            names.join(", ")
        );
    }
    let f = files.remove(0);
    mon.status(format!(
        "{source}: assembled by cuasm {} → {} ({} bytes, not written)",
        cuasm::VERSION,
        f.path,
        f.bytes.len()
    ));
    Ok((f, start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;

    fn run_convert(source: &str, dest: &crate::paths::Dest, o: &AsmOptions, mon: &mut dyn Monitor) -> Result<String> {
        plan_convert(source, dest, o, mon)?.run(true, mon)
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
    fn convert_writes_the_tape_to_the_folder() {
        let d = dir("tap");
        std::fs::create_dir_all(d.join("inc")).unwrap();
        std::fs::write(d.join("inc/x.inc"), "X = 0x41\n").unwrap();
        std::fs::write(d.join("prog.asm"), PC1403).unwrap();
        let src = s(&d.join("prog.asm"));
        // Without -I the include is not found: an error, nothing written.
        let e = run_convert(&src, &crate::paths::Dest::Dir(d.clone()), &AsmOptions::default(), &mut Silent).unwrap_err();
        assert!(e.to_string().ends_with("errors; nothing written"), "{e}");
        assert!(!d.join("prog.ce140f.bin").exists());

        let o = AsmOptions {
            include_dirs: vec![s(&d.join("inc"))],
            name: Some("demo".into()),
        };
        let msg = run_convert(&src, &crate::paths::Dest::Dir(d.clone()), &o, &mut Silent).unwrap();
        assert!(msg.contains("prog.ce140f.bin"), "{msg}");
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
        assert!(e.to_string().contains("no `.machine`"), "{e}");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }

    #[test]
    fn put_reads_the_stand_in() {
        let d = dir("put");
        std::fs::write(d.join("x.inc"), "X = 0x41\n").unwrap();
        std::fs::write(d.join("p.asm"), PC1403).unwrap();
        let (file, start) = stand_in(&s(&d.join("p.asm")), &AsmOptions::default(), &mut Silent).unwrap();
        assert!(file.path.ends_with("/p.tap"), "{}", file.path);
        assert_eq!(
            start,
            StartInfo {
                series: Some(sharpdx::pc1403::tape::Series::New),
                device: Some(sharpdx::registry::Device::Pc1403),
                ..StartInfo::default()
            }
        );
        assert!(!Path::new(&file.path).exists(), "nothing written");
        assert_eq!(
            sharpdx::pc1403::tape::parse(&file.bytes).unwrap().payload,
            [0x02, 0x41, 0x37]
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
                entry: Some(0x40C6),
                usage: vec!["CALL &40C6".into()],
                series: None,
                device: Some(sharpdx::registry::Device::Pc1500),
            }
        );

        std::fs::write(
            d.join("bad.asm"),
            ".cpu sc61860\n.machine pc1403\n.org 0x8030\nlia Y\n",
        )
        .unwrap();
        let e = stand_in(&s(&d.join("bad.asm")), &AsmOptions::default(), &mut Silent).unwrap_err();
        assert!(e.to_string().ends_with("1 error; nothing sent"), "{e}");
    }
}
