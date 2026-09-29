mod application;
mod domain;
mod infrastructure;

use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use clap::Parser;

use crate::application::monitoring::Monitoring;
use crate::domain::rotation::Rotation;
use crate::infrastructure::mystique::MystiqueUsb;
use crate::infrastructure::system_sensors::SystemSensors;

/// Вывод температуры и загрузки системы на экран СЖО DeepCool MYSTIQUE 240/360.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Интервал обновления в секундах, не меньше 0.2
    #[arg(short, long, value_name = "СЕК", default_value = "1", value_parser = Cli::interval)]
    interval: Duration,
    /// Поворот экрана в градусах: 0, 90, 180 или 270
    #[arg(short, long, value_name = "ГРАД", default_value = "0", value_parser = Cli::rotation)]
    rotation: Rotation,
    /// Печатать показания в терминал
    #[arg(short, long)]
    verbose: bool,
}

impl Cli {
    fn interval(seconds: &str) -> Result<Duration> {
        let seconds: f64 = seconds.parse()?;
        ensure!(seconds >= 0.2, "interval must be at least 0.2 s");
        Ok(Duration::try_from_secs_f64(seconds)?)
    }

    fn rotation(degrees: &str) -> Result<Rotation> {
        Ok(Rotation::from_degrees(degrees.parse()?)?)
    }
}

const RETRY_DELAY: Duration = Duration::from_secs(5);

fn main() {
    let cli = Cli::parse();
    let sensors = SystemSensors::detect();
    println!("Sensors: {}", sensors.sources());
    let mut monitoring = Monitoring::new(Box::new(sensors), Box::new(MystiqueUsb), cli.rotation);
    loop {
        let started = Instant::now();
        match monitoring.refresh() {
            Ok(metrics) => {
                if cli.verbose {
                    println!("{metrics}");
                }
                sleep(cli.interval.saturating_sub(started.elapsed()));
            }
            Err(error) => {
                eprintln!("{error:#}; retrying in {} s", RETRY_DELAY.as_secs());
                sleep(RETRY_DELAY);
            }
        }
    }
}
