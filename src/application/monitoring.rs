use anyhow::Result;

use crate::domain::metrics::SystemMetrics;
use crate::domain::rotation::Rotation;

pub trait MetricsSource {
    fn sample(&mut self) -> SystemMetrics;
}

/// Экран, на который выводятся показания системы.
pub trait Screen {
    fn show(&mut self, metrics: &SystemMetrics) -> Result<()>;
}

pub trait ScreenConnector {
    /// Подключается к экрану и готовит его к выводу показаний.
    fn connect(&self, rotation: Rotation) -> Result<Box<dyn Screen>>;
}

/// Вывод показаний системы на экран.
pub struct Monitoring {
    sensors: Box<dyn MetricsSource>,
    connector: Box<dyn ScreenConnector>,
    rotation: Rotation,
    screen: Option<Box<dyn Screen>>,
}

impl Monitoring {
    pub fn new(sensors: Box<dyn MetricsSource>, connector: Box<dyn ScreenConnector>, rotation: Rotation) -> Self {
        Self { sensors, connector, rotation, screen: None }
    }

    /// Выводит свежие показания. После сбоя связь с экраном сбрасывается, и следующее обновление подключается заново.
    pub fn refresh(&mut self) -> Result<SystemMetrics> {
        let mut screen = match self.screen.take() {
            Some(screen) => screen,
            None => self.connector.connect(self.rotation)?,
        };
        let metrics = self.sensors.sample();
        screen.show(&metrics)?;
        self.screen = Some(screen);
        Ok(metrics)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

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
        connections: Rc<Cell<u32>>,
    }

    impl ScreenConnector for CountingConnector {
        fn connect(&self, _rotation: Rotation) -> Result<Box<dyn Screen>> {
            self.connections.set(self.connections.get() + 1);
            Ok(Box::new(FlakyScreen { shown: false }))
        }
    }

    #[test]
    fn reconnects_after_screen_failure() {
        let connections = Rc::new(Cell::new(0));
        let connector = CountingConnector { connections: Rc::clone(&connections) };
        let mut monitoring = Monitoring::new(Box::new(IdleSystem), Box::new(connector), Rotation::default());

        monitoring.refresh().unwrap();
        assert!(monitoring.refresh().is_err());
        monitoring.refresh().unwrap();

        assert_eq!(connections.get(), 2);
    }
}
