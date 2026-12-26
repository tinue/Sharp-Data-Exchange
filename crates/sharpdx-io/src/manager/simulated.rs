//! A PC-1600 with the sde manager and one RAM disk S2:, for tests: it answers as `manager.asm` does,
//! over a wire that loses and damages frames.

use std::time::Duration;

use sharpdx::Result;

use super::*;

/// What happens to one request or to its reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    RequestLost,
    RequestDamaged,
    ReplyLost,
    ReplyDamaged,
    ReplyTwice,
}

pub struct StoredFile {
    pub name: [u8; 11],
    pub attr: u8,
    pub bytes: Vec<u8>,
}

pub struct Simulated {
    pub files: Vec<StoredFile>,
    /// Of 512 bytes, on the whole disk.
    pub clusters: usize,
    /// One for each of the next frames that arrive.
    pub faults: Vec<Fault>,
    /// BREAK after so many requests.
    pub ends_after: Option<usize>,
    /// Every request carried out.
    pub asked: Vec<u8>,
    pub out: Vec<u8>,
    pub version: u8,
    pub partial: Vec<u8>,
    pub last: Option<(u16, Vec<u8>)>,
    /// The open file, its next block, and whether it is being written.
    pub open: Option<(usize, usize, bool)>,
    pub find: ([u8; 11], usize),
}

impl Default for Simulated {
    fn default() -> Self {
        Simulated {
            files: Vec::new(),
            clusters: 200,
            faults: Vec::new(),
            ends_after: None,
            asked: Vec::new(),
            out: Vec::new(),
            version: VERSION,
            partial: Vec::new(),
            last: None,
            open: None,
            find: ([b' '; 11], 0),
        }
    }
}

const STATE: [u8; 2] = [0xE0, 0];
const UNKNOWN: [u8; 2] = [0xE1, 0];

impl Simulated {
    fn ended(&self) -> bool {
        self.ends_after.is_some_and(|n| self.asked.len() >= n)
    }

    fn free(&self) -> usize {
        self.clusters - self.files.iter().map(|f| f.bytes.len().div_ceil(512)).sum::<usize>()
    }

    fn next_match(&mut self) -> Vec<u8> {
        let (pattern, from) = self.find;
        let fits = |f: &StoredFile| f.name.iter().zip(pattern).all(|(&c, p)| p == b'?' || p == c);
        let Some(i) = (from..self.files.len()).find(|&i| fits(&self.files[i])) else { return vec![1, NOT_FOUND] };
        self.find.1 = i + 1;
        let f = &self.files[i];
        let mut e = vec![0; 34];
        e[2..13].copy_from_slice(&f.name);
        e[13] = f.attr;
        e[30..34].copy_from_slice(&(f.bytes.len() as u32).to_le_bytes());
        e
    }

