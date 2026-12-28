//! `put`'s paced/unpaced transmit logic.

use std::time::{Duration, Instant};

use sharpdx::Result;

use crate::monitor::{Event, Monitor};
use crate::pocket_device::PocketDevice;
use crate::serial::{cts_stall_error, Transport, STALL_TIMEOUT};

const HEADER_PAUSE: Duration = Duration::from_millis(300);
const BYTE_DELAY: Duration = Duration::from_millis(1);
const TAIL_PAUSE: Duration = Duration::from_millis(500);
const DRAIN_TIMEOUT: Duration = Duration::from_millis(2000);

/// Send a fully-formed data block (`header_len` leading bytes are the header, if any;
/// `header_len == 0` for a headerless send, e.g. `--raw`). Paced devices (PC-1500
/// family, PC-1600 emulator, and PC-1600 with `--no-flowcontrol`) send the header at
/// full speed, pause, then send the payload byte-by-byte with a 1ms delay; the emulated
/// CE-158 gets header and payload at its own speed ([`PocketDevice::line_pace`]). A real PC-1600
/// by default sends everything at full speed and relies on the RTS/CTS handshake to
/// throttle it, failing if the handshake stalls (CTS never comes on).
pub fn send_data<T: Transport>(
    transport: &mut T,
    device: PocketDevice,
    header_len: usize,
    data: &[u8],
    no_flow_control: bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    if device.is_paced_send(no_flow_control) {
        let header = &data[..header_len.min(data.len())];
        let payload = &data[header_len.min(data.len())..];

        let mut out = Writer::new(transport, data.len(), mon);

        if let Some(pace) = device.line_pace() {
            out.write_paced(header, pace)?;
            out.transport.sleep(HEADER_PAUSE);
            out.write_paced(payload, pace)?;
        } else {
            out.write_all(header)?;
            out.transport.sleep(HEADER_PAUSE);
            for &b in payload {
                out.write_all(&[b])?;
                out.transport.sleep(BYTE_DELAY);
            }
        }

        out.drain(DRAIN_TIMEOUT)?;
        transport.sleep(TAIL_PAUSE);
    } else {
        let mut out = Writer::new(transport, data.len(), mon);
        out.write_all(data)?;
        out.drain_or_stall()?;
    }
    Ok(())
}

/// Writes to a transport, reporting how far it is and ending when cancelled.
struct Writer<'a, T: Transport> {
    transport: &'a mut T,
    mon: &'a mut dyn Monitor,
    done: usize,
    total: usize,
    reported: Option<Instant>,
}

impl<'a, T: Transport> Writer<'a, T> {
    fn new(transport: &'a mut T, total: usize, mon: &'a mut dyn Monitor) -> Self {
        Writer {
            transport,
            mon,
            done: 0,
            total,
            reported: None,
        }
    }

    /// All of `bytes`, at the transport's speed. Under RTS/CTS it takes none while its
    /// buffer is full and CTS is off; fail once that lasts for the stall timeout.
    fn write_all(&mut self, mut bytes: &[u8]) -> Result<()> {
        let mut last_progress = Instant::now();
        while !bytes.is_empty() {
            self.check_cancelled()?;
            let n = self.transport.write(bytes)?;
            if n > 0 {
                bytes = &bytes[n..];
                last_progress = Instant::now();
                self.advance(n);
            } else if self.transport.stall_timeout().is_some_and(|t| last_progress.elapsed() >= t) {
                return Err(cts_stall_error(bytes.len() + self.transport.queued()));
            }
        }
        Ok(())
    }

    /// All of `bytes`, one each `pace`. A sleep takes longer than asked for: the next one is
    /// shorter by that.
    fn write_paced(&mut self, bytes: &[u8], pace: Duration) -> Result<()> {
        let mut late = Duration::ZERO;
        for &b in bytes {
            self.write_all(&[b])?;
            let wait = pace.saturating_sub(late);
            let start = Instant::now();
            self.transport.sleep(wait);
            late = (late + wait + start.elapsed().saturating_sub(wait)).saturating_sub(pace);
        }
        Ok(())
    }

    /// Report the progress, at most ten times a second and at the end.
    fn advance(&mut self, n: usize) {
        self.done += n;
        let due = self.reported.is_none_or(|t| t.elapsed() >= Duration::from_millis(100));
        if due || self.done >= self.total {
            self.reported = Some(Instant::now());
            self.mon.event(Event::Sent {
                done: self.done,
                total: self.total,
            });
        }
    }

    /// Wait for the queue to empty; returns what is left in it.
    fn drain(&mut self, timeout: Duration) -> Result<usize> {
        let mon = &*self.mon;
        let left = self.transport.drain(timeout, &|| mon.cancelled());
        self.check_cancelled()?;
        Ok(left)
    }

    /// RTS/CTS send: wait for the queue to empty, and fail if CTS held it up for good.
    fn drain_or_stall(&mut self) -> Result<()> {
        match self.drain(STALL_TIMEOUT)? {
            0 => Ok(()),
            unsent => Err(cts_stall_error(unsent)),
        }
    }

