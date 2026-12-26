//! Serial transport abstraction for `get`/`put`.
//!
//! [`Transport`] is implemented by [`RealSerial`] (backed by the `serialport` crate),
//! [`PtySerial`] (a plain file descriptor, for `pc1600emul`'s pseudo-terminal — see its
//! doc comment for why), and `FakeSerial` (an in-memory test double, test builds only). `sleep` is part
//! of the trait specifically so the paced-send/watchdog-receive logic in
//! [`crate::sender`] / [`crate::receiver`] can be unit-tested without a real,
//! multi-second-long wait. [`open_transport`] picks between [`RealSerial`] and
//! [`PtySerial`] based on the target device and is what `get_cmd`/`put_cmd` actually use.

use std::time::Duration;

use sharpdx::{bail, msg, Error, Result};

use crate::pocket_device::PocketDevice;

/// A byte-oriented transport to/from the Pocket Computer. No call waits for long, so that
/// the loops on top of it ([`crate::sender`], [`crate::receiver`]) can be cancelled.
pub trait Transport {
    /// Hand over as many of `bytes` as the transport takes now, and return their number;
    /// 0 after about 50 ms in which it took none (CTS off, the emulator busy).
    fn write(&mut self, bytes: &[u8]) -> Result<usize>;

    /// Read whatever is available within `poll_timeout`. Returns an empty `Vec` (not an
    /// error) when nothing arrived within the timeout, so callers can check their own
    /// watchdog deadline between polls.
    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>>;

    /// The number of bytes written and not sent yet.
    fn queued(&mut self) -> usize;

    /// Wait until the outgoing buffer is empty, giving up once it has made no progress
    /// for `timeout`, or when `cancelled`. Returns the number of bytes still queued (0 =
    /// all sent).
    fn drain(&mut self, timeout: Duration, cancelled: &dyn Fn() -> bool) -> usize;

    /// Drop what is written and not sent yet: after a cancel, so that closing the port
    /// doesn't wait for it.
    fn discard(&mut self) {}

    /// How long a write may make no progress before it fails; `None`: for ever.
    fn stall_timeout(&self) -> Option<Duration> {
        Some(STALL_TIMEOUT)
    }

    /// Pause. Real transports actually sleep; test doubles just record the request.
    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        (**self).write(bytes)
    }

    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>> {
        (**self).read(poll_timeout)
    }

    fn queued(&mut self) -> usize {
        (**self).queued()
    }

    fn drain(&mut self, timeout: Duration, cancelled: &dyn Fn() -> bool) -> usize {
        (**self).drain(timeout, cancelled)
    }

    fn discard(&mut self) {
        (**self).discard()
    }

    fn stall_timeout(&self) -> Option<Duration> {
        (**self).stall_timeout()
    }

    fn sleep(&mut self, d: Duration) {
        (**self).sleep(d)
    }
}

/// How long an RTS/CTS send may make no progress before `put` gives up: the PC-1600
/// holds CTS off only briefly while `LOAD` digests a record, so a longer stall means
/// it never raised CTS at all.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(5);

/// The error for an RTS/CTS send that stalled with `unsent` bytes left.
pub fn cts_stall_error(unsent: usize) -> Error {
    msg::port_no_cts(unsent).into()
}

/// The most bytes handed to a serial port at once.
const MAX_WRITE: usize = 256;

/// Real serial port, backed by the `serialport` crate.
pub struct RealSerial {
    port: Box<dyn serialport::SerialPort>,
}

