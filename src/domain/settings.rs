use std::time::Duration;

use thiserror::Error;

use crate::domain::rotation::Rotation;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("refresh interval must be at least {} ms", RefreshInterval::MIN.as_millis())]
pub struct IntervalError;

/// Как часто обновляются показания на экране.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshInterval(Duration);

impl RefreshInterval {
    pub const MIN: Duration = Duration::from_millis(200);
    // При преобразовании в f64 верхняя граница Duration округляется вверх до 2^64.
    pub const MAX_SECONDS: f64 = Duration::MAX.as_secs_f64().next_down();

    pub fn from_seconds(seconds: f64) -> Result<Self, IntervalError> {
        let interval = Duration::try_from_secs_f64(seconds).map_err(|_| IntervalError)?;
        if interval < Self::MIN {
            return Err(IntervalError);
        }
        Ok(Self(interval))
    }

    pub fn duration(self) -> Duration {
        self.0
    }
}

impl Default for RefreshInterval {
    fn default() -> Self {
        Self(Duration::from_secs(1))
    }
}

/// Настройки вывода показаний на экран.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenSettings {
    pub rotation: Rotation,
    pub interval: RefreshInterval,
}
