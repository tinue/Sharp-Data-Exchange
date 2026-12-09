//! Live tape decoding: samples go in as the audio input delivers them, and a tape file
//! comes out as soon as it is complete. A checksum that fails ends the reception at once.
//!
//! No gain and no level setting: the decoder is level independent ([`super::demod`]), the
//! start of a tape is the *leader lock* (≥ 256 steady half periods in the format's band,
//! which noise can't fake), and the ROMs' long leaders give the signal level, against
//! which the end of the signal is measured.
//!
//! Every stage works one sample or one edge at a time and drops what it has used (a
//! sliding window). Only the bits of the file being received are kept: each time another
//! stretch of them arrives, the format's batch parser runs again on all of them. That is
//! cheap (a tape file is at most 64 KB) and means live and batch decoding are one parser.

use std::collections::VecDeque;

use super::demod::{dbfs, EdgeDetector};
use super::pc1500::{skip_tone, Bit, RunDemod};
use super::pc1600::{Block, CycleDemod};
use super::{find_steady, issue_text, pc1600, TapeFile, TapeFormat, TapeIssue, TapeKind};

/// Level windows (RMS, peaks), seconds.
const WINDOW_SECS: f64 = 0.02;
/// Windows kept for the leader level (0.5 s).
const RECENT_WINDOWS: usize = 25;
/// The leader level is measured over this much leader after the lock.
const MEASURE_SECS: f64 = 0.3;
/// A raw peak at or above this (−1 dBFS) counts as clipping.
const CLIP: f32 = 0.89;
/// Edges kept while looking for a leader, and kept after a search that found none.
const SEARCH_EDGES: usize = 8192;
const KEEP_EDGES: usize = 512;
/// New edges between two leader searches.
const SEARCH_EVERY: usize = 128;
/// A signal this long with no leader of the format: give up.
const NO_LOCK_SECS: f64 = 15.0;
/// This much silence (no edge, or 20 dB under the leader) ends the tape signal. Shorter
/// dropouts don't: one inside the data fails its checksum, one inside a tone is harmless.
/// (A PC-1403 `PRINT#` file has no end mark: a 1 ms dropout must not end it.)
const END_SECS: f64 = 0.5;
/// PC-1600: the data block follows the header after a pause; wait this long for it.
const RESUME_SECS: f64 = 5.0;
/// "Silence" before the lock: this far above the quietest window.
const SIGNAL_OVER_FLOOR: f64 = 4.0;
/// Below this absolute RMS (−80 dBFS) nothing counts as a signal.
const MIN_SIGNAL: f64 = 1e-4;

/// The signal when the leader locked.
#[derive(Clone, Debug, PartialEq)]
pub struct Lock {
    /// Seconds from the start of the recording.
    pub time: f64,
    /// RMS level of the leader, dBFS.
    pub level_dbfs: f64,
    /// Leader over the quietest stretch before it; `None` without one (the recording
    /// started inside the leader).
    pub snr_db: Option<f64>,
    /// The leader reached −1 dBFS: the input volume is too high.
    pub clipping: bool,
    /// Measured tape speed relative to nominal.
    pub speed: f64,
}

/// How a reception ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done(TapeFile),
    Failed(String),
}

/// What the decoder is doing, for a status line.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub lock: Option<Lock>,
    pub name: Option<String>,
    pub kind: Option<TapeKind>,
    /// Payload bytes read so far (`None` before the header has been read).
    pub bytes: Option<usize>,
    /// Seconds of tape signal since the lock.
    pub seconds: f64,
    /// RMS level of the last 20 ms, dBFS.
    pub level_dbfs: f64,
}

/// The bit pipeline of one segment (a stretch of tape signal from a leader to a gap).
enum Pipe {
    /// PC-1500 and PC-1403: half periods by run length.
    Runs {
        demod: RunDemod,
        bits: Vec<Bit>,
        prev: f64,
    },
    /// PC-1600: whole cycles, edge to edge of the same direction, in both polarities.
    Cycles { phases: [Phase; 2] },
}

struct Phase {
    demod: CycleDemod,
    bits: Vec<(u8, f64)>,
    prev: Option<f64>,
}

struct Segment {
    pipe: Pipe,
    short: f64,
    start: f64,
    last_parse: f64,
}

/// One reading of the bits received so far.
enum Verdict {
    File(TapeFile),
    /// The file so far is sound but not complete.
    Pending(TapeIssue),
    /// A checksum (or another check) failed: final.
    Final(TapeIssue),
    Nothing,
}

