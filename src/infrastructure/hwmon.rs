use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::metrics::Temperature;

/// Датчик температуры hwmon.
pub struct HwmonSensor {
    chip_name: String,
    input: PathBuf,
}

impl HwmonSensor {
    const ROOT: &'static str = "/sys/class/hwmon";
    const MAX_CHANNELS: u32 = 16;

    /// Предпочтение получает подписанный канал первой доступной микросхемы.
    pub fn find(chips: &[&str], labels: &[&str]) -> Option<Self> {
        fs::read_dir(Self::ROOT).ok()?.flatten().find_map(|entry| Self::in_chip(&entry.path(), chips, labels))
    }

    pub fn temperature(&self) -> Option<Temperature> {
        let millidegrees: i64 = fs::read_to_string(&self.input).ok()?.trim().parse().ok()?;
        // После переподключения номер hwmon может достаться другому устройству.
        if fs::read_to_string(self.input.parent()?.join("name")).ok()?.trim() != self.chip_name {
            return None;
        }
        Some(Temperature::from_celsius(i32::try_from(millidegrees / 1000).ok()?))
    }

    fn in_chip(chip: &Path, chips: &[&str], labels: &[&str]) -> Option<Self> {
        let name = fs::read_to_string(chip.join("name")).ok()?;
        if !chips.contains(&name.trim()) {
            return None;
        }
        let channels: Vec<u32> =
            (1..=Self::MAX_CHANNELS).filter(|channel| chip.join(format!("temp{channel}_input")).exists()).collect();
        let labeled = channels.iter().find(|channel| {
            fs::read_to_string(chip.join(format!("temp{channel}_label")))
                .is_ok_and(|label| labels.contains(&label.trim()))
        });
        let channel = labeled.or(channels.first())?;
        let sensor = Self { chip_name: name.trim().to_owned(), input: chip.join(format!("temp{channel}_input")) };
        sensor.temperature()?;
        Some(sensor)
    }
}

impl fmt::Display for HwmonSensor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.input.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_temperature_from_another_chip_at_the_same_path() {
        let directory = tempfile::tempdir().unwrap();
        let chip = directory.path();
        fs::write(chip.join("name"), "amdgpu\n").unwrap();
        fs::write(chip.join("temp1_input"), "57000").unwrap();
        let sensor = HwmonSensor::in_chip(chip, &["amdgpu"], &["edge"]).unwrap();

        fs::write(chip.join("name"), "nvme\n").unwrap();
        fs::write(chip.join("temp1_input"), "35000").unwrap();
        assert_eq!(sensor.temperature(), None);
    }
}