impl RealSerial {
    /// Open `port_name` configured for `device` (baud rate per [`PocketDevice::baud_rate`],
    /// flow control as below): 8 data bits, no parity, 1 stop bit, hardware
    /// flow control iff `device.uses_hardware_flow_control(no_flow_control)`. On Unix, unless `alone`, no
    /// exclusive lock (so a peer that already holds the port open doesn't make the open fail);
    /// Windows has no non-exclusive open mode for `serialport`, so this is skipped
    /// there and every open is exclusive.
    pub fn open(
        port_name: &str,
        device: PocketDevice,
        no_flow_control: bool,
        alone: bool,
    ) -> Result<RealSerial> {
        let flow = if device.uses_hardware_flow_control(no_flow_control) {
            serialport::FlowControl::Hardware
        } else {
            serialport::FlowControl::None
        };
        let builder = serialport::new(port_name, device.baud_rate())
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(flow)
            .timeout(Duration::from_millis(50));
        // `exclusive(false)`: a real USB/serial adapter is never opened by anyone
        // else, so dropping the exclusive lock is safe -- and needed so a peer that
        // already holds the port open (e.g. one end of a pty pair) doesn't make the
        // open fail. `SerialPortBuilder::exclusive` doesn't exist on Windows, which
        // has no non-exclusive COM port mode to begin with.
        #[cfg(not(windows))]
        let builder = builder.exclusive(alone);
        #[cfg(windows)]
        let _ = alone;
        let port = builder
            .open()
            .map_err(|e| msg::port_open(port_name, e))?;
        Ok(RealSerial { port })
    }
}

impl RealSerial {
    /// Open the Sharp Pocket Interface. It is a USB device without a line: no baud rate, and
    /// DTR says that a program is there.
    pub fn open_interface(port_name: &str) -> Result<RealSerial> {
        let mut port = serialport::new(port_name, 115_200)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| msg::port_open(port_name, e))?;
        port.write_data_terminal_ready(true).map_err(|e| msg::port_open(port_name, e))?;
        Ok(RealSerial { port })
    }
}

impl Transport for RealSerial {
    /// The port is a blocking one: a write larger than the system's free buffer would hang
    /// in the system for as long as CTS is off, where neither the stall timeout nor a
    /// cancel reaches it. `serialport` waits until there is room, and [`MAX_WRITE`] fits.
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        use std::io::{ErrorKind, Write};
        match self.port.write(&bytes[..bytes.len().min(MAX_WRITE)]) {
            Ok(0) => bail!(msg::port_no_data()),
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => Ok(0),
            Err(e) => Err(msg::port_write(e).into()),
        }
    }

    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>> {
        use std::io::{ErrorKind, Read};
        let _ = self.port.set_timeout(poll_timeout);
        let mut buf = [0u8; 4096];
        match self.port.read(&mut buf) {
            Ok(n) => Ok(buf[..n].to_vec()),
            // Interrupted: a signal such as Ctrl-C, which the caller asks about itself.
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => Ok(Vec::new()),
            Err(e) => Err(msg::port_read(e).into()),
        }
    }

    fn queued(&mut self) -> usize {
        self.port.bytes_to_write().unwrap_or(0) as usize
    }

    fn drain(&mut self, timeout: Duration, cancelled: &dyn Fn() -> bool) -> usize {
        let mut last = usize::MAX;
        let mut deadline = std::time::Instant::now() + timeout;
        loop {
            let queued = self.queued();
            if queued == 0 {
                return 0;
            }
            if queued < last {
                last = queued;
                deadline = std::time::Instant::now() + timeout;
            } else if std::time::Instant::now() >= deadline {
                return queued;
            }
            if cancelled() {
                return queued;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn discard(&mut self) {
        let _ = self.port.clear(serialport::ClearBuffer::Output);
    }
}

/// `pc1600emul`'s pseudo-terminal, opened as a plain file descriptor with no OS-level
/// serial configuration at all.
///
/// The `serialport` crate cannot be used here: on macOS its `TTYPort::open` always
/// applies the requested baud rate via the `IOSSIOSPEED` ioctl (see
/// `serialport-4.10.1/src/posix/termios.rs`'s own comment: "attempting to set the baud
/// rate on a pseudo terminal via this ioctl call will fail with the `ENOTTY` error").
/// Real hardware supports that ioctl; a BSD pseudo-terminal never does, so opening a
/// `pc1600emul` pty through `RealSerial` always fails with "Not a typewriter"
/// (confirmed against a live Calc-U-1600 emulator's pty on macOS 26 arm64).
///
/// This isn't a loss of functionality: baud/parity/flow-control at the OS level are
/// meaningless for a local pty anyway — the emulator paces bytes on its own side
/// (Calc-U-1600's `TC8576F::tick()`), and our own `pc1600emul` send path already paces
/// every byte itself (`sender::send_data`'s paced branch). A plain blocking
/// read/write on the pty fd is exactly what's needed; a write that has to wait under the
/// emulator's RX back-pressure is the intended stand-in for a real RTS drop. The fd is
/// non-blocking, so that such a wait can be cancelled.
#[cfg(unix)]
pub struct PtySerial {
    file: std::fs::File,
}

#[cfg(unix)]
impl PtySerial {
    pub fn open(path: &str) -> Result<PtySerial> {
        use std::os::unix::io::AsRawFd;

        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| msg::port_open_terminal(path, e))?;

        // Put the fd into raw mode -- everything the `serialport` crate's own
        // `cfmakeraw()` call does (see `serialport-4.10.1/src/posix/tty.rs`), except we
        // deliberately never touch the baud rate (that's the `IOSSIOSPEED` ioctl this
        // struct exists to avoid; see its doc comment). Skipping this step was a real
        // bug: a freshly-opened pty defaults to cooked/canonical line-discipline
        // processing (echo, ICRNL/ONLCR CR<->LF translation, IXON/IXOFF), which
        // corrupts a binary tokenized-BASIC stream -- every `0x0D` line terminator is
        // exactly the kind of byte ONLCR/ICRNL mangles. Confirmed as the actual cause
        // of deterministic (not occasional) corruption seen only via this pty path,
        // never via `RealSerial`'s real-hardware path (which already calls
        // `cfmakeraw()`).
        let fd = file.as_raw_fd();
        let mut termios: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut termios) } != 0 {
            bail!(msg::port_terminal("tcgetattr", path, std::io::Error::last_os_error()));
        }
        termios.c_cflag |= libc::CREAD | libc::CLOCAL;
        unsafe { libc::cfmakeraw(&mut termios) };
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &termios) } != 0 {
            bail!(msg::port_terminal("tcsetattr", path, std::io::Error::last_os_error()));
        }

        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            bail!(msg::port_terminal("fcntl", path, std::io::Error::last_os_error()));
        }

        Ok(PtySerial { file })
    }
}

