use std::thread::sleep;

use crate::application::monitoring::{Monitoring, MonitoringEvent, Wait};

/// Вывод показаний без графического интерфейса, с сообщениями в терминал.
pub struct Console;

impl Console {
    pub fn run(mut monitoring: Monitoring, verbose: bool) {
        let wait = |delay| {
            sleep(delay);
            Wait::Elapsed
        };
        monitoring.run(wait, |event| Self::report(event, verbose));
    }

    fn report(event: MonitoringEvent, verbose: bool) {
        match event {
            MonitoringEvent::Connected { confirmed: true } => println!("Screen connected"),
            MonitoringEvent::Connected { confirmed: false } => {
                eprintln!("Screen did not confirm Machine Info mode, continuing")
            }
            MonitoringEvent::Shown(metrics) if verbose => println!("{metrics}"),
            MonitoringEvent::Shown(_) => {}
            MonitoringEvent::Failed(error) => {
                eprintln!("{error:#}; retrying in {} s", Monitoring::RETRY_DELAY.as_secs())
            }
        }
    }
}
