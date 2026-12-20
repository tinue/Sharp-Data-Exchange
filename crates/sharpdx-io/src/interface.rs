//! The Sharp Pocket Interface: a device between a pocket computer's 11-pin port and USB.
//! Its protocol is §6 of the Specification in Sharp-Data-Exchange-Hardware; the frames in
//! `tests/fixtures/interface-frames.txt` are the ones its firmware is tested with.

use std::time::{Duration, Instant};

use sharpdx::ce126p::Printer;
use sharpdx::{bail, msg, Result};

use crate::monitor::Monitor;
use crate::serial::{interface_ports, RealSerial, Transport};

/// The version of the protocol spoken here.
const PROTOCOL: u8 = 1;
const MAX_BODY: usize = 512;
/// What an encoded frame can't exceed, its 00 not counted.
const MAX_FRAME: usize = MAX_BODY + 5 + (MAX_BODY + 5) / 254 + 1;
const ANSWER_TIME: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(50);

const HELLO: u8 = 0x01;
const LISTEN: u8 = 0x03;
const PRINT: u8 = 0x40;
/// Added to a request's type in its reply.
const REPLY: u8 = 0x80;
/// `LISTEN`: what the pocket computer prints.
const LISTEN_PRINTER: u8 = 0x01;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Frame {
    kind: u8,
    id: u16,
    body: Vec<u8>,
}

/// CRC-16/CCITT-FALSE.
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF, |crc, &b| {
        (0..8).fold(crc ^ u16::from(b) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 })
    })
}