#[cfg(unix)]
impl Transport for PtySerial {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        use std::io::{ErrorKind, Write};
        use std::os::unix::io::AsRawFd;
        let mut pfd = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLOUT,
            revents: 0,
        };
        if unsafe { libc::poll(&mut pfd, 1, 50) } <= 0 {
            return Ok(0);
        }
        match self.file.write(bytes) {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(0),
            Err(e) => Err(msg::port_write_terminal(e).into()),
        }
    }

    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>> {
        use std::os::unix::io::AsRawFd;
        let mut pfd = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let timeout_ms = poll_timeout.as_millis().min(i32::MAX as u128) as i32;
        let ready = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if ready <= 0 {
            return Ok(Vec::new());
        }
        use std::io::{ErrorKind, Read};
        let mut buf = [0u8; 4096];
        match self.file.read(&mut buf) {
            Ok(n) => Ok(buf[..n].to_vec()),
            // Interrupted: a signal such as Ctrl-C, which the caller asks about itself.
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(Vec::new()),
            Err(e) => Err(msg::port_read_terminal(e).into()),
        }
    }

    fn queued(&mut self) -> usize {
        0
    }

    fn drain(&mut self, _timeout: Duration, _cancelled: &dyn Fn() -> bool) -> usize {
        // No introspectable output queue for a plain fd (unlike `serialport`'s
        // `bytes_to_write`); a short pause is enough since local pty writes are
        // delivered to the line discipline essentially immediately.
        std::thread::sleep(Duration::from_millis(20));
        0
    }

    /// The emulator takes bytes when it is ready for them: that is no failure.
    fn stall_timeout(&self) -> Option<Duration> {
        None
    }
}

/// Open the transport for `device`: [`PtySerial`] for `pc1600emul` (see its doc
/// comment for why), [`RealSerial`] for everything else. This is what
/// `get_cmd`/`put_cmd` actually open.
pub fn open_transport(
    port_name: &str,
    device: PocketDevice,
    no_flow_control: bool,
) -> Result<Box<dyn Transport>> {
    #[cfg(unix)]
    if device.is_emulator() {
        return Ok(Box::new(PtySerial::open(port_name)?));
    }
    Ok(Box::new(RealSerial::open(
        port_name,
        device,
        no_flow_control,
        false,
    )?))
}

