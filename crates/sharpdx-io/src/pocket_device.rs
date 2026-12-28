//! The four `get`/`put` transport targets.
//!
//! This is a strict superset of [`sharpdx::registry::Device`]: the pure tokenizer/header
//! core only needs to know "CE-158 flavor" vs. "PC-1600 flavor" (`registry::Device`),
//! but the serial layer additionally needs to know real hardware vs. the pseudo-terminal
//! emulator, since that changes baud/flow-control/pacing even when the header flavor is
//! identical. Kept out of `registry`/`header` so the C ABI (`ffi.rs`) never has to know
//! about serial transport at all.

use std::time::Duration;

#[cfg(all(feature = "serial", feature = "audio"))]
use crate::settings::Settings;
use sharpdx::registry::Device;
#[cfg(all(feature = "serial", feature = "audio"))]
use sharpdx::registry::Link;

/// The most the stock CE-158 can, as Calc-U-1600 emulates it; the setup asks for it (`SETCOM`).
pub const CE158_BAUD: u32 = 2400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PocketDevice {
    Pc1500,
    Pc1600,
    Pc1600Emul,
    /// A PC-1500 in Calc-U-1600, or a PC-1600 there as a PC-1500: the emulated CE-158's
    /// pseudo-terminal.
    Pc1500Emul,
}

impl PocketDevice {
    pub fn is_pc1500_family(self) -> bool {
        matches!(self, Self::Pc1500 | Self::Pc1500Emul)
    }

    pub fn is_pc1600_family(self) -> bool {
        matches!(self, Self::Pc1600 | Self::Pc1600Emul)
    }

    /// True for the pseudo-terminal emulator links, which have no modem-control lines.
    pub fn is_emulator(self) -> bool {
        matches!(self, Self::Pc1600Emul | Self::Pc1500Emul)
    }

    /// Reject `--no-flowcontrol` for every device but a real PC-1600: the others never
    /// use RTS/CTS (the CE-158 has no handshake lines, the emulator's pseudo-terminal has
    /// none either), so there is nothing to turn off.
    pub fn check_no_flow_control(self, no_flow_control: bool) -> sharpdx::Result<()> {
        if no_flow_control && self != Self::Pc1600 {
            sharpdx::bail!(sharpdx::msg::port_no_flow_control());
        }
        Ok(())
    }

    /// True when the OS-level serial port is opened with RTS/CTS handshaking: a real
    /// PC-1600 unless `--no-flowcontrol` was given.
    pub fn uses_hardware_flow_control(self, no_flow_control: bool) -> bool {
        self == Self::Pc1600 && !no_flow_control
    }

    /// True when the sender must pace bytes itself because nothing reliably throttles
    /// it: the PC-1500 family (CE-158 has no handshake), the emulator (pseudo-terminal
    /// has no handshake lines), and a real PC-1600 with `--no-flowcontrol`.
    pub fn is_paced_send(self, no_flow_control: bool) -> bool {
        !self.uses_hardware_flow_control(no_flow_control)
    }

    /// The time of one character, for a link to be sent to at the speed the other end reads:
    /// the emulated CE-158, 10 bits at [`CE158_BAUD`]. Its pseudo-terminal takes
    /// bytes at any speed, and the progress would run far ahead of the load.
    pub fn line_pace(self) -> Option<Duration> {
        (self == Self::Pc1500Emul).then(|| Duration::from_micros(10 * 1_000_000 / u64::from(self.baud_rate())))
    }

    pub fn baud_rate(self) -> u32 {
        match self {
            Self::Pc1500 => 19200,
            Self::Pc1500Emul => CE158_BAUD,
            Self::Pc1600 | Self::Pc1600Emul => 9600,
        }
    }

    /// Idle-timeout fallback for `get`'s end-of-transfer watchdog (only used when the
    /// transfer length can't be determined from a header).
    pub fn idle_timeout_ms(self) -> u64 {
        if self.is_pc1500_family() {
            5000
        } else {
            500
        }
    }

    /// Maps down to the 2-variant device used by the pure tokenizer/header core.
    pub fn to_registry_device(self) -> Device {
        if self.is_pc1500_family() {
            Device::Pc1500
        } else {
            Device::Pc1600
        }
    }

    /// Hex-digit width for verbose address reporting: 4 for PC-1500 family (16-bit
    /// addresses), 6 for PC-1600 (24-bit addresses).
    pub fn addr_hex_width(self) -> usize {
        self.to_registry_device().addr_hex_width()
    }

