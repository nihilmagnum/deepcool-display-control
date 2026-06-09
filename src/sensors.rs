//! System metrics from sysfs/procfs: CPU temperature (hwmon), CPU load
//! (/proc/stat), RAM (/proc/meminfo), CPU frequency (cpufreq).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// nvidia-smi is a full process spawn (~10 ms) and keeps the GPU driver
/// awake, so it is polled at most this often; GPU temp changes slowly.
const NVIDIA_POLL_PERIOD: Duration = Duration::from_secs(5);

pub struct Sensors {
    cpu_temp_path: Option<PathBuf>,
    gpu_temp_path: Option<PathBuf>,
    nvidia_smi: bool,
    nvidia_cache: Option<(Instant, u8)>,
    cpufreq_paths: Vec<PathBuf>,
    prev_idle: u64,
    prev_total: u64,
}

impl Sensors {
    pub fn new() -> Self {
        let cpu_temp_path = find_hwmon_temp(
            &["k10temp", "zenpower", "coretemp", "cpu_thermal"],
            &["Tctl", "Tdie", "Package id 0"],
        );
        let gpu_temp_path = find_hwmon_temp(&["amdgpu", "nouveau", "radeon"], &["edge"]);
        let nvidia_smi = gpu_temp_path.is_none()
            && Command::new("nvidia-smi")
                .arg("-L")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
        Self {
            cpu_temp_path,
            gpu_temp_path,
            nvidia_smi,
            nvidia_cache: None,
            cpufreq_paths: find_cpufreq_paths(),
            prev_idle: 0,
            prev_total: 0,
        }
    }

    pub fn describe(&self) -> String {
        format!(
            "CPU temp: {} | GPU temp: {}",
            self.cpu_temp_path
                .as_deref()
                .map_or("не найден".into(), |p| p.display().to_string()),
            self.gpu_temp_path
                .as_deref()
                .map_or(
                    if self.nvidia_smi { "nvidia-smi".into() } else { "не найден".into() },
                    |p| p.display().to_string()
                ),
        )
    }

    pub fn cpu_temp(&self) -> u8 {
        self.cpu_temp_path
            .as_deref()
            .and_then(read_millideg)
            .unwrap_or(0)
    }

    pub fn gpu_temp(&mut self) -> u8 {
        if let Some(t) = self.gpu_temp_path.as_deref().and_then(read_millideg) {
            return t;
        }
        if self.nvidia_smi {
            if let Some((at, t)) = self.nvidia_cache {
                if at.elapsed() < NVIDIA_POLL_PERIOD {
                    return t;
                }
            }
            if let Ok(out) = Command::new("nvidia-smi")
                .args(["--query-gpu=temperature.gpu", "--format=csv,noheader,nounits"])
                .output()
            {
                if let Ok(t) = String::from_utf8_lossy(&out.stdout).trim().parse::<u8>() {
                    self.nvidia_cache = Some((Instant::now(), t));
                    return t;
                }
            }
            // не дёргать сломанный nvidia-smi каждую секунду
            self.nvidia_cache = Some((Instant::now(), 0));
        }
        0
    }

    /// CPU usage since the previous call (first call returns 0).
    pub fn cpu_usage(&mut self) -> u8 {
        let Ok(stat) = fs::read_to_string("/proc/stat") else {
            return 0;
        };
        let fields: Vec<u64> = stat
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse().ok())
            .collect();
        if fields.len() < 5 {
            return 0;
        }
        let idle = fields[3] + fields[4]; // idle + iowait
        let total: u64 = fields.iter().sum();
        let (d_idle, d_total) = (idle - self.prev_idle, total - self.prev_total);
        let first_call = self.prev_total == 0;
        self.prev_idle = idle;
        self.prev_total = total;
        if first_call || d_total == 0 {
            return 0;
        }
        (100 - d_idle * 100 / d_total) as u8
    }

    pub fn ram_usage(&self) -> u8 {
        let Ok(meminfo) = fs::read_to_string("/proc/meminfo") else {
            return 0;
        };
        let field = |name: &str| -> Option<u64> {
            meminfo
                .lines()
                .find(|l| l.starts_with(name))?
                .split_whitespace()
                .nth(1)?
                .parse()
                .ok()
        };
        match (field("MemTotal:"), field("MemAvailable:")) {
            (Some(total), Some(avail)) if total > 0 => {
                ((total.saturating_sub(avail)) * 100 / total) as u8
            }
            _ => 0,
        }
    }

    /// Maximum current core frequency in MHz.
    pub fn cpu_mhz(&self) -> u16 {
        let max_khz: u64 = self
            .cpufreq_paths
            .iter()
            .filter_map(|p| fs::read_to_string(p).ok()?.trim().parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        if max_khz > 0 {
            (max_khz / 1000).min(u16::MAX as u64) as u16
        } else {
            3500
        }
    }
}

fn find_cpufreq_paths() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path().join("cpufreq/scaling_cur_freq"))
        .filter(|p| p.exists())
        .collect()
}

/// Locate tempN_input of the first hwmon whose name matches, preferring
/// channels with a matching label.
fn find_hwmon_temp(names: &[&str], preferred_labels: &[&str]) -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/hwmon").ok()?;
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(name) = fs::read_to_string(dir.join("name")) else {
            continue;
        };
        if !names.contains(&name.trim()) {
            continue;
        }
        let mut fallback = None;
        for n in 1..=16 {
            let input = dir.join(format!("temp{n}_input"));
            if !input.exists() {
                continue;
            }
            if fallback.is_none() {
                fallback = Some(input.clone());
            }
            if let Ok(label) = fs::read_to_string(dir.join(format!("temp{n}_label"))) {
                if preferred_labels.contains(&label.trim()) {
                    return Some(input);
                }
            }
        }
        if fallback.is_some() {
            return fallback;
        }
    }
    None
}

fn read_millideg(path: &Path) -> Option<u8> {
    let milli: i64 = fs::read_to_string(path).ok()?.trim().parse().ok()?;
    Some((milli / 1000).clamp(0, 127) as u8)
}
