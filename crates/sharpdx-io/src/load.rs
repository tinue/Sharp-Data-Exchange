//! A file handed to Calc-U-1600, which puts it into the memory of the machine it runs, as when
//! the file is dropped on its window ([`plan`], [`LoadPlan::run`]).

use sharpdx::config::Config;
use sharpdx::decide::{self, Clue};
use sharpdx::registry::Device;
use sharpdx::{msg, Error, Message, Result};

use crate::carriers::{self, Carrier};
use crate::examine::own_addresses;
use crate::hints::{self, Steps, What};
use crate::link::{self, EmulatorApp, Inbox, Link, Probe};
use crate::monitor::Monitor;
use crate::pairs;
use crate::plan::Decision;
use crate::put::{self, Request};
use crate::send_as::{self, Form, Offer};

/// What will be handed over.
pub struct LoadPlan {
    pub decision: Decision,
    pub form: Form,
    pub forms: Vec<Offer>,
    /// The load and run address of machine code, as it is handed over.
    pub addresses: Option<(u32, Option<u32>)>,
    pub carriers: Vec<Carrier>,
    /// What to do in the emulator before.
    pub steps: Steps,
    /// What comes after: how the program starts.
    pub next: Option<Message>,
    /// What to type then.
    pub start: Vec<String>,
    /// Why it can't be done now.
    pub problem: Option<Error>,
    /// Name and bytes; an error where they can't be made.
    file: Result<(String, Vec<u8>)>,
    app: EmulatorApp,
    dry_run: bool,
}

/// The forms of `offers` that a file can be opened in: only those with a header.
fn direct_forms(kind: &decide::Kind, assembled: bool, d: Device) -> Vec<Offer> {
    let mut all = send_as::offers(kind, assembled, d, Link::Emulator);
    for o in &mut all {
        if matches!(o.form, Form::Text | Form::Raw | Form::SharpText) {
            o.refused = Some(msg::load_only_over_serial());
        }
    }
    all
}

/// Decide everything; nothing is handed over. Of `r` the input, the computer, the addresses and
/// the include folders count.
pub fn plan(mut r: Request, config: &Config, probe: &dyn Probe, mon: &mut dyn Monitor) -> Result<LoadPlan> {
    let assembled = crate::asm::is_source(&r.input);
    let (source, start) = put::read_source(&mut r, mon)?;
    let kind = decide::kind_of(Some(&source.path), &source.bytes, config);
    let certain = source.files.as_ref().map(|f| f[0].devices()).unwrap_or_default();
    let (emulator, app) = link::emulator(config, probe);
    let clue = emulator.models.first().map(|d| Clue {
        detector: "ports",
        label: msg::clue_emulator(),
        keeps: emulator.models.clone(),
        why: msg::pair_runs(decide::computer_name(*d)),
    });
    let clues: Vec<Clue> = clue.into_iter().filter(|_| r.device.is_none() && certain.is_empty()).collect();
    let d = decide::decide_device(&kind, &source.bytes, r.device, &certain, &decide::COMPUTERS, &clues, config)?;
    let device = d.device;
    let forms = direct_forms(&kind, assembled, device);
    let form = forms[0].form;
    let carriers = carriers::to_emulator(Some(device), Some(forms.clone()), &app, &emulator, config);
    mon.status(msg::decision_send(&source.name, kind.term(), d.term(), form.term(), msg::load_direct()));
    for l in &d.detail {
        mon.detail(l.clone());
    }
    mon.listing_warnings(kind.content, &source.bytes, device);

    let refused = carriers[0].refused.clone();
    let problem = pairs::emulator_problem(&[device], &emulator).or(refused).map(Error::from);
    let file = put::loadable(source, &r, device, config, mon);
    let bytes = file.as_ref().map(|f| f.1.as_slice()).unwrap_or_default();
    let addresses = own_addresses(bytes);
    let what = if addresses.is_some() || form == Form::AddHeader { What::Machine } else { What::Basic };
    let run = addresses.and_then(|a| a.1);
    let typed = hints::start(device, what, start.entry.filter(|_| run.is_none()), &start.usage);
    let next = match (what, run) {
        (What::Machine, Some(a)) => Some(msg::load_starts(hints::address(a))),
        (What::Machine, None) if typed.is_empty() => Some(msg::load_call()),
        (What::Machine, None) => Some(msg::load_type()),
        _ => Some(msg::load_run()),
    };
    Ok(LoadPlan {
        steps: hints::load(device, what),
        decision: Decision { kind, device: d },
        form,
        forms,
        addresses,
        carriers,
        next,
        start: typed,
        problem,
        file,
        app,
        dry_run: r.dry_run,
    })
}

impl LoadPlan {
    /// Name and size of what is handed over.
    pub fn file(&self) -> std::result::Result<(&str, usize), &Error> {
        self.file.as_ref().map(|(n, b)| (n.as_str(), b.len()))
    }

    /// Hand it over. Calc-U-1600 opens it by itself and doesn't answer.
    pub fn run(self, mon: &mut dyn Monitor) -> Result<Message> {
        if self.dry_run {
            let (name, bytes) = self.file?;
            return Ok(msg::load_would_hand(name, bytes.len()));
        }
        if let Some(e) = self.problem {
            return Err(e);
        }
        let (name, bytes) = self.file?;
        mon.check_cancelled()?;
        let size = bytes.len();
        match self.app {
            EmulatorApp::Running(Inbox::Folder(dir)) => write(&dir.join(&name), &bytes)?,
            EmulatorApp::Running(Inbox::App) => {
                // It reads the file after this has returned: the last one stays until the next.
                let dir = std::env::temp_dir().join("sharpdx-load");
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).map_err(|e| msg::file_write(&dir, e))?;
                let file = dir.join(&name);
                write(&file, &bytes)?;
                link::open_in_emulator(&file)?;
            }
            _ => return Err(msg::pair_emulator_not_running().into()),
        }
        Ok(msg::load_handed(name, size))
    }
}

fn write(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    Ok(std::fs::write(path, bytes).map_err(|e| msg::file_write(path, e))?)
}
