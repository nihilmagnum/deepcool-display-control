use std::fmt;

use crate::application::monitoring::MetricsSource;
use crate::domain::metrics::{SystemMetrics, Temperature};
use crate::infrastructure::cpufreq::CpuFrequencyMeter;
use crate::infrastructure::hwmon::HwmonSensor;
use crate::infrastructure::nvidia_smi::NvidiaSmi;
use crate::infrastructure::procfs::{CpuLoadMeter, Meminfo};

/// Датчики системы из hwmon, procfs, cpufreq и nvidia-smi.
pub struct SystemSensors {
    cpu_sensor: Option<HwmonSensor>,
    gpu_sensor: Option<GpuSensor>,
    cpu_load: CpuLoadMeter,
    cpu_frequency: CpuFrequencyMeter,
}

impl SystemSensors {
    const CPU_CHIPS: [&'static str; 4] = ["k10temp", "zenpower", "coretemp", "cpu_thermal"];
    const CPU_LABELS: [&'static str; 3] = ["Tctl", "Tdie", "Package id 0"];
    const GPU_CHIPS: [&'static str; 3] = ["amdgpu", "nouveau", "radeon"];
    const GPU_LABELS: [&'static str; 1] = ["edge"];

    pub fn detect() -> Self {
        let gpu_sensor = HwmonSensor::find(&Self::GPU_CHIPS, &Self::GPU_LABELS)
            .map(GpuSensor::Hwmon)
            .or_else(|| NvidiaSmi::detect().map(GpuSensor::NvidiaSmi));
        Self {
            cpu_sensor: HwmonSensor::find(&Self::CPU_CHIPS, &Self::CPU_LABELS),
            gpu_sensor,
            cpu_load: CpuLoadMeter::start(),
            cpu_frequency: CpuFrequencyMeter::find(),
        }
    }

    /// Откуда берутся температуры процессора и видеокарты.
    pub fn sources(&self) -> String {
        format!(
            "CPU temperature: {}, GPU temperature: {}",
            Self::source(self.cpu_sensor.as_ref()),
            Self::source(self.gpu_sensor.as_ref()),
        )
    }

    fn source(sensor: Option<&impl fmt::Display>) -> String {
        sensor.map_or_else(|| "not found".to_owned(), ToString::to_string)
    }
}

impl MetricsSource for SystemSensors {
    fn sample(&mut self) -> SystemMetrics {
        SystemMetrics {
            cpu_temperature: self.cpu_sensor.as_ref().and_then(HwmonSensor::temperature),
            cpu_load: self.cpu_load.load(),
            memory_usage: Meminfo::usage(),
            cpu_frequency: self.cpu_frequency.frequency(),
            gpu_temperature: self.gpu_sensor.as_mut().and_then(GpuSensor::temperature),
        }
    }
}

/// Датчик температуры видеокарты.
enum GpuSensor {
    Hwmon(HwmonSensor),
    NvidiaSmi(NvidiaSmi),
}

impl GpuSensor {
    fn temperature(&mut self) -> Option<Temperature> {
        match self {
            Self::Hwmon(sensor) => sensor.temperature(),
            Self::NvidiaSmi(nvidia_smi) => nvidia_smi.temperature(),
        }
    }
}

impl fmt::Display for GpuSensor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hwmon(sensor) => write!(formatter, "{sensor}"),
            Self::NvidiaSmi(_) => formatter.write_str("nvidia-smi"),
        }
    }
}