pub struct LiveDecoder {
    format: TapeFormat,
    rate: u32,
    det: EdgeDetector,
    samples: u64,
    // Level windows.
    win_n: usize,
    win_size: usize,
    win_sq: f64,
    win_raw_peak: f32,
    win_peak: f64,
    /// The last windows: end time, RMS, filtered peak, raw peak.
    recent: VecDeque<(f64, f64, f64, f32)>,
    /// When the leader level is due to be measured (speed of the lock).
    lock_due: Option<(f64, f64)>,
    floor: f64,
    level: f64,
    signal_since: Option<f64>,
    /// Since when the signal is 20 dB under the leader.
    quiet_since: Option<f64>,
    // Edges.
    edges: VecDeque<f64>,
    edge_count: u64,
    since_search: usize,
    last_edge: f64,
    seg: Option<Segment>,
    lock: Option<Lock>,
    progress_name: Option<String>,
    progress_kind: Option<TapeKind>,
    progress_bytes: Option<usize>,
    /// PC-1600: blocks of earlier segments, per polarity.
    carried: [Vec<Block>; 2],
    resume_until: Option<f64>,
    outcome: Option<Outcome>,
}

impl LiveDecoder {
    /// A decoder for tapes of `format`, fed samples at `rate`.
    pub fn new(format: TapeFormat, rate: u32) -> Self {
        LiveDecoder {
            format,
            rate,
            det: EdgeDetector::new(rate, 0.0),
            samples: 0,
            win_n: 0,
            win_size: ((rate as f64 * WINDOW_SECS) as usize).max(1),
            win_sq: 0.0,
            win_raw_peak: 0.0,
            win_peak: 0.0,
            recent: VecDeque::new(),
            lock_due: None,
            floor: f64::INFINITY,
            level: 0.0,
            signal_since: None,
            quiet_since: None,
            edges: VecDeque::new(),
            edge_count: 0,
            since_search: 0,
            last_edge: 0.0,
            seg: None,
            lock: None,
            progress_name: None,
            progress_kind: None,
            progress_bytes: None,
            carried: [Vec::new(), Vec::new()],
            resume_until: None,
            outcome: None,
        }
    }

    pub fn format(&self) -> TapeFormat {
        self.format
    }

    fn now(&self) -> f64 {
        self.samples as f64 / self.rate as f64
    }

    /// Feed mono samples in `-1.0..=1.0`. `Some` once the reception has ended (and from
    /// then on).
    pub fn push(&mut self, samples: &[f32]) -> Option<Outcome> {
        if self.outcome.is_some() {
            return self.outcome.clone();
        }
        for &x in samples {
            self.samples += 1;
            if let Some(t) = self.det.push(x) {
                self.on_edge(t);
            }
            self.on_level(x);
            if self.outcome.is_some() {
                return self.outcome.clone();
            }
        }
        self.after_chunk();
        self.outcome.clone()
    }

    /// The input has ended (end of a file, or the user stopped): judge what is there.
    pub fn finish(&mut self) -> Option<Outcome> {
        if self.outcome.is_none() && self.seg.is_some() {
            self.end_segment();
        }
        if self.outcome.is_none() && self.resume_until.is_some() {
            self.resume_until = Some(f64::NEG_INFINITY);
            self.after_chunk();
        }
        self.outcome.clone()
    }

    pub fn progress(&self) -> Progress {
        Progress {
            lock: self.lock.clone(),
            name: self.progress_name.clone(),
            kind: self.progress_kind,
            bytes: self.progress_bytes,
            seconds: self.seg.as_ref().map_or(0.0, |s| self.now() - s.start),
            level_dbfs: dbfs(self.level),
        }
    }

    // ---- level ------------------------------------------------------------------------