    fn answer(&mut self, kind: u8, body: &[u8]) -> Vec<u8> {
        self.asked.push(kind);
        let done = vec![0, 0];
        if matches!(kind, INFO | FIND | CREATE | OPEN | DELETE | ATTRIB) {
            if self.open.is_some() {
                return STATE.to_vec();
            }
            if &body[..4] != b"S2\0\0" {
                return vec![0x20, NOT_READY];
            }
        }
        let name: [u8; 11] = body.get(4..15).map_or([0; 11], |n| n.try_into().unwrap());
        let at = self.files.iter().position(|f| f.name == name);
        let protected = at.is_some_and(|i| self.files[i].attr & 1 != 0);
        let block = body.first_chunk().map(|n| usize::from(u16::from_le_bytes(*n)));
        match kind {
            HELLO => vec![0, 0, self.version, 1],
            INFO => {
                let free = (self.free() as u16).to_le_bytes();
                vec![0, 0, 0, 2, 1, free[0], free[1]]
            }
            FIND => {
                self.find = (name, 0);
                self.next_match()
            }
            NEXT => self.next_match(),
            CREATE | DELETE if protected => vec![b'H', PROTECTED],
            CREATE => {
                let i = at.unwrap_or_else(|| {
                    self.files.push(StoredFile { name, attr: PLAIN, bytes: Vec::new() });
                    self.files.len() - 1
                });
                self.files[i].bytes.clear();
                self.open = Some((i, 0, true));
                done
            }
            OPEN | DELETE | ATTRIB if at.is_none() => vec![1, NOT_FOUND],
            OPEN => {
                self.open = Some((at.unwrap(), 0, false));
                done
            }
            DELETE => {
                self.files.remove(at.unwrap());
                done
            }
            ATTRIB => {
                self.files[at.unwrap()].attr = body[15];
                done
            }
            WRITE => match self.open {
                Some((i, n, true)) if block == Some(n) && self.files[i].bytes.len() == n * BLOCK => {
                    let more = &body[2..];
                    assert!((1..=BLOCK).contains(&more.len()));
                    if n % 2 == 0 && self.free() == 0 {
                        return vec![2, FULL];
                    }
                    self.files[i].bytes.extend(more);
                    self.open = Some((i, n + 1, true));
                    done
                }
                _ => STATE.to_vec(),
            },
            READ => match self.open {
                Some((i, n, false)) if block == Some(n) => {
                    let mut data = self.files[i].bytes[n * BLOCK..].to_vec();
                    data.resize(BLOCK, 0);
                    self.open = Some((i, n + 1, false));
                    [done, data].concat()
                }
                _ => STATE.to_vec(),
            },
            CLOSE => match self.open {
                Some((i, _, true)) if body != (self.files[i].bytes.len() as u32).to_le_bytes() => STATE.to_vec(),
                Some(_) => {
                    self.open = None;
                    done
                }
                None => STATE.to_vec(),
            },
            ABORT => {
                if let Some((i, _, true)) = self.open.take() {
                    self.files.remove(i);
                }
                done
            }
            BYE => {
                self.ends_after = Some(0);
                done
            }
            _ => UNKNOWN.to_vec(),
        }
    }

    fn take(&mut self, mut wire: Vec<u8>) {
        if self.ended() {
            return;
        }
        let fault = self.faults.pop();
        match fault {
            Some(Fault::RequestLost) => return,
            Some(Fault::RequestDamaged) => wire[1] ^= 0x10,
            _ => {}
        }
        let Some(f) = Frame::decode(&wire) else { return };
        if self.last.as_ref().is_none_or(|(id, _)| *id != f.id) {
            let body = self.answer(f.kind, &f.body);
            self.last = Some((f.id, Frame { kind: f.kind | REPLY, id: f.id, body }.encode()));
        }
        let mut reply = self.last.clone().unwrap().1;
        match fault {
            Some(Fault::ReplyLost) => return,
            Some(Fault::ReplyDamaged) => reply[1] ^= 0x10,
            Some(Fault::ReplyTwice) => self.out.extend(&reply),
            _ => {}
        }
        self.out.extend(reply);
        if f.kind != BYE && self.ended() {
            self.out = Frame { kind: END, id: 0, body: vec![] }.encode();
        }
    }
}

impl Transport for Simulated {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        for &b in bytes {
            if b != 0 {
                self.partial.push(b);
            } else {
                let wire = std::mem::take(&mut self.partial);
                self.take(wire);
            }
        }
        Ok(bytes.len())
    }

    fn read(&mut self, _: Duration) -> Result<Vec<u8>> {
        if self.out.is_empty() && self.asked.is_empty() && !self.ended() {
            // It says so until it is asked something; then nothing comes for a while.
            self.asked.push(READY);
            return Ok(Frame { kind: READY, id: 0, body: vec![self.version, 1] }.encode());
        }
        Ok(std::mem::take(&mut self.out))
    }

    fn queued(&mut self) -> usize {
        0
    }

    fn drain(&mut self, _: Duration, _: &dyn Fn() -> bool) -> usize {
        0
    }
}
