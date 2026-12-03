//! Raw-HID access to the RK65 over the QMK/VIA protocol.
//!
//! Every "set lighting value" lands in the keyboard's flash, even without a save,
//! so this layer only lets an allowlisted set of commands reach the device and
//! never sends a set whose value is already there.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};

pub const VID: u16 = 0x342D;
pub const PID: u16 = 0xE481;
const USAGE_PAGE: u16 = 0xFF60;
const CONFIG_INTERFACE: i32 = 1;
const REPORT_LEN: usize = 32;
const TIMEOUT: Duration = Duration::from_secs(1);

const CMD_PROTOCOL_VERSION: u8 = 0x01;
const CMD_SET_VALUE: u8 = 0x07;
const CMD_GET_VALUE: u8 = 0x08;
const CMD_SAVE: u8 = 0x09;
const CHANNEL_RGB_MATRIX: u8 = 3;
const UNSUPPORTED: u8 = 0xFF;

const ID_BRIGHTNESS: u8 = 1;
const ID_EFFECT: u8 = 2;
const ID_SPEED: u8 = 3;
const ID_COLOR: u8 = 4;

pub const MAX_EFFECT: u8 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lighting {
    pub brightness: u8,
    pub effect: u8,
    pub speed: u8,
    pub hue: u8,
    pub sat: u8,
}

impl Lighting {
    pub fn clamped(mut self) -> Self {
        self.effect = self.effect.min(MAX_EFFECT);
        self
    }
}

/// Refuses anything outside the commands the brief allows: protocol version,
/// get/set of lighting values 1-4 on channel 3, and save on channel 3.
/// That keeps EEPROM reset (0x0A), bootloader jump (0x0B), keymap writes and
/// the RK-only channel 0 out of reach.
fn check_allowed(packet: &[u8]) -> Result<()> {
    let ok = match packet {
        [CMD_PROTOCOL_VERSION, ..] => true,
        [CMD_GET_VALUE | CMD_SET_VALUE, CHANNEL_RGB_MATRIX, id, ..] => (1..=4).contains(id),
        [CMD_SAVE, CHANNEL_RGB_MATRIX, ..] => true,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        bail!("refused command {:02X?}: not on the allowlist", &packet[..packet.len().min(3)])
    }
}

pub struct Keyboard {
    dev: HidDevice,
}

impl Keyboard {
    /// Finds the VIA interface: usage page 0xFF60, or interface 1 when the
    /// backend doesn't report usage pages.
    pub fn open(api: &mut HidApi) -> Result<Self> {
        api.refresh_devices()?;
        let candidates: Vec<_> = api
            .device_list()
            .filter(|d| d.vendor_id() == VID && d.product_id() == PID)
            .collect();
        if candidates.is_empty() {
            bail!("RK65 not found (USB {VID:04x}:{PID:04x})");
        }
        let info = candidates
            .iter()
            .find(|d| d.usage_page() == USAGE_PAGE)
            .or_else(|| candidates.iter().find(|d| d.interface_number() == CONFIG_INTERFACE))
            .ok_or_else(|| anyhow!("RK65 found, but not its lighting interface"))?;
        let dev = info.open_device(api).with_context(|| {
            format!(
                "could not open {} (on Linux, is the udev rule installed?)",
                info.path().to_string_lossy()
            )
        })?;
        let kb = Self { dev };
        let reply = kb.transact(&[CMD_PROTOCOL_VERSION])?;
        if reply[1..3] != [0x00, 0x0C] {
            eprintln!(
                "warning: VIA protocol {:02X}{:02X}, expected 000C",
                reply[1], reply[2]
            );
        }
        Ok(kb)
    }

    /// Whether the keyboard is still plugged in.
    pub fn present(api: &mut HidApi) -> bool {
        api.refresh_devices().is_ok()
            && api
                .device_list()
                .any(|d| d.vendor_id() == VID && d.product_id() == PID)
    }

