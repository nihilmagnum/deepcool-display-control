use std::time::{Duration, Instant};

use anyhow::Result;

use crate::domain::metrics::SystemMetrics;
use crate::domain::rotation::Rotation;
use crate::domain::settings::ScreenSettings;

pub trait MetricsSource: Send {
    fn sample(&mut self) -> SystemMetrics;
}

/// Экран, на который выводятся показания системы.
pub trait Screen: Send {
    fn show(&mut self, metrics: &SystemMetrics) -> Result<()>;
}

/// Экран, готовый к выводу показаний.
pub struct Connection {
    pub screen: Box<dyn Screen>,
    /// Экран подтвердил, что перешёл в режим вывода показаний.
    pub confirmed: bool,
}

pub trait ScreenConnector: Send {
    fn connect(&self, rotation: Rotation) -> Result<Connection>;
}

pub trait ScreenSettingsRepository: Send + Sync {
    fn load(&self) -> Result<ScreenSettings>;
    fn save(&self, settings: &ScreenSettings) -> Result<()>;
}

/// Что произошло за очередное обновление.
#[derive(Debug)]
pub enum MonitoringEvent {
    Connected { confirmed: bool },
    Shown(SystemMetrics),
    /// Связь с экраном потеряна или не установлена; следующая попытка через `Monitoring::RETRY_DELAY`.
    Failed(anyhow::Error),
}

/// Чем закончилось ожидание следующего обновления.
pub enum Wait {
    Elapsed,
    Changed(ScreenSettings),
    Stop,
}

/// Вывод показаний системы на экран.
pub struct Monitoring {
    sensors: Box<dyn MetricsSource>,
    connector: Box<dyn ScreenConnector>,
    settings: ScreenSettings,
    screen: Option<Box<dyn Screen>>,
}

impl Monitoring {
    pub const RETRY_DELAY: Duration = Duration::from_secs(5);

    pub fn new(sensors: Box<dyn MetricsSource>, connector: Box<dyn ScreenConnector>, settings: ScreenSettings) -> Self {
        Self { sensors, connector, settings, screen: None }
    }

    pub fn settings(&self) -> ScreenSettings {
        self.settings
    }

    /// Обновляет экран, пока `wait` не попросит остановиться. После сбоя связь с экраном сбрасывается,
    /// и следующее обновление подключается заново.
    pub fn run(&mut self, mut wait: impl FnMut(Duration) -> Wait, mut report: impl FnMut(MonitoringEvent)) {
        loop {
            let started = Instant::now();
            let delay = match self.refresh(&mut report) {
                Ok(()) => self.settings.interval.duration().saturating_sub(started.elapsed()),
                Err(error) => {
                    report(MonitoringEvent::Failed(error));
                    Self::RETRY_DELAY
                }
            };
            match wait(delay) {
                Wait::Elapsed => {}
                Wait::Changed(settings) => self.apply(settings),
                Wait::Stop => return,
            }
        }
    }

    fn refresh(&mut self, report: &mut impl FnMut(MonitoringEvent)) -> Result<()> {
        let mut screen = match self.screen.take() {
            Some(screen) => screen,
            None => {
                let connection = self.connector.connect(self.settings.rotation)?;
                report(MonitoringEvent::Connected { confirmed: connection.confirmed });
                connection.screen
            }
        };
        let metrics = self.sensors.sample();
        screen.show(&metrics)?;
        self.screen = Some(screen);
        report(MonitoringEvent::Shown(metrics));
        Ok(())
    }

    /// Поворот задаётся при подключении, поэтому после его смены экран подключается заново.
    fn apply(&mut self, settings: ScreenSettings) {
        if settings.rotation != self.settings.rotation {
            self.screen = None;
        }
        self.settings = settings;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use anyhow::bail;

    use super::*;

    struct IdleSystem;

    impl MetricsSource for IdleSystem {
        fn sample(&mut self) -> SystemMetrics {
            SystemMetrics::default()
        }
    }

    /// Экран, который теряет связь после первого вывода.
    struct FlakyScreen {
        shown: bool,
    }

    impl Screen for FlakyScreen {
        fn show(&mut self, _metrics: &SystemMetrics) -> Result<()> {
            if self.shown {
                bail!("link lost");
            }
            self.shown = true;
            Ok(())
        }
    }

    struct CountingConnector {
        connections: Arc<AtomicU32>,
    }

    impl ScreenConnector for CountingConnector {
        fn connect(&self, _rotation: Rotation) -> Result<Connection> {
            self.connections.fetch_add(1, Ordering::Relaxed);
            Ok(Connection { screen: Box::new(FlakyScreen { shown: false }), confirmed: true })
        }
    }

    #[test]
    fn reconnects_after_screen_failure() {
        let connections = Arc::new(AtomicU32::new(0));
        let connector = CountingConnector { connections: Arc::clone(&connections) };
        let mut monitoring = Monitoring::new(Box::new(IdleSystem), Box::new(connector), ScreenSettings::default());
        let mut delays = Vec::new();
        let mut events = Vec::new();

        let wait = |delay| {
            delays.push(delay);
            if delays.len() < 3 { Wait::Elapsed } else { Wait::Stop }
        };
        monitoring.run(wait, |event| events.push(event));

        assert_eq!(connections.load(Ordering::Relaxed), 2);
        assert_eq!(delays[1], Monitoring::RETRY_DELAY);
        assert!(matches!(events[2], MonitoringEvent::Failed(_)));
    }
}
