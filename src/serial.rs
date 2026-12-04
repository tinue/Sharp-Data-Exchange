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

use anyhow::{bail, Context, Result};

use crate::pocket_device::PocketDevice;

/// A byte-oriented transport to/from the Pocket Computer.
pub trait Transport {
    /// Write all of `bytes` at full transport speed (no per-byte pacing here — that's
    /// the caller's job via repeated small writes + `sleep`).
    fn write_all(&mut self, bytes: &[u8]) -> Result<()>;

    /// Read whatever is available within `poll_timeout`. Returns an empty `Vec` (not an
    /// error) when nothing arrived within the timeout, so callers can check their own
    /// watchdog deadline between polls.
    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>>;

    /// Block until the outgoing buffer is empty, giving up once it has made no progress
    /// for `timeout`. Returns the number of bytes still queued (0 = all sent).
    fn drain(&mut self, timeout: Duration) -> usize;

    /// Pause. Real transports actually sleep; test doubles just record the request.
    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        (**self).write_all(bytes)
    }

    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>> {
        (**self).read(poll_timeout)
    }

    fn drain(&mut self, timeout: Duration) -> usize {
        (**self).drain(timeout)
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
pub fn cts_stall_error(unsent: usize) -> anyhow::Error {
    anyhow::anyhow!(
        "{unsent} bytes not sent: the PC-1600 never raised CTS. Check that it waits in \
         LOAD \"COM1:\" with OUTSTAT \"COM1:\" set, and the RTS/CTS wires (crossed and \
         inverted), or retry with --no-flowcontrol"
    )
}

/// Real serial port, backed by the `serialport` crate.
pub struct RealSerial {
    port: Box<dyn serialport::SerialPort>,
}

impl RealSerial {
    /// Open `port_name` configured for `device` (baud rate per [`PocketDevice::baud_rate`],
    /// flow control as below): 8 data bits, no parity, 1 stop bit, hardware
    /// flow control iff `device.uses_hardware_flow_control(no_flow_control)`. On Unix, no exclusive
    /// lock (so a peer that already holds the port open doesn't make the open fail);
    /// Windows has no non-exclusive open mode for `serialport`, so this is skipped
    /// there and every open is exclusive.
    pub fn open(port_name: &str, device: PocketDevice, no_flow_control: bool) -> Result<RealSerial> {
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
        let builder = builder.exclusive(false);
        let port = builder
            .open()
            .with_context(|| format!("could not open serial port {port_name}"))?;
        Ok(RealSerial { port })
    }

    /// Enumerate candidate ports for auto-detection: `cu.usb*` on macOS, `ttyACM*` /
    /// `ttyUSB*` on Linux. Succeeds only when exactly one candidate matches;
    /// `pc1600emul` never calls this (its pseudo-terminal is never
    /// enumerated) and must be resolved via `--port` or the config-file default instead.
    ///
    /// Matches against the final path component (`serialport::available_ports()`
    /// returns a full device path on macOS/Linux, e.g. `/dev/cu.usbserial-XXXX`, not
    /// the bare device name).
    pub fn autodetect() -> Result<String> {
        let candidates = usb_serial_ports()?;
        match candidates.len() {
            1 => Ok(candidates[0].clone()),
            0 => bail!("no serial port found; specify --port explicitly"),
            n => bail!(
                "{n} candidate serial ports found ({}); specify --port explicitly",
                candidates.join(", ")
            ),
        }
    }
}

impl Transport for RealSerial {
    /// Under RTS/CTS a write times out whenever the OS buffer is full while CTS is off;
    /// keep retrying until [`STALL_TIMEOUT`] passes without a single byte accepted.
    fn write_all(&mut self, mut bytes: &[u8]) -> Result<()> {
        use std::io::{ErrorKind, Write};
        let mut last_progress = std::time::Instant::now();
        while !bytes.is_empty() {
            match self.port.write(bytes) {
                Ok(0) => bail!("serial write failed: port accepted no data"),
                Ok(n) => {
                    bytes = &bytes[n..];
                    last_progress = std::time::Instant::now();
                }
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    if last_progress.elapsed() >= STALL_TIMEOUT {
                        let queued = self.port.bytes_to_write().unwrap_or(0) as usize;
                        return Err(cts_stall_error(bytes.len() + queued));
                    }
                }
                Err(e) => return Err(e).context("serial write failed"),
            }
        }
        Ok(())
    }

    fn read(&mut self, poll_timeout: Duration) -> Result<Vec<u8>> {
        use std::io::Read;
        let _ = self.port.set_timeout(poll_timeout);
        let mut buf = [0u8; 4096];
        match self.port.read(&mut buf) {
            Ok(n) => Ok(buf[..n].to_vec()),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(Vec::new()),
            Err(e) => Err(e).context("serial read failed"),
        }
    }

    fn drain(&mut self, timeout: Duration) -> usize {
        let mut last = usize::MAX;
        let mut deadline = std::time::Instant::now() + timeout;
        loop {
            let queued = match self.port.bytes_to_write() {
                Ok(n) => n as usize,
                Err(_) => return 0,
            };
            if queued == 0 {
                return 0;
            }
            if queued < last {
                last = queued;
                deadline = std::time::Instant::now() + timeout;
            } else if std::time::Instant::now() >= deadline {
                return queued;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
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
/// read/write on the pty fd is exactly what's needed; a blocked write under the
/// emulator's RX back-pressure is the intended stand-in for a real RTS drop.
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
            .with_context(|| format!("could not open pty {path}"))?;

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
            bail!("tcgetattr failed on pty {path}: {}", std::io::Error::last_os_error());
        }
        termios.c_cflag |= libc::CREAD | libc::CLOCAL;
        unsafe { libc::cfmakeraw(&mut termios) };
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &termios) } != 0 {
            bail!("tcsetattr failed on pty {path}: {}", std::io::Error::last_os_error());
        }

        Ok(PtySerial { file })
    }
}

