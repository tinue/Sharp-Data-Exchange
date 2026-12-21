//! Round-trip and robustness tests: encode, distort like a real tape / sound card
//! would, decode, and require the exact payload — or a clean rejection.

use crate::Code;
use super::*;

/// Every format, each with the kinds a test file can have.
const ALL: [TapeFormat; 3] = [
    TapeFormat::Pc1500Ce150,
    TapeFormat::Pc1600Ce1600p,
    TapeFormat::Pc1403Ce126p,
];

pub(super) fn file(format: TapeFormat, kind: TapeKind, len: usize) -> TapeFile {
    let mut x = 0x1234_5678u32;
    let payload = (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    if format == TapeFormat::Pc1403Ce126p {
        return pc1403_file(kind, payload);
    }
    TapeFile {
        format,
        kind,
        name: "TEST".into(),
        load: if kind == TapeKind::Machine { 0x7C01 } else { 0 },
        entry: if kind == TapeKind::Machine { 0xFFFF } else { 0 },
        payload,
        header: Vec::new(),
        start_time: 0.0,
        end_time: 0.0,
        speed: 1.0,
    }
}

/// A PC-1403 tape file: BASIC lines of up to 80 bytes filling `bytes` (at least 5), the
/// machine code `bytes` at 8100, or a data file with `bytes` of array data.
fn pc1403_file(kind: TapeKind, bytes: Vec<u8>) -> TapeFile {
    use crate::pc1403::tape::{build, build_data, DataBlock, MachineHeader, TapeType};
    let tap = match kind {
        TapeKind::Basic => {
            let mut lines = Vec::new();
            let mut n = 1u16;
            let mut left = bytes.len().max(5);
            while left > 0 {
                // A line is 4 bytes and its body; leave at least 5 bytes for the next.
                let body = match left {
                    ..=84 => left - 4,
                    85..=88 => left - 9,
                    _ => 80,
                };
                let [h, l] = n.to_be_bytes();
                lines.extend([h, l, body as u8 + 1]);
                lines.extend(bytes.iter().cycle().take(body).map(|&b| b.max(0x20) & 0x7F));
                lines.push(0x0D);
                left -= body + 4;
                n += 1;
            }
            build(TapeType::Basic, "TEST", None, None, &lines).unwrap()
        }
        TapeKind::Machine => {
            let h = MachineHeader {
                reserved: [0; 4],
                start: 0x8100,
                length: bytes.len(),
            };
            build(TapeType::Machine, "TEST", None, Some(h), &bytes).unwrap()
        }
        _ => build_data(
            "TEST",
            &[
                DataBlock::fixed(vec![0x12; 8]),
                DataBlock::array((bytes.len() as u8, 0), 1, {
                    let mut d = bytes.clone();
                    d.push(0);
                    d
                }),
            ],
        )
        .unwrap(),
    };
    super::from_image(&tap, None).unwrap()
}

fn short_leader(rate: u32) -> EncodeOptions {
    EncodeOptions {
        sample_rate: rate,
        leader: Leader::Seconds(0.5),
    }
}

fn decode_samples(s: &[f32], rate: u32) -> DecodeReport {
    decode(&riff::write_pcm16(s, rate)).unwrap()
}

fn assert_round_trip(f: &TapeFile, s: &[f32], rate: u32, what: &str) {
    let r = decode_samples(s, rate);
    assert!(r.issues.is_empty(), "{what}: issues {:?}", r.issues);
    assert_eq!(r.files.len(), 1, "{what}: {} files", r.files.len());
    let g = &r.files[0];
    assert_eq!(
        (g.format, g.kind, &g.name),
        (f.format, f.kind, &f.name),
        "{what}"
    );
    assert_eq!(g.payload, f.payload, "{what}: payload");
    if f.format == TapeFormat::Pc1403Ce126p {
        assert_eq!(g.header, f.header, "{what}: tape image");
    }
    if f.kind == TapeKind::Machine {
        assert_eq!(
            (g.load, g.autorun()),
            (f.load, f.autorun()),
            "{what}: addresses"
        );
    }
}

#[test]
fn round_trip_sizes_all_formats() {
    for format in ALL {
        for kind in [TapeKind::Basic, TapeKind::Machine] {
            for len in [1, 79, 80, 81, 119, 120, 121, 255, 256, 257] {
                let f = file(format, kind, len);
                let s = encode_samples(std::slice::from_ref(&f), &short_leader(22050)).unwrap();
                assert_round_trip(&f, &s, 22050, &format!("{format:?} {kind:?} {len}"));
            }
        }
    }
}

#[test]
fn pc1500_reserve_and_basic_empty_program() {
    let f = file(TapeFormat::Pc1500Ce150, TapeKind::Reserve, 188);
    let s = encode_samples(std::slice::from_ref(&f), &short_leader(22050)).unwrap();
    assert_round_trip(&f, &s, 22050, "reserve");
    // An empty BASIC program is just the FF end mark on tape.
    let f = file(TapeFormat::Pc1500Ce150, TapeKind::Basic, 0);
    let s = encode_samples(std::slice::from_ref(&f), &short_leader(22050)).unwrap();
    assert_round_trip(&f, &s, 22050, "empty basic");
}

#[test]
fn several_files_on_one_tape() {
    for format in ALL {
        let name = |f: TapeFile, n: &str| match format {
            TapeFormat::Pc1403Ce126p => from_image(&to_image(&f).unwrap(), Some(n)).unwrap(),
            _ => TapeFile {
                name: n.into(),
                ..f
            },
        };
        let a = name(file(format, TapeKind::Basic, 100), "ONE");
        let b = name(file(format, TapeKind::Machine, 30), "TWO");
        let s = encode_samples(&[a.clone(), b.clone()], &short_leader(22050)).unwrap();
        let r = decode_samples(&s, 22050);
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        let names: Vec<_> = r.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["ONE", "TWO"], "{format:?}");
        assert_eq!(r.files[1].payload, b.payload);
    }
}

