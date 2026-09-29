use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::metrics::Temperature;

/// Датчик температуры hwmon.
pub struct HwmonSensor {
    input: PathBuf,
}

impl HwmonSensor {
    const ROOT: &'static str = "/sys/class/hwmon";
    const MAX_CHANNELS: u32 = 16;

    /// Датчик первой найденной микросхемы из `chips`: канал с подписью из `labels`, а если такого нет, первый канал.
    pub fn find(chips: &[&str], labels: &[&str]) -> Option<Self> {
        fs::read_dir(Self::ROOT).ok()?.flatten().find_map(|entry| Self::in_chip(&entry.path(), chips, labels))
    }

    pub fn temperature(&self) -> Option<Temperature> {
        let millidegrees: i64 = fs::read_to_string(&self.input).ok()?.trim().parse().ok()?;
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
        Some(Self { input: chip.join(format!("temp{channel}_input")) })
    }
}

impl fmt::Display for HwmonSensor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.input.display())
    }
}