    fn on_level(&mut self, x: f32) {
        let v = self.det.filtered();
        self.win_sq += v * v;
        self.win_peak = self.win_peak.max(v.abs());
        self.win_raw_peak = self.win_raw_peak.max(x.abs());
        self.win_n += 1;
        if self.win_n < self.win_size {
            return;
        }
        let rms = (self.win_sq / self.win_n as f64).sqrt();
        self.level = rms;
        if self.recent.len() == RECENT_WINDOWS {
            self.recent.pop_front();
        }
        let now = self.now();
        self.recent
            .push_back((now, rms, self.win_peak, self.win_raw_peak));
        (self.win_n, self.win_sq, self.win_peak, self.win_raw_peak) = (0, 0.0, 0.0, 0.0);
        if self.lock_due.is_some_and(|(due, _)| now >= due) {
            self.measure_lock();
        }
        if let (Some(_), Some(lock)) = (&self.seg, &self.lock) {
            let quiet = dbfs(rms) < lock.level_dbfs - 20.0;
            match (quiet, self.quiet_since) {
                (true, None) => self.quiet_since = Some(now),
                (false, Some(_)) => self.quiet_since = None,
                _ => {}
            }
        }
        if self.seg.is_none() {
            self.floor = self.floor.min(rms);
            let signal = rms > MIN_SIGNAL && rms > self.floor * SIGNAL_OVER_FLOOR;
            match (signal, self.signal_since) {
                (true, None) => self.signal_since = Some(self.now()),
                (false, Some(_)) => self.signal_since = None,
                _ => {}
            }
        }
    }

    // ---- edges ------------------------------------------------------------------------

    fn on_edge(&mut self, t: f64) {
        self.last_edge = t;
        let index = self.edge_count;
        self.edge_count += 1;
        if self.seg.is_some() {
            self.feed(t, index);
            return;
        }
        self.edges.push_back(t);
        if self.edges.len() > SEARCH_EDGES {
            self.edges.pop_front();
        }
        self.since_search += 1;
        if self.since_search >= SEARCH_EVERY {
            self.since_search = 0;
            self.search();
        }
    }

    /// Look for this format's leader among the edges kept.
    fn search(&mut self) {
        let t: Vec<f64> = self.edges.iter().copied().collect();
        let first = self.edge_count - t.len() as u64;
        let found = match self.format {
            TapeFormat::Pc1600Ce1600p => {
                // Cycles of one polarity; the batch decoder takes any steady tone here.
                let off = (first % 2) as usize;
                let even: Vec<f64> = t.iter().skip(off).step_by(2).copied().collect();
                let c: Vec<f64> = even.windows(2).map(|w| w[1] - w[0]).collect();
                find_steady(&c, 0, 256).map(|(s, short)| (off + 2 * s, short))
            }
            f => {
                let ok = f.runs().expect("a run-length format").leader_ok;
                let d: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
                let mut pos = 0;
                let mut hit = None;
                while let Some((s, short)) = find_steady(&d, pos, 256) {
                    if ok(short) {
                        hit = Some((s, short));
                        break;
                    }
                    pos = skip_tone(&d, s, short);
                }
                hit
            }
        };
        let Some((start, short)) = found else {
            while self.edges.len() > KEEP_EDGES {
                self.edges.pop_front();
            }
            return;
        };
        self.start_segment(start, short, &t, first);
    }

    fn start_segment(&mut self, start: usize, short: f64, t: &[f64], first: u64) {
        let pipe = match self.format {
            TapeFormat::Pc1600Ce1600p => Pipe::Cycles {
                phases: [0, 1].map(|_| Phase {
                    demod: CycleDemod::new(short),
                    bits: Vec::new(),
                    prev: None,
                }),
            },
            f => {
                let bit_secs = f.runs().expect("a run-length format").bit_secs;
                Pipe::Runs {
                    demod: RunDemod::new(short, bit_secs),
                    bits: Vec::new(),
                    prev: t[start],
                }
            }
        };
        let now = self.now();
        let speed = self.format.nominal_speed(short);
        if self.resume_until.is_none() {
            self.lock = None;
            self.lock_due = Some((t[start] + MEASURE_SECS, speed));
        }
        self.resume_until = None;
        self.signal_since = None;
        self.seg = Some(Segment {
            pipe,
            short,
            start: t[start],
            last_parse: now,
        });
        self.edges.clear();
        let begin = match self.format {
            TapeFormat::Pc1600Ce1600p => start,
            _ => start + 1,
        };
        for (k, &e) in t.iter().enumerate().skip(begin) {
            self.feed(e, first + k as u64);
        }
    }

    /// The leader's level, from the windows since the lock. From then on hiss is no edge:
    /// the gate goes to 2 % of the leader's peak, as in a file.
    fn measure_lock(&mut self) {
        let (Some((_, speed)), Some(seg)) = (self.lock_due.take(), &self.seg) else {
            return;
        };
        let w: Vec<_> = self
            .recent
            .iter()
            .filter(|w| w.0 > seg.start + WINDOW_SECS)
            .collect();
        if w.is_empty() {
            return;
        }
        let level = median(&w.iter().map(|w| w.1).collect::<Vec<_>>());
        let peak = median(&w.iter().map(|w| w.2).collect::<Vec<_>>());
        self.det.set_gate(peak * 0.02);
        let snr = level / self.floor;
        self.lock = Some(Lock {
            time: seg.start,
            level_dbfs: dbfs(level),
            snr_db: (self.floor.is_finite() && snr > 2.0).then(|| 20.0 * snr.log10()),
            clipping: w.iter().any(|w| w.3 >= CLIP),
            speed,
        });
    }

