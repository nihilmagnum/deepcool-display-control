mod device;
mod sensors;

use device::{Metrics, Mystique};
use sensors::Sensors;
use std::process::exit;
use std::thread::sleep;
use std::time::{Duration, Instant};

struct Options {
    interval: Duration,
    rotation: u8, // 0..=3 → 0/90/180/270°
    verbose: bool,
}

fn parse_args() -> Options {
    let mut opts = Options {
        interval: Duration::from_secs(1),
        rotation: 0,
        verbose: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-i" | "--interval" => {
                let v = args.next().and_then(|v| v.parse::<f64>().ok());
                match v {
                    Some(secs) if secs >= 0.2 => opts.interval = Duration::from_secs_f64(secs),
                    _ => die("--interval требует число секунд (>= 0.2)"),
                }
            }
            "-r" | "--rotation" => {
                let v = args.next().and_then(|v| v.parse::<u16>().ok());
                match v {
                    Some(deg @ (0 | 90 | 180 | 270)) => opts.rotation = (deg / 90) as u8,
                    _ => die("--rotation принимает 0, 90, 180 или 270"),
                }
            }
            "-v" | "--verbose" => opts.verbose = true,
            "-h" | "--help" => {
                println!(
                    "deepcool-display — вывод температуры CPU на экран DeepCool MYSTIQUE 240/360\n\n\
                     Использование: deepcool-display [ОПЦИИ]\n\n\
                     Опции:\n  \
                     -i, --interval <сек>   интервал обновления (по умолчанию 1)\n  \
                     -r, --rotation <град>  поворот экрана: 0, 90, 180, 270\n  \
                     -v, --verbose          печатать метрики в терминал\n  \
                     -h, --help             эта справка"
                );
                exit(0);
            }
            other => die(&format!("неизвестный аргумент: {other} (см. --help)")),
        }
    }
    opts
}

fn die(msg: &str) -> ! {
    eprintln!("ошибка: {msg}");
    exit(1)
}

fn main() {
    let opts = parse_args();
    let mut sensors = Sensors::new();
    println!("Источники данных — {}", sensors.describe());
    sensors.cpu_usage(); // первый замер /proc/stat

    loop {
        let dev = match Mystique::open() {
            Ok(dev) => dev,
            Err(e) => {
                eprintln!("{e}; повтор через 5 с");
                sleep(Duration::from_secs(5));
                continue;
            }
        };

        match dev.init(opts.rotation) {
            Ok(true) => println!("Устройство инициализировано, режим Machine Info активен"),
            Ok(false) => eprintln!("Устройство не подтвердило режим Machine Info, продолжаю"),
            Err(e) => {
                eprintln!("Ошибка инициализации: {e}; повтор через 5 с");
                sleep(Duration::from_secs(5));
                continue;
            }
        }

        loop {
            let tick = Instant::now();
            let m = Metrics {
                cpu_temp: sensors.cpu_temp(),
                cpu_usage: sensors.cpu_usage(),
                ram_usage: sensors.ram_usage(),
                gpu_temp: sensors.gpu_temp(),
                cpu_mhz: sensors.cpu_mhz(),
            };
            if opts.verbose {
                println!(
                    "CPU {}°C {}% {} MHz | RAM {}% | GPU {}°C",
                    m.cpu_temp, m.cpu_usage, m.cpu_mhz, m.ram_usage, m.gpu_temp
                );
            }
            if let Err(e) = dev.update(&m) {
                eprintln!("Ошибка передачи ({e}), переподключаюсь...");
                break; // drop handle → reopen + reinit
            }
            sleep(opts.interval.saturating_sub(tick.elapsed()));
        }
        sleep(Duration::from_secs(2));
    }
}
