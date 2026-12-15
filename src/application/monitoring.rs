use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use crate::domain::metrics::SystemMetrics;
use crate::domain::rotation::Rotation;
use crate::domain::settings::ScreenSettings;

pub trait MetricsSource: Send {
    fn sample(&mut self) -> SystemMetrics;
}

/// Экран, на который выводятся показания системы.
pub trait Screen: Send {
    fn mode_confirmed(&self) -> Result<bool>;
    fn show(&mut self, metrics: &SystemMetrics) -> Result<()>;
}

pub trait ScreenConnector: Send {
    fn connect(&self, rotation: Rotation) -> Result<Box<dyn Screen>>;
}

pub trait ScreenSettingsRepository: Send + Sync {
    fn load(&self) -> Result<ScreenSettings>;
    fn save(&self, settings: &ScreenSettings) -> Result<()>;
}

/// Что произошло за очередное обновление.
#[derive(Debug)]
pub enum MonitoringEvent {
    Connected {
        confirmed: bool,
    },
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
    mode_confirmed: bool,
}

impl Monitoring {
    pub const RETRY_DELAY: Duration = Duration::from_secs(5);

    pub fn new(sensors: Box<dyn MetricsSource>, connector: Box<dyn ScreenConnector>, settings: ScreenSettings) -> Self {
        Self { sensors, connector, settings, screen: None, mode_confirmed: false }
    }

    pub fn settings(&self) -> ScreenSettings {
        self.settings
    }

    /// После сбоя следующее обновление подключается заново.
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
        let connecting = self.screen.is_none();
        let mut screen = match self.screen.take() {
            Some(screen) => screen,
            None => self.connector.connect(self.settings.rotation)?,
        };
        // Некоторые экраны работают без подтверждения, но полученное подтверждение теряться не должно.
        let confirmed = screen.mode_confirmed()?;
        ensure!(!self.mode_confirmed || confirmed, "screen stopped confirming display mode");
        if connecting || self.mode_confirmed != confirmed {
            self.mode_confirmed = confirmed;
            report(MonitoringEvent::Connected { confirmed });
        }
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
    use anyhow::bail;

    use super::*;
    use MonitoringEvent::{Connected, Failed, Shown};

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
        fn mode_confirmed(&self) -> Result<bool> {
            Ok(true)
        }

        fn show(&mut self, _metrics: &SystemMetrics) -> Result<()> {
            if self.shown {
                bail!("link lost");
            }
            self.shown = true;
            Ok(())
        }
    }

    struct TestConnector(fn() -> Box<dyn Screen>);

    impl ScreenConnector for TestConnector {
        fn connect(&self, _rotation: Rotation) -> Result<Box<dyn Screen>> {
            Ok((self.0)())
        }
    }

    #[test]
    fn reconnects_after_screen_failure() {
        let connector = TestConnector(|| Box::new(FlakyScreen { shown: false }));
        let mut monitoring = Monitoring::new(Box::new(IdleSystem), Box::new(connector), ScreenSettings::default());
        let mut delays = Vec::new();
        let mut events = Vec::new();

        let wait = |delay| {
            delays.push(delay);
            if delays.len() < 3 { Wait::Elapsed } else { Wait::Stop }
        };
        monitoring.run(wait, |event| events.push(event));

        assert_eq!(delays[1], Monitoring::RETRY_DELAY);
        assert!(matches!(events[..], [Connected { .. }, Shown(_), Failed(_), Connected { .. }, Shown(_)]));
    }

    struct DelayedScreen {
        frames: u32,
    }

    impl Screen for DelayedScreen {
        fn mode_confirmed(&self) -> Result<bool> {
            Ok(self.frames == 1)
        }

        fn show(&mut self, _metrics: &SystemMetrics) -> Result<()> {
            self.frames += 1;
            Ok(())
        }
    }

    #[test]
    fn requires_a_late_confirmation_to_persist_across_reconnections() {
        let connector = TestConnector(|| Box::new(DelayedScreen { frames: 0 }));
        let mut monitoring = Monitoring::new(Box::new(IdleSystem), Box::new(connector), ScreenSettings::default());
        let mut events = Vec::new();
        let mut attempts = 0;
        monitoring.run(
            |_| {
                attempts += 1;
                if attempts < 4 { Wait::Elapsed } else { Wait::Stop }
            },
            |event| events.push(event),
        );
        assert!(matches!(
            events[..],
            [Connected { confirmed: false }, Shown(_), Connected { confirmed: true }, Shown(_), Failed(_), Failed(_)]
        ));
    }
}
