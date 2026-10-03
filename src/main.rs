mod application;
mod domain;
mod infrastructure;
mod ui;

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use directories::{BaseDirs, ProjectDirs};

use crate::application::monitoring::{Monitoring, ScreenSettingsRepository};
use crate::domain::rotation::Rotation;
use crate::domain::settings::{RefreshInterval, ScreenSettings};
use crate::infrastructure::autostart::DesktopEntryAutostart;
use crate::infrastructure::mystique::MystiqueUsb;
use crate::infrastructure::settings_file::SettingsFile;
use crate::infrastructure::system_sensors::SystemSensors;
use crate::ui::app::{App, Features};
use crate::ui::console::Console;

/// Вывод температуры и загрузки системы на экран СЖО DeepCool MYSTIQUE 240/360.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Работать без графического интерфейса, с настройками из командной строки (для сервиса)
    #[arg(long, conflicts_with = "background")]
    headless: bool,
    /// Не открывать окно при запуске (для автозапуска)
    #[arg(long)]
    background: bool,
    /// Интервал обновления в секундах, не меньше 0.2; только с --headless
    #[arg(short, long, value_name = "СЕК", default_value = "1", value_parser = Cli::interval, requires = "headless")]
    interval: RefreshInterval,
    /// Поворот экрана в градусах: 0, 90, 180 или 270; только с --headless
    #[arg(short, long, value_name = "ГРАД", default_value = "0", value_parser = Cli::rotation, requires = "headless")]
    rotation: Rotation,
    /// Печатать показания в терминал; только с --headless
    #[arg(short, long, requires = "headless")]
    verbose: bool,
}

impl Cli {
    fn interval(seconds: &str) -> Result<RefreshInterval> {
        let interval = Duration::try_from_secs_f64(seconds.parse()?)?;
        Ok(RefreshInterval::new(interval)?)
    }

    fn rotation(degrees: &str) -> Result<Rotation> {
        Ok(Rotation::from_degrees(degrees.parse()?)?)
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let sensors = SystemSensors::detect();
    if cli.headless {
        println!("Sensors: {}", sensors.sources());
        let settings = ScreenSettings { rotation: cli.rotation, interval: cli.interval };
        Console::run(Monitoring::new(Box::new(sensors), Box::new(MystiqueUsb), settings), cli.verbose);
        return ExitCode::SUCCESS;
    }
    match features(sensors) {
        Ok(features) => App::run(features, cli.background).into(),
        Err(error) => {
            eprintln!("deepcool-display: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn features(sensors: SystemSensors) -> Result<Features> {
    let directories = ProjectDirs::from("", "", "deepcool-display").context("home directory is unknown")?;
    let settings = SettingsFile::new(directories.config_dir().join("settings.json"));
    let initial = settings.load().unwrap_or_else(|error| {
        eprintln!("deepcool-display: {error:#}");
        ScreenSettings::default()
    });
    Ok(Features {
        monitoring: Monitoring::new(Box::new(sensors), Box::new(MystiqueUsb), initial),
        settings: Arc::new(settings),
        autostart: Arc::new(autostart()?),
    })
}

fn autostart() -> Result<DesktopEntryAutostart> {
    let directories = BaseDirs::new().context("home directory is unknown")?;
    let binary = std::env::current_exe().context("cannot locate deepcool-display binary")?;
    Ok(DesktopEntryAutostart::new(directories.config_dir(), App::ID, binary))
}