/// As [`open_transport`], for a dialogue that another program on the same port would spoil: until this one
/// is closed, a serial port can't be opened again. RTS/CTS isn't used.
pub fn open_alone(port_name: &str, device: PocketDevice) -> Result<Box<dyn Transport>> {
    if device.is_emulator() {
        return open_transport(port_name, device, false);
    }
    Ok(Box::new(RealSerial::open(port_name, device, true, true)?))
}

/// The USB serial ports plugged in, by full name (`/dev/cu.usbserial-…`, `COM3`): the
/// ports the system reports as USB, and on macOS and Linux also those whose name says so
/// (in case the type is unknown, e.g. Linux without udev). On Linux a port goes by its
/// stable name in `/dev/serial/by-id` (`usb-FTDI_TTL232R_FTD4RJIR-if00-port0`, with the
/// cable's serial number), not `ttyUSB0`, whose number depends on the order of plugging in.
/// Without the Sharp Pocket Interfaces: no pocket computer is on their serial port.
pub fn usb_serial_ports() -> Result<Vec<String>> {
    Ok(usb_ports()?.0)
}

/// The serial ports of the Sharp Pocket Interfaces plugged in, named as by
/// [`usb_serial_ports`].
pub fn interface_ports() -> Result<Vec<String>> {
    Ok(usb_ports()?.1)
}

/// [`usb_serial_ports`] and [`interface_ports`], from one look at the system.
pub fn usb_ports() -> Result<(Vec<String>, Vec<String>)> {
    let ports = serialport::available_ports().map_err(msg::port_list)?;
    let (interfaces, serial): (Vec<_>, Vec<_>) = ports
        .into_iter()
        .filter(|p| is_usb_serial(&p.port_name, matches!(p.port_type, serialport::SerialPortType::UsbPort(_)), OS))
        .partition(|p| is_interface(&p.port_type));
    let links = if OS == "linux" { by_id_links(BY_ID_DIR) } else { Vec::new() };
    let names = |ports: Vec<serialport::SerialPortInfo>| {
        let names = ports.into_iter().map(|p| p.port_name).collect();
        if OS == "linux" { by_id_names(names, &links) } else { names }
    };
    Ok((names(serial), names(interfaces)))
}

/// Where Linux (udev) keeps a stable name for each serial device.
const BY_ID_DIR: &str = "/dev/serial/by-id";

/// The links in `dir`: each link's path and the device it points to.
fn by_id_links(dir: &str) -> Vec<(String, std::path::PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut links: Vec<(String, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            Some((
                e.path().to_str()?.to_string(),
                std::fs::canonicalize(e.path()).ok()?,
            ))
        })
        .collect();
    links.sort();
    links
}

/// `ports` with each one that a link points to replaced by the link (the first, if
/// several do); a port without one keeps its name.
fn by_id_names(ports: Vec<String>, links: &[(String, std::path::PathBuf)]) -> Vec<String> {
    ports
        .into_iter()
        .map(|p| {
            let dev = std::fs::canonicalize(&p).unwrap_or_else(|_| std::path::PathBuf::from(&p));
            links
                .iter()
                .find(|(_, target)| *target == dev)
                .map_or(p, |(link, _)| link.clone())
        })
        .collect()
}

const OS: &str = std::env::consts::OS;

/// The Sharp Pocket Interface's USB ID: pid.codes' one for tests, until it has its own.
fn is_interface(port: &serialport::SerialPortType) -> bool {
    matches!(port, serialport::SerialPortType::UsbPort(u) if (u.vid, u.pid) == (0x1209, 0x0001))
}

