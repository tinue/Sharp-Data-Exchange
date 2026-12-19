//! `convert` of a file of your computer to a folder or file: from what is asked for and the
//! file's content to the [`Plan`] of what is written.

use std::path::Path;

use anyhow::{bail, Result};

use crate::asm::{self, AsmOptions};
use crate::monitor::Monitor;
use crate::paths::{self, Dest};
use crate::plan::{Decision, Plan};
use crate::settings::{first_computer, Output, Settings, TapeRequest};
use crate::wav_cmd::{self, WavGetOptions};
use sharpdx::config::Config;
use sharpdx::decide;
use sharpdx::detokenize::LineEnding;
use sharpdx::registry::Device;

/// What is asked for; `None` and empty: decided from the file and the settings.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub device: Option<Device>,
    pub format: Option<Output>,
    pub eol: Option<LineEnding>,
    pub start_address: Option<u32>,
    pub run_address: Option<u32>,
    pub tape: TapeRequest,
    /// `-I`: where an assembly source's includes are looked for.
    pub include_dirs: Vec<String>,
    /// `--raw`, which only applies to drives.
    pub raw: bool,
}

/// What converting `input` (a file, or `tape.wav:NAME`) to `dest` writes.
pub fn plan(
    input: &str,
    dest: &Dest,
    r: &Request,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    mon.check_cancelled()?;
    if r.raw {
        bail!("--raw only applies onto and off a floppy side or a host drive");
    }
    // An assembly source: cuasm assembles it, sharpdx makes its loadable file.
    if asm::is_source(input) {
        if r.device.is_some() {
            bail!("{input}: -d does not apply to an assembly source (its .machine decides)");
        }
        if matches!(r.format, Some(Output::Ascii | Output::Img)) {
            bail!("{input}: an assembly source becomes machine code: -f takes binary, wav or tap");
        }
        if r.format != Some(Output::Wav) && (r.tape.sample_rate.is_some() || r.tape.leader.is_some()) {
            bail!("--sample-rate and --leader only apply with -f wav");
        }
        let o = AsmOptions {
            include_dirs: r.include_dirs.clone(),
            name: r.tape.name.clone(),
            start_address: r.start_address,
            run_address: r.run_address,
        };
        if matches!(r.format, Some(Output::Wav | Output::Tap)) {
            return asm::plan_convert_to_tape(input, dest, &o, r, config, mon);
        }
        return asm::plan_convert(input, dest, &o, mon);
    }
    if !r.include_dirs.is_empty() {
        bail!("-I only applies to an assembly source (.asm)");
    }
    check_addresses(r.start_address, r.run_address)?;
    let decision = decide_input(input, r.device, config, mon)?;
    let device = decision
        .as_ref()
        .map(|d| d.device.device)
        .or(r.device)
        .unwrap_or_else(|| first_computer(config));
    let mut plan = plan_decided(input, dest, r, device, decision.as_ref(), config, mon)?;
    plan.decision = decision;
    Ok(plan)
}

/// Bytes without a header need the load address before a run address.
pub(crate) fn check_addresses(start: Option<u32>, run: Option<u32>) -> Result<()> {
    if run.is_some() && start.is_none() {
        bail!("--run-address needs --start-address");
    }
    Ok(())
}

