//! Baterai, beban prosesor, dan memori.
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// None bila komputernya tidak memakai baterai.
    pub battery: Option<u8>,
    pub plugged: bool,
    pub saver: bool,
    pub minutes_left: Option<u32>,
    pub cpu: Option<u8>,
    pub ram: u8,
    pub ram_used: f32,
    pub ram_total: f32,
}

impl Stats {
    pub fn low(&self) -> bool {
        !self.plugged && self.battery.is_some_and(|b| b <= 20)
    }
}

#[derive(Default)]
pub struct Reader {
    idle: u64,
    total: u64,
}

impl Reader {
    pub fn read(&mut self, before: Stats) -> Stats {
        let mut s = before;
        unsafe {
            let mut p = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut p).is_ok() {
                let none = p.BatteryFlag != 255 && p.BatteryFlag & 128 != 0;
                s.battery = (!none && p.BatteryLifePercent <= 100).then_some(p.BatteryLifePercent);
                s.plugged = p.ACLineStatus == 1;
                s.saver = p.SystemStatusFlag == 1;
                s.minutes_left = (p.BatteryLifeTime != u32::MAX && p.BatteryLifeTime > 0).then_some(p.BatteryLifeTime / 60);
            }
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                let gb = |b: u64| b as f32 / (1u64 << 30) as f32;
                (s.ram, s.ram_used, s.ram_total) = (m.dwMemoryLoad as u8, gb(m.ullTotalPhys - m.ullAvailPhys), gb(m.ullTotalPhys));
            }
            let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
                let (idle, total) = (n(idle), n(kernel) + n(user)); // waktu kernel sudah termasuk idle
                let (di, dt) = (idle.saturating_sub(self.idle), total.saturating_sub(self.total));
                if self.total > 0 && dt > 0 {
                    s.cpu = Some((100.0 * dt.saturating_sub(di) as f64 / dt as f64).round().clamp(0.0, 100.0) as u8);
                }
                (self.idle, self.total) = (idle, total);
            }
        }
        s
    }
}
