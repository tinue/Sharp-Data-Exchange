//! CLI-only: record from an audio input (`get` from a cassette interface).
//!
//! Samples arrive on cpal's audio thread and are handed to the caller's thread through a
//! channel, as mono `f32`: the loudest channel (the cassette interface's plug may feed
//! only one side of a stereo input). No gain: the tape decoder doesn't need any.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::monitor::Monitor;
use crate::audio_out::{device_name, find_device};

/// An audio input: its device and native configuration.
pub struct Input {
    device: cpal::Device,
    config: cpal::SupportedStreamConfig,
}

impl Input {
    /// The input named `name` (as [`crate::audio_out::device_names`] lists it), or the
    /// system's default input.
    pub fn open(name: Option<&str>) -> Result<Self> {
        let device = match name {
            Some(name) => find_device(true, name)?,
            None => cpal::default_host()
                .default_input_device()
                .ok_or_else(|| anyhow!("no audio input device found"))?,
        };
        let config = device
            .default_input_config()
            .context("cannot query the audio input")?;
        Ok(Input { device, config })
    }

    pub fn name(&self) -> String {
        device_name(&self.device).unwrap_or_else(|| "default input".into())
    }

    pub fn sample_rate(&self) -> u32 {
        self.config.sample_rate()
    }

    /// Record until `on_chunk` returns `false` or `mon` cancels. It gets mono samples at
    /// [`Self::sample_rate`] as they arrive, and an empty slice about ten times a second
    /// when none do (so a status line can still be redrawn).
    pub fn record(
        &self,
        mon: &mut dyn Monitor,
        on_chunk: impl FnMut(&[f32], &mut dyn Monitor) -> bool,
    ) -> Result<()> {
        let config: StreamConfig = self.config.into();
        match self.config.sample_format() {
            SampleFormat::I8 => self.run::<i8>(config, mon, on_chunk),
            SampleFormat::I16 => self.run::<i16>(config, mon, on_chunk),
            SampleFormat::I32 => self.run::<i32>(config, mon, on_chunk),
            SampleFormat::U8 => self.run::<u8>(config, mon, on_chunk),
            SampleFormat::U16 => self.run::<u16>(config, mon, on_chunk),
            SampleFormat::U32 => self.run::<u32>(config, mon, on_chunk),
            SampleFormat::F32 => self.run::<f32>(config, mon, on_chunk),
            SampleFormat::F64 => self.run::<f64>(config, mon, on_chunk),
            f => bail!("unsupported audio input sample format {f}"),
        }
    }

    fn run<T>(
        &self,
        config: StreamConfig,
        mon: &mut dyn Monitor,
        mut on_chunk: impl FnMut(&[f32], &mut dyn Monitor) -> bool,
    ) -> Result<()>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let channels = (config.channels as usize).max(1);
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        // The messages of the device's thread.
        let failed = Arc::new(Mutex::new(Vec::<String>::new()));
        let f = failed.clone();
        let stream = self.device.build_input_stream(
            config,
            move |data: &[T], _| {
                // The receiver is gone once recording has stopped: nothing to do then.
                let _ = tx.send(data.iter().map(|&s| s.to_sample::<f32>()).collect());
            },
            move |e| {
                f.lock().unwrap().push(format!("audio input error: {e}"));
            },
            None,
        )?;
        stream.play()?;
        let mut mix = Downmix::new(channels);
        loop {
            mon.check_cancelled()?;
            let errors = std::mem::take(&mut *failed.lock().unwrap());
            if !errors.is_empty() {
                errors.into_iter().for_each(|e| mon.status(e));
                bail!("the audio input failed while recording");
            }
            let more = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(frames) => on_chunk(&mix.mono(frames), mon),
                Err(mpsc::RecvTimeoutError::Timeout) => on_chunk(&[], mon),
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!("the audio input stopped"),
            };
            if !more {
                return Ok(());
            }
        }
    }
}

/// Interleaved frames → the loudest channel. The choice changes only when another
/// channel is clearly (6 dB) louder for a while, so it doesn't flip on noise.
struct Downmix {
    channels: usize,
    power: Vec<f64>,
    pick: usize,
}

impl Downmix {
    fn new(channels: usize) -> Self {
        Downmix {
            channels,
            power: vec![0.0; channels],
            pick: 0,
        }
    }

    fn mono(&mut self, frames: Vec<f32>) -> Vec<f32> {
        if self.channels == 1 {
            return frames;
        }
        for frame in frames.chunks_exact(self.channels) {
            for (p, &s) in self.power.iter_mut().zip(frame) {
                *p = *p * 0.9999 + (s as f64) * (s as f64) * 0.0001;
            }
        }
        let (best, &loudest) = self
            .power
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap_or((0, &0.0));
        if loudest > self.power[self.pick] * 4.0 {
            self.pick = best;
        }
        frames
            .chunks_exact(self.channels)
            .map(|f| f[self.pick])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Downmix;

    #[test]
    fn takes_the_loud_channel() {
        let mut m = Downmix::new(2);
        // Left silent, right a tone.
        let frames: Vec<f32> = (0..20_000)
            .flat_map(|i| [0.0, if i % 2 == 0 { 0.1 } else { -0.1 }])
            .collect();
        let out = m.mono(frames);
        assert_eq!(out.len(), 20_000);
        assert!(out[10_000..].iter().all(|x| x.abs() == 0.1));
    }
}
