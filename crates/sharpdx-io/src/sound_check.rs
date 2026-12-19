//! Whether an audio device is the right one: a tone for an output, the level of an input.

use sharpdx::Result;

use crate::audio_in::Input;
use crate::audio_out::Output;
use crate::monitor::{Event, Monitor};

const TONE_HZ: f32 = 1000.0;
const TONE_SECONDS: f32 = 1.5;
/// As loud as a listener can stand, not as loud as a tape.
const TONE_PEAK: f32 = 0.25;

/// Play a short tone through the output named `name`, or the system default.
pub fn play_tone(name: Option<&str>, mon: &mut dyn Monitor) -> Result<()> {
    let out = Output::open(name)?;
    out.play(tone(out.sample_rate()), mon)?;
    Ok(())
}

/// The tone, faded in and out over 20 ms so that it doesn't click.
fn tone(rate: u32) -> Vec<f32> {
    let rate = rate as f32;
    let n = (rate * TONE_SECONDS) as usize;
    let fade = rate * 0.02;
    (0..n)
        .map(|i| {
            let edge = (i.min(n - 1 - i) as f32 / fade).min(1.0);
            TONE_PEAK * edge * (std::f32::consts::TAU * TONE_HZ * (i as f32 / rate)).sin()
        })
        .collect()
}

/// Report the level of the input named `name`, or the system default, ten times a second until
/// cancelled. Nothing is kept.
pub fn watch_level(name: Option<&str>, mon: &mut dyn Monitor) -> Result<()> {
    let input = Input::open(name)?;
    let mut meter = LevelMeter::new(input.sample_rate());
    input.record(mon, |samples, mon| {
        meter.feed(samples, |dbfs| mon.event(Event::Level { dbfs }));
        true
    })
}

/// The RMS level of each tenth of a second, in dBFS.
struct LevelMeter {
    window: usize,
    n: usize,
    squares: f64,
}

impl LevelMeter {
    fn new(rate: u32) -> Self {
        LevelMeter { window: (rate as usize / 10).max(1), n: 0, squares: 0.0 }
    }

    fn feed(&mut self, samples: &[f32], mut level: impl FnMut(f64)) {
        for &s in samples {
            self.squares += f64::from(s) * f64::from(s);
            self.n += 1;
            if self.n == self.window {
                level(10.0 * (self.squares / self.n as f64).log10());
                (self.n, self.squares) = (0, 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_of_the_tone() {
        let mut m = LevelMeter::new(48_000);
        let mut levels = Vec::new();
        // In pieces, as a device delivers them.
        for part in tone(48_000).chunks(441) {
            m.feed(part, |l| levels.push(l));
        }
        assert_eq!(levels.len(), 15);
        // A peak of 0.25 is -12.04 dBFS, its RMS 3.01 dB less.
        assert!((levels[7] + 15.05).abs() < 0.05, "{levels:?}");
        m.feed(&[0.0; 4800], |l| levels.push(l));
        assert_eq!(levels[15], f64::NEG_INFINITY);
    }
}