/// Whether a port is one of [`usb_serial_ports`]: `usb` is what the system says about
/// it. On macOS every device is there twice, as `tty.*` (for incoming calls) and `cu.*`:
/// only the `cu.` one counts.
fn is_usb_serial(name: &str, usb: bool, os: &str) -> bool {
    let base = crate::link::port_basename(name);
    match os {
        "macos" => base.starts_with("cu.") && (usb || base.starts_with("cu.usb")),
        "linux" => usb || base.starts_with("ttyACM") || base.starts_with("ttyUSB"),
        _ => usb,
    }
}

/// In-memory test double. Records every write and every requested sleep (in order) so
/// pacing logic can be asserted exactly, without actually waiting.
#[cfg(test)]
#[derive(Default)]
pub struct FakeSerial {
    pub written: Vec<u8>,
    /// Byte length of each individual `write` call, in order (lets tests assert the
    /// header/payload split without re-deriving it from `written` alone).
    pub write_calls: Vec<usize>,
    pub sleeps: Vec<Duration>,
    pub drains: usize,
    pub discards: usize,
    /// Takes no bytes, as with CTS off.
    pub blocked: bool,
    /// What every `drain()` reports as still queued (simulates a stalled RTS/CTS send).
    pub pending_after_drain: usize,
    pub to_read: std::collections::VecDeque<Vec<u8>>,
}

#[cfg(test)]
impl FakeSerial {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue a chunk to be returned by the next `read()` call.
    pub fn push_incoming(&mut self, bytes: &[u8]) {
        self.to_read.push_back(bytes.to_vec());
    }
}

