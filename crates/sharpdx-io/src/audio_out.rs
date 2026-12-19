//! CLI-only: play samples through the default audio output (`put -f wav`).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sharpdx::{bail, msg, Message, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::monitor::{Event, Monitor};

/// The names of the audio outputs (`inputs`: inputs) connected now, the system default
/// marked `true`.
pub fn device_names(inputs: bool) -> Result<Vec<(String, bool)>> {
    let host = cpal::default_host();
    let default = if inputs {
        host.default_input_device()
    } else {
        host.default_output_device()
    };
    let default = default.as_ref().and_then(device_name);
    let names = devices(&host, inputs)?.filter_map(|d| device_name(&d));
    Ok(names
        .map(|n| (n.clone(), Some(&n) == default.as_ref()))
        .collect())
}

/// A device's name, as [`device_names`] lists it.
pub(crate) fn device_name(d: &cpal::Device) -> Option<String> {
    d.description().map(|d| d.name().to_string()).ok()
}

/// What a message calls the device: an audio input, or an output.
pub(crate) fn kind(inputs: bool) -> Message {
    if inputs {
        msg::audio_input()
    } else {
        msg::audio_output()
    }
}

/// The output (`inputs`: input) named `name`, as [`device_names`] lists it.
pub(crate) fn find_device(inputs: bool, name: &str) -> Result<cpal::Device> {
    let device = kind(inputs);
    devices(&cpal::default_host(), inputs)?
        .find(|d| device_name(d).as_deref() == Some(name))
        .ok_or_else(|| msg::audio_not_connected(device, name).into())
}

fn devices(host: &cpal::Host, inputs: bool) -> Result<Box<dyn Iterator<Item = cpal::Device>>> {
    Ok(if inputs {
        Box::new(
            host.input_devices()
                .map_err(msg::audio_input_list)?,
        )
    } else {
        Box::new(
            host.output_devices()
                .map_err(msg::audio_output_list)?,
        )
    })
}

/// The default output device: its name and native sample rate.
pub struct Output {
    device: cpal::Device,
    config: cpal::SupportedStreamConfig,
}

impl Output {
    /// The output named `name` (as [`device_names`] lists it), or the default output.
    pub fn open(name: Option<&str>) -> Result<Self> {
        let Some(name) = name else {
            return Self::open_default();
        };
        let device = find_device(false, name)?;
        let config = device
            .default_output_config()
            .map_err(msg::audio_output_settings)?;
        Ok(Output { device, config })
    }

    pub fn open_default() -> Result<Self> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or_else(|| {
            msg::audio_no_output()
        })?;
        let config = device
            .default_output_config()
            .map_err(msg::audio_output_settings)?;
        Ok(Output { device, config })
    }

    pub fn name(&self) -> String {
        device_name(&self.device).unwrap_or_else(|| "default output".into())
    }

    pub fn sample_rate(&self) -> u32 {
        self.config.sample_rate()
    }

    /// Play mono `samples` (at [`Self::sample_rate`]) to the end or until cancelled,
    /// reporting [`Event::Playing`] about twenty times a second. Returns the output latency
    /// (how long a sample sits in the device's buffers before it is heard).
    pub fn play(&self, samples: Vec<f32>, mon: &mut dyn Monitor) -> Result<Duration> {
        let config: StreamConfig = self.config.into();
        match self.config.sample_format() {
            SampleFormat::I8 => self.run::<i8>(config, samples, mon),
            SampleFormat::I16 => self.run::<i16>(config, samples, mon),
            SampleFormat::I32 => self.run::<i32>(config, samples, mon),
            SampleFormat::U8 => self.run::<u8>(config, samples, mon),
            SampleFormat::U16 => self.run::<u16>(config, samples, mon),
            SampleFormat::U32 => self.run::<u32>(config, samples, mon),
            SampleFormat::F32 => self.run::<f32>(config, samples, mon),
            SampleFormat::F64 => self.run::<f64>(config, samples, mon),
            f => bail!(msg::audio_output_format(f)),
        }
    }

    fn run<T>(
        &self,
        config: StreamConfig,
        samples: Vec<f32>,
        mon: &mut dyn Monitor,
    ) -> Result<Duration>
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = config.channels as usize;
        let rate = self.sample_rate() as f64;
        let total = samples.len();
        let pos = Arc::new(AtomicUsize::new(0));
        // The largest output latency seen, µs: a sample handed over in a callback is
        // heard this much later. With a server such as PulseAudio this can be seconds.
        let latency = Arc::new(AtomicU64::new(0));
        let seconds = total as f64 / rate;
        let progress = |mon: &mut dyn Monitor, done| mon.event(Event::Playing { done, seconds });
        // The messages of the device's thread.
        let failed = Arc::new(Mutex::new(Vec::<Message>::new()));
        let (p, l, f) = (pos.clone(), latency.clone(), failed.clone());
        let stream = self.device.build_output_stream(
            config,
            move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
                let ts = info.timestamp();
                let d = ts.playback.duration_since(ts.callback);
                l.fetch_max(d.as_micros() as u64, Ordering::Relaxed);
                let mut i = p.load(Ordering::Relaxed);
                for frame in out.chunks_mut(channels) {
                    let v = T::from_sample(samples.get(i).copied().unwrap_or(0.0));
                    frame.iter_mut().for_each(|s| *s = v);
                    i += 1;
                }
                p.store(i, Ordering::Relaxed);
            },
            move |e| {
                f.lock().unwrap().push(msg::audio_output_error(&e));
            },
            None,
        ).map_err(msg::system_error)?;
        stream.play().map_err(msg::system_error)?;
        // `pos` counts samples handed to the device, which runs ahead of what is heard by
        // the output latency. Stopping the stream when `pos` reaches the end would cut off
        // the tail of the tape (the last bytes and the end mark), so wait until the last
        // sample has been played, plus a margin for the device's own buffer.
        let margin = Duration::from_millis(500);
        let mut handed_over: Option<std::time::Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(50));
            mon.check_cancelled()?;
            let errors = std::mem::take(&mut *failed.lock().unwrap());
            if !errors.is_empty() {
                errors.into_iter().for_each(|e| mon.status(e));
                bail!(msg::audio_output_failed());
            }
            let i = pos.load(Ordering::Relaxed);
            let lat = Duration::from_micros(latency.load(Ordering::Relaxed));
            let heard = (i as f64 - lat.as_secs_f64() * rate).max(0.0);
            progress(mon, (heard / total.max(1) as f64).min(1.0));
            if i >= total {
                let t = *handed_over.get_or_insert_with(std::time::Instant::now);
                if t.elapsed() >= lat + margin {
                    progress(mon, 1.0);
                    return Ok(lat);
                }
            }
        }
    }
}

/// Linear-interpolation resampling (for playing a WAV at the device's rate).
pub fn resample(samples: Vec<f32>, from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples;
    }
    let step = from as f64 / to as f64;
    let n = (samples.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let k = x as usize;
            let a = samples[k.min(samples.len() - 1)];
            let b = samples[(k + 1).min(samples.len() - 1)];
            a + (b - a) * (x - k as f64) as f32
        })
        .collect()
}