    fn check_cancelled(&mut self) -> Result<()> {
        self.mon.check_cancelled().inspect_err(|_| self.transport.discard())
    }
}

/// Send an ASCII BASIC listing as discrete lines (only reached when `--format ascii`
/// forces line-by-line transfer instead of tokenized binary). Each line is CP437 bytes
/// terminated by CR (PC-1500 family) or CR+LF (PC-1600 family); paced devices pause
/// 500ms after each line, and the emulated CE-158 gets the bytes at its own speed
/// ([`PocketDevice::line_pace`]). A final EOF marker follows: `0x0D` (PC-1500 family) or
/// `0x1A` (PC-1600 family).
pub fn send_ascii_lines<T: Transport>(
    transport: &mut T,
    device: PocketDevice,
    lines: &[String],
    no_flow_control: bool,
    mon: &mut dyn Monitor,
) -> Result<()> {
    let paced = device.is_paced_send(no_flow_control);
    let lines: Vec<Vec<u8>> = lines
        .iter()
        .map(|line| {
            let mut bytes = sharpdx::cp437::encode_lossy(line);
            bytes.push(0x0D);
            if device.is_pc1600_family() {
                bytes.push(0x0A);
            }
            bytes
        })
        .collect();
    let total = lines.iter().map(Vec::len).sum::<usize>() + 1;
    let mut out = Writer::new(transport, total, mon);
    for line in &lines {
        match device.line_pace() {
            Some(pace) => out.write_paced(line, pace)?,
            None => out.write_all(line)?,
        }
        if paced {
            out.transport.sleep(TAIL_PAUSE);
        }
    }
    let eof: u8 = if device.is_pc1500_family() {
        0x0D
    } else {
        0x1A
    };
    out.write_all(&[eof])?;
    if paced {
        out.drain(DRAIN_TIMEOUT)?;
    } else {
        out.drain_or_stall()?;
    }
    transport.sleep(TAIL_PAUSE);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Silent;
    use crate::serial::FakeSerial;

    #[test]
    fn plain_pc1500_send_paces_header_then_payload() {
        let mut t = FakeSerial::new();
        let data = [0xAAu8, 0xBB, 0x01, 0x02, 0x03];
        send_data(&mut t, PocketDevice::Pc1500, 2, &data, false, &mut Silent).unwrap();
        assert_eq!(t.written, data);
        // header write, then 1 sleep per payload byte + header pause + tail pause.
        assert_eq!(t.sleeps[0], HEADER_PAUSE);
        assert_eq!(&t.sleeps[1..4], &[BYTE_DELAY, BYTE_DELAY, BYTE_DELAY]);
        assert_eq!(t.sleeps[4], TAIL_PAUSE);
        assert_eq!(t.drains, 1);
    }

    /// 2400 baud, the header too.
    #[test]
    fn the_emulated_ce158_is_sent_to_at_its_speed() {
        let pace = Duration::from_micros(4166);
        let mut t = FakeSerial::new();
        let data = [0xAAu8, 0xBB, 0x01, 0x02, 0x03];
        send_data(&mut t, PocketDevice::Pc1500Emul, 2, &data, false, &mut Silent).unwrap();
        assert_eq!(t.written, data);
        assert_eq!(t.sleeps, [pace, pace, HEADER_PAUSE, pace, pace, pace, TAIL_PAUSE]);

        let mut t = FakeSerial::new();
        let lines = vec!["1 A".to_string(), "2 B".to_string()];
        send_ascii_lines(&mut t, PocketDevice::Pc1500Emul, &lines, false, &mut Silent).unwrap();
        assert_eq!(t.written, b"1 A\r2 B\r\r");
        let line = [pace, pace, pace, pace, TAIL_PAUSE];
        assert_eq!(t.sleeps, [&line[..], &line[..], &[TAIL_PAUSE]].concat());
    }

    #[test]
    fn real_pc1600_no_flowcontrol_send_is_paced() {
        let mut t = FakeSerial::new();
        let data = [1u8, 2];
        send_data(&mut t, PocketDevice::Pc1600, 0, &data, true, &mut Silent).unwrap();
        assert_eq!(t.written, data);
        assert_eq!(
            t.sleeps,
            vec![HEADER_PAUSE, BYTE_DELAY, BYTE_DELAY, TAIL_PAUSE]
        );
    }

    #[test]
    fn real_pc1600_default_send_is_unpaced_no_sleeps() {
        let mut t = FakeSerial::new();
        let data = [1u8, 2, 3, 4];
        send_data(&mut t, PocketDevice::Pc1600, 0, &data, false, &mut Silent).unwrap();
        assert_eq!(t.written, data);
        assert!(t.sleeps.is_empty());
        assert_eq!(t.drains, 1);
    }

    #[test]
    fn real_pc1600_send_fails_when_cts_never_comes_on() {
        let mut t = FakeSerial::new();
        t.pending_after_drain = 3;
        let err = send_data(&mut t, PocketDevice::Pc1600, 0, &[1u8, 2, 3], false, &mut Silent).unwrap_err();
        assert_eq!(*err.message(), sharpdx::msg::port_no_cts(3));

        let mut t = FakeSerial::new();
        t.pending_after_drain = 2;
        let lines = vec!["10 END".to_string()];
        assert!(send_ascii_lines(&mut t, PocketDevice::Pc1600, &lines, false, &mut Silent).is_err());

        // A paced send never checks: nothing throttles it, so leftovers just drain late.
        let mut t = FakeSerial::new();
        t.pending_after_drain = 2;
        send_data(&mut t, PocketDevice::Pc1600, 0, &[1u8, 2], true, &mut Silent).unwrap();
    }

    #[test]
    fn pc1600emul_paces_byte_by_byte_with_no_segment_pause() {
        let mut t = FakeSerial::new();
        // header_len=0 for simplicity; the payload holds the bytes of a segment marker (FF 00 00).
        let payload = [0x01u8, 0x02, 0xFF, 0x00, 0x00, 0x03];
        send_data(&mut t, PocketDevice::Pc1600Emul, 0, &payload, false, &mut Silent).unwrap();
        assert_eq!(t.written, payload);
        // header pause, then one BYTE_DELAY sleep per payload byte, no extra pauses.
        assert_eq!(
            t.sleeps,
            vec![
                HEADER_PAUSE,
                BYTE_DELAY,
                BYTE_DELAY,
                BYTE_DELAY,
                BYTE_DELAY,
                BYTE_DELAY,
                BYTE_DELAY,
                TAIL_PAUSE,
            ]
        );
    }

    #[test]
    fn ascii_lines_pace_and_terminate_per_family() {
        let mut t = FakeSerial::new();
        let lines = vec!["10 PRINT".to_string(), "20 END".to_string()];
        send_ascii_lines(&mut t, PocketDevice::Pc1500, &lines, false, &mut Silent).unwrap();
        assert_eq!(t.written, b"10 PRINT\r20 END\r\r");
        assert_eq!(t.sleeps, vec![TAIL_PAUSE, TAIL_PAUSE, TAIL_PAUSE]);

        let mut t = FakeSerial::new();
        send_ascii_lines(&mut t, PocketDevice::Pc1600, &lines, false, &mut Silent).unwrap();
        assert_eq!(t.written, b"10 PRINT\r\n20 END\r\n\x1A");
        // real PC-1600 is not paced: no per-line sleeps, but the trailing tail pause
        // after the EOF marker still applies (drain/tail-pause happen unconditionally).
        assert_eq!(t.sleeps, vec![TAIL_PAUSE]);
    }

    /// Cancelled from the `after`th question on; keeps the progress reported.
    struct CancelAfter {
        after: usize,
        asked: std::cell::Cell<usize>,
        sent: Vec<(usize, usize)>,
    }

    impl Monitor for CancelAfter {
        fn event(&mut self, e: Event) {
            if let Event::Sent { done, total } = e {
                self.sent.push((done, total));
            }
        }
        fn cancelled(&self) -> bool {
            self.asked.set(self.asked.get() + 1);
            self.asked.get() > self.after
        }
    }

    /// A send that hangs (CTS never on, the emulator not reading) ends when cancelled, and
    /// what the port still holds is dropped.
    #[test]
    fn a_hanging_send_can_be_cancelled() {
        for device in [PocketDevice::Pc1600, PocketDevice::Pc1600Emul] {
            let mut t = FakeSerial::new();
            t.blocked = true;
            let mut mon = CancelAfter { after: 3, asked: Default::default(), sent: vec![] };
            let e = send_data(&mut t, device, 0, &[1, 2, 3], false, &mut mon).unwrap_err();
            assert!(e.code() == sharpdx::Code::RunCancelled, "{e}");
            assert_eq!((t.written.len(), t.discards), (0, 1));
        }
        // Everything written, but still queued in the port.
        let mut t = FakeSerial::new();
        t.pending_after_drain = 3;
        let mut mon = CancelAfter { after: 1, asked: Default::default(), sent: vec![] };
        let e = send_data(&mut t, PocketDevice::Pc1600, 0, &[1, 2, 3], false, &mut mon).unwrap_err();
        assert!(e.code() == sharpdx::Code::RunCancelled, "{e}");
        assert_eq!(t.discards, 1);
    }

    #[test]
    fn a_send_reports_its_progress() {
        let mut t = FakeSerial::new();
        let mut mon = CancelAfter { after: usize::MAX, asked: Default::default(), sent: vec![] };
        send_data(&mut t, PocketDevice::Pc1500, 2, &[0; 6], false, &mut mon).unwrap();
        assert_eq!(mon.sent.first(), Some(&(2, 6)));
        assert_eq!(mon.sent.last(), Some(&(6, 6)));
    }
}
