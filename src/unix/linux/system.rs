//! Baterai, beban prosesor, dan memori, langsung dari /proc dan /sys.
pub use crate::shared::system::*;
use std::{
    collections::HashMap,
    fs,
    path::Path,
    time::{Duration, Instant},
};

const SUPPLIES: &str = "/sys/class/power_supply";
/// Membaca baterai bisa membangunkan pengendali kecil di laptopnya, jadi cukup sesekali.
const SETTLED: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Reader {
    idle: u64,
    total: u64,
    power: Option<(Instant, bool, Power)>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Power {
    battery: Option<u8>,
    plugged: bool,
    minutes_left: Option<u32>,
}

impl Reader {
    pub fn read(&mut self, before: Stats) -> Stats {
        let mut s = before;
        if cfg!(test) {
            return s;
        }
        let online = on_mains(Path::new(SUPPLIES));
        let power = match self.power.filter(|p| p.0.elapsed() < SETTLED && p.1 == online) {
            Some(p) => p.2,
            None => {
                let p = power(&supplies(Path::new(SUPPLIES)));
                self.power = Some((Instant::now(), online, p));
                p
            }
        };
        (s.battery, s.plugged, s.minutes_left, s.saver) = (power.battery, power.plugged, power.minutes_left, saver());
        if let Some((total, free)) = fs::read_to_string("/proc/meminfo").ok().and_then(|t| memory(&t)) {
            let (used, gb) = (total.saturating_sub(free), |k: u64| k as f32 / (1 << 20) as f32);
            (s.ram, s.ram_used, s.ram_total) = ((100.0 * used as f64 / total as f64).round() as u8, gb(used), gb(total));
        }
        if let Some((idle, total)) = fs::read_to_string("/proc/stat").ok().and_then(|t| times(t.lines().next()?)) {
            let (di, dt) = (idle.saturating_sub(self.idle), total.saturating_sub(self.total));
            if self.total > 0 && dt > 0 {
                s.cpu = Some((100.0 * dt.saturating_sub(di) as f64 / dt as f64).round().clamp(0.0, 100.0) as u8);
            }
            (self.idle, self.total) = (idle, total);
        }
        s
    }
}

/// Waktu menganggur dan waktu seluruhnya dari satu baris "cpu" di /proc/stat.
pub(super) fn times(line: &str) -> Option<(u64, u64)> {
    // user nice system idle iowait irq softirq steal; dua kolom guest sesudahnya sudah termasuk user.
    let all: Vec<u64> = line.split_whitespace().skip(1).take(8).map_while(|n| n.parse().ok()).collect();
    (line.starts_with("cpu") && all.len() >= 4).then(|| (all[3] + all.get(4).unwrap_or(&0), all.iter().sum()))
}
/// Seluruh memori dan yang masih bisa dipakai, dalam kilobyte.
fn memory(text: &str) -> Option<(u64, u64)> {
    let find = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse().ok());
    find("MemTotal:").zip(find("MemAvailable:")).filter(|m| m.0 > 0)
}

pub(super) fn text(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|t| t.trim().to_owned())
}
fn on_mains(root: &Path) -> bool {
    fs::read_dir(root).into_iter().flatten().flatten().any(|d| text(d.path().join("online")).as_deref() == Some("1"))
}

