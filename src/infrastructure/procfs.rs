use std::fs;

use crate::domain::metrics::Percentage;

/// Загрузка процессора между замерами по счётчикам /proc/stat.
pub struct CpuLoadMeter {
    previous: Option<CpuTimes>,
}

impl CpuLoadMeter {
    /// Первый замер делается сразу, поэтому первое показание уже отражает загрузку.
    pub fn start() -> Self {
        Self { previous: CpuTimes::read() }
    }

    /// Загрузка с предыдущего замера.
    pub fn load(&mut self) -> Option<Percentage> {
        let current = CpuTimes::read()?;
        let previous = self.previous.replace(current)?;
        Some(current.load_since(previous))
    }
}

/// Время работы процессора в тиках с загрузки системы.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CpuTimes {
    idle: u64,
    total: u64,
}

impl CpuTimes {
    const PATH: &'static str = "/proc/stat";

    fn read() -> Option<Self> {
        Self::parse(&fs::read_to_string(Self::PATH).ok()?)
    }

    /// Первая строка /proc/stat суммирует все ядра; простоем считается и ожидание ввода-вывода.
    fn parse(stat: &str) -> Option<Self> {
        // Время guest и guest_nice уже учтено в user и nice.
        let counters: Vec<u64> =
            stat.lines().next()?.split_whitespace().skip(1).take(8).map(str::parse).collect::<Result<_, _>>().ok()?;
        if counters.len() < 5 {
            return None;
        }
        Some(Self { idle: counters[3] + counters[4], total: counters.iter().sum() })
    }

    fn load_since(self, earlier: Self) -> Percentage {
        let total = self.total.saturating_sub(earlier.total);
        let idle = self.idle.saturating_sub(earlier.idle);
        Percentage::of(total.saturating_sub(idle), total)
    }
}

/// Занятая память по /proc/meminfo.
pub struct Meminfo;

impl Meminfo {
    const PATH: &'static str = "/proc/meminfo";

    /// Занятой считается память, недоступная приложениям: MemTotal за вычетом MemAvailable.
    pub fn usage() -> Option<Percentage> {
        Self::parse(&fs::read_to_string(Self::PATH).ok()?)
    }

    fn parse(meminfo: &str) -> Option<Percentage> {
        let total = Self::field(meminfo, "MemTotal:")?;
        let available = Self::field(meminfo, "MemAvailable:")?;
        Some(Percentage::of(total.saturating_sub(available), total))
    }

    fn field(meminfo: &str, name: &str) -> Option<u64> {
        meminfo.lines().find(|line| line.starts_with(name))?.split_whitespace().nth(1)?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_iowait_as_idle() {
        let earlier = CpuTimes::parse("cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 2 3 4 5").unwrap();
        let later = CpuTimes::parse("cpu  150 0 150 750 150 0 0 0 0 0").unwrap();
        assert_eq!(later.load_since(earlier), Percentage::of(1, 2));
    }

    #[test]
    fn counts_guest_time_only_once() {
        let earlier = CpuTimes::parse("cpu  0 0 0 0 0 0 0 0 0 0").unwrap();
        let later = CpuTimes::parse("cpu  40 10 0 50 0 0 0 0 40 10").unwrap();
        assert_eq!(later.load_since(earlier), Percentage::of(1, 2));
    }
}
