//! Tape images (`.tap`): the bytes a tape carries, without the sound — PocketTools'
//! format (`bin2wav --type=tap`, `wav2bin`), for all three tape formats.
//!
//! * PC-1500: one byte per nibble, `F0` + the nibble, in the order the tape has them
//!   (the low nibble of a byte first): the ident nibble `A`, the header and its
//!   checksum, the blocks and their checksums, the `55` end byte. Leader, start and stop
//!   bits and the pauses are not in the image.
//! * PC-1600: the bytes as they are: the 48-byte header and its checksum, the data and
//!   its checksum. Leaders, sync, start bits and the closing "1"s are not in it.
//! * PC-1403: ID, name, data, checksums and the end marks ([`super::pc1403`]).
//!
//! An image is read by the tape's own reader, so it is checked as a recording is: every
//! checksum must match.

use super::{issue_text, pc1403, pc1500, pc1600, TapeError, TapeFile, TapeFormat, TapeIssue};

/// The tape format of a tape image, from its content; `None` when `raw` isn't one.
pub fn tap_format(raw: &[u8]) -> Option<TapeFormat> {
    if crate::pc1403::tape::looks_like_tape(raw) {
        Some(TapeFormat::Pc1403Ce126p)
    } else if is_pc1500_image(raw) {
        Some(TapeFormat::Pc1500Ce150)
    } else if is_pc1600_image(raw) {
        Some(TapeFormat::Pc1600Ce1600p)
    } else {
        None
    }
}

/// The ident nibble, then the first two header bytes (`10`, `11`), every byte a nibble.
fn is_pc1500_image(raw: &[u8]) -> bool {
    raw.starts_with(&[0xFA, 0xF0, 0xF1, 0xF1, 0xF1]) && raw.iter().all(|&b| b >= 0xF0)
}

/// A PC-1600 header with its checksum: a known type, `0D` after the name.
fn is_pc1600_image(raw: &[u8]) -> bool {
    let n = 48;
    raw.len() >= n + 2
        && [1, 2, 4, 8].contains(&raw[0])
        && raw[0x11] == 0x0D
        && raw[..n].iter().map(|b| b.count_ones() as u16).sum::<u16>()
            == u16::from_be_bytes([raw[n], raw[n + 1]])
}

/// Every file of a tape image. An error unless `raw` is a tape image whose every file
/// passes its checksums; the files of a PC-1500 or PC-1600 image follow each other as on
/// tape. `name` renames the file of a single-file image.
pub fn decode_tap(raw: &[u8], name: Option<&str>) -> Result<Vec<TapeFile>, TapeError> {
    let format =
        tap_format(raw).ok_or_else(|| TapeError::Unsupported("not a tape image".into()))?;
    let (mut files, issues): (Vec<TapeFile>, Vec<TapeIssue>) = match format {
        TapeFormat::Pc1403Ce126p => {
            let name = name.map(|n| crate::pc1403::tape_name(Some(n)));
            return Ok(vec![pc1403::from_tap(raw, name.as_deref())?]);
        }
        TapeFormat::Pc1500Ce150 => {
            let nibbles: Vec<u8> = raw.iter().map(|b| b & 0x0F).collect();
            pc1500::parse_nibbles(&nibbles)
        }
        TapeFormat::Pc1600Ce1600p => pc1600::parse_image(raw),
    };
    let bad = |m: String| TapeError::Corrupt(format!("{} tape image: {m}", format.describe()));
    if let Some(i) = issues.first() {
        return Err(bad(issue_text(i)));
    }
    if files.is_empty() {
        return Err(bad("no file in it".into()));
    }
    if let (Some(n), [f]) = (name, files.as_mut_slice()) {
        f.name = n.to_string();
    }
    Ok(files)
}

/// The tape image of `f`: the bytes its tape carries.
pub fn to_tap(f: &TapeFile) -> Result<Vec<u8>, TapeError> {
    match f.format {
        TapeFormat::Pc1403Ce126p => Ok(f.header.clone()),
        TapeFormat::Pc1600Ce1600p => pc1600::tape_bytes(f),
        TapeFormat::Pc1500Ce150 => {
            let mut out = Vec::new();
            for step in pc1500::steps(f)? {
                match step {
                    pc1500::Step::Nibble(n) => out.push(0xF0 | n),
                    pc1500::Step::Byte(b) => out.extend([0xF0 | b & 0x0F, 0xF0 | b >> 4]),
                    pc1500::Step::Pause => {}
                }
            }
            Ok(out)
        }
    }
}

/// A recording: a WAV, or a PC-1500 or PC-1600 tape image. Both are converted, put and
/// described as the files on a tape. (A PC-1403 tape image is a file of its own kind:
/// it is what the PC-1403 saves, the way a header file is for the others.)
pub fn is_recording(data: &[u8]) -> bool {
    super::is_wav(data)
        || matches!(
            tap_format(data),
            Some(TapeFormat::Pc1500Ce150 | TapeFormat::Pc1600Ce1600p)
        )
}

/// The files of a recording ([`is_recording`]); an error unless one passed its checks.
pub fn recorded_files(data: &[u8]) -> Result<Vec<TapeFile>, TapeError> {
    if super::is_wav(data) {
        super::decode_files(data)
    } else {
        decode_tap(data, None)
    }
}
