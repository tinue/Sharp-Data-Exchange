//! The live decoder against the batch decoder: every fixture, fed in odd chunks, at odd
//! levels, with noise, without pre-roll; and the early end on a damaged or cut tape.

use crate::Code;
use super::*;
use crate::wav::{decode, encode_samples, riff, EncodeOptions, Leader};

const FIXTURES: &[&str] = &[
    "tests/fixtures/pc1403/wav",
    "tests/fixtures/pc1403/wav/real",
    "tests/fixtures/pc1360/wav",
    "tests/fixtures/wav",
];

fn fixtures() -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = FIXTURES
        .iter()
        .flat_map(|d| std::fs::read_dir(format!("{}/{d}", env!("CARGO_MANIFEST_DIR"))).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "wav"))
        .collect();
    v.sort();
    v
}

/// Mono samples and rate of a WAV file.
fn samples(wav: &[u8]) -> (Vec<f32>, u32) {
    let pcm = riff::read(wav).unwrap();
    (pcm.samples().collect(), pcm.sample_rate)
}

/// Feed `s` in pseudo-random chunks of 1…4096 samples; the outcome and the time (s) of
/// the sample it came with.
fn run(format: TapeFormat, s: &[f32], rate: u32, seed: u32) -> (Option<Outcome>, f64, LiveDecoder) {
    let mut d = LiveDecoder::new(format, rate);
    let mut x = seed | 1;
    let mut pos = 0;
    while pos < s.len() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let n = (1 + x as usize % 4096).min(s.len() - pos);
        if let Some(o) = d.push(&s[pos..pos + n]) {
            return (Some(o), (pos + n) as f64 / rate as f64, d);
        }
        pos += n;
    }
    let o = d.finish();
    (o, s.len() as f64 / rate as f64, d)
}

fn noise(n: usize, rms: f32, seed: u32) -> Vec<f32> {
    let mut x = seed | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32 / u32::MAX as f32 - 0.5) * rms * 3.46
        })
        .collect()
}

fn same_file(a: &TapeFile, b: &TapeFile) -> bool {
    (
        a.format, a.kind, &a.name, a.load, a.entry, &a.payload, &a.header,
    ) == (
        b.format, b.kind, &b.name, b.load, b.entry, &b.payload, &b.header,
    )
}

fn expect_done(
    p: &std::path::Path,
    s: &[f32],
    rate: u32,
    want: &TapeFile,
    what: &str,
) -> (f64, LiveDecoder) {
    let (o, t, d) = run(want.format, s, rate, 0x9E37_79B9);
    match o {
        Some(Outcome::Done(f)) => assert!(same_file(&f, want), "{p:?} {what}: got {f:?}"),
        o => panic!("{p:?} {what}: {o:?}"),
    }
    (t, d)
}

/// Every fixture: the file the batch decoder finds, soon after it ends on the tape.
#[test]
fn fixtures_decode_live_like_batch() {
    for p in fixtures() {
        let wav = std::fs::read(&p).unwrap();
        let want = decode(&wav).unwrap().files.remove(0);
        let (s, rate) = samples(&wav);
        let (t, d) = expect_done(&p, &s, rate, &want, "plain");
        // PC-1403 data files end with the signal (≤ 0.5 s after the tape's end).
        assert!(
            t <= want.end_time + 1.0,
            "{p:?}: done at {t:.2} s, file ends at {:.2} s",
            want.end_time
        );
        if want.kind == TapeKind::Data {
            // No end mark: done only once the signal is gone.
            let last =
                s.iter().rposition(|x| x.abs() > peak(&s) * 0.3).unwrap() as f64 / rate as f64;
            assert!(
                t > last,
                "{p:?}: data file done at {t:.2} s, signal until {last:.2} s"
            );
        }
        let lock = d.progress().lock.expect("lock");
        // Only a recording that reaches −1 dBFS can clip (the 8-bit bin2wav fixtures do).
        assert!(!lock.clipping || peak(&s) >= CLIP, "{p:?}");
        assert!(
            (lock.speed - want.speed).abs() < 0.05,
            "{p:?}: speed {} vs {}",
            lock.speed,
            want.speed
        );
    }
}