#[cfg(unix)]
impl Transport for PtySerial {
    fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        self.file.write_all(bytes).context("pty write failed")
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
        use std::io::Read;
        let mut buf = [0u8; 4096];
        let n = self.file.read(&mut buf).context("pty read failed")?;
        Ok(buf[..n].to_vec())
    }

    fn drain(&mut self, _timeout: Duration) -> usize {
        // No introspectable output queue for a plain fd (unlike `serialport`'s
        // `bytes_to_write`); a short pause is enough since local pty writes are
        // delivered to the line discipline essentially immediately.
        std::thread::sleep(Duration::from_millis(20));
        0
    }
}

/// Open the transport for `device`: [`PtySerial`] for `pc1600emul` (see its doc
/// comment for why), [`RealSerial`] for everything else. This is what
/// `get_cmd`/`put_cmd` actually open.
pub fn open_transport(port_name: &str, device: PocketDevice, no_flow_control: bool) -> Result<Box<dyn Transport>> {
    #[cfg(unix)]
    if device.is_emulator() {
        return Ok(Box::new(PtySerial::open(port_name)?));
    }
    Ok(Box::new(RealSerial::open(port_name, device, no_flow_control)?))
}

/// The USB serial ports plugged in, by full name (`/dev/cu.usbserial-…`, `COM3`): the
/// ports the system reports as USB, and on macOS and Linux also those whose name says so
/// (in case the type is unknown, e.g. Linux without udev). On Linux a port goes by its
/// stable name in `/dev/serial/by-id` (`usb-FTDI_TTL232R_FTD4RJIR-if00-port0`, with the
/// cable's serial number), not `ttyUSB0`, whose number depends on the order of plugging in.
pub fn usb_serial_ports() -> Result<Vec<String>> {
    let ports = serialport::available_ports().context("could not list serial ports")?;
    let ports: Vec<String> = ports
        .into_iter()
        .filter(|p| is_usb_serial(&p.port_name, matches!(p.port_type, serialport::SerialPortType::UsbPort(_)), OS))
        .map(|p| p.port_name)
        .collect();
    Ok(if OS == "linux" { by_id_names(ports, &by_id_links(BY_ID_DIR)) } else { ports })
}

/// Where Linux (udev) keeps a stable name for each serial device.
const BY_ID_DIR: &str = "/dev/serial/by-id";

/// The links in `dir`: each link's path and the device it points to.
fn by_id_links(dir: &str) -> Vec<(String, std::path::PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut links: Vec<(String, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| Some((e.path().to_str()?.to_string(), std::fs::canonicalize(e.path()).ok()?)))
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
            links.iter().find(|(_, target)| *target == dev).map_or(p, |(link, _)| link.clone())
        })
        .collect()
}

const OS: &str = std::env::consts::OS;

/// Whether a port is one of [`usb_serial_ports`]: `usb` is what the system says about
/// it. On macOS every device is there twice, as `tty.*` (for incoming calls) and `cu.*`:
/// only the `cu.` one counts.
fn is_usb_serial(name: &str, usb: bool, os: &str) -> bool {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match os {
        "macos" => base.starts_with("cu.") && (usb || base.starts_with("cu.usb")),
        "linux" => usb || base.starts_with("ttyACM") || base.starts_with("ttyUSB"),
        _ => usb,
    }
}

