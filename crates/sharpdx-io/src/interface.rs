//! The Sharp Pocket Interface: a device between a pocket computer's 11-pin port and USB.
//! Its protocol is §6 of the Specification in Sharp-Data-Exchange-Hardware; the frames in
//! `tests/fixtures/interface-frames.txt` are the ones its firmware is tested with.

use std::rc::Rc;
use std::time::{Duration, Instant};

use sharpdx::ce126p::Printer;
use sharpdx::diskfs::FileName;
use sharpdx::{bail, msg, Result};

use crate::link::interface_port;
use crate::monitor::Monitor;
use crate::serial::{interface_ports, RealSerial, Transport};
use crate::serve::{Direction, Disk, Server};

/// The version of the protocol spoken here.
const PROTOCOL: u8 = 1;
const MAX_BODY: usize = 512;
/// What an encoded frame can't exceed, its 00 not counted.
const MAX_FRAME: usize = MAX_BODY + 5 + (MAX_BODY + 5) / 254 + 1;
const ANSWER_TIME: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(50);

/// For `SERVE` and `DRIVES`: the interface ends the pocket computer's command first.
const ORDER_TIME: Duration = Duration::from_secs(15);
/// After so long without a word the interface is asked whether it is still there.
const SILENCE: Duration = Duration::from_secs(3);
/// A `put` or `get` is over once the interface has asked for nothing for so long: the pocket
/// computer still takes the last bytes after they are read here.
const QUIET: Duration = Duration::from_millis(1500);

const HELLO: u8 = 0x01;
const SERVE: u8 = 0x02;
const LISTEN: u8 = 0x03;
const DRIVES: u8 = 0x05;
const PRINT: u8 = 0x40;
/// Added to a request's type in its reply.
const REPLY: u8 = 0x80;
/// `LISTEN`: what the pocket computer prints.
const LISTEN_PRINTER: u8 = 0x01;

/// Public for the tests of the C library, which play the interface.
#[doc(hidden)]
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

/// What `HELLO` says of the device.
struct Device {
    firmware: String,
    /// It has a drive whose files this program serves.
    drive: bool,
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

    /// Start afresh.
    fn hello(&mut self, port: &str, mon: &dyn Monitor) -> Result<Device> {
        // Ends what an earlier program may have left half sent.
        while self.transport.write(&[0])? == 0 {
            mon.check_cancelled()?;
        }
        let Some(answer) = self.request(HELLO, &[PROTOCOL], mon)? else {
            bail!(msg::interface_no_answer(port));
        };
        let &[protocol, major, minor, patch, _, stores, ..] = &answer[..] else {
            bail!(msg::interface_no_answer(port));
        };
        if protocol > PROTOCOL {
            bail!(msg::interface_newer(protocol, PROTOCOL));
        }
        Ok(Device { firmware: format!("{major}.{minor}.{patch}"), drive: stores & 1 != 0 })
    }

