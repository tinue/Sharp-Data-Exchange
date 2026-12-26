//! `convert` of a file of your computer to a folder or file: from what is asked for and the
//! file's content to the [`Plan`] of what is written.

use std::path::Path;

use sharpdx::{bail, msg, Result};

use crate::asm::{self, AsmOptions};
use crate::monitor::Monitor;
use crate::paths::{self, Dest};
use crate::plan::{Decision, Plan, Write};
use crate::settings::{first_computer, MachineFiles, Output, Settings, TapeRequest};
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
    /// Onto a drive: a name that isn't 8.3 gets a proposed one instead of an error.
    pub propose_name: bool,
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
        bail!(msg::convert_raw_only_drives());
    }
    // An assembly source: cuasm assembles it, sharpdx makes its loadable file.
    if asm::is_source(input) {
        if r.device.is_some() {
            bail!(msg::convert_source_names_computer(input));
        }
        if matches!(r.format, Some(Output::Ascii | Output::Img)) {
            bail!(msg::convert_source_format(input));
        }
        if r.format != Some(Output::Wav) && (r.tape.sample_rate.is_some() || r.tape.leader.is_some()) {
            bail!(msg::tape_rate_and_leader_only_wav());
        }
        let o = AsmOptions {
            include_dirs: r.include_dirs.clone(),
            name: r.tape.name.clone(),
            start_address: r.start_address,
            run_address: r.run_address,
            target: None,
        };
        if matches!(r.format, Some(Output::Wav | Output::Tap)) {
            return asm::plan_convert_to_tape(input, dest, &o, r, config, mon);
        }
        return asm::plan_convert(input, dest, &o, MachineFiles { config, format: r.format }, mon);
    }
    if !r.include_dirs.is_empty() {
        bail!(msg::convert_includes_only_source());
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

/// Copying `input` unchanged to `dest`: the same bytes under the same name.
pub fn plan_copy(input: &str, dest: &Dest, mon: &mut dyn Monitor) -> Result<Plan> {
    mon.check_cancelled()?;
    let path = Path::new(input);
    let bytes = std::fs::read(path).map_err(|e| msg::file_read(path, e))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let out = dest.path(&name, "");
    let plan = Plan {
        summary: vec![msg::convert_done(path, &out, msg::form_unchanged())],
        writes: vec![Write::new(out, bytes, msg::form_unchanged(), None)],
        input: Some(path.to_path_buf()),
        ..Plan::default()
    };
    plan.check_input(path)?;
    Ok(plan)
}

/// Bytes without a header need the load address before a run address.
pub(crate) fn check_addresses(start: Option<u32>, run: Option<u32>) -> Result<()> {
    if run.is_some() && start.is_none() {
        bail!(msg::address_run_without_start());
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
    mon.note(msg::decision_line(input, kind.term(), device.term()));
    for line in &device.detail {
        mon.detail(line.clone());
    }
    mon.listing_warnings(kind.content, &data, device.device);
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
        bail!(msg::convert_bare_with_address());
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
    let machine_files = MachineFiles { config, format: r.format };
    // A cassette WAV converts to the files on it (`tape.wav:NAME`: that one).
    if let Some(src) = wav_cmd::tape_source(input) {
        if r.start_address.is_some() {
            bail!(msg::tape_no_start_address());
        }
        let o = WavGetOptions {
            machine_files: Some(machine_files),
            device: r.device,
            format: None,
            skip_header: false,
            eol,
        };
        let files = wav_cmd::decode_source(&src, mon)?;
        return wav_cmd::plan_tape_files(&files, msg::file_in(&src.path), dest, &o, mon);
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
        machine_files,
    };
    paths::plan_convert(input, dest, &opts, mon)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::monitor::Silent;
    use std::path::PathBuf;

    pub(crate) fn scratch(name: &str) -> PathBuf {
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
        assert_eq!(p.writes[0].what, msg::form_tokenized());
        assert_eq!(p.writes[0].device, Some(Device::Pc1500));
        assert_eq!(p.decision.as_ref().unwrap().device.device, Device::Pc1500);
        assert!(!p.replaces(&p.writes[0]));

        std::fs::write(d.join("p.bbas"), "mine").unwrap();
        assert!(p.replaces(&p.writes[0]));
        let e = p.run(false, &mut Silent).unwrap_err();
        assert_eq!(*e.message(), msg::file_exists(d.join("p.bbas")));
        assert_eq!(std::fs::read(d.join("p.bbas")).unwrap(), b"mine");

        plan_in(&d, "p.bas", &r).run(true, &mut Silent).unwrap();
        assert_ne!(std::fs::read(d.join("p.bbas")).unwrap(), b"mine");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_keeps_bytes_and_name() {
        let d = scratch("copy");
        std::fs::create_dir(d.join("to")).unwrap();
        std::fs::write(d.join("x.dat"), [1, 2, 0xFF]).unwrap();
        let input = d.join("x.dat").to_string_lossy().into_owned();
        let p = plan_copy(&input, &Dest::Dir(d.join("to")), &mut Silent).unwrap();
        p.run(false, &mut Silent).unwrap();
        assert_eq!(std::fs::read(d.join("to/x.dat")).unwrap(), [1, 2, 0xFF]);
        let e = plan_copy(&input, &Dest::Dir(d.clone()), &mut Silent).unwrap_err();
        assert_eq!(e.code().name(), "file.overwrites-input");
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