#[test]
fn header_fields_match_the_rom() {
    // PC-1500: as the CE-150's own CSAVE M writes it (ROM-made recording, ml80).
    let mut f = file(TapeFormat::Pc1500Ce150, TapeKind::Machine, 80);
    f.name = "ML80".into();
    let r = decode_samples(&encode_samples(&[f], &short_leader(22050)).unwrap(), 22050);
    assert_eq!(
        r.files[0].header,
        [
            0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x00, b'M', b'L', b'8', b'0', 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x7C, 0x01, 0x00, 0x4F, 0xFF,
            0xFF
        ]
    );
    // PC-1600: as the CE-1600P's CSAVE M writes it (ROM-made recording, ml257).
    let mut f = file(TapeFormat::Pc1600Ce1600p, TapeKind::Machine, 257);
    f.name = "ML257".into();
    f.load = 0xD000;
    let r = decode_samples(&encode_samples(&[f], &short_leader(22050)).unwrap(), 22050);
    let mut want = vec![0u8; 48];
    want[..6].copy_from_slice(&[0x01, b'M', b'L', b'2', b'5', b'7']);
    want[0x11..0x20].copy_from_slice(&[
        0x0D, 0x01, 0x01, 0x00, 0xD0, 0xFF, 0xFF, 0x00, 1, 1, 0, 0, 0, 0, 0xFF,
    ]);
    assert_eq!(r.files[0].header, want);
}

// ---- distortions -------------------------------------------------------------------

/// Play back `speed` times faster (linear-interpolation resampling).
fn resample(s: &[f32], speed: f64) -> Vec<f32> {
    let n = (s.len() as f64 / speed) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * speed;
            let k = x as usize;
            let f = (x - k as f64) as f32;
            let a = s[k.min(s.len() - 1)];
            let b = s[(k + 1).min(s.len() - 1)];
            a + (b - a) * f
        })
        .collect()
}

