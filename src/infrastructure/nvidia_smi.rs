use std::process::Command;
use std::thread;
use std::time::Duration;

use gtk::glib;

use crate::domain::metrics::Temperature;

/// Фоновый опрос температуры первой видеокарты NVIDIA.
pub struct NvidiaSmi {
    readings: async_channel::Receiver<Option<Temperature>>,
    latest: Option<Temperature>,
}

impl NvidiaSmi {
    const POLL_PERIOD: Duration = Duration::from_secs(5);

    pub fn detect() -> Option<Self> {
        glib::find_program_in_path("nvidia-smi")?;
        glib::find_program_in_path("timeout")?;
        let (sender, readings) = async_channel::bounded(1);
        thread::spawn(move || {
            while !sender.is_closed() {
                if sender.force_send(Self::query()).is_err() {
                    break;
                }
                thread::sleep(Self::POLL_PERIOD);
            }
        });
        Some(Self { readings, latest: None })
    }

    pub fn temperature(&mut self) -> Option<Temperature> {
        if let Ok(reading) = self.readings.try_recv() {
            self.latest = reading;
        }
        self.latest
    }

    fn query() -> Option<Temperature> {
        // Отдельный процесс ограничивает время запроса даже после выхода приложения.
        let output = Command::new("timeout")
            .args([
                "--signal=KILL",
                "2s",
                "nvidia-smi",
                "--id=0",
                "--query-gpu=temperature.gpu",
                "--format=csv,noheader,nounits",
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let celsius = std::str::from_utf8(&output.stdout).ok()?.lines().next()?.trim().parse().ok()?;
        Some(Temperature::from_celsius(celsius))
    }
}