    /// One edge into the segment's pipeline.
    fn feed(&mut self, t: f64, index: u64) {
        let Some(seg) = self.seg.as_mut() else { return };
        match &mut seg.pipe {
            Pipe::Runs { demod, bits, prev } => {
                // A dropout: the run before it is complete, the next one starts afresh.
                if !demod.push(t - *prev, *prev, bits) {
                    demod.finish(bits);
                }
                *prev = t;
            }
            Pipe::Cycles { phases } => {
                let k = (index % 2) as usize;
                let p = &mut phases[k];
                if let Some(prev) = p.prev {
                    if let Some(b) = p.demod.push(t - prev) {
                        p.bits.push((b, prev));
                    } else {
                        // A pause (the PC-1600 pauses between header and data): the blocks
                        // so far are kept, and the next leader starts a new stream.
                        pc1600::blocks_of(&p.bits, seg.short, &mut self.carried[k]);
                        p.bits.clear();
                        p.demod = CycleDemod::new(seg.short);
                    }
                }
                p.prev = Some(t);
            }
        }
    }

    // ---- judging ------------------------------------------------------------------------

    fn after_chunk(&mut self) {
        let now = self.now();
        if let Some(seg) = &self.seg {
            let quiet = self.quiet_since.is_some_and(|q| now - q >= END_SECS);
            if quiet || now - self.last_edge > END_SECS {
                self.end_segment();
            } else if now - seg.last_parse >= (0.01 * (now - seg.start)).max(0.2) {
                self.seg.as_mut().unwrap().last_parse = now;
                match self.verdict() {
                    Verdict::File(f) if !self.waits_for_end(&f) => {
                        self.outcome = Some(Outcome::Done(f))
                    }
                    // A PC-1403 data file: `header` is its whole tape image so far.
                    Verdict::File(f) => {
                        self.note(Some(f.name.clone()), Some(f.kind), f.header.len())
                    }
                    Verdict::Final(i) => self.outcome = Some(Outcome::Failed(issue_text(&i))),
                    Verdict::Pending(i) => self.note(i.name, i.kind, i.bytes),
                    Verdict::Nothing => {}
                }
            }
        }
        if self.outcome.is_some() {
            return;
        }
        if self.resume_until.is_some_and(|u| now > u) {
            self.resume_until = None;
            let blocks = std::mem::take(&mut self.carried);
            self.outcome = Some(match judge_blocks(&blocks) {
                Verdict::File(f) => Outcome::Done(f),
                Verdict::Final(i) | Verdict::Pending(i) => Outcome::Failed(issue_text(&i)),
                Verdict::Nothing => {
                    Outcome::Failed("the tape signal ended before a file could be read".into())
                }
            });
            return;
        }
        if self.seg.is_none()
            && self.resume_until.is_none()
            && self.signal_since.is_some_and(|s| now - s > NO_LOCK_SECS)
        {
            self.outcome = Some(Outcome::Failed(format!(
                "a signal for {NO_LOCK_SECS:.0} s, but no {} tape (another computer? give it with -d)",
                self.format.describe()
            )));
        }
    }

    fn note(&mut self, name: Option<String>, kind: Option<TapeKind>, bytes: usize) {
        if name.is_some() || kind.is_some() {
            self.progress_bytes = Some(bytes);
        }
        if name.is_some() {
            self.progress_name = name;
        }
        if kind.is_some() {
            self.progress_kind = kind;
        }
    }

    /// A PC-1403 data file (`PRINT#`) has no end mark: it is complete when the signal ends.
    fn waits_for_end(&self, f: &TapeFile) -> bool {
        f.format == TapeFormat::Pc1403Ce126p && f.kind == TapeKind::Data
    }

