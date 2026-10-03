use crate::application::monitoring::MonitoringEvent;
use crate::domain::metrics::SystemMetrics;

/// Связь с экраном.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Connecting,
    Connected {
        confirmed: bool,
    },
    Failed(String),
}

/// Последнее, что известно об экране.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenState {
    pub link: Link,
    /// Показания, выведенные на экран последними; без связи с экраном их нет.
    pub metrics: Option<SystemMetrics>,
}

impl ScreenState {
    pub fn observe(&mut self, event: MonitoringEvent) {
        match event {
            MonitoringEvent::Connected { confirmed } => self.link = Link::Connected { confirmed },
            MonitoringEvent::Shown(metrics) => self.metrics = Some(metrics),
            MonitoringEvent::Failed(error) => {
                self.link = Link::Failed(format!("{error:#}"));
                self.metrics = None;
            }
        }
    }
}