/// Resolve the port to use: explicit `--port` wins; for the emulator, the socket of the
/// interface in `emulator.dir`: `calcu1600-rs232c.serial` for `pc1600emul`,
/// `calcu1600-ce158.serial` for `pc1500emul` (the file names are fixed — the setting only
/// says which folder); otherwise auto-detect.
pub fn resolve_port(
    device: PocketDevice,
    explicit: Option<&str>,
    config: &crate::config::Config,
) -> Result<String> {
    if let Some(p) = explicit {
        return Ok(p.to_string());
    }
    if device.is_emulator() {
        // Joined with `/`, never `std::path::Path`: a Unix pty path, used only by the
        // `#[cfg(unix)]` PtySerial.
        return crate::decide::link::emulator_socket(device.to_registry_device(), config)
            .ok_or_else(|| anyhow::anyhow!("Calc-U-1600 has no serial socket for {device}"));
    }
    RealSerial::autodetect()
}

/// In-memory test double. Records every write and every requested sleep (in order) so
/// pacing logic can be asserted exactly, without actually waiting.
#[cfg(test)]
#[derive(Default)]
pub struct FakeSerial {
    pub written: Vec<u8>,
    /// Byte length of each individual `write_all` call, in order (lets tests assert the
    /// header/payload split without re-deriving it from `written` alone).
    pub write_calls: Vec<usize>,
    pub sleeps: Vec<Duration>,
    pub drains: usize,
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
    fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        self.written.extend_from_slice(bytes);
        self.write_calls.push(bytes.len());
        Ok(())
    }

    fn read(&mut self, _poll_timeout: Duration) -> Result<Vec<u8>> {
        Ok(self.to_read.pop_front().unwrap_or_default())
    }

    fn drain(&mut self, _timeout: Duration) -> usize {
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
        t.write_all(&[1, 2, 3]).unwrap();
        t.sleep(Duration::from_millis(300));
        t.write_all(&[4]).unwrap();
        t.drain(Duration::from_millis(2000));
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
    fn resolve_port_prefers_explicit() {
        let config = crate::config::Config::from_entries_for_test(Default::default());
        let port = resolve_port(PocketDevice::Pc1600Emul, Some("/dev/ttys006"), &config).unwrap();
        assert_eq!(port, "/dev/ttys006");
    }

    #[test]
    fn resolve_port_emulator_joins_configured_directory_with_fixed_filename() {
        let mut entries = std::collections::BTreeMap::new();
        entries.insert(crate::config::KEY_EMULATOR_DIR.to_string(), "/tmp/emul".to_string());
        let config = crate::config::Config::from_entries_for_test(entries);
        let port = resolve_port(PocketDevice::Pc1600Emul, None, &config).unwrap();
        assert_eq!(port, "/tmp/emul/calcu1600-rs232c.serial");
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
        assert!(!is_usb_serial("/dev/cu.Bluetooth-Incoming-Port", false, "macos"));
        // Linux: by type, or ttyUSB / ttyACM when udev can't tell.
        assert!(is_usb_serial("/dev/ttyUSB0", false, "linux"));
        assert!(is_usb_serial("/dev/ttyACM0", false, "linux"));
        assert!(!is_usb_serial("/dev/ttyS0", false, "linux"));
    }

    #[test]
    fn linux_ports_by_id() {
        let links = vec![
            ("/dev/serial/by-id/usb-FTDI_TTL232R_FTD4RJIR-if00-port0".to_string(), "/dev/ttyUSB0".into()),
            ("/dev/serial/by-id/usb-FTDI_FT232R_D30IUOSH-if00-port0".to_string(), "/dev/ttyUSB1".into()),
        ];
        let ports = vec!["/dev/ttyUSB1".to_string(), "/dev/ttyUSB0".to_string(), "/dev/ttyACM0".to_string()];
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
    fn resolve_port_emulator_ce158_for_the_pc1500() {
        let mut entries = std::collections::BTreeMap::new();
        entries.insert(crate::config::KEY_EMULATOR_DIR.to_string(), "/tmp/emul".to_string());
        let config = crate::config::Config::from_entries_for_test(entries);
        let port = resolve_port(PocketDevice::Pc1500Emul, None, &config).unwrap();
        assert_eq!(port, "/tmp/emul/calcu1600-ce158.serial");
    }

    #[test]
    fn resolve_port_emulator_defaults_to_the_calc_u_folder() {
        let config = crate::config::Config::from_entries_for_test(Default::default());
        let port = resolve_port(PocketDevice::Pc1600Emul, None, &config).unwrap();
        assert!(port.ends_with("/Calc-U-1600/calcu1600-rs232c.serial"), "{port}");
    }
}