    /// The tape signal has ended (a gap, silence or the end of the input).
    fn end_segment(&mut self) {
        self.measure_lock();
        let verdict = self.verdict();
        let seg = self.seg.take().expect("a segment");
        self.det.set_gate(0.0);
        self.quiet_since = None;
        let seconds = self.now() - seg.start;
        let data_seen = match &seg.pipe {
            Pipe::Runs { bits, .. } => bits.iter().any(|b| b.v == 0),
            Pipe::Cycles { .. } => false,
        };
        if let Pipe::Cycles { phases } = seg.pipe {
            // PC-1600: keep the blocks; the data block follows after a pause.
            for (k, p) in phases.iter().enumerate() {
                pc1600::blocks_of(&p.bits, seg.short, &mut self.carried[k]);
            }
            match judge_blocks(&self.carried) {
                Verdict::File(f) => self.outcome = Some(Outcome::Done(f)),
                Verdict::Final(i) => self.outcome = Some(Outcome::Failed(issue_text(&i))),
                Verdict::Pending(i) => {
                    self.note(i.name, i.kind, i.bytes);
                    self.resume_until = Some(self.now() + RESUME_SECS);
                }
                // Blocks, but none of them a header: a file was there and is lost.
                Verdict::Nothing if self.carried.iter().flatten().any(|b| !b.bytes.is_empty()) => {
                    self.outcome = Some(self.no_file(seconds));
                }
                Verdict::Nothing => {
                    self.carried = [Vec::new(), Vec::new()];
                    self.lock = None;
                }
            }
            return;
        }
        self.outcome = match verdict {
            Verdict::File(f) => Some(Outcome::Done(f)),
            Verdict::Final(i) => Some(Outcome::Failed(issue_text(&i))),
            Verdict::Pending(i) => Some(Outcome::Failed(format!(
                "the tape signal ended inside the file, after {seconds:.1} s ({}){}",
                issue_text(&i),
                self.level_hint()
            ))),
            Verdict::Nothing if data_seen => Some(self.no_file(seconds)),
            Verdict::Nothing => {
                self.lock = None;
                None
            }
        };
    }

    /// `seconds` of tape signal that held no readable file.
    fn no_file(&self, seconds: f64) -> Outcome {
        Outcome::Failed(format!(
            "{seconds:.1} s of {} tape signal, but no file could be read from it{}",
            self.format.describe(),
            self.level_hint()
        ))
    }

    fn level_hint(&self) -> String {
        match &self.lock {
            Some(l) => format!(
                "; leader level {:.0} dBFS{}",
                l.level_dbfs,
                l.snr_db
                    .map(|s| format!(", {s:.0} dB above the noise"))
                    .unwrap_or_default()
            ),
            None => String::new(),
        }
    }

    /// What the bits of the current segment say.
    fn verdict(&self) -> Verdict {
        let Some(seg) = &self.seg else {
            return Verdict::Nothing;
        };
        match &seg.pipe {
            Pipe::Runs { demod, bits, .. } => {
                // The run in progress, as far as it goes (never more bits than it will have).
                let mut all = bits.clone();
                demod.clone().finish(&mut all);
                let parse = self.format.runs().expect("a run-length format").parse_bits;
                let (files, issues) = parse(&all, seg.short);
                judge(files, issues)
            }
            Pipe::Cycles { phases } => {
                let mut blocks = self.carried.clone();
                for (k, p) in phases.iter().enumerate() {
                    pc1600::blocks_of(&p.bits, seg.short, &mut blocks[k]);
                }
                judge_blocks(&blocks)
            }
        }
    }
}

/// PC-1600: the better of the two polarities, as the batch decoder picks.
fn judge_blocks(blocks: &[Vec<Block>; 2]) -> Verdict {
    let v = blocks.each_ref().map(|b| {
        let (f, i) = pc1600::files_of(b);
        judge(f, i)
    });
    let rank = |v: &Verdict| match v {
        Verdict::File(_) => 3,
        Verdict::Pending(_) => 2,
        Verdict::Final(_) => 1,
        Verdict::Nothing => 0,
    };
    let [a, b] = v;
    if rank(&b) > rank(&a) {
        b
    } else {
        a
    }
}

fn judge(files: Vec<TapeFile>, issues: Vec<TapeIssue>) -> Verdict {
    if let Some(f) = files.into_iter().next() {
        return Verdict::File(f);
    }
    // A final issue anywhere settles it; else the last one may still complete.
    if let Some(i) = issues.iter().find(|i| !i.truncated) {
        return Verdict::Final(i.clone());
    }
    match issues.into_iter().last() {
        Some(i) => Verdict::Pending(i),
        None => Verdict::Nothing,
    }
}

fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[cfg(test)]
mod tests;
