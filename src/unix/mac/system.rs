//! Baterai, beban prosesor, dan memori.
use super::cfkit::{dict, number, text};
pub use crate::shared::system::*;
use objc2::{available, rc::autoreleasepool};
use objc2_foundation::NSProcessInfo;
use objc2_io_kit::*;
use std::{
    ffi::{CStr, c_char},
    sync::OnceLock,
};

unsafe extern "C" {
    fn notify_register_check(name: *const c_char, token: *mut i32) -> u32;
    fn notify_check(token: i32, changed: *mut i32) -> u32;
}
/// Kabar yang dikirim macOS saat persen, sisa waktu, atau sumber dayanya berubah. Menanyakannya hanya membaca memori bersama,
/// jadi baterainya sendiri tidak perlu dibaca tiap detik.
const POWER: [&CStr; 3] = [kIOPSNotifyTimeRemaining, kIOPSNotifyPowerSource, kIOPSNotifyAnyPowerSource];

/// Pintu ke kernel. Setiap `mach_host_self` menambah satu pemakaian, jadi cukup diminta sekali.
pub(super) fn host() -> libc::mach_port_t {
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    #[allow(deprecated)]
    *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
}

#[derive(Default)]
pub struct Reader {
    ticks: Option<[u32; 4]>,
    tokens: Vec<i32>,
    skipped: u8,
}
impl Reader {
    pub fn read(&mut self, before: Stats) -> Stats {
        if cfg!(test) {
            return before;
        }
        let mut s = before;
        if self.power_changed() {
            autoreleasepool(|_| power(&mut s));
        }
        if available!(macos = 12.0) {
            s.saver = autoreleasepool(|_| NSProcessInfo::processInfo().isLowPowerModeEnabled());
        }
        if let Some((used, total)) = memory() {
            let gb = |b: u64| b as f32 / (1u64 << 30) as f32;
            (s.ram, s.ram_used, s.ram_total) = ((used as f64 / total as f64 * 100.0).round() as u8, gb(used), gb(total));
        }
        if let Some(now) = ticks() {
            s.cpu = self.ticks.replace(now).and_then(|b| busy(b, now)).map(|b| b.round() as u8).or(s.cpu);
        }
        s
    }
    fn power_changed(&mut self) -> bool {
        let mut changed = self.tokens.is_empty();
        if changed {
            for name in POWER {
                let mut token = 0;
                if unsafe { notify_register_check(name.as_ptr(), &mut token) } == 0 {
                    self.tokens.push(token);
                }
            }
        }
        for t in &self.tokens {
            let mut new = 0;
            changed |= unsafe { notify_check(*t, &mut new) } != 0 || new != 0;
        }
        // Kabar yang terlewat tersusul paling lama setengah menit kemudian.
        self.skipped = if changed || self.skipped >= 30 { 0 } else { self.skipped + 1 };
        self.skipped == 0
    }
}

fn power(s: &mut Stats) {
    unsafe {
        let Some(all) = IOPSCopyPowerSourcesInfo() else { return };
        let list = IOPSCopyPowerSourcesList(Some(&all));
        // UPS juga muncul di sini, tetapi bukan baterai laptopnya.
        let own = list.iter().flat_map(|l| l.cast_unchecked().iter()).filter_map(|p| IOPSGetPowerSourceDescription(Some(&all), Some(&p))).find(|d| text(dict(d), "Type").as_deref() == Some("InternalBattery"));
        let of = |key| own.as_ref().and_then(|d| number(dict(d), key));
        let share = of("Current Capacity").zip(of("Max Capacity")).filter(|c| c.1 > 0.0).map(|(now, full)| (now / full * 100.0).round().clamp(0.0, 100.0) as u8);
        (s.battery, s.plugged) = (share, IOPSGetProvidingPowerSourceType(Some(&all)).is_none_or(|k| k.to_string() == "AC Power"));
        // -1 selama masih dihitung, dan selama diisi yang tertulis bukan waktu sampai habis.
        s.minutes_left = of("Time to Empty").filter(|m| *m > 0.0 && !s.plugged).map(|m| m as u32);
    }
}

/// Yang terpakai dan seluruhnya dalam byte. Yang terpakai dihitung seperti "Memory Used" di Activity Monitor: memori aplikasi,
/// yang dikunci sistemnya, dan yang dipadatkan. Simpanan berkas tidak dihitung, karena langsung dilepas bila dibutuhkan.
fn memory() -> Option<(u64, u64)> {
    /// Ukuran jawaban yang dikenal semua versi macOS yang didukung, dalam kelipatan empat byte.
    const KNOWN: u32 = 38;
    unsafe extern "C" {
        fn host_page_size(host: libc::mach_port_t, size: *mut usize) -> i32;
    }
    unsafe {
        let (mut v, mut count, mut page) = (std::mem::zeroed::<libc::vm_statistics64>(), KNOWN, 0usize);
        if libc::host_statistics64(host(), libc::HOST_VM_INFO64, (&raw mut v).cast(), &mut count) != 0 || host_page_size(host(), &mut page) != 0 {
            return None;
        }
        let (mut total, mut size) = (0u64, 8);
        libc::sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut total).cast(), &mut size, std::ptr::null_mut(), 0);
        let pages = u64::from(v.internal_page_count).saturating_sub(u64::from(v.purgeable_count)) + u64::from(v.wire_count) + u64::from(v.compressor_page_count);
        (total > 0).then(|| ((pages * page as u64).min(total), total))
    }
}

/// Waktu semua inti sejak komputernya menyala: pengguna, sistem, menganggur, dan prioritas rendah.
fn ticks() -> Option<[u32; 4]> {
    let (mut now, mut count) = ([0u32; 4], 4);
    (unsafe { libc::host_statistics(host(), libc::HOST_CPU_LOAD_INFO, now.as_mut_ptr().cast(), &mut count) } == 0).then_some(now)
}
/// Persen waktu yang tidak menganggur di antara dua bacaan. Penghitungnya berputar kembali ke nol setelah beberapa minggu.
pub(super) fn busy(before: [u32; 4], now: [u32; 4]) -> Option<f64> {
    let spent: Vec<f64> = now.iter().zip(before).map(|(n, b)| f64::from(n.wrapping_sub(b))).collect();
    let all: f64 = spent.iter().sum();
    (all > 0.0).then(|| (100.0 * (all - spent[2]) / all).clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beban_dari_dua_bacaan() {
        assert_eq!(busy([100, 50, 1000, 0], [120, 60, 1070, 0]), Some(30.0));
        assert_eq!(busy([u32::MAX, 0, 0, 0], [24, 0, 75, 0]), Some(25.0), "penghitungnya baru saja berputar");
        assert_eq!(busy([1; 4], [1; 4]), None);
    }
}
