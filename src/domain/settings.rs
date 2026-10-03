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

    pub fn new(interval: Duration) -> Result<Self, IntervalError> {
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