    /// Give `line` each line the pocket computer prints, until it returns `false` or `mon`
    /// cancels.
    fn print(&mut self, port: &str, line: &mut dyn FnMut(&str) -> bool, mon: &mut dyn Monitor) -> Result<()> {
        let firmware = self.hello(port, mon)?.firmware;
        if self.request(LISTEN, &[LISTEN_PRINTER], mon)?.is_none() {
            bail!(msg::interface_no_answer(port));
        }
        mon.status(msg::printer_listening(port, firmware));
        let mut printer = Printer::default();
        while !mon.cancelled() {
            let Some(Frame { kind: PRINT, body, .. }) = self.receive()? else {
                continue;
            };
            if !print_codes(&mut printer, &body, line, mon) {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// The lines that a `PRINT` completes; `false` once `line` returns it.
fn print_codes(printer: &mut Printer, body: &[u8], line: &mut dyn FnMut(&str) -> bool, mon: &mut dyn Monitor) -> bool {
    let Some((dropped, codes)) = body.split_first_chunk::<4>() else { return true };
    let dropped = u32::from_le_bytes(*dropped);
    if dropped > 0 {
        mon.warn(msg::printer_dropped(dropped));
    }
    codes.iter().filter_map(|&c| printer.print(c)).all(|text| line(&text))
}

const LETTERS: [&str; 2] = ["X:", "Y:"];

/// The program's side while it serves disks.
struct Session<'a, T> {
    device: Interface<T>,
    server: Server,
    printer: Printer,
    line: &'a mut dyn FnMut(&str) -> bool,
    mon: &'a mut dyn Monitor,
    /// When something last came.
    heard: Instant,
    /// Nobody takes the printed lines any more.
    ended: bool,
    /// `LISTEN`: 0 leaves what is printed in the interface, for `sde printer`.
    events: u8,
}

impl<T: Transport> Session<'_, T> {
    fn send(&mut self, kind: u8, id: u16, body: Vec<u8>) -> Result<()> {
        let wire = Frame { kind, id, body }.encode();
        let (mut sent, mut since) = (0, Instant::now());
        while sent < wire.len() {
            match self.device.transport.write(&wire[sent..])? {
                // The device takes nothing: lost, and noticed as silence.
                0 if since.elapsed() > ANSWER_TIME => return Ok(()),
                0 => {}
                n => {
                    sent += n;
                    since = Instant::now();
                }
            }
        }
        Ok(())
    }

    /// Do what one frame from the device asks for; it, if it is a reply.
    fn take(&mut self) -> Result<Option<Frame>> {
        let Some(f) = self.device.receive()? else { return Ok(None) };
        self.heard = Instant::now();
        match f.kind {
            PRINT => self.ended |= !print_codes(&mut self.printer, &f.body, self.line, self.mon),
            kind if kind & REPLY != 0 => return Ok(Some(f)),
            kind if kind < PRINT => {
                let reply = self.server.answer(kind, &f.body, self.mon);
                self.send(kind | REPLY, f.id, reply)?;
                self.heard = Instant::now();
            }
            _ => {}
        }
        Ok(None)
    }

    /// Send a request and go on serving until its answer; `false`: none came in time.
    fn ask(&mut self, kind: u8, body: &[u8], patience: Duration) -> Result<bool> {
        let id = self.device.next_id;
        self.device.next_id = id.wrapping_add(1);
        self.send(kind, id, body.to_vec())?;
        let mut since = Instant::now();
        while since.elapsed() < patience {
            match self.take()? {
                Some(f) if f.kind == kind | REPLY && f.id == id => match f.body[..] {
                    [0, ..] => return Ok(true),
                    [status, ..] => bail!(msg::interface_refused(status)),
                    [] => return Ok(false),
                },
                // It is busy with the open files.
                _ => since = since.max(self.heard),
            }
        }
        Ok(false)
    }

    fn order(&mut self, port: &str, kind: u8, body: &[u8]) -> Result<()> {
        if !self.ask(kind, body, ORDER_TIME)? {
            bail!(msg::interface_no_answer(port));
        }
        Ok(())
    }

    fn drives(&self) -> Vec<u8> {
        (0..2).filter(|&i| self.server.disks[usize::from(i)].is_some()).collect()
    }

    fn start(&mut self, port: &str) -> Result<Device> {
        let device = self.device.hello(port, self.mon)?;
        if !device.drive {
            bail!(msg::interface_no_drive(device.firmware));
        }
        let drives = self.drives();
        self.order(port, DRIVES, &[drives.len() as u8])?;
        for d in drives {
            self.order(port, SERVE, &[d, 1])?;
        }
        self.order(port, LISTEN, &[self.events])?;
        Ok(device)
    }

    fn tell_disk(&mut self, drive: usize) {
        if let Some(disk) = &self.server.disks[drive] {
            self.mon.status(msg::interface_disk(LETTERS[drive], &disk.label));
        }
    }

    fn run(&mut self, port: &str, change: &mut dyn FnMut() -> Option<Disk>) -> Result<()> {
        let device = self.start(port)?;
        if self.server.transfer.is_none() {
            self.mon.status(msg::interface_drive(port, device.firmware));
            (0..2).for_each(|d| self.tell_disk(d));
        }
        while !self.mon.cancelled() && !self.ended {
            if self.server.transferred().is_some() && self.heard.elapsed() > QUIET {
                break;
            }
            self.take()?;
            if let Some(disk) = change() {
                // Out first: the files open on the old disk still go there.
                self.order(port, SERVE, &[0, 0])?;
                self.server.disks[0] = Some(Rc::new(disk));
                self.order(port, SERVE, &[0, 1])?;
                self.tell_disk(0);
            }
            if self.heard.elapsed() > SILENCE && !self.ask(LISTEN, &[self.events], SILENCE)? {
                self.mon.warn(msg::interface_lost());
                self.server.finish(self.mon);
                self.start(port)?;
            }
        }
        for d in self.drives() {
            self.order(port, SERVE, &[d, 0])?;
        }
        Ok(())
    }
}

/// Give the pocket computer the drive X:, with a second disk also Y:, until `mon` cancels.
/// `change`, asked all the time: a disk to put into X: in place of the one there. What the
/// pocket computer prints meanwhile goes to `line`, as with [`print`]; `false` ends it.
pub fn drive(
    port: Option<&str>,
    x: Disk,
    y: Option<Disk>,
    change: &mut dyn FnMut() -> Option<Disk>,
    line: &mut dyn FnMut(&str) -> bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let port = interface_port(port, &interface_ports()?)?;
    serve(RealSerial::open_interface(&port)?, &port, [Some(x), y], change, line, mon)
}

/// [`drive`] through an open connection to the interface on `port`.
pub fn serve<T: Transport>(
    transport: T,
    port: &str,
    disks: [Option<Disk>; 2],
    change: &mut dyn FnMut() -> Option<Disk>,
    line: &mut dyn FnMut(&str) -> bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let mut s = Session {
        device: Interface::new(transport),
        server: Server::new(disks.map(|d| d.map(Rc::new))),
        printer: Printer::default(),
        line,
        mon,
        heard: Instant::now(),
        ended: false,
        events: LISTEN_PRINTER,
    };
    let result = s.run(port, change);
    s.server.finish(s.mon);
    result
}

/// `put`: lend the pocket computer a disk with this one file until it has loaded it.
/// `whole`: a program, which counts as loaded only once it is read to its end.
pub fn lend(port: &str, name: FileName, bytes: &[u8], whole: bool, mon: &mut dyn Monitor) -> Result<()> {
    transfer(RealSerial::open_interface(port)?, port, &[(name, bytes)], Direction::Put { whole }, mon).map(drop)
}

/// `get`: lend the pocket computer an empty disk until it has saved a file on it.
pub fn collect(port: &str, mon: &mut dyn Monitor) -> Result<(FileName, Vec<u8>)> {
    transfer(RealSerial::open_interface(port)?, port, &[], Direction::Get, mon)
}

/// The file that came through.
fn transfer<T: Transport>(
    transport: T,
    port: &str,
    files: &[(FileName, &[u8])],
    direction: Direction,
    mon: &mut dyn Monitor,
) -> Result<(FileName, Vec<u8>)> {
    let disk = Rc::new(Disk::temporary(files));
    let mut server = Server::new([Some(disk.clone()), None]);
    server.follow(direction);
    let mut s = Session {
        device: Interface::new(transport),
        server,
        printer: Printer::default(),
        line: &mut |_| true,
        mon,
        heard: Instant::now(),
        ended: false,
        events: 0,
    };
    let result = s.run(port, &mut || None);
    match s.server.transferred() {
        // It came through, even if the interface was unplugged right after.
        Some(name) => Ok((name, disk.read(&name)?)),
        None => {
            result?;
            bail!(msg::run_cancelled())
        }
    }
}

/// What the pocket computer prints, line by line, until `line` returns `false` or `mon`
/// cancels. `port`: the interface's serial port or a part of its name, needed only with
/// several plugged in.
pub fn print(port: Option<&str>, line: &mut dyn FnMut(&str) -> bool, mon: &mut dyn Monitor) -> Result<()> {
    let port = interface_port(port, &interface_ports()?)?;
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

    /// Cancels once it has been asked a number of times; keeps what it is told.
    struct Told(std::cell::Cell<u32>, Vec<Code>);
    impl Monitor for Told {
        fn event(&mut self, e: Event) {
            match e {
                Event::Status(m) | Event::Warning(m) => self.1.push(m.code()),
                Event::Note(_) => {}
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
        assert_eq!(interface_port(None, &ports(1)).unwrap(), "/dev/cu.usbmodem1");
        assert_eq!(interface_port(Some("modem2"), &ports(2)).unwrap(), "/dev/cu.usbmodem2");
        let code = |t, n| interface_port(t, &ports(n)).unwrap_err().code();
        assert_eq!(code(None, 0), msg::interface_none().code());
        assert_eq!(code(Some("COM3"), 0), msg::interface_none().code());
        assert_eq!(code(None, 2), msg::interface_several(Vec::<String>::new()).code());
        assert_eq!(code(Some("COM3"), 2), msg::interface_no_match("", Vec::<String>::new()).code());
    }

    /// The device, as far as the program sees it: answers what it is asked, then sends the
    /// next of its own frames once the last one is answered.
    struct Played {
        script: std::collections::VecDeque<Frame>,
        /// Sent when the disk goes out, before the answer.
        closing: std::collections::VecDeque<Frame>,
        partial: Vec<u8>,
        out: Vec<u8>,
        replies: Shared<Vec<Frame>>,
        asked: Shared<Asked>,
        waiting: bool,
        order: Option<Frame>,
        /// Answers nothing from the start of the silence to the next HELLO.
        asleep: bool,
        stores: u8,
    }
    impl Transport for Played {
        fn write(&mut self, bytes: &[u8]) -> Result<usize> {
            for &b in bytes {
                if b != 0 {
                    self.partial.push(b);
                    continue;
                }
                let Some(f) = Frame::decode(&std::mem::take(&mut self.partial)) else { continue };
                if f.kind & REPLY != 0 {
                    self.replies.borrow_mut().push(f);
                    self.waiting = false;
                    continue;
                }
                self.asleep &= f.kind != HELLO;
                if self.asleep {
                    continue;
                }
                self.asked.borrow_mut().push((f.kind, f.body.clone()));
                let mut body = vec![0];
                if f.kind == HELLO {
                    body = HELLO_ANSWER.to_vec();
                    body[6] = self.stores;
                }
                let reply = frame(f.kind | REPLY, f.id, &body);
                if f.kind == SERVE && f.body[1] == 0 {
                    self.order = Some(reply);
                } else {
                    self.out.extend(reply.encode());
                }
            }
            Ok(bytes.len())
        }
        fn read(&mut self, _: Duration) -> Result<Vec<u8>> {
            if self.asleep {
                std::thread::sleep(Duration::from_millis(20));
            } else if self.out.is_empty() && !self.waiting {
                let next = if self.order.is_some() { &mut self.closing } else { &mut self.script };
                if let Some(f) = next.pop_front() {
                    self.waiting = f.kind != PRINT;
                    self.asleep = f.kind == 0xEE;
                    if self.asleep {
                        self.waiting = false;
                    } else {
                        self.out.extend(f.encode());
                    }
                } else if let Some(f) = self.order.take() {
                    self.out.extend(f.encode());
                }
            }
            let n = self.out.len().min(7);
            Ok(self.out.drain(..n).collect())
        }
        fn queued(&mut self) -> usize {
            0
        }
        fn drain(&mut self, _: Duration, _: &dyn Fn() -> bool) -> usize {
            0
        }
    }

    type Asked = Vec<(u8, Vec<u8>)>;

    struct Place(std::path::PathBuf);
    impl Place {
        fn new(what: &str) -> Place {
            let d = std::env::temp_dir().join(format!("sde_drive_{what}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Place(d)
        }
        fn disk(&self) -> Disk {
            Disk::at(&format!("host:{}:", self.0.display()), &sharpdx::config::Config::from_text("")).unwrap()
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What was told, what the device was asked, its answers.
    fn played(
        disks: [Option<Disk>; 2],
        script: Vec<Frame>,
        closing: Vec<Frame>,
        stores: u8,
        mut change: Option<Disk>,
    ) -> (Result<()>, Vec<Code>, Asked, Vec<Frame>) {
        let (device, replies, asked) = device(script, closing, stores);
        let mut told = Told(u32::MAX.into(), Vec::new());
        let mut change = || change.take();
        // The last line the Sharp prints ends it.
        let result = serve(device, "port", disks, &mut change, &mut |l| l != "ENDE", &mut told);
        let (a, r) = (asked.borrow().clone(), replies.borrow().clone());
        (result, told.1, a, r)
    }

    type Shared<T> = Rc<std::cell::RefCell<T>>;

    fn device(script: Vec<Frame>, closing: Vec<Frame>, stores: u8) -> (Played, Shared<Vec<Frame>>, Shared<Asked>) {
        let (replies, asked) = <(Shared<Vec<Frame>>, Shared<Asked>)>::default();
        let device = Played {
            script: script.into(),
            closing: closing.into(),
            partial: Vec::new(),
            out: Vec::new(),
            replies: replies.clone(),
            asked: asked.clone(),
            waiting: false,
            order: None,
            asleep: false,
            stores,
        };
        (device, replies, asked)
    }

    #[test]
    fn one_file_there_and_back() {
        let name = FileName::parse("SUM.BAS").unwrap();
        let read = |id, length| frame(0x22, id, &[1, 0, 0, 0, 0, 0, length, 0]);
        // As after a real LOAD: the file isn't closed.
        let script = vec![frame(0x21, 1, b"\x01\0\0SUM     BAS"), read(2, 3)];
        let (d, replies, asked) = device(script, vec![], 1);
        let put = Direction::Put { whole: true };
        assert_eq!(transfer(d, "port", &[(name, b"abc")], put, &mut crate::monitor::Silent).unwrap(), (name, b"abc".to_vec()));
        assert_eq!(replies.borrow()[1].body, b"\0abc");
        // What it prints stays for `sde printer`.
        assert!(asked.borrow().contains(&(LISTEN, vec![0])));
        assert_eq!(asked.borrow().last().unwrap(), &(SERVE, vec![0, 0]));

        let script = vec![
            frame(0x23, 1, b"\x02\0\0SUM     BAS\0\0\0\0\0"),
            frame(0x24, 2, b"\x02\0\0\0\0\0xyz"),
            frame(0x25, 3, &[2, 0]),
            frame(0x26, 4, &[2, 0]),
        ];
        let got = transfer(device(script, vec![], 1).0, "port", &[], Direction::Get, &mut crate::monitor::Silent);
        assert_eq!(got.unwrap(), (name, b"xyz".to_vec()));

        let mut told = Told(50.into(), Vec::new());
        let cancelled = transfer(device(vec![], vec![], 1).0, "port", &[], Direction::Get, &mut told);
        assert_eq!(cancelled.unwrap_err().code(), Code::RunCancelled);
    }

    fn end() -> Frame {
        frame(PRINT, 0, b"\0\0\0\0ENDE\x0D")
    }

    #[test]
    fn a_disk_is_served() {
        let d = Place::new("served");
        std::fs::write(d.0.join("T1.BAS"), b"\xFF\x20\0\x1A\n").unwrap();
        let script = vec![
            frame(0x21, 10, b"\x01\0\0T1      BAS"),
            frame(0x22, 11, &[1, 0, 1, 0, 0, 0, 4, 0]),
            frame(0x26, 12, &[1, 0]),
            frame(0x21, 13, b"\x02\0\0T2      BAS"),
            frame(0x30, 14, &[]),
            frame(0x23, 15, b"\x03\0\0D       TXT\x01\0\0\0\0"),
            end(),
        ];
        // The device writes its open file before the disk is out.
        let closing = vec![frame(0x24, 16, b"\x03\0\0\0\0\x001\r\n\x1A"), frame(0x25, 17, &[3, 0])];
        let (result, told, asked, replies) = played([Some(d.disk()), None], script, closing, 1, None);
        result.unwrap();
        let codes = [msg::interface_drive("", "").code(), msg::interface_disk("", "").code(), msg::interface_not_found("").code()];
        assert_eq!(told, codes);
        assert_eq!(
            asked,
            [(HELLO, vec![1]), (DRIVES, vec![1]), (SERVE, vec![0, 1]), (LISTEN, vec![1]), (SERVE, vec![0, 0])]
        );
        assert_eq!(
            replies,
            [
                frame(0xA1, 10, &[0, 5, 0, 0, 0, 0]),
                frame(0xA2, 11, b"\0\x20\0\x1A\n"),
                frame(0xA6, 12, &[0]),
                frame(0xA1, 13, &[0x10]),
                frame(0xB0, 14, &[0x19]),
                frame(0xA3, 15, &[0]),
                frame(0xA4, 16, &[0]),
                frame(0xA5, 17, &[0]),
            ]
        );
        assert_eq!(std::fs::read(d.0.join("D.TXT")).unwrap(), b"1\r\n\x1A");
    }

    #[test]
    fn two_drives_and_a_changed_disk() {
        let (a, b, c) = (Place::new("a"), Place::new("b"), Place::new("c"));
        // Printed lines keep it going until the disk is changed.
        let script = (0..20).map(|_| frame(PRINT, 0, b"\0\0\0\0A\x0D")).chain([end()]).collect();
        let (result, told, asked, _) = played([Some(a.disk()), Some(b.disk())], script, vec![], 1, Some(c.disk()));
        result.unwrap();
        assert_eq!(told.len(), 4);
        let serve: Vec<_> = asked.iter().filter(|(k, _)| *k != HELLO && *k != LISTEN).cloned().collect();
        assert_eq!(
            serve,
            [
                (DRIVES, vec![2]),
                (SERVE, vec![0, 1]),
                (SERVE, vec![1, 1]),
                (SERVE, vec![0, 0]),
                (SERVE, vec![0, 1]),
                (SERVE, vec![0, 0]),
                (SERVE, vec![1, 0]),
            ]
        );
    }

    /// Takes the 6 seconds in which the program misses the device.
    #[test]
    fn a_device_that_slept() {
        let d = Place::new("slept");
        let script = vec![
            frame(0x23, 15, b"\x03\0\0D       TXT\x01\0\0\0\0"),
            frame(0x24, 16, b"\x03\0\0\0\0\x001\r\n"),
            frame(0xEE, 0, &[]),
            end(),
        ];
        let (result, told, asked, _) = played([Some(d.disk()), None], script, vec![], 1, None);
        result.unwrap();
        assert_eq!(told[2..], [msg::interface_lost().code(), msg::interface_unfinished("").code()]);
        assert_eq!(asked.iter().filter(|(k, _)| *k == HELLO).count(), 2);
        assert_eq!(std::fs::read(d.0.join("D.TXT")).unwrap(), b"1\r\n\x1A");
    }

    #[test]
    fn a_firmware_without_the_drive() {
        let d = Place::new("old");
        let (result, _, asked, _) = played([Some(d.disk()), None], vec![], vec![], 0, None);
        assert_eq!(result.unwrap_err().code(), msg::interface_no_drive("").code());
        assert_eq!(asked.len(), 1);
    }
}
