use std::fs;
use std::path::PathBuf;

use crate::domain::metrics::Frequency;

/// Частота процессора по cpufreq: наибольшая среди ядер.
pub struct CpuFrequencyMeter {
    inputs: Vec<PathBuf>,
}

impl CpuFrequencyMeter {
    const ROOT: &'static str = "/sys/devices/system/cpu";

    pub fn find() -> Self {
        let inputs = fs::read_dir(Self::ROOT)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path().join("cpufreq/scaling_cur_freq"))
                    .filter(|input| input.exists())
                    .collect()
            })
            .unwrap_or_default();
        Self { inputs }
    }

    pub fn frequency(&self) -> Option<Frequency> {
        let kilohertz = self
            .inputs
            .iter()
            .filter_map(|input| fs::read_to_string(input).ok()?.trim().parse::<u64>().ok())
            .max()
            .filter(|&kilohertz| kilohertz > 0)?;
        Some(Frequency::from_megahertz(u32::try_from(kilohertz / 1000).ok()?))
    }
}