/// Wow and flutter: the playback speed swings by ±`depth` at `hz`.
fn flutter(s: &[f32], rate: u32, depth: f64, hz: f64) -> Vec<f32> {
    let mut out = Vec::with_capacity(s.len());
    let mut x = 0.0f64;
    let mut i = 0usize;
    while (x as usize) + 1 < s.len() {
        let k = x as usize;
        let f = (x - k as f64) as f32;
        out.push(s[k] + (s[k + 1] - s[k]) * f);
        i += 1;
        x += 1.0 + depth * (2.0 * std::f64::consts::PI * hz * i as f64 / rate as f64).sin();
    }
    out
}

fn noise(s: &[f32], amplitude: f32) -> Vec<f32> {
    let mut x = 0x9E37_79B9u32;
    s.iter()
        .map(|&v| {
            // Sum of 4 uniforms ≈ Gaussian.
            let mut g = 0.0f32;
            for _ in 0..4 {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                g += (x as f32 / u32::MAX as f32) - 0.5;
            }
            v + g * amplitude
        })
        .collect()
}

fn lowpass(s: &[f32], rate: u32, hz: f64) -> Vec<f32> {
    let a = (-2.0 * std::f64::consts::PI * hz / rate as f64).exp() as f32;
    let mut y = 0.0;
    s.iter()
        .map(|&v| {
            y = a * y + (1.0 - a) * v;
            y
        })
        .collect()
}

fn quantize8(s: &[f32]) -> Vec<f32> {
    s.iter()
        .map(|&v| ((v * 127.0).round() / 127.0).clamp(-1.0, 1.0))
        .collect()
}

fn distortions(s: &[f32], rate: u32) -> Vec<(&'static str, Vec<f32>)> {
    vec![
        ("15 % fast", resample(s, 1.15)),
        ("25 % fast", resample(s, 1.25)),
        ("25 % slow", resample(s, 0.75)),
        ("flutter 5 % / 6 Hz", flutter(s, rate, 0.05, 6.0)),
        ("wow 8 % / 0.5 Hz", flutter(s, rate, 0.08, 0.5)),
        ("low-pass 2.5 kHz", lowpass(s, rate, 2500.0)),
        ("15 % slow", resample(s, 0.85)),
        ("wow 3 % / 1 Hz", flutter(s, rate, 0.03, 1.0)),
        ("flutter 2 % / 12 Hz", flutter(s, rate, 0.02, 12.0)),
        ("-40 dBFS", s.iter().map(|v| v * 0.01).collect()),
        ("noise 20 dB SNR", noise(s, 0.12)),
        ("inverted", s.iter().map(|v| -v).collect()),
        ("DC offset", s.iter().map(|v| v * 0.5 + 0.3).collect()),
        ("low-pass 4 kHz", lowpass(s, rate, 4000.0)),
        (
            "8-bit",
            quantize8(&s.iter().map(|v| v * 0.3).collect::<Vec<_>>()),
        ),
        (
            "slow + flutter + noise + quiet",
            noise(&flutter(&resample(s, 0.9), rate, 0.02, 8.0), 0.01)
                .iter()
                .map(|v| v * 0.1)
                .collect(),
        ),
    ]
}

#[test]
fn survives_tape_and_sound_card_distortions() {
    let rate = 44100;
    for format in ALL {
        let f = file(format, TapeKind::Machine, 300);
        let clean = encode_samples(std::slice::from_ref(&f), &short_leader(rate)).unwrap();
        for (what, s) in distortions(&clean, rate) {
            assert_round_trip(&f, &s, rate, &format!("{format:?}, {what}"));
        }
    }
}

#[test]
fn pc1500_at_5khz_8bit() {
    let f = file(TapeFormat::Pc1500Ce150, TapeKind::Basic, 200);
    let s = encode_samples(std::slice::from_ref(&f), &short_leader(5000)).unwrap();
    assert_round_trip(&f, &quantize8(&s), 5000, "5 kHz");
}