#[cfg(test)]
impl Transport for FakeSerial {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        if self.blocked {
            return Ok(0);
        }
        self.written.extend_from_slice(bytes);
        self.write_calls.push(bytes.len());
        Ok(bytes.len())
    }

    fn read(&mut self, _poll_timeout: Duration) -> Result<Vec<u8>> {
        Ok(self.to_read.pop_front().unwrap_or_default())
    }

    fn queued(&mut self) -> usize {
        self.pending_after_drain
    }

    fn discard(&mut self) {
        self.discards += 1;
    }

    fn drain(&mut self, _timeout: Duration, _cancelled: &dyn Fn() -> bool) -> usize {
        self.drains += 1;
        self.pending_after_drain
    }

    fn sleep(&mut self, d: Duration) {
        self.sleeps.push(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_serial_records_writes_and_sleeps() {
        let mut t = FakeSerial::new();
        t.write(&[1, 2, 3]).unwrap();
        t.sleep(Duration::from_millis(300));
        t.write(&[4]).unwrap();
        t.drain(Duration::from_millis(2000), &|| false);
        assert_eq!(t.written, vec![1, 2, 3, 4]);
        assert_eq!(t.write_calls, vec![3, 1]);
        assert_eq!(t.sleeps, vec![Duration::from_millis(300)]);
        assert_eq!(t.drains, 1);
    }

    #[test]
    fn fake_serial_read_returns_queued_chunks_then_empty() {
        let mut t = FakeSerial::new();
        t.push_incoming(&[1, 2]);
        t.push_incoming(&[3]);
        assert_eq!(t.read(Duration::from_millis(50)).unwrap(), vec![1, 2]);
        assert_eq!(t.read(Duration::from_millis(50)).unwrap(), vec![3]);
        assert_eq!(t.read(Duration::from_millis(50)).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn usb_serial_ports_on_each_system() {
        // Windows: whatever the system reports as USB (a CE-158X, an FTDI cable).
        assert!(is_usb_serial("COM3", true, "windows"));
        assert!(!is_usb_serial("COM1", false, "windows"));
        // macOS: the cu. device, never its tty. twin; by type or by name.
        assert!(is_usb_serial("/dev/cu.usbserial-D30IUOSH", true, "macos"));
        assert!(is_usb_serial("/dev/cu.usbserial-D30IUOSH", false, "macos"));
        assert!(is_usb_serial("/dev/cu.SLAB_USBtoUART", true, "macos"));
        assert!(!is_usb_serial("/dev/tty.usbserial-D30IUOSH", true, "macos"));
        assert!(!is_usb_serial(
            "/dev/cu.Bluetooth-Incoming-Port",
            false,
            "macos"
        ));
        // Linux: by type, or ttyUSB / ttyACM when udev can't tell.
        assert!(is_usb_serial("/dev/ttyUSB0", false, "linux"));
        assert!(is_usb_serial("/dev/ttyACM0", false, "linux"));
        assert!(!is_usb_serial("/dev/ttyS0", false, "linux"));
    }

    #[test]
    fn linux_ports_by_id() {
        let links = vec![
            (
                "/dev/serial/by-id/usb-FTDI_TTL232R_FTD4RJIR-if00-port0".to_string(),
                "/dev/ttyUSB0".into(),
            ),
            (
                "/dev/serial/by-id/usb-FTDI_FT232R_D30IUOSH-if00-port0".to_string(),
                "/dev/ttyUSB1".into(),
            ),
        ];
        let ports = vec![
            "/dev/ttyUSB1".to_string(),
            "/dev/ttyUSB0".to_string(),
            "/dev/ttyACM0".to_string(),
        ];
        assert_eq!(
            by_id_names(ports, &links),
            [
                "/dev/serial/by-id/usb-FTDI_FT232R_D30IUOSH-if00-port0",
                "/dev/serial/by-id/usb-FTDI_TTL232R_FTD4RJIR-if00-port0",
                "/dev/ttyACM0",
            ]
        );
        // No such folder (macOS, Windows, Linux without udev): nothing to rename.
        assert!(by_id_links("/nonexistent/by-id").is_empty());
    }

    #[test]
    fn emulator_socket_per_interface_in_the_configured_folder() {
        use crate::link::emulator_socket;
        use sharpdx::registry::Device;
        let mut entries = std::collections::BTreeMap::new();
        entries.insert(
            sharpdx::config::KEY_EMULATOR_DIR.to_string(),
            "/tmp/emul".to_string(),
        );
        let config = sharpdx::config::Config::from_entries_for_test(entries);
        assert_eq!(
            emulator_socket(Device::Pc1600, &config).unwrap(),
            "/tmp/emul/calcu1600-rs232c.serial"
        );
        assert_eq!(
            emulator_socket(Device::Pc1500, &config).unwrap(),
            "/tmp/emul/calcu1600-ce158.serial"
        );
        assert_eq!(emulator_socket(Device::Pc1403, &config), None);
    }

    #[test]
    fn emulator_socket_defaults_to_the_calc_u_folder() {
        let config = sharpdx::config::Config::from_entries_for_test(Default::default());
        let port =
            crate::link::emulator_socket(sharpdx::registry::Device::Pc1600, &config).unwrap();
        assert!(
            // By path component: the home folder is joined with `\` on Windows.
            std::path::Path::new(&port).ends_with("Calc-U-1600/calcu1600-rs232c.serial"),
            "{port}"
        );
    }

    /// The emulator's end open, but nobody reading: a write that finds no room comes back,
    /// and cancelling ends the send.
    #[cfg(unix)]
    #[test]
    fn a_pty_nobody_reads_can_be_cancelled() {
        use crate::monitor::{Event, Monitor};
        struct Stop(std::time::Instant);
        impl Monitor for Stop {
            fn event(&mut self, _: Event) {}
            fn cancelled(&self) -> bool {
                self.0.elapsed() > Duration::from_millis(300)
            }
        }
        let (mut master, mut slave) = (0, 0);
        let mut name = [0 as libc::c_char; 128];
        assert_eq!(unsafe { libc::openpty(&mut master, &mut slave, name.as_mut_ptr(), std::ptr::null_mut(), std::ptr::null_mut()) }, 0);
        let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_str().unwrap();
        let mut t = PtySerial::open(path).unwrap();
        // The header goes out at full speed: far more than the terminal holds.
        let data = vec![0u8; 1 << 20];
        let mut stop = Stop(std::time::Instant::now());
        let e = crate::sender::send_data(&mut t, PocketDevice::Pc1600Emul, data.len(), &data, false, &mut stop)
            .unwrap_err();
        assert!(e.code() == sharpdx::Code::RunCancelled, "{e}");
        assert!(stop.0.elapsed() < Duration::from_secs(2));
        unsafe {
            libc::close(master);
            libc::close(slave);
        }
    }
}