/// Steps ① and ② for an input file. `None` for a recording, which carries its own
/// computer, and for a file that can't be read or is empty (the error comes later).
fn decide_input(
    input: &str,
    typed: Option<Device>,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Option<Decision>> {
    let path = Path::new(input);
    // A WAV is not read here: it can be long.
    if wav_cmd::is_wav_file(path) {
        return Ok(None);
    }
    let Some(data) = std::fs::read(path)
        .ok()
        .filter(|d| !d.is_empty() && !sharpdx::wav::is_recording(d))
    else {
        return Ok(None);
    };
    let kind = decide::kind_of(Some(path), &data, config);
    let device = decide::decide_device(&kind, &data, typed, &[], &decide::COMPUTERS, &[], config)?;
    mon.note(format!(
        "{}: {} → {}",
        path.display(),
        kind.describe(),
        device.describe()
    ));
    for line in &device.detail {
        mon.note(format!("  {line}"));
    }
    Ok(Some(Decision { kind, device }))
}

fn plan_decided(
    input: &str,
    dest: &Dest,
    r: &Request,
    device: Device,
    decision: Option<&Decision>,
    config: &Config,
    mon: &mut dyn Monitor,
) -> Result<Plan> {
    let s = Settings::of(config, device);
    let eol = s.eol(r.eol);
    let bare = r.format == Some(Output::Img);
    if bare && r.start_address.is_some() {
        bail!("-f img tokenizes a listing file into bare program lines (no --start-address)");
    }
    if let Some(t) = r.tape.for_format(r.format, &s)? {
        wav_cmd::check_run_address_fits(device, r.run_address)?;
        let c = wav_cmd::ToTape {
            infile: input,
            files: None,
            dest,
            device,
            start_address: r.start_address,
            run_address: r.run_address,
            tape: &t,
        };
        return if r.format == Some(Output::Tap) {
            wav_cmd::plan_convert_to_tap(&c, mon)
        } else {
            wav_cmd::plan_convert_to_wav(&c, mon)
        };
    }
    // A cassette WAV converts to the files on it (`tape.wav:NAME`: that one).
    if let Some(src) = wav_cmd::tape_source(input) {
        if r.start_address.is_some() {
            bail!("--start-address does not apply to a cassette WAV (its files carry their addresses)");
        }
        let o = WavGetOptions {
            machine_as_ce140f: true,
            device: r.device,
            format: None,
            skip_header: false,
            eol,
        };
        let files = wav_cmd::decode_source(&src, mon)?;
        return wav_cmd::plan_tape_files(&files, &src.path.display().to_string(), dest, &o, mon);
    }
    let opts = paths::ConvertOptions {
        device,
        typed: r.device,
        eol,
        start_address: r.start_address,
        run_address: r.run_address,
        bare,
        text_or_bytes: r.format.and_then(Output::file_format),
        kind: decision.map(|d| d.kind.clone()),
    };
    paths::plan_convert(input, dest, &opts, mon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sde_plan_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn plan_in(d: &Path, name: &str, r: &Request) -> Plan {
        let input = d.join(name).to_string_lossy().into_owned();
        plan(&input, &Dest::Dir(d.into()), r, &Config::from_text(""), &mut Silent).unwrap()
    }

    /// A plan says what will be written and for which computer, and writes nothing; running
    /// it without `replace` leaves a file that has appeared since alone.
    #[test]
    fn a_plan_writes_nothing_until_it_runs() {
        let d = scratch("run");
        std::fs::write(d.join("p.bas"), "10 PRINT \"HI\"\n").unwrap();
        let r = Request {
            device: Some(Device::Pc1500),
            ..Request::default()
        };
        let p = plan_in(&d, "p.bas", &r);
        assert_eq!(names(&d), ["p.bas"]);
        assert_eq!(p.writes[0].path, d.join("p.bbas"));
        assert_eq!(p.writes[0].what, "tokenized BASIC");
        assert_eq!(p.writes[0].device, Some(Device::Pc1500));
        assert_eq!(p.decision.as_ref().unwrap().device.device, Device::Pc1500);
        assert!(!p.replaces(&p.writes[0]));

        std::fs::write(d.join("p.bbas"), "mine").unwrap();
        assert!(p.replaces(&p.writes[0]));
        let e = p.run(false, &mut Silent).unwrap_err();
        assert!(e.to_string().ends_with("p.bbas already exists"), "{e}");
        assert_eq!(std::fs::read(d.join("p.bbas")).unwrap(), b"mine");

        plan_in(&d, "p.bas", &r).run(true, &mut Silent).unwrap();
        assert_ne!(std::fs::read(d.join("p.bbas")).unwrap(), b"mine");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Tokenized `PROG.BAS`: its listing takes the name, and only running the plan renames.
    #[test]
    fn a_rename_waits_for_the_run() {
        let d = scratch("rename");
        let tokenized =
            sharpdx::convert(b"10 CLS\n", Device::Pc1600, Some("PROG"), true).unwrap();
        std::fs::write(d.join("prog.bas"), &tokenized.bytes).unwrap();
        let p = plan_in(&d, "prog.bas", &Request::default());
        assert_eq!(p.rename, Some((d.join("prog.bas"), d.join("prog.bbas"))));
        assert_eq!(names(&d), ["prog.bas"]);
        // The input moves aside, so nothing is replaced.
        assert!(!p.replaces(&p.writes[0]));
        p.run(false, &mut Silent).unwrap();
        assert_eq!(names(&d), ["prog.bas", "prog.bbas"]);
        assert_eq!(std::fs::read(d.join("prog.bbas")).unwrap(), tokenized.bytes);
        let _ = std::fs::remove_dir_all(&d);
    }
}