#[test]
fn corrupted_block_is_rejected_not_misread() {
    let rate = 22050;
    for format in ALL {
        let f = file(format, TapeKind::Machine, 200);
        let mut s = encode_samples(std::slice::from_ref(&f), &short_leader(rate)).unwrap();
        // Wipe 3 ms inside the data: a dropout on the tape. (PC-1500: the data fills
        // most of the tape; PC-1600: it is the last second before the 0.5 s of silence.)
        let at = match format {
            TapeFormat::Pc1500Ce150 => s.len() / 2,
            TapeFormat::Pc1600Ce1600p | TapeFormat::Pc1403Ce126p => s.len() - rate as usize,
        };
        for v in &mut s[at..at + rate as usize * 3 / 1000] {
            *v = 0.0;
        }
        let r = decode_samples(&s, rate);
        assert!(
            r.files.is_empty(),
            "{format:?}: a damaged file must not decode"
        );
        assert_eq!(r.issues.len(), 1, "{format:?}: {:?}", r.issues);
        assert_eq!(r.issues[0].name.as_deref(), Some("TEST"));
        assert!(matches!(
            decode_files(&riff::write_pcm16(&s, rate)),
            Err(e) if e.code() == Code::TapeCorrupt
        ));
    }
}

#[test]
fn silence_and_non_tape_audio_have_no_files() {
    let rate = 22050;
    let silence = vec![0.0f32; rate as usize];
    assert!(matches!(
        decode_files(&riff::write_pcm16(&silence, rate)),
        Err(e) if e.code() == Code::TapeNoSignal
    ));
    let tone: Vec<f32> = (0..rate * 2)
        .map(|i| (i as f32 * 0.31).sin() * 0.5)
        .collect();
    let r = decode_samples(&tone, rate);
    assert!(r.files.is_empty() && r.issues.is_empty());
}

#[test]
fn leader_lengths() {
    let f = file(TapeFormat::Pc1500Ce150, TapeKind::Machine, 10);
    let len = |l| {
        let s = encode_samples(
            std::slice::from_ref(&f),
            &EncodeOptions {
                sample_rate: 8000,
                leader: l,
            },
        )
        .unwrap();
        duration(&s, 8000)
    };
    let (d, rom, long) = (
        len(Leader::Default),
        len(Leader::Rom),
        len(Leader::Seconds(20.0)),
    );
    assert!(rom - d > 5.5 && rom - d < 6.5, "default {d} rom {rom}");
    assert!((long - d - 18.0).abs() < 0.1);
    assert!(encode_samples(
        &[f],
        &EncodeOptions {
            sample_rate: 8000,
            leader: Leader::Seconds(0.0)
        }
    )
    .is_err());
}

#[test]
fn pc1403_data_file_round_trip() {
    let f = file(TapeFormat::Pc1403Ce126p, TapeKind::Data, 20);
    let s = encode_samples(std::slice::from_ref(&f), &short_leader(22050)).unwrap();
    assert_round_trip(&f, &s, 22050, "PRINT#");
}

/// The PC-1500 and the PC-1403 share the bit scheme at 2500 / 4000 Hz: each tape is
/// read by its own decoder only, even 20 % off speed toward the other.
#[test]
fn pc1500_and_pc1403_tapes_are_not_confused() {
    let rate = 44100;
    for (format, speed) in [
        (TapeFormat::Pc1500Ce150, 1.2),
        (TapeFormat::Pc1403Ce126p, 0.8),
    ] {
        let f = file(format, TapeKind::Machine, 50);
        let s = resample(
            &encode_samples(std::slice::from_ref(&f), &short_leader(rate)).unwrap(),
            speed,
        );
        let r = decode_samples(&s, rate);
        assert!(r.issues.is_empty(), "{format:?}: {:?}", r.issues);
        assert_eq!(
            r.files.iter().map(|f| f.format).collect::<Vec<_>>(),
            [format]
        );
    }
}

