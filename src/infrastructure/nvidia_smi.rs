use std::process::Command;
use std::time::{Duration, Instant};

use crate::domain::metrics::Temperature;

/// Температура видеокарты NVIDIA по данным nvidia-smi.
pub struct NvidiaSmi {
    last: Option<Reading>,
}

/// Показание nvidia-smi и момент, когда оно получено.
struct Reading {
    at: Instant,
    temperature: Option<Temperature>,
}

impl NvidiaSmi {
    /// Каждый запрос запускает процесс (около 10 мс) и будит драйвер видеокарты, а температура видеокарты
    /// меняется медленно, поэтому nvidia-smi опрашивается не чаще этого.
    const POLL_PERIOD: Duration = Duration::from_secs(5);

    /// `None`, если nvidia-smi не установлен или не видит видеокарту.
    pub fn detect() -> Option<Self> {
        let listed = Command::new("nvidia-smi").arg("-L").output().is_ok_and(|output| output.status.success());
        listed.then_some(Self { last: None })
    }

    /// Неудачный запрос тоже запоминается, чтобы сломанный nvidia-smi не запускался при каждом обновлении.
    pub fn temperature(&mut self) -> Option<Temperature> {
        match &self.last {
            Some(last) if last.at.elapsed() < Self::POLL_PERIOD => last.temperature,
            _ => {
                let temperature = Self::query();
                self.last = Some(Reading { at: Instant::now(), temperature });
                temperature
            }
        }
    }

    fn query() -> Option<Temperature> {
        let output = Command::new("nvidia-smi")
            .args(["--query-gpu=temperature.gpu", "--format=csv,noheader,nounits"])
            .output()
            .ok()?;
        let celsius = String::from_utf8_lossy(&output.stdout).trim().parse().ok()?;
        Some(Temperature::from_celsius(celsius))
    }
}
