//! USB protocol for the DeepCool MYSTIQUE 240/360 LCD.
//!
//! Based on qt-deepcool (https://github.com/mymymy1303/qt-deepcool),
//! MIT License, see THIRD_PARTY_LICENSES. Protocol reverse-engineered
//! there from the Windows DeepCreative software.
//!
//! Every packet is 48 bytes:
//!   [0xAA 0x2E] [cmd] [39-byte payload] ["HIDC"] [u16 LE checksum of bytes 0..46]
//! Init/config commands go to endpoint 0x01, display updates to 0x02.

use rusb::{DeviceHandle, GlobalContext};
use std::thread::sleep;
use std::time::Duration;

pub const VENDOR_ID: u16 = 0x3633;
pub const PRODUCT_ID: u16 = 0x0009;

const EP_INIT_OUT: u8 = 0x01;
const EP_INIT_IN: u8 = 0x81;
const EP_DATA_OUT: u8 = 0x02;
const EP_DATA_IN: u8 = 0x82;
const INTERFACE: u8 = 0;
const USB_TIMEOUT: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Copy, Default)]
pub struct Metrics {
    pub cpu_temp: u8,  // °C, 0..=127
    pub cpu_usage: u8, // %
    pub ram_usage: u8, // %
    pub gpu_temp: u8,  // °C, 0 if unknown
    pub cpu_mhz: u16,
}

fn build_packet(cmd: u8, payload: &[u8]) -> [u8; 48] {
    assert!(payload.len() <= 39);
    let mut pkt = [0u8; 48];
    pkt[0] = 0xAA;
    pkt[1] = 0x2E;
    pkt[2] = cmd;
    pkt[3..3 + payload.len()].copy_from_slice(payload);
    finalize_packet(&mut pkt);
    pkt
}

fn finalize_packet(pkt: &mut [u8; 48]) {
    pkt[42..46].copy_from_slice(b"HIDC");
    let checksum: u16 = pkt[..46].iter().map(|&b| b as u16).sum();
    pkt[46] = (checksum & 0xFF) as u8;
    pkt[47] = (checksum >> 8) as u8;
}

pub struct Mystique {
    handle: DeviceHandle<GlobalContext>,
}

impl Mystique {
    pub fn open() -> Result<Self, String> {
        let devices = rusb::devices().map_err(|e| format!("libusb: {e}"))?;
        let dev = devices
            .iter()
            .find(|d| {
                d.device_descriptor().is_ok_and(|desc| {
                    desc.vendor_id() == VENDOR_ID && desc.product_id() == PRODUCT_ID
                })
            })
            .ok_or(format!(
                "DeepCool MYSTIQUE ({VENDOR_ID:04x}:{PRODUCT_ID:04x}) не найден — проверьте подключение USB"
            ))?;
        let handle = dev.open().map_err(|e| match e {
            rusb::Error::Access => {
                "нет прав доступа к устройству — запустите от root или установите udev-правило (см. README)"
                    .to_string()
            }
            e => format!("не удалось открыть устройство: {e}"),
        })?;
        handle.set_auto_detach_kernel_driver(true).ok();
        handle
            .claim_interface(INTERFACE)
            .map_err(|e| format!("не удалось захватить интерфейс {INTERFACE}: {e}"))?;
        Ok(Self { handle })
    }

    /// Send a packet and read the (ignored) response; timeouts on read are tolerated.
    fn transfer(&self, ep_out: u8, ep_in: u8, pkt: &[u8; 48]) -> rusb::Result<[u8; 64]> {
        self.handle.write_bulk(ep_out, pkt, USB_TIMEOUT)?;
        let mut buf = [0u8; 64];
        match self.handle.read_bulk(ep_in, &mut buf, USB_TIMEOUT) {
            Ok(_) | Err(rusb::Error::Timeout) => Ok(buf),
            Err(e) => Err(e),
        }
    }

    fn send_init(&self, cmd: u8, payload: &[u8]) -> rusb::Result<[u8; 64]> {
        self.transfer(EP_INIT_OUT, EP_INIT_IN, &build_packet(cmd, payload))
    }

    /// Activate Machine Info mode. Required after a cold boot, harmless otherwise.
    /// Returns true if the device confirmed the mode switch.
    pub fn init(&self, rotation: u8) -> rusb::Result<bool> {
        self.send_init(0x12, &[])?; // device info request
        sleep(Duration::from_millis(10));

        self.send_init(0x02, &[0x01, 0x00, rotation & 0x03, 0x01, 0x24])?; // config + rotation
        sleep(Duration::from_millis(10));

        self.send_init(0x03, &[0x01])?;
        self.send_init(0x04, &[0x05, 0x00, 0x00, 0x01])?;
        self.send_init(0x07, &[0x00, 0x02])?;
        self.send_init(0x08, &[0x00, 0x04])?;
        self.send_init(0x05, &[0x01, 0x01])?;
        self.send_init(0x0B, &[])?;
        self.send_init(0x06, &[0x01])?;
        sleep(Duration::from_millis(10));

        self.send_init(0x15, &[0x2D, 0x2D])?;
        self.send_init(0x16, &[0x2D, 0x2D])?;
        self.send_init(0x17, &[0x2D, 0x2D])?;
        sleep(Duration::from_millis(10));

        // Mode switch into Machine Info
        self.send_init(0x0A, &[0xEA, 0x07, 0x02, 0x02, 0x02, 0x27, 0x21, 0x00])?;
        sleep(Duration::from_millis(100));

        // Status: response byte 5 is 0xFF in Machine Info mode.
        // The device answers 0x10 only on the data endpoint, not the init one.
        let resp = self.transfer(EP_DATA_OUT, EP_DATA_IN, &build_packet(0x10, &[]))?;
        Ok(resp[5] == 0xFF)
    }

    /// Push current metrics to the LCD.
    pub fn update(&self, m: &Metrics) -> rusb::Result<()> {
        // The Windows software polls status before every frame; the device
        // expects this rhythm, so we keep it.
        self.transfer(EP_DATA_OUT, EP_DATA_IN, &build_packet(0x10, &[]))?;

        let mut pkt = [0u8; 48];
        pkt[0] = 0xAA;
        pkt[1] = 0x2E;
        pkt[2] = 0x01;
        pkt[3] = m.cpu_temp.min(127);
        pkt[6] = m.cpu_usage.min(100);
        pkt[9] = m.ram_usage.min(100);
        pkt[11] = match m.gpu_temp {
            0..=34 => 0x05,
            35..=37 => 0x06,
            _ => 0x09,
        };
        pkt[12] = 0x03;
        pkt[14] = m.gpu_temp.min(127);
        pkt[15] = 0x05;
        pkt[17] = 0x06;
        pkt[18] = 0x0C;
        pkt[20] = 0x07;

        // CPU frequency, shown as X.YY GHz
        pkt[21] = (m.cpu_mhz / 1000) as u8;
        let hundredths = ((m.cpu_mhz % 1000) / 10) as u8;
        pkt[23] = if hundredths < 10 { 0x0A } else { hundredths };
        let decimal = (hundredths as u16) * 100;
        pkt[24] = (decimal & 0xFF) as u8;
        pkt[25] = (decimal >> 8) as u8;
        pkt[27] = (decimal & 0xFF) as u8;
        pkt[28] = (decimal >> 8) as u8;

        finalize_packet(&mut pkt);
        self.transfer(EP_DATA_OUT, EP_DATA_IN, &pkt)?;
        Ok(())
    }
}