impl Frame {
    /// The frame as it is sent: COBS, then a 00.
    fn encode(&self) -> Vec<u8> {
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
    fn decode(wire: &[u8]) -> Option<Frame> {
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

/// A connection to the device.
struct Interface<T> {
    transport: T,
    /// What has arrived of the next frame.
    partial: Vec<u8>,
    frames: std::collections::VecDeque<Frame>,
    next_id: u16,
}

impl<T: Transport> Interface<T> {
    fn new(transport: T) -> Self {
        Interface { transport, partial: Vec::new(), frames: Default::default(), next_id: 1 }
    }

    /// The next frame, if one comes within a short time.
    fn receive(&mut self) -> Result<Option<Frame>> {
        if self.frames.is_empty() {
            for b in self.transport.read(POLL)? {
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

    /// Send a request; its answer after the status. `None`: no answer in time. Events that
    /// come before it are dropped: none come before `LISTEN` is answered.
    fn request(&mut self, kind: u8, body: &[u8], mon: &dyn Monitor) -> Result<Option<Vec<u8>>> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let wire = Frame { kind, id, body: body.to_vec() }.encode();
        let deadline = Instant::now() + ANSWER_TIME;
        let mut sent = 0;
        while Instant::now() < deadline {
            mon.check_cancelled()?;
            if sent < wire.len() {
                sent += self.transport.write(&wire[sent..])?;
                continue;
            }
            match self.receive()? {
                Some(f) if f.kind == kind | REPLY && f.id == id => {
                    return match f.body.split_first() {
                        Some((0, data)) => Ok(Some(data.to_vec())),
                        Some((&status, _)) => bail!(msg::interface_refused(status)),
                        None => Ok(None),
                    }
                }
                _ => {}
            }
        }
        Ok(None)
    }

    /// Start afresh; the version of the firmware.
    fn hello(&mut self, port: &str, mon: &dyn Monitor) -> Result<String> {
        // Ends what an earlier program may have left half sent.
        while self.transport.write(&[0])? == 0 {
            mon.check_cancelled()?;
        }
        let Some(answer) = self.request(HELLO, &[PROTOCOL], mon)? else {
            bail!(msg::interface_no_answer(port));
        };
        let &[protocol, major, minor, patch, ..] = &answer[..] else {
            bail!(msg::interface_no_answer(port));
        };
        if protocol > PROTOCOL {
            bail!(msg::interface_newer(protocol, PROTOCOL));
        }
        Ok(format!("{major}.{minor}.{patch}"))
    }

    /// Give `line` each line the pocket computer prints, until it returns `false` or `mon`
    /// cancels.
    fn print(&mut self, port: &str, line: &mut dyn FnMut(&str) -> bool, mon: &mut dyn Monitor) -> Result<()> {
        let firmware = self.hello(port, mon)?;
        if self.request(LISTEN, &[LISTEN_PRINTER], mon)?.is_none() {
            bail!(msg::interface_no_answer(port));
        }
        mon.status(msg::printer_listening(port, firmware));
        let mut printer = Printer::default();
        while !mon.cancelled() {
            let Some(Frame { kind: PRINT, body, .. }) = self.receive()? else {
                continue;
            };
            let Some((dropped, codes)) = body.split_first_chunk::<4>() else {
                continue;
            };
            let dropped = u32::from_le_bytes(*dropped);
            if dropped > 0 {
                mon.warn(msg::printer_dropped(dropped));
            }
            for text in codes.iter().filter_map(|&c| printer.print(c)) {
                if !line(&text) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

/// The port of the interface: the one `typed` names, else the only one plugged in.
fn choose(typed: Option<&str>, plugged: &[String]) -> Result<String> {
    match (typed, plugged) {
        (_, []) => bail!(msg::interface_none()),
        (Some(t), _) => match crate::link::match_name(t, plugged) {
            Ok(one) => Ok(one.clone()),
            Err(_) => bail!(msg::interface_no_match(t, plugged.to_vec())),
        },
        (None, [one]) => Ok(one.clone()),
        (None, _) => bail!(msg::interface_several(plugged.to_vec())),
    }
}

/// What the pocket computer prints, line by line, until `line` returns `false` or `mon`
/// cancels. `port`: the interface's serial port or a part of its name, needed only with
/// several plugged in.
pub fn print(port: Option<&str>, line: &mut dyn FnMut(&str) -> bool, mon: &mut dyn Monitor) -> Result<()> {
    let port = choose(port, &interface_ports()?)?;
    Interface::new(RealSerial::open_interface(&port)?).print(&port, line, mon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Event;
    use crate::serial::FakeSerial;
    use sharpdx::Code;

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

    /// Cancels once it has been asked a number of times; keeps what it is told.
    struct Told(std::cell::Cell<u32>, Vec<Code>);
    impl Monitor for Told {
        fn event(&mut self, e: Event) {
            match e {
                Event::Status(m) | Event::Warning(m) => self.1.push(m.code()),
                other => panic!("{other:?}"),
            }
        }
        fn cancelled(&self) -> bool {
            self.0.set(self.0.get().saturating_sub(1));
            self.0.get() == 0
        }
    }

    const HELLO_ANSWER: [u8; 15] = [0, 1, 0, 1, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8];

    fn run(incoming: &[Frame]) -> (Result<()>, Vec<String>, Vec<Code>, Vec<u8>) {
        let mut serial = FakeSerial::new();
        // A half frame of an earlier connection, then frames cut anywhere.
        let mut bytes = vec![0x55, 0x66, 0];
        incoming.iter().for_each(|f| bytes.extend(f.encode()));
        bytes.chunks(7).for_each(|c| serial.push_incoming(c));
        let mut device = Interface::new(serial);
        let (mut lines, mut told) = (Vec::new(), Told(200.into(), Vec::new()));
        let mut line = |l: &str| {
            lines.push(l.to_string());
            l != "ENDE"
        };
        let result = device.print("port", &mut line, &mut told);
        (result, lines, told.1, device.transport.written)
    }

    #[test]
    fn what_the_sharp_prints() {
        let (result, lines, told, written) = run(&[
            frame(0x81, 1, &HELLO_ANSWER),
            frame(0x83, 2, &[0]),
            frame(PRINT, 0, b"\x88\x13\0\0LAST\x0D"),
            frame(0x42, 1, &[1, 2, 3]), // an event not asked for
            frame(PRINT, 2, b"\0\0\0\0\x0FHE"),
            frame(PRINT, 3, b"\0\0\0\0LL\x30 \xF0  \x0D\x0E"),
            frame(PRINT, 4, b"\0\0\0\0ENDE\x0DMEHR\x0D"),
        ]);
        result.unwrap();
        assert_eq!(lines, ["LAST", "HELLO 0", "ENDE"]);
        assert_eq!(told, [msg::printer_listening("", "").code(), msg::printer_dropped(1u32).code()]);
        let mut expected = vec![0];
        expected.extend(frame(HELLO, 1, &[1]).encode());
        expected.extend(frame(LISTEN, 2, &[1]).encode());
        assert_eq!(written, expected);
    }

    #[test]
    fn a_device_that_does_not_fit() {
        let failed = |f: &[Frame]| run(f).0.unwrap_err().code();
        let mut newer = HELLO_ANSWER;
        newer[1] = 2;
        assert_eq!(failed(&[frame(0x81, 1, &newer)]), msg::interface_newer(2u8, 1u8).code());
        assert_eq!(failed(&[frame(0x81, 1, &[0x19])]), msg::interface_refused(0x19u8).code());
        assert_eq!(failed(&[frame(0x81, 1, &[0, 1])]), msg::interface_no_answer("").code());
    }

    #[test]
    fn the_port() {
        let ports = |n: usize| ["/dev/cu.usbmodem1", "/dev/cu.usbmodem2"][..n].iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(choose(None, &ports(1)).unwrap(), "/dev/cu.usbmodem1");
        assert_eq!(choose(Some("modem2"), &ports(2)).unwrap(), "/dev/cu.usbmodem2");
        let code = |t, n| choose(t, &ports(n)).unwrap_err().code();
        assert_eq!(code(None, 0), msg::interface_none().code());
        assert_eq!(code(Some("COM3"), 0), msg::interface_none().code());
        assert_eq!(code(None, 2), msg::interface_several(Vec::<String>::new()).code());
        assert_eq!(code(Some("COM3"), 2), msg::interface_no_match("", Vec::<String>::new()).code());
    }
}
