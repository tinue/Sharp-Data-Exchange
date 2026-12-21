//! A conversion in two steps: a [`Plan`] holds everything that would be written, ready
//! made; [`Plan::run`] writes it. Making a plan changes nothing on the disk.

use std::path::{Path, PathBuf};

use sharpdx::{bail, msg, Error, Message, Result};

use crate::monitor::Monitor;
use crate::paths::{refuse_overwrite, same_file};
use sharpdx::decide::{DeviceDecision, Kind};
use sharpdx::registry::Device;

/// One file to write.
#[derive(Clone, Debug)]
pub struct Write {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    /// What the file will be: `form.tokenized`, `form.header-added`.
    pub what: Message,
    /// The computer it is for, when known.
    pub device: Option<Device>,
    /// The line of a dry run.
    pub(crate) dry: Message,
}

impl Write {
    pub(crate) fn new(path: PathBuf, bytes: Vec<u8>, what: Message, device: Option<Device>) -> Self {
        let dry = msg::plan_would_write(bytes.len(), &path, what.clone());
        Write {
            path,
            bytes,
            what,
            device,
            dry,
        }
    }

    /// Whether a file is already there. [`Plan::replaces`] says whether it is lost.
    fn is_there(&self) -> bool {
        self.path.exists()
    }
}

/// What step ① and ② found about an input: what it is, and its computer.
#[derive(Clone, Debug)]
pub struct Decision {
    pub kind: Kind,
    pub device: DeviceDecision,
}

/// What a conversion of one input writes.
#[derive(Debug, Default)]
pub struct Plan {
    /// How input and computer were recognized; `None` for a source or a recording, which
    /// name their computer ([`Write::device`]).
    pub decision: Option<Decision>,
    pub writes: Vec<Write>,
    /// The input is renamed first (from, to): its listing takes its name.
    pub rename: Option<(PathBuf, PathBuf)>,
    /// A file of the input (a tape with several) that can't be converted: running the plan
    /// writes the ones before it, then fails with this.
    pub error: Option<Error>,
    /// The input, which is never overwritten.
    pub(crate) input: Option<PathBuf>,
    /// Report each file as it is written.
    pub(crate) note_writes: bool,
    /// The report once everything is written, a line each.
    pub(crate) summary: Vec<Message>,
}

impl Plan {
    /// Whether running the plan replaces a file that is there. The input that is renamed
    /// first is not replaced: it moves out of the way.
    pub fn replaces(&self, w: &Write) -> bool {
        let moved = self.rename.as_ref().is_some_and(|(from, _)| same_file(from, &w.path));
        w.is_there() && !moved
    }

    /// Write everything. With `replace`, over files that are there already; without, such
    /// a file is an error and nothing is written. Returns the report, a line each.
    pub fn run(self, replace: bool, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
        mon.check_cancelled()?;
        if !replace {
            if let Some(w) = self.writes.iter().find(|w| self.replaces(w)) {
                bail!(msg::file_exists(&w.path));
            }
        }
        if let Some((from, to)) = &self.rename {
            std::fs::rename(from, to)
                .map_err(|e| msg::file_rename(from, to, e))?;
        }
        if let Err(e) = self.write(mon) {
            if let Some((from, to)) = &self.rename {
                let _ = std::fs::rename(to, from);
            }
            return Err(e);
        }
        match self.error {
            Some(e) => Err(e),
            None => Ok(self.summary),
        }
    }

    fn write(&self, mon: &mut dyn Monitor) -> Result<()> {
        // The folder may have changed since the plan was made.
        let input = self.rename.as_ref().map(|(_, to)| to).or(self.input.as_ref());
        if let Some(input) = input {
            self.check_input(input)?;
        }
        for w in &self.writes {
            std::fs::write(&w.path, &w.bytes)
                .map_err(|e| msg::file_write(&w.path, e))?;
            if self.note_writes {
                mon.note(msg::plan_wrote(w.bytes.len(), &w.path));
            }
        }
        Ok(())
    }

    /// An error if a file to write is `input`.
    pub(crate) fn check_input(&self, input: &Path) -> Result<()> {
        self.writes.iter().try_for_each(|w| refuse_overwrite(input, &w.path))
    }

    /// Write everything, replacing files; under `dry_run` only say what would be written.
    pub fn run_or_say(self, dry_run: bool, mon: &mut dyn Monitor) -> Result<Vec<Message>> {
        if !dry_run {
            return self.run(true, mon);
        }
        let mut lines = Vec::new();
        if let Some((from, to)) = &self.rename {
            lines.push(msg::plan_would_rename(from, to));
        }
        for w in &self.writes {
            lines.push(if self.replaces(w) { msg::plan_replacing(w.dry.clone()) } else { w.dry.clone() });
        }
        match self.error {
            Some(e) => Err(e),
            None => Ok(lines),
        }
    }
}