#[test]
fn pc1403_leader_lengths() {
    let f = file(TapeFormat::Pc1403Ce126p, TapeKind::Machine, 10);
    let len = |l| {
        duration(
            &encode_samples(
                std::slice::from_ref(&f),
                &EncodeOptions {
                    sample_rate: 16000,
                    leader: l,
                },
            )
            .unwrap(),
            16000,
        )
    };
    let (d, rom) = (len(Leader::Default), len(Leader::Rom));
    assert!((rom - d - 6.0).abs() < 0.01, "default {d} rom {rom}");
}

#[test]
fn image_round_trip() {
    // CE-158 BASIC image → tape file → image is the identity.
    let raw = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/depreciation-tokenized-ce158header.bin"
    ))
    .unwrap();
    let f = from_image(&raw, None).unwrap();
    assert_eq!(
        (f.format, f.kind, f.name.as_str()),
        (TapeFormat::Pc1500Ce150, TapeKind::Basic, "depreciation")
    );
    assert_eq!(f.payload, raw[27..]);
    let back = to_image(&f).unwrap();
    assert_eq!(back[27..], raw[27..]);
    let raw = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/depreciation-tokenized-pc1600header.bin"
    ))
    .unwrap();
    let f = from_image(&raw, Some("DEPR")).unwrap();
    assert_eq!(
        (f.format, f.name.as_str()),
        (TapeFormat::Pc1600Ce1600p, "DEPR")
    );
    assert_eq!(to_image(&f).unwrap(), raw);
}

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// A PC-1500 tape image of these tape bytes: `A`, then each byte low nibble first.
fn pc1500_image(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFA];
    for b in bytes {
        out.extend([0xF0 | b & 0x0F, 0xF0 | b >> 4]);
    }
    out
}

// The tape bytes of ROM-made recordings, read off the sound by a decoder of its own (not
// this crate's): header and checksum, the blocks and their checksums, the end byte.
const ML1_1500: &str =
    "10 11 12 13 14 15 16 17 00 4D 4C 31 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 7C 01 00 00 FF FF 03 E1  0B 00 0B  55";
const ML1_1600: &str =
    "01 4D 4C 31 00 00 00 00 00 00 00 00 00 00 00 00 00 0D 01 00 00 D0 FF FF 00 01
    01 00 00 00 00 FF 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 2C  0B 00 03";
// Calc-U `CSAVE "TEST"` of `10 PRINT "HELLO"` / `20 GOTO 10`, and the same program as the
// ROM sends it over serial (CE-158; PC-1600 `SAVE "COM1:"`).
const BAS_1500: &str =
    "10 11 12 13 14 15 16 17 01 54 45 53 54 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 40 C5 00 15 00 00 02 F7  00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D 00
    14 05 F1 92 31 30 0D FF 06 69  55";
const BAS_1500_SERIAL: &str = "01 40 43 4F 4D 54 45 53 54 00 00 00 00 00 00 00 00 00 00 00 00 40 C5
    00 14 40 DA 00 0A 0A F0 97 22 48 45 4C 4C 4F 22 0D 00 14 05 F1 92 31 30 0D";
const BAS_1600: &str =
    "02 54 45 53 54 00 00 00 00 00 00 00 00 00 00 00 00 0D 17 00 00 00 00 00 01 01
    01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 18  00 0A 0A F0 97 22
    48 45 4C 4C 4F 22 0D 00 14 07 F1 92 1F 00 0A 00 0D 00 3B";
const BAS_1600_SERIAL: &str = "FF 10 00 00 21 17 00 00 00 00 00 00 00 00 00 0F 00 0A 0A F0 97 22 48
    45 4C 4C 4F 22 0D 00 14 07 F1 92 1F 00 0A 00 0D";

