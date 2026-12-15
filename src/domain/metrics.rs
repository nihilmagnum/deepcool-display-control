use std::fmt;

/// Температура в градусах Цельсия.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Temperature {
    celsius: i32,
}

impl Temperature {
    pub fn from_celsius(celsius: i32) -> Self {
        Self { celsius }
    }

    pub fn celsius(self) -> i32 {
        self.celsius
    }
}

impl fmt::Display for Temperature {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}°C", self.celsius)
    }
}

/// Доля в процентах, от 0 до 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Percentage(u8);

impl Percentage {
    /// Доля `part` от `whole` с округлением вниз; от пустого целого доля нулевая.
    pub fn of(part: u64, whole: u64) -> Self {
        if whole == 0 {
            return Self(0);
        }
        Self((u128::from(part.min(whole)) * 100 / u128::from(whole)) as u8)
    }

    pub fn value(self) -> u8 {
        self.0
    }
}

impl fmt::Display for Percentage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}%", self.0)
    }
}

/// Тактовая частота.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frequency {
    megahertz: u32,
}

impl Frequency {
    pub fn from_megahertz(megahertz: u32) -> Self {
        Self { megahertz }
    }

    pub fn megahertz(self) -> u32 {
        self.megahertz
    }
}

impl fmt::Display for Frequency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} MHz", self.megahertz)
    }
}

/// Показания системы, которые выводятся на экран.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemMetrics {
    pub cpu_temperature: Option<Temperature>,
    pub cpu_load: Option<Percentage>,
    pub memory_usage: Option<Percentage>,
    pub cpu_frequency: Option<Frequency>,
    pub gpu_temperature: Option<Temperature>,
}

impl SystemMetrics {
    fn shown(reading: Option<impl fmt::Display>) -> String {
        reading.map_or_else(|| "n/a".to_owned(), |reading| reading.to_string())
    }
}

impl fmt::Display for SystemMetrics {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "CPU {} {} {} | RAM {} | GPU {}",
            Self::shown(self.cpu_temperature),
            Self::shown(self.cpu_load),
            Self::shown(self.cpu_frequency),
            Self::shown(self.memory_usage),
            Self::shown(self.gpu_temperature),
        )
    }
}
