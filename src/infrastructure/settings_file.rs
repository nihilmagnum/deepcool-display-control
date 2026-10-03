use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::application::monitoring::ScreenSettingsRepository;
use crate::domain::rotation::Rotation;
use crate::domain::settings::{RefreshInterval, ScreenSettings};

#[derive(Serialize, Deserialize, Default)]
struct StoredSettings {
    rotation_degrees: Option<u16>,
    interval_seconds: Option<f64>,
}

/// Настройки в JSON-файле.
pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn stored(&self) -> Result<StoredSettings> {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).with_context(|| format!("cannot parse {}", self.path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(StoredSettings::default()),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", self.path.display())),
        }
    }
}

impl ScreenSettingsRepository for SettingsFile {
    fn load(&self) -> Result<ScreenSettings> {
        let stored = self.stored()?;
        let invalid = || format!("{} has invalid settings", self.path.display());
        let mut settings = ScreenSettings::default();
        if let Some(degrees) = stored.rotation_degrees {
            settings.rotation = Rotation::from_degrees(degrees).with_context(invalid)?;
        }
        if let Some(seconds) = stored.interval_seconds {
            let interval = Duration::try_from_secs_f64(seconds).with_context(invalid)?;
            settings.interval = RefreshInterval::new(interval).with_context(invalid)?;
        }
        Ok(settings)
    }

    fn save(&self, settings: &ScreenSettings) -> Result<()> {
        let stored = StoredSettings {
            rotation_degrees: Some(u16::from(settings.rotation.quarter_turns()) * 90),
            interval_seconds: Some(settings.interval.duration().as_secs_f64()),
        };
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory).with_context(|| format!("cannot create {}", directory.display()))?;
        }
        let text = serde_json::to_string_pretty(&stored)?;
        fs::write(&self.path, text).with_context(|| format!("cannot write {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_rotation_and_interval() {
        let directory = tempfile::tempdir().unwrap();
        let settings_file = SettingsFile::new(directory.path().join("settings.json"));
        let settings = ScreenSettings {
            rotation: Rotation::from_degrees(270).unwrap(),
            interval: RefreshInterval::new(Duration::from_millis(1500)).unwrap(),
        };

        settings_file.save(&settings).unwrap();
        assert_eq!(settings_file.load().unwrap(), settings);
    }
}
