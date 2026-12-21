//! The disk drive of the Sharp Pocket Interface through the C ABI: feature `io`.

use std::ffi::{c_char, c_void};

use serde::Deserialize;
use serde_json::{json, Value};

use sharpdx::{msg, Code, Result};
use sharpdx_io::interface;
use sharpdx_io::link::interface_port;
#[cfg(unix)]
use sharpdx_io::serial::PtySerial;
use sharpdx_io::serial::{RealSerial, Transport};
use sharpdx_io::serve::Disk;

use crate::io::{answer, config_of, sde_io_canceller, sde_io_event_fn, CMonitor};
use crate::transfer::{probe, text, Pretend};

/// The request of `sde_io_serve`; library.md describes the fields.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// The disk in X:, a floppy side or a host drive by its address.
    x: String,
    #[serde(default)]
    y: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    settings: Option<String>,
    /// For tests: the interface's port is then a pseudo-terminal.
    #[serde(default)]
    connected: Option<Pretend>,
}

/// Give a PC-1403 or PC-1360 the disk drive X: through the Sharp Pocket Interface, as `sde drive`
/// does it, until `cancel` ends it. Every byte passes as it is stored. `request_json` needs
/// `"x"`, a floppy side or a host drive; library.md, "Serving a disk drive", has the other
/// fields and the events. Only in a library built with the feature `io`.
///
/// Stopping it is no error: the answer, `{"ok": true}`, comes once the pocket computer's open
/// files are written, which can take some seconds. If the interface is lost it is `{"ok": false,
/// "error": {…}}`.
///
/// Returns a NUL-terminated UTF-8 JSON string, never NULL: release it with `sde_io_free`.
///
/// # Safety
/// As for `sde_io_plan`.
#[no_mangle]
pub unsafe extern "C" fn sde_io_serve(
    request_json: *const c_char,
    event: sde_io_event_fn,
    ctx: *mut c_void,
    cancel: *const sde_io_canceller,
) -> *mut c_char {
    answer(|| {
        let r: Request = serde_json::from_str(text(request_json)?).map_err(msg::request_not_json)?;
        let config = config_of(r.settings.as_deref())?;
        let x = Disk::at(&r.x, &config)?;
        let y = r.y.map(|y| Disk::at(&y, &config)).transpose()?;
        #[cfg(unix)]
        let pretended = r.connected.is_some();
        let port = interface_port(r.port.as_deref(), &probe(r.connected).interfaces())?;
        let mon = CMonitor { event, ctx, cancel: cancel.as_ref() };
        #[cfg(unix)]
        if pretended {
            return serve(PtySerial::open(&port)?, &port, [Some(x), y], mon);
        }
        serve(RealSerial::open_interface(&port)?, &port, [Some(x), y], mon)
    })
}