type Supply = HashMap<String, String>;
/// Keterangan tiap sumber daya; semuanya ada di satu berkas, jadi perangkatnya cukup ditanya sekali.
fn supplies(root: &Path) -> Vec<Supply> {
    let read = |d: fs::DirEntry| {
        let mut one: Supply = text(d.path().join("uevent"))?.lines().filter_map(|l| l.strip_prefix("POWER_SUPPLY_")?.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
        one.insert("TYPE".into(), text(d.path().join("type"))?);
        Some(one)
    };
    fs::read_dir(root).into_iter().flatten().flatten().filter_map(read).collect()
}
fn power(all: &[Supply]) -> Power {
    let is = |s: &Supply, k: &str, v: &str| s.get(k).is_some_and(|x| x == v);
    let number = |s: &Supply, k: &str| s.get(k).and_then(|v| v.parse::<f64>().ok());
    let mains = all.iter().any(|s| !is(s, "TYPE", "Battery") && is(s, "ONLINE", "1"));
    // Mouse dan headset nirkabel juga muncul di sini, tetapi bukan baterai komputernya.
    let own: Vec<&Supply> = all.iter().filter(|s| is(s, "TYPE", "Battery") && !is(s, "SCOPE", "Device") && !is(s, "PRESENT", "0")).collect();
    if own.is_empty() {
        return Power { plugged: true, ..Default::default() };
    }
    let (mut now, mut full, mut rate) = (0.0, 0.0, 0.0);
    for s in &own {
        // Sebagian baterai melaporkan energi, sebagian lagi muatan.
        let (unit, pace) = if s.contains_key("ENERGY_FULL") { ("ENERGY", "POWER_NOW") } else { ("CHARGE", "CURRENT_NOW") };
        now += number(s, &format!("{unit}_NOW")).unwrap_or(0.0);
        full += number(s, &format!("{unit}_FULL")).unwrap_or(0.0);
        rate += number(s, pace).unwrap_or(0.0).abs();
    }
    let given: Vec<f64> = own.iter().filter_map(|s| number(s, "CAPACITY")).collect();
    // Satu baterai memakai angka dari kernel, supaya sama dengan yang tampil di desktopnya.
    let percent = match given[..] {
        [one] if own.len() == 1 => Some(one),
        _ if full > 0.0 => Some(100.0 * now / full),
        [] => None,
        _ => Some(given.iter().sum::<f64>() / given.len() as f64),
    };
    let draining = own.iter().any(|s| is(s, "STATUS", "Discharging"));
    let hours = if draining && rate > 0.0 && now > 0.0 { now / rate } else { f64::MAX };
    Power { battery: percent.map(|p| p.round().clamp(0.0, 100.0) as u8), plugged: mains || !draining, minutes_left: (hours < 72.0).then_some((hours * 60.0) as u32) }
}
/// Mode hemat daya, dari profil papan induknya atau dari pilihan hemat prosesornya.
fn saver() -> bool {
    match text("/sys/firmware/acpi/platform_profile") {
        Some(p) => p == "low-power",
        None => text("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference").as_deref() == Some("power"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn supply(pairs: &[(&str, &str)]) -> Supply {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn beban_dan_memori() {
        assert_eq!(times("cpu  100 0 50 800 50 0 0 0 9 9"), Some((850, 1000)));
        assert_eq!(times("intr 1 2 3 4"), None);
        assert_eq!(memory("MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:    4000000 kB\n"), Some((16_000_000, 4_000_000)));
        assert_eq!(memory("MemTotal: 0 kB"), None);
    }

    #[test]
    fn baterai_laptop_bukan_baterai_mouse() {
        let mouse = supply(&[("TYPE", "Battery"), ("SCOPE", "Device"), ("CAPACITY", "9")]);
        let own = supply(&[("TYPE", "Battery"), ("STATUS", "Discharging"), ("CAPACITY", "61"), ("ENERGY_NOW", "30000000"), ("ENERGY_FULL", "50000000"), ("POWER_NOW", "10000000")]);
        assert_eq!(power(&[mouse.clone(), own.clone()]), Power { battery: Some(61), plugged: false, minutes_left: Some(180) });
        assert_eq!(power(&[mouse]), Power { battery: None, plugged: true, minutes_left: None });
        let mains = supply(&[("TYPE", "Mains"), ("ONLINE", "1")]);
        let second = supply(&[("TYPE", "Battery"), ("STATUS", "Charging"), ("CHARGE_NOW", "1000"), ("CHARGE_FULL", "1000"), ("CAPACITY", "100")]);
        assert!(power(&[mains, own, second]).plugged);
    }
}
