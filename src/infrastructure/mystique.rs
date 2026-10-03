//! Основано на qt-deepcool (https://github.com/mymymy1303/qt-deepcool), MIT License,
//! текст лицензии в THIRD_PARTY_LICENSES.

use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use rusb::{DeviceHandle, GlobalContext};

use crate::application::monitoring::{Connection, Screen, ScreenConnector};
use crate::domain::metrics::SystemMetrics;
use crate::domain::rotation::Rotation;
use crate::infrastructure::mystique_packet::Packet;

/// Подключение к экрану DeepCool MYSTIQUE по USB.
pub struct MystiqueUsb;

impl ScreenConnector for MystiqueUsb {
    fn connect(&self, rotation: Rotation) -> Result<Connection> {
        let screen = Mystique::open()?;
        let confirmed = screen.start(rotation).context("cannot initialize the screen")?;
        Ok(Connection { screen: Box::new(screen), confirmed })
    }
}

/// Пара bulk endpoint'ов: для запроса и для ответа.
struct Endpoints {
    request: u8,
    response: u8,
}

/// Экран СЖО DeepCool MYSTIQUE 240/360.
struct Mystique {
    handle: DeviceHandle<GlobalContext>,
}

impl Mystique {
    const VENDOR_ID: u16 = 0x3633;
    const PRODUCT_ID: u16 = 0x0009;
    const INTERFACE: u8 = 0;
    const TIMEOUT: Duration = Duration::from_secs(1);
    const RESPONSE_SIZE: usize = 64;
    const SETUP: Endpoints = Endpoints { request: 0x01, response: 0x81 };
    const DATA: Endpoints = Endpoints { request: 0x02, response: 0x82 };
    const CONFIGURE: u8 = 0x02;
    const SWITCH_MODE: u8 = 0x0A;
    const STATUS: u8 = 0x10;
    const DEVICE_INFO: u8 = 0x12;
    /// Байт 5 ответа на `STATUS`, когда экран в режиме Machine Info.
    const MACHINE_INFO_MODE: u8 = 0xFF;

    fn open() -> Result<Self> {
        let device = rusb::devices()
            .context("cannot list USB devices")?
            .iter()
            .find(|device| {
                device.device_descriptor().is_ok_and(|descriptor| {
                    descriptor.vendor_id() == Self::VENDOR_ID && descriptor.product_id() == Self::PRODUCT_ID
                })
            })
            .with_context(|| {
                format!("DeepCool MYSTIQUE ({:04x}:{:04x}) is not connected", Self::VENDOR_ID, Self::PRODUCT_ID)
            })?;
        let handle = device.open().map_err(|error| match error {
            rusb::Error::Access => anyhow!("no access to the screen: run as root or install the udev rule"),
            error => anyhow!(error).context("cannot open the screen"),
        })?;
        handle.set_auto_detach_kernel_driver(true).ok();
        handle.claim_interface(Self::INTERFACE).map_err(|error| match error {
            rusb::Error::Busy => anyhow!("the screen is used by another program, e.g. the deepcool-display service"),
            error => anyhow!(error).context(format!("cannot claim USB interface {}", Self::INTERFACE)),
        })?;
        Ok(Self { handle })
    }

    /// Переводит экран в режим Machine Info, без которого после холодного старта ПК экран показывает логотип
    /// и не выводит показания. Возвращает, подтвердил ли экран переход.
    fn start(&self, rotation: Rotation) -> Result<bool> {
        let pause = Duration::from_millis(10);
        self.setup(Self::DEVICE_INFO, &[])?;
        sleep(pause);
        self.setup(Self::CONFIGURE, &[0x01, 0x00, rotation.quarter_turns(), 0x01, 0x24])?;
        sleep(pause);

        // Назначение этих команд неизвестно, их шлёт DeepCreative.
        self.setup(0x03, &[0x01])?;
        self.setup(0x04, &[0x05, 0x00, 0x00, 0x01])?;
        self.setup(0x07, &[0x00, 0x02])?;
        self.setup(0x08, &[0x00, 0x04])?;
        self.setup(0x05, &[0x01, 0x01])?;
        self.setup(0x0B, &[])?;
        self.setup(0x06, &[0x01])?;
        sleep(pause);
        self.setup(0x15, &[0x2D, 0x2D])?;
        self.setup(0x16, &[0x2D, 0x2D])?;
        self.setup(0x17, &[0x2D, 0x2D])?;
        sleep(pause);

        self.setup(Self::SWITCH_MODE, &[0xEA, 0x07, 0x02, 0x02, 0x02, 0x27, 0x21, 0x00])?;
        sleep(Duration::from_millis(100));
        Ok(self.status()?[5] == Self::MACHINE_INFO_MODE)
    }

    fn setup(&self, command: u8, payload: &[u8]) -> rusb::Result<()> {
        self.transfer(&Self::SETUP, &Packet::command(command, payload)).map(drop)
    }

    /// Экран отвечает на запрос состояния только через endpoint'ы показаний.
    fn status(&self) -> rusb::Result<[u8; Self::RESPONSE_SIZE]> {
        self.transfer(&Self::DATA, &Packet::command(Self::STATUS, &[]))
    }

    /// Отправляет пакет и читает ответ; если ответа нет, возвращает нули.
    fn transfer(&self, endpoints: &Endpoints, packet: &Packet) -> rusb::Result<[u8; Self::RESPONSE_SIZE]> {
        self.handle.write_bulk(endpoints.request, packet.as_bytes(), Self::TIMEOUT)?;
        let mut response = [0; Self::RESPONSE_SIZE];
        match self.handle.read_bulk(endpoints.response, &mut response, Self::TIMEOUT) {
            Ok(_) | Err(rusb::Error::Timeout) => Ok(response),
            Err(error) => Err(error),
        }
    }
}

impl Screen for Mystique {
    fn show(&mut self, metrics: &SystemMetrics) -> Result<()> {
        // Перед каждым кадром экран ждёт запроса состояния, как от DeepCreative.
        self.status().context("cannot request the screen status")?;
        self.transfer(&Self::DATA, &Packet::metrics(metrics)).context("cannot send metrics to the screen")?;
        Ok(())
    }
}
