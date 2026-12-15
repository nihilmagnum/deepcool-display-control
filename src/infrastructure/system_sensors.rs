use std::fmt;
use std::time::{Duration, Instant};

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
    last_search: Instant,
}

impl SystemSensors {
    const CPU_CHIPS: [&'static str; 4] = ["k10temp", "zenpower", "coretemp", "cpu_thermal"];
    const CPU_LABELS: [&'static str; 3] = ["Tctl", "Tdie", "Package id 0"];
    const GPU_CHIPS: [&'static str; 3] = ["amdgpu", "nouveau", "radeon"];
    const GPU_LABELS: [&'static str; 1] = ["edge"];
    const SEARCH_INTERVAL: Duration = Duration::from_secs(5);

    pub fn detect() -> Self {
        Self {
            cpu_sensor: Self::find_cpu(),
            gpu_sensor: Self::find_gpu(None),
            cpu_load: CpuLoadMeter::start(),
            cpu_frequency: CpuFrequencyMeter::find(),
            last_search: Instant::now(),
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

    fn find_cpu() -> Option<HwmonSensor> {
        HwmonSensor::find(&Self::CPU_CHIPS, &Self::CPU_LABELS)
    }

    fn find_gpu(previous: Option<GpuSensor>) -> Option<GpuSensor> {
        HwmonSensor::find(&Self::GPU_CHIPS, &Self::GPU_LABELS)
            .map(GpuSensor::Hwmon)
            .or_else(|| previous.filter(|sensor| matches!(sensor, GpuSensor::NvidiaSmi(_))))
            .or_else(|| NvidiaSmi::detect().map(GpuSensor::NvidiaSmi))
    }

    fn measure<S, T>(
        sensor: &mut S,
        can_search: bool,
        read: impl Fn(&mut S) -> Option<T>,
        rediscover: impl FnOnce(&mut S),
    ) -> Option<T> {
        let value = read(sensor);
        if value.is_some() || !can_search {
            return value;
        }
        rediscover(sensor);
        read(sensor)
    }
}

impl MetricsSource for SystemSensors {
    fn sample(&mut self) -> SystemMetrics {
        let can_search = self.last_search.elapsed() >= Self::SEARCH_INTERVAL;
        if can_search {
            self.last_search = Instant::now();
        }
        SystemMetrics {
            cpu_temperature: Self::measure(
                &mut self.cpu_sensor,
                can_search,
                |sensor| sensor.as_ref()?.temperature(),
                |sensor| *sensor = Self::find_cpu(),
            ),
            cpu_load: self.cpu_load.load(),
            memory_usage: Meminfo::usage(),
            cpu_frequency: Self::measure(
                &mut self.cpu_frequency,
                can_search,
                |meter| meter.frequency(),
                |meter| *meter = CpuFrequencyMeter::find(),
            ),
            gpu_temperature: Self::measure(
                &mut self.gpu_sensor,
                can_search,
                |sensor| sensor.as_mut()?.temperature(),
                |sensor| *sensor = Self::find_gpu(sensor.take()),
            ),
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
