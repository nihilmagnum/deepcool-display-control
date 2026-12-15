//! Основано на qt-deepcool (https://github.com/mymymy1303/qt-deepcool), MIT License,
//! текст лицензии в THIRD_PARTY_LICENSES.

use anyhow::{Result, ensure};

use crate::domain::metrics::{SystemMetrics, Temperature};

/// Пакет протокола экрана DeepCool MYSTIQUE.
pub struct Packet([u8; Packet::SIZE]);

impl Packet {
    pub(super) const SIZE: usize = 48;
    const HEADER: [u8; 2] = [0xAA, 0x2E];
    const RESPONSE_HEADER: [u8; 2] = [0x55, 0x2E];
    const PAYLOAD_START: usize = 3;
    const MAX_PAYLOAD: usize = 39;
    const SIGNATURE: &'static [u8; 4] = b"HIDC";
    const SIGNATURE_START: usize = 42;
    const CHECKSUM_START: usize = 46;
    const METRICS: u8 = 0x01;
    const STATUS: u8 = 0x10;
    const MACHINE_INFO_MODE: u8 = 0xFF;
    /// Выше этой температуры экран не показывает.
    const MAX_TEMPERATURE: i32 = 127;

    pub fn command(command: u8, payload: &[u8]) -> Self {
        assert!(payload.len() <= Self::MAX_PAYLOAD, "payload of command {command:#04x} is too long");
        let mut bytes = Self::blank(command);
        bytes[Self::PAYLOAD_START..Self::PAYLOAD_START + payload.len()].copy_from_slice(payload);
        Self::sealed(bytes)
    }

    pub fn status_request() -> Self {
        Self::command(Self::STATUS, &[])
    }

    /// На том же endpoint может запоздать ответ на предыдущий кадр.
    pub fn machine_info_status(response: &[u8]) -> Result<Option<bool>> {
        ensure!(response.len() >= Self::SIZE, "short screen status response: {} bytes", response.len());
        ensure!(response.starts_with(&Self::RESPONSE_HEADER), "invalid screen response header");
        match response[2] {
            Self::METRICS => Ok(None),
            Self::STATUS => Ok(Some(response[5] == Self::MACHINE_INFO_MODE)),
            // У части прошивок неподтверждённый режим приходит с нулевым кодом команды.
            0 => Ok(Some(false)),
            command => anyhow::bail!("unexpected screen response command {command:#04x}"),
        }
    }

    pub fn metrics(metrics: &SystemMetrics) -> Self {
        let gpu_temperature = Self::temperature(metrics.gpu_temperature);
        let mut bytes = Self::blank(Self::METRICS);
        bytes[3] = Self::temperature(metrics.cpu_temperature);
        bytes[6] = metrics.cpu_load.unwrap_or_default().value();
        bytes[9] = metrics.memory_usage.unwrap_or_default().value();
        bytes[11] = match gpu_temperature {
            0..=34 => 0x05,
            35..=37 => 0x06,
            _ => 0x09,
        };
        bytes[12] = 0x03;
        bytes[14] = gpu_temperature;
        bytes[15] = 0x05;
        bytes[17] = 0x06;
        bytes[18] = 0x0C;
        bytes[20] = 0x07;

        if let Some(frequency) = metrics.cpu_frequency {
            let megahertz = frequency.megahertz();
            let hundredths = ((megahertz % 1000) / 10) as u8;
            let decimal = (u16::from(hundredths) * 100).to_le_bytes();
            bytes[21] = (megahertz / 1000) as u8;
            bytes[23] = if hundredths < 10 { 0x0A } else { hundredths };
            bytes[24..26].copy_from_slice(&decimal);
            bytes[27..29].copy_from_slice(&decimal);
        }
        Self::sealed(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Неизвестная температура выводится нулём.
    fn temperature(temperature: Option<Temperature>) -> u8 {
        temperature.map_or(0, |temperature| temperature.celsius().clamp(0, Self::MAX_TEMPERATURE) as u8)
    }

    fn blank(command: u8) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        bytes[..Self::HEADER.len()].copy_from_slice(&Self::HEADER);
        bytes[Self::HEADER.len()] = command;
        bytes
    }

    /// Дописывает подпись и контрольную сумму: сумму всех байтов перед ней в little-endian.
    fn sealed(mut bytes: [u8; Self::SIZE]) -> Self {
        bytes[Self::SIGNATURE_START..Self::CHECKSUM_START].copy_from_slice(Self::SIGNATURE);
        let checksum: u16 = bytes[..Self::CHECKSUM_START].iter().map(|&byte| u16::from(byte)).sum();
        bytes[Self::CHECKSUM_START..].copy_from_slice(&checksum.to_le_bytes());
        Self(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::metrics::Frequency;

    #[test]
    fn seals_command_with_signature_and_checksum() {
        let bytes = Packet::status_request().as_bytes().to_vec();
        assert_eq!(bytes[..3], [0xAA, 0x2E, 0x10]);
        assert_eq!(bytes[42..], [0x48, 0x49, 0x44, 0x43, 0x00, 0x02]);
    }

    #[test]
    fn skips_a_late_metrics_acknowledgement_before_status() {
        let mut response = [0; Packet::SIZE];
        response[..3].copy_from_slice(&[0x55, 0x2E, 0x01]);
        assert_eq!(Packet::machine_info_status(&response).unwrap(), None);

        response[2] = 0x10;
        response[5] = 0xFF;
        assert_eq!(Packet::machine_info_status(&response).unwrap(), Some(true));
    }

    #[test]
    fn encodes_frequency_as_gigahertz_with_hundredths() {
        let metrics =
            SystemMetrics { cpu_frequency: Some(Frequency::from_megahertz(4250)), ..SystemMetrics::default() };
        let bytes = Packet::metrics(&metrics).as_bytes().to_vec();
        assert_eq!([bytes[21], bytes[23]], [4, 25]);
        assert_eq!(bytes[24..26], 2500u16.to_le_bytes());
    }

    #[test]
    fn leaves_missing_readings_zeroed_without_losing_cpu_temperature() {
        let packet = Packet::metrics(&SystemMetrics {
            cpu_temperature: Some(Temperature::from_celsius(53)),
            ..SystemMetrics::default()
        });
        let bytes = packet.as_bytes();
        assert_eq!(bytes[3], 53);
        assert_eq!([bytes[6], bytes[9], bytes[14]], [0; 3]);
        assert_eq!(bytes[21..29], [0; 8]);
    }
}