    fn transact(&self, packet: &[u8]) -> Result<[u8; REPORT_LEN]> {
        check_allowed(packet)?;
        let mut out = [0u8; REPORT_LEN + 1]; // leading 0x00 = report ID
        out[1..=packet.len()].copy_from_slice(packet);
        self.dev.write(&out).context("write to keyboard failed")?;

        let mut buf = [0u8; REPORT_LEN];
        let deadline = std::time::Instant::now() + TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                bail!("keyboard did not answer command {:02X}", packet[0]);
            }
            let n = self
                .dev
                .read_timeout(&mut buf, left.as_millis() as i32)
                .context("read from keyboard failed")?;
            if n == 0 {
                continue;
            }
            if buf[0] == UNSUPPORTED {
                bail!("keyboard rejected command {:02X?}", &packet[..packet.len().min(3)]);
            }
            if buf[0] == packet[0] {
                return Ok(buf);
            }
            // A stray report from an earlier request: keep reading.
        }
    }

    fn get(&self, id: u8) -> Result<[u8; REPORT_LEN]> {
        self.transact(&[CMD_GET_VALUE, CHANNEL_RGB_MATRIX, id])
    }

    fn set(&self, id: u8, value: &[u8]) -> Result<()> {
        let mut p = vec![CMD_SET_VALUE, CHANNEL_RGB_MATRIX, id];
        p.extend_from_slice(value);
        self.transact(&p).map(|_| ())
    }

    pub fn read(&self) -> Result<Lighting> {
        let color = self.get(ID_COLOR)?;
        Ok(Lighting {
            brightness: self.get(ID_BRIGHTNESS)?[3],
            effect: self.get(ID_EFFECT)?[3],
            speed: self.get(ID_SPEED)?[3],
            hue: color[3],
            sat: color[4],
        })
    }

    /// Writes only the values that differ from what the keyboard holds now.
    /// Returns how many set commands were sent (each one is a flash write).
    pub fn apply(&self, target: Lighting) -> Result<usize> {
        let target = target.clamped();
        let now = self.read()?;
        let mut writes = 0;
        // Brightness rounds on write (153 reads back 151), so a value within
        // 2 of the target counts as already there; otherwise every apply of a
        // profile would rewrite it.
        if now.brightness.abs_diff(target.brightness) > 2 {
            self.set(ID_BRIGHTNESS, &[target.brightness])?;
            writes += 1;
        }
        if now.effect != target.effect {
            self.set(ID_EFFECT, &[target.effect])?;
            writes += 1;
        }
        if now.speed != target.speed {
            self.set(ID_SPEED, &[target.speed])?;
            writes += 1;
        }
        if (now.hue, now.sat) != (target.hue, target.sat) {
            self.set(ID_COLOR, &[target.hue, target.sat])?;
            writes += 1;
        }
        // No save (0x09): on this firmware every set already persists, so a
        // save would only be one more flash write.
        Ok(writes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist() {
        assert!(check_allowed(&[0x01]).is_ok());
        assert!(check_allowed(&[0x08, 3, 1]).is_ok());
        assert!(check_allowed(&[0x07, 3, 4, 170, 255]).is_ok());
        assert!(check_allowed(&[0x09, 3]).is_ok());

        assert!(check_allowed(&[0x0A]).is_err(), "EEPROM reset");
        assert!(check_allowed(&[0x0B]).is_err(), "bootloader jump");
        assert!(check_allowed(&[0x05, 0, 0, 0, 0, 4]).is_err(), "keymap write");
        assert!(check_allowed(&[0x07, 0, 1, 7]).is_err(), "RK channel 0");
        assert!(check_allowed(&[0x07, 3, 5, 0]).is_err(), "unknown value id");
        assert!(check_allowed(&[0x07, 3, 0, 0]).is_err(), "value id 0");
        assert!(check_allowed(&[]).is_err());
    }

    #[test]
    fn clamps_effect() {
        let l = Lighting { brightness: 255, effect: 200, speed: 0, hue: 0, sat: 0 };
        assert_eq!(l.clamped().effect, MAX_EFFECT);
    }
}
