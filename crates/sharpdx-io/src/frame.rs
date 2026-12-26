//! Frames over a serial line, for the Sharp Pocket Interface and the sde manager: type, id, body and a
//! CRC-16, COBS-encoded so that a 00 ends a frame and nothing else. Those in
//! `tests/fixtures/interface-frames.txt` are the ones the interface's firmware is tested with.

use std::collections::VecDeque;
use std::time::Duration;

use sharpdx::Result;

use crate::serial::Transport;

const MAX_BODY: usize = 512;
/// What an encoded frame can't exceed, its 00 not counted.
const MAX_FRAME: usize = MAX_BODY + 5 + (MAX_BODY + 5) / 254 + 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub id: u16,
    pub body: Vec<u8>,
}

/// CRC-16/CCITT-FALSE.
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF, |crc, &b| {
        (0..8).fold(crc ^ u16::from(b) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 })
    })
}

impl Frame {
    /// The frame as it is sent: COBS, then a 00.
    pub fn encode(&self) -> Vec<u8> {
        let mut raw = vec![self.kind];
        raw.extend(self.id.to_le_bytes());
        raw.extend(&self.body);
        raw.extend(crc16(&raw).to_le_bytes());

        let mut out = vec![0];
        let mut code = 0; // where the length of the block goes
        for (i, &b) in raw.iter().enumerate() {
            if b != 0 {
                out.push(b);
            }
            if b == 0 || (out.len() - code == 255 && i + 1 < raw.len()) {
                out[code] = (out.len() - code) as u8;
                code = out.len();
                out.push(0);
            }
        }
        out[code] = (out.len() - code) as u8;
        out.push(0);
        out
    }

    /// `None` for a damaged one. `wire`: without the 00.
    pub fn decode(wire: &[u8]) -> Option<Frame> {
        let mut raw = Vec::with_capacity(wire.len());
        let mut rest = wire;
        while let Some((&code, after)) = rest.split_first() {
            let block = after.get(..usize::from(code).checked_sub(1)?)?;
            raw.extend(block);
            rest = &after[block.len()..];
            if code != 255 && !rest.is_empty() {
                raw.push(0);
            }
        }
        let (data, crc) = raw.split_at(raw.len().checked_sub(2)?);
        if data.len() < 3 || data.len() > 3 + MAX_BODY || crc16(data).to_le_bytes() != crc {
            return None;
        }
        Some(Frame {
            kind: data[0],
            id: u16::from_le_bytes([data[1], data[2]]),
            body: data[3..].to_vec(),
        })
    }
}

/// Puts frames together from what arrives.
#[derive(Default)]
pub struct Reader {
    /// What has arrived of the next frame.
    partial: Vec<u8>,
    frames: VecDeque<Frame>,
}

impl Reader {
    /// The next frame, if one comes within `poll`; damaged ones are dropped.
    pub fn receive(&mut self, transport: &mut impl Transport, poll: Duration) -> Result<Option<Frame>> {
        if self.frames.is_empty() {
            for b in transport.read(poll)? {
                if b != 0 {
                    // One byte more than fits makes it invalid; the rest isn't kept.
                    if self.partial.len() <= MAX_FRAME {
                        self.partial.push(b);
                    }
                } else {
                    let wire = std::mem::take(&mut self.partial);
                    if wire.len() <= MAX_FRAME {
                        self.frames.extend(Frame::decode(&wire));
                    }
                }
            }
        }
        Ok(self.frames.pop_front())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        if s == "-" {
            return Vec::new();
        }
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn frame(kind: u8, id: u16, body: &[u8]) -> Frame {
        Frame { kind, id, body: body.to_vec() }
    }

    #[test]
    fn the_frames_of_the_firmware() {
        let mut count = 0;
        for line in include_str!("../tests/fixtures/interface-frames.txt").lines().filter(|l| !l.starts_with('#')) {
            let [kind, id, body, wire] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let f = frame(hex(kind)[0], u16::from_str_radix(id, 16).unwrap(), &hex(body));
            let wire = hex(wire);
            assert_eq!(f.encode(), wire, "{line}");
            assert!(wire.len() <= MAX_FRAME + 1);
            assert_eq!(Frame::decode(&wire[..wire.len() - 1]), Some(f), "{line}");
            count += 1;
        }
        assert!(count >= 12);
    }

    /// The copy here against the original, where both repositories are checked out.
    #[test]
    fn the_frames_are_those_of_the_hardware_repository() {
        let original = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../Sharp-Data-Exchange-Hardware/protocol/frames.txt");
        let Ok(original) = std::fs::read_to_string(original) else { return };
        let same = original.lines().eq(include_str!("../tests/fixtures/interface-frames.txt").lines());
        assert!(same, "copy protocol/frames.txt to tests/fixtures/interface-frames.txt");
    }

    #[test]
    fn damage_is_found() {
        let wire = frame(0x41, 7, &[1, 0, 2, 0, 3]).encode();
        for i in 0..wire.len() - 1 {
            for bit in 0..8 {
                let mut bad = wire.clone();
                bad[i] ^= 1 << bit;
                assert!(bad[..bad.len() - 1].split(|&b| b == 0).all(|part| Frame::decode(part).is_none()), "byte {i} bit {bit}");
            }
        }
        assert_eq!(Frame::decode(&[]), None);
    }
}