    /// The CLI's spelling of this device, for narration/error messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pc1500 => "pc1500",
            Self::Pc1600 => "pc1600",
            Self::Pc1600Emul => "pc1600emul",
            Self::Pc1500Emul => "pc1500emul",
        }
    }
}

impl std::fmt::Display for PocketDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The transport target of `d` on a serial line or the emulator's socket.
#[cfg(all(feature = "serial", feature = "audio"))]
pub(crate) fn pocket_device(d: Device, link: Link) -> PocketDevice {
    match (d, link) {
        (Device::Pc1600, Link::Emulator) => PocketDevice::Pc1600Emul,
        (_, Link::Emulator) => PocketDevice::Pc1500Emul,
        (Device::Pc1600, _) => PocketDevice::Pc1600,
        _ => PocketDevice::Pc1500,
    }
}

/// `--no-flowcontrol`. The setting applies where the option would; typed, it must fit.
#[cfg(all(feature = "serial", feature = "audio"))]
pub(crate) fn no_flow_control(typed: Option<bool>, pocket: PocketDevice, s: &Settings) -> bool {
    typed.unwrap_or_else(|| pocket == PocketDevice::Pc1600 && s.flag(false, "no-flowcontrol"))
}

/// The link of a serial `get` or `put` for its hints, and whether it uses RTS/CTS.
#[cfg(all(feature = "serial", feature = "audio"))]
pub(crate) fn serial_link(pocket: PocketDevice, no_flow_control: bool) -> (Link, bool) {
    let via = if pocket.is_emulator() {
        Link::Emulator
    } else {
        Link::Serial
    };
    (via, pocket.uses_hardware_flow_control(no_flow_control))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc1500_family_facts() {
        let d = PocketDevice::Pc1500;
        assert!(d.is_pc1500_family());
        assert!(!d.is_pc1600_family());
        assert!(!d.is_emulator());
        for no_fc in [false, true] {
            assert!(!d.uses_hardware_flow_control(no_fc));
            assert!(d.is_paced_send(no_fc));
        }
        assert!(d.check_no_flow_control(true).is_err());
        assert_eq!(d.baud_rate(), 19200);
        assert_eq!(d.idle_timeout_ms(), 5000);
        assert_eq!(d.to_registry_device(), Device::Pc1500);
        assert_eq!(d.addr_hex_width(), 4);
    }

    #[test]
    fn pc1600_hardware_facts() {
        let d = PocketDevice::Pc1600;
        assert!(d.is_pc1600_family());
        assert!(!d.is_emulator());
        assert!(d.uses_hardware_flow_control(false));
        assert!(!d.is_paced_send(false));
        assert!(!d.uses_hardware_flow_control(true));
        assert!(d.is_paced_send(true));
        assert!(d.check_no_flow_control(true).is_ok());
        assert_eq!(d.baud_rate(), 9600);
        assert_eq!(d.idle_timeout_ms(), 500);
        assert_eq!(d.to_registry_device(), Device::Pc1600);
        assert_eq!(d.addr_hex_width(), 6);
    }

    #[test]
    fn pc1600_emulator_facts() {
        let d = PocketDevice::Pc1600Emul;
        assert!(d.is_pc1600_family());
        assert!(d.is_emulator());
        assert!(!d.uses_hardware_flow_control(false));
        assert!(d.is_paced_send(false));
        assert!(d.check_no_flow_control(true).is_err());
        assert_eq!(d.baud_rate(), 9600);
        assert_eq!(d.idle_timeout_ms(), 500);
        assert_eq!(d.to_registry_device(), Device::Pc1600);
        assert_eq!(d.addr_hex_width(), 6);
    }

    #[test]
    fn pc1500_emulator_facts() {
        let d = PocketDevice::Pc1500Emul;
        assert!(d.is_pc1500_family());
        assert!(d.is_emulator());
        assert!(!d.uses_hardware_flow_control(false));
        assert!(d.is_paced_send(false));
        assert!(d.check_no_flow_control(true).is_err());
        assert_eq!(d.baud_rate(), 2400);
        assert_eq!(d.idle_timeout_ms(), 5000);
        assert_eq!(d.to_registry_device(), Device::Pc1500);
        assert_eq!(d.addr_hex_width(), 4);
    }

    #[test]
    fn display_matches_cli_spelling() {
        assert_eq!(PocketDevice::Pc1500.to_string(), "pc1500");
        assert_eq!(PocketDevice::Pc1600.to_string(), "pc1600");
        assert_eq!(PocketDevice::Pc1600Emul.to_string(), "pc1600emul");
        assert_eq!(PocketDevice::Pc1500Emul.to_string(), "pc1500emul");
    }
}