fn serve(transport: impl Transport, port: &str, disks: [Option<Disk>; 2], mut mon: CMonitor) -> Result<Value> {
    let CMonitor { event, ctx, cancel } = mon;
    let printer = CMonitor { event, ctx, cancel };
    let mut line = |text: &str| {
        if let Some(f) = event {
            printer.send(f, json!({"event": "printed", "text": text}));
        }
        true
    };
    match interface::serve(transport, port, disks, &mut || None, &mut line, &mut mon) {
        Err(e) if e.code() != Code::RunCancelled => Err(e),
        _ => Ok(json!({"ok": true})),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::io::{c_string, sde_io_cancel, sde_io_canceller_free, sde_io_canceller_new, tests::{scratch, take}};
    use std::ffi::CStr;
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;

    fn call(r: Value, log: &mut Vec<Value>, cancel: *const sde_io_canceller) -> Value {
        unsafe extern "C" fn keep(ctx: *mut c_void, event: *const c_char) {
            let log = &mut *(ctx as *mut Vec<Value>);
            log.push(serde_json::from_str(CStr::from_ptr(event).to_str().unwrap()).unwrap());
        }
        take(unsafe { sde_io_serve(c_string(r).as_ptr(), Some(keep), log as *mut _ as *mut c_void, cancel) })
    }

    #[test]
    fn what_cannot_be_served() {
        let d = scratch("serve-not");
        let code = |r: Value| call(r, &mut Vec::new(), std::ptr::null())["error"]["code"].clone();
        let x = format!("host:{}:", d.display());
        assert_eq!(code(json!({"x": x, "settings": "", "connected": {}})), "interface.none");
        assert_eq!(code(json!({"x": d, "settings": "", "connected": {}})), "drive.not-a-drive");
        assert_eq!(code(json!({"settings": ""})), "request.not-json");
        let two = json!({"interfaces": ["/dev/cu.usbmodem1", "/dev/cu.usbmodem2"]});
        assert_eq!(code(json!({"x": x, "settings": "", "connected": two})), "interface.several");
    }

    /// The frames of the interface's side, made with §6.1 of its Specification.
    const HELLO: (u8, &[u8]) = (0x01, &[0, 1, 0, 2, 2, 1, 1, 1, 2, 3, 4, 5, 6, 7, 8]);

    fn frame(kind: u8, id: [u8; 2], body: &[u8]) -> Vec<u8> {
        let mut raw = [&[kind], &id[..], body].concat();
        let crc = raw.iter().fold(0xFFFFu16, |crc, &b| {
            (0..8).fold(crc ^ u16::from(b) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 })
        });
        raw.extend(crc.to_le_bytes());
        // COBS: these are shorter than a block.
        raw.push(0);
        let mut out = Vec::new();
        for block in raw.split_inclusive(|&b| b == 0) {
            out.push(block.len() as u8);
            out.extend(&block[..block.len() - 1]);
        }
        out.push(0);
        out
    }

    #[test]
    fn a_folder_is_served_until_it_is_stopped() {
        let d = scratch("serve");
        let (mut master, mut slave) = (0, 0);
        let mut name = [0 as c_char; 128];
        let none = std::ptr::null_mut();
        assert_eq!(unsafe { libc::openpty(&mut master, &mut slave, name.as_mut_ptr(), none, none as *mut _) }, 0);
        let tty = unsafe { CStr::from_ptr(name.as_ptr()) }.to_str().unwrap();
        let mut far = unsafe { std::fs::File::from_raw_fd(master) };

        let cancel = sde_io_canceller_new();
        let stop = cancel as usize;
        // Answers each request. Once the printer is asked for, the pocket computer prints a line and
        // opens a file, which it closes only when the disk is taken out.
        let device = std::thread::spawn(move || {
            let mut far_bytes = std::io::BufReader::new(far.try_clone().unwrap()).bytes().map(Result::unwrap);
            loop {
                let wire: Vec<u8> = far_bytes.by_ref().take_while(|&b| b != 0).collect();
                if wire.is_empty() {
                    continue;
                }
                let mut raw = Vec::new();
                let mut at = 0;
                while at < wire.len() {
                    let end = at + usize::from(wire[at]);
                    raw.extend(&wire[at + 1..end]);
                    raw.push(0);
                    at = end;
                }
                let (kind, id, body) = (raw[0], [raw[1], raw[2]], raw[3..].to_vec());
                let mut tell = |f: Vec<u8>| far.write_all(&f).unwrap();
                match kind {
                    0x01 => tell(frame(HELLO.0 | 0x80, id, HELLO.1)),
                    0x03 => {
                        tell(frame(0x83, id, &[0]));
                        tell(frame(0x40, [0, 0], b"\0\0\0\0HI\x0D"));
                        tell(frame(0x23, [1, 0], b"\x05\0\0D       TXT\x01\0\0\0\0"));
                        tell(frame(0x24, [2, 0], b"\x05\0\0\0\0\x001\r\n"));
                    }
                    // The reply to the WRITE: it is stopped now.
                    0xA4 if id == [2, 0] => unsafe { sde_io_cancel(stop as *const sde_io_canceller) },
                    0x02 if body[1] == 0 => {
                        tell(frame(0x24, [3, 0], b"\x05\0\x03\0\0\0\x1A"));
                        tell(frame(0x25, [4, 0], &[5, 0]));
                        tell(frame(0x82, id, &[0]));
                        return far;
                    }
                    0x02 | 0x05 => tell(frame(kind | 0x80, id, &[0])),
                    _ => {}
                }
            }
        });

        let mut log = Vec::new();
        let r = json!({"x": format!("host:{}:", d.display()), "settings": "", "connected": {"interfaces": [tty]}});
        let v = call(r, &mut log, cancel);
        assert_eq!(v, json!({"ok": true}), "{log:?}");
        assert_eq!(std::fs::read(d.join("D.TXT")).unwrap(), b"1\r\n\x1A");
        let codes: Vec<_> = log.iter().map(|e| e["message"]["code"].as_str().unwrap_or("").to_string()).collect();
        assert_eq!(codes, ["interface.drive", "interface.disk", "", "interface.written"], "{log:?}");
        assert_eq!(log[2], json!({"event": "printed", "text": "HI"}));
        drop(device.join().unwrap());
        unsafe { sde_io_canceller_free(cancel) };
        unsafe { libc::close(slave) };
    }
}