fn rom_wav(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/wav/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn tape_image_is_the_recordings_bytes() {
    for (wav, image) in [
        ("ml1-1500-rom.wav", pc1500_image(&hex(ML1_1500))),
        ("ml1-1600-rom.wav", hex(ML1_1600)),
    ] {
        let files = decode_files(&rom_wav(wav)).unwrap();
        assert_eq!(to_tap(&files[0]).unwrap(), image, "{wav}");
        let back = decode_tap(&image, None).unwrap();
        assert_eq!(
            (
                back[0].kind,
                &back[0].name,
                back[0].load,
                back[0].entry,
                &back[0].payload
            ),
            (
                files[0].kind,
                &files[0].name,
                files[0].load,
                files[0].entry,
                &files[0].payload
            ),
            "{wav}"
        );
    }
}

#[test]
fn tape_image_of_what_the_rom_sends_over_serial() {
    for (serial, image) in [
        (BAS_1500_SERIAL, pc1500_image(&hex(BAS_1500))),
        (BAS_1600_SERIAL, hex(BAS_1600)),
    ] {
        // The PC-1600 serial header has no name: the tape's comes from elsewhere.
        let f = from_image(&hex(serial), Some("TEST")).unwrap();
        assert_eq!(to_tap(&f).unwrap(), image);
        let back = decode_tap(&image, None).unwrap();
        assert_eq!(to_image(&back[0]).unwrap(), to_image(&f).unwrap());
    }
}

#[test]
fn tape_image_formats_are_told_apart() {
    let p1500 = pc1500_image(&hex(BAS_1500));
    let p1600 = hex(BAS_1600);
    let p1403 = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/pc1403/wav/csave.tap"
    ))
    .unwrap();
    assert_eq!(tap_format(&p1500), Some(TapeFormat::Pc1500Ce150));
    assert_eq!(tap_format(&p1600), Some(TapeFormat::Pc1600Ce1600p));
    assert_eq!(tap_format(&p1403), Some(TapeFormat::Pc1403Ce126p));
    // Serial images, bare nibbles and a WAV are no tape images.
    for other in [
        hex(BAS_1500_SERIAL),
        hex(BAS_1600_SERIAL),
        pc1500_image(&hex(BAS_1500))
            .iter()
            .map(|b| b & 0x0F)
            .collect(),
        rom_wav("ml1-1600-rom.wav"),
    ] {
        assert_eq!(tap_format(&other), None);
    }
}

#[test]
fn tape_image_with_a_bad_checksum_is_refused() {
    let mut p1500 = pc1500_image(&hex(BAS_1500));
    p1500[90] ^= 0x01;
    let mut p1600 = hex(BAS_1600);
    p1600[55] ^= 0x10;
    for bad in [p1500, p1600] {
        let e = decode_tap(&bad, None).unwrap_err();
        assert!(e.code() == Code::TapeCorrupt, "{e}");
    }
    // Cut short: the data breaks off.
    let short = &hex(BAS_1600)[..60];
    assert!(decode_tap(short, None).is_err());
    let short = &pc1500_image(&hex(BAS_1500))[..120];
    assert!(decode_tap(short, None).is_err());
}

#[test]
fn tape_image_round_trip_all_formats_and_several_files() {
    for format in ALL {
        for (kind, len) in [(TapeKind::Basic, 200), (TapeKind::Machine, 81)] {
            let f = file(format, kind, len);
            let back = decode_tap(&to_tap(&f).unwrap(), Some("NEW")).unwrap();
            assert_eq!(back.len(), 1);
            assert_eq!(
                (back[0].kind, &back[0].payload),
                (kind, &f.payload),
                "{format:?}"
            );
            assert_eq!(back[0].name, "NEW");
        }
    }
    // The PC-1500 and PC-1600 images take files one after the other, as a tape does.
    for format in [TapeFormat::Pc1500Ce150, TapeFormat::Pc1600Ce1600p] {
        let (a, b) = (
            file(format, TapeKind::Basic, 100),
            file(format, TapeKind::Machine, 5),
        );
        let mut image = to_tap(&a).unwrap();
        image.extend(to_tap(&b).unwrap());
        let back = decode_tap(&image, None).unwrap();
        assert_eq!(
            back.iter()
                .map(|f| (f.kind, f.payload.clone()))
                .collect::<Vec<_>>(),
            [(a.kind, a.payload), (b.kind, b.payload)],
            "{format:?}"
        );
    }
}