fn peak(s: &[f32]) -> f32 {
    s.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// Level doesn't matter: −40 dB, 20 dB over full scale (clipped), noise at −60 dBFS, 5 s of noise
/// before the tape. The clipping is reported.
#[test]
fn any_level_and_noise() {
    for p in fixtures() {
        let wav = std::fs::read(&p).unwrap();
        let want = decode(&wav).unwrap().files.remove(0);
        let (s, rate) = samples(&wav);
        let quiet: Vec<f32> = s.iter().map(|x| x * 0.01).collect();
        expect_done(&p, &quiet, rate, &want, "-40 dB");
        let k = 10.0 / peak(&s);
        let loud: Vec<f32> = s.iter().map(|x| (x * k).clamp(-1.0, 1.0)).collect();
        let (_, d) = expect_done(&p, &loud, rate, &want, "clipped");
        assert!(
            d.progress().lock.unwrap().clipping,
            "{p:?}: no clipping reported"
        );
        let lead = (5 * rate) as usize;
        let mut noisy = noise(lead + s.len(), 0.001, 7);
        for (n, x) in noisy[lead..].iter_mut().zip(&s) {
            *n += x;
        }
        let (_, d) = expect_done(&p, &noisy, rate, &want, "noise");
        let lock = d.progress().lock.unwrap();
        assert!(lock.snr_db.is_some_and(|s| s > 15.0), "{p:?}: {lock:?}");
    }
}

/// The recording starts inside the leader: still a file, and no made-up SNR.
#[test]
fn no_pre_roll() {
    for p in fixtures() {
        let wav = std::fs::read(&p).unwrap();
        let want = decode(&wav).unwrap().files.remove(0);
        let (s, rate) = samples(&wav);
        let first = s.iter().position(|x| x.abs() > peak(&s) * 0.3).unwrap() + (rate / 20) as usize;
        let (_, d) = expect_done(&p, &s[first..], rate, &want, "no pre-roll");
        let lock = d.progress().lock.unwrap();
        assert!(lock.snr_db.is_none_or(|s| s > 15.0), "{p:?}: {lock:?}");
    }
}

/// Two tapes that differ in one payload byte; the first with that byte's signal taken
/// from the second: a checksum error in mid-body. ("0" and "1" last the same time on
/// PC-1500 and PC-1403 tapes, so the two line up sample for sample.)
fn damaged(format: TapeFormat) -> (Vec<f32>, u32, TapeFile) {
    let rate = 22_050;
    let a = crate::wav::tests::file(format, TapeKind::Machine, 600);
    let mut payload = a.payload.clone();
    payload[300] ^= 0x5A;
    let b = match format {
        TapeFormat::Pc1403Ce126p => {
            use crate::pc1403::tape::{build, MachineHeader, TapeType};
            let img = build(
                TapeType::Machine,
                &a.name,
                None,
                Some(MachineHeader {
                    reserved: [0; 4],
                    start: 0x8100,
                    length: payload.len(),
                }),
                &payload,
            )
            .unwrap();
            crate::wav::from_image(&img, None).unwrap()
        }
        _ => TapeFile {
            payload,
            ..a.clone()
        },
    };
    let opts = EncodeOptions {
        sample_rate: rate,
        leader: Leader::Rom,
    };
    let mut sa = encode_samples(std::slice::from_ref(&a), &opts).unwrap();
    let sb = encode_samples(std::slice::from_ref(&b), &opts).unwrap();
    assert_eq!(sa.len(), sb.len());
    let from = sa.iter().zip(&sb).position(|(x, y)| x != y).unwrap();
    let to = (from..sa.len())
        .find(|&i| sa[i..(i + 200).min(sa.len())] == sb[i..(i + 200).min(sa.len())])
        .unwrap();
    sa[from..to].copy_from_slice(&sb[from..to]);
    (sa, rate, a)
}

#[test]
fn checksum_error_ends_reception_early() {
    for format in [TapeFormat::Pc1403Ce126p, TapeFormat::Pc1500Ce150] {
        let (s, rate, _) = damaged(format);
        let end = s.len() as f64 / rate as f64;
        let (o, t, _) = run(format, &s, rate, 3);
        match o {
            Some(Outcome::Failed(m)) => assert!(m.to_string().contains("checksum"), "{format:?}: {m}"),
            o => panic!("{format:?}: {o:?}"),
        }
        // The error is in byte 300 of 600: stop well before the end.
        assert!(
            t < end - 1.0,
            "{format:?}: failed at {t:.2} s of {end:.2} s"
        );
    }
}

/// The plug pulled mid-file: an error naming the cut, not a file and not silence forever.
#[test]
fn cut_tape_fails() {
    for format in [
        TapeFormat::Pc1403Ce126p,
        TapeFormat::Pc1500Ce150,
        TapeFormat::Pc1600Ce1600p,
    ] {
        let rate = 22_050;
        let f = crate::wav::tests::file(format, TapeKind::Machine, 600);
        let mut s = encode_samples(
            &[f],
            &EncodeOptions {
                sample_rate: rate,
                leader: Leader::Rom,
            },
        )
        .unwrap();
        let cut = s.len() * 3 / 4;
        s.truncate(cut);
        s.extend(std::iter::repeat_n(0.0, 10 * rate as usize));
        let (o, t, _) = run(format, &s, rate, 5);
        match o {
            Some(Outcome::Failed(_)) => {}
            o => panic!("{format:?}: {o:?}"),
        }
        let cut = cut as f64 / rate as f64;
        assert!(
            t < cut + RESUME_SECS + 1.0,
            "{format:?}: failed only at {t:.2} s (cut at {cut:.2} s)"
        );
    }
}

/// Synthetic tapes of every kind and format, with ROM leaders.
#[test]
fn every_format_and_kind() {
    use TapeKind::*;
    for (format, kinds) in [
        (TapeFormat::Pc1500Ce150, &[Basic, Machine, Reserve][..]),
        (TapeFormat::Pc1600Ce1600p, &[Basic, Machine][..]),
        (TapeFormat::Pc1403Ce126p, &[Basic, Machine, Data][..]),
    ] {
        for &kind in kinds {
            let f = crate::wav::tests::file(format, kind, 300);
            let rate = 16_000;
            let s = encode_samples(
                std::slice::from_ref(&f),
                &EncodeOptions {
                    sample_rate: rate,
                    leader: Leader::Rom,
                },
            )
            .unwrap();
            let wav = riff::write_pcm16(&s, rate);
            let want = decode(&wav).unwrap().files.remove(0);
            let (o, _, _) = run(format, &s, rate, 11);
            match o {
                Some(Outcome::Done(g)) => assert!(same_file(&g, &want), "{format:?} {kind:?}"),
                o => panic!("{format:?} {kind:?}: {o:?}"),
            }
        }
    }
}

/// Another computer's tape: no lock, and after a while an error that says so.
#[test]
fn wrong_computer() {
    let rate = 22_050;
    let f = crate::wav::tests::file(TapeFormat::Pc1500Ce150, TapeKind::Machine, 4000);
    let s = encode_samples(
        &[f],
        &EncodeOptions {
            sample_rate: rate,
            leader: Leader::Rom,
        },
    )
    .unwrap();
    let (o, _, _) = run(TapeFormat::Pc1403Ce126p, &s, rate, 13);
    match o {
        Some(Outcome::Failed(m)) => assert_eq!(m.code(), Code::LiveNoLock),
        o => panic!("{o:?}"),
    }
}

/// A 5 ms dropout anywhere: one of the tape's files, or an error. Never a damaged or
/// shortened file (a `PRINT#` file has no end mark, so a dropout must not pass for its
/// end). On a two-file tape a dropout in the first file's header leaves the second.
#[test]
fn dropout_never_gives_a_wrong_file() {
    for p in fixtures() {
        let wav = std::fs::read(&p).unwrap();
        let all = decode(&wav).unwrap().files;
        let want = &all[0];
        let (s, rate) = samples(&wav);
        let (mut done, mut failed) = (0, 0);
        for k in 1..20 {
            let mut s = s.clone();
            let at = s.len() * k / 20;
            let n = (rate / 200) as usize;
            let end = (at + n).min(s.len());
            s[at..end].fill(0.0);
            match run(want.format, &s, rate, k as u32).0 {
                Some(Outcome::Done(f)) => {
                    assert!(
                        all.iter().any(|w| same_file(&f, w)),
                        "{p:?} dropout at {at}: {} bytes",
                        f.payload.len()
                    );
                    done += 1;
                }
                Some(Outcome::Failed(_)) => failed += 1,
                None => panic!("{p:?} dropout at {at}: no outcome"),
            }
        }
        assert!(done > 0 || failed > 0, "{p:?}");
    }
}

/// The status line's byte count: it climbs while a file comes in, never past the file.
#[test]
fn progress_counts_bytes() {
    for p in fixtures() {
        let wav = std::fs::read(&p).unwrap();
        let want = decode(&wav).unwrap().files.remove(0);
        let total = if want.format == TapeFormat::Pc1403Ce126p && want.kind == TapeKind::Data {
            want.header.len()
        } else {
            want.payload.len()
        };
        let (s, rate) = samples(&wav);
        let mut d = LiveDecoder::new(want.format, rate);
        let mut seen = Vec::new();
        for chunk in s.chunks(rate as usize / 10) {
            if d.push(chunk).is_some() {
                break;
            }
            seen.extend(d.progress().bytes);
        }
        assert!(
            seen.iter().all(|&n| n <= total),
            "{p:?}: {seen:?} of {total}"
        );
        if total >= 200 {
            let (first, last) = (
                seen.iter().position(|&n| n > 0),
                seen.last().copied().unwrap_or(0),
            );
            assert!(
                first.is_some() && last > total / 2,
                "{p:?}: {seen:?} of {total}"
            );
        }
    }
}
