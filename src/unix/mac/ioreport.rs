//! Kecepatan inti prosesor Apple, dari catatan hemat dayanya: berapa lama tiap inti berjalan di tiap tingkat kecepatan.
//! Pustakanya tidak didokumentasikan, tetapi dipakai powermetrics bawaan macOS. Di Mac Intel tidak ada catatannya.
use super::{
    cfkit::{Dict, dict, get, private},
    sensors::Entry,
};
use objc2_core_foundation::{CFArray, CFData, CFDictionary, CFMutableDictionary, CFRetained, CFString, CFType};
use std::{
    ffi::{CStr, c_void},
    ptr::{NonNull, null, null_mut},
    sync::OnceLock,
};

const LIBRARY: &CStr = c"/usr/lib/libIOReport.dylib";

type Channels = *mut CFMutableDictionary;
/// Fungsi pustakanya, dan langganan ke catatannya.
struct Source {
    sample: unsafe extern "C" fn(*const CFType, Channels, *const c_void) -> *mut CFDictionary,
    between: unsafe extern "C" fn(*const CFDictionary, *const CFDictionary, *const c_void) -> *mut CFDictionary,
    name: unsafe extern "C" fn(*const CFDictionary) -> *const CFString,
    count: unsafe extern "C" fn(*const CFDictionary) -> i32,
    state: unsafe extern "C" fn(*const CFDictionary, i32) -> *const CFString,
    spent: unsafe extern "C" fn(*const CFDictionary, i32) -> i64,
    subscription: CFRetained<CFType>,
    channels: CFRetained<CFMutableDictionary>,
    /// Kecepatan tiap tingkat dalam GHz, untuk inti hemat dan inti cepat.
    steps: [Vec<f64>; 2],
}
// Objek Core Foundation boleh berpindah thread, dan hanya satu thread sensor yang memakainya pada satu waktu.
unsafe impl Send for Source {}
unsafe impl Sync for Source {}

impl Source {
    fn open() -> Option<Source> {
        let steps = steps()?;
        unsafe {
            let copy: unsafe extern "C" fn(*const CFString, *const CFString, u64, u64, u64) -> *mut CFDictionary = private(LIBRARY, c"IOReportCopyChannelsInGroup")?;
            let subscribe: unsafe extern "C" fn(*const c_void, Channels, *mut Channels, u64, *const c_void) -> *mut CFType = private(LIBRARY, c"IOReportCreateSubscription")?;
            let (group, part) = (CFString::from_static_str("CPU Stats"), CFString::from_static_str("CPU Core Performance States"));
            let all = owned(copy(&*group, &*part, 0, 0, 0))?;
            let channels = CFMutableDictionary::new_copy(None, 0, Some(&all))?;
            // Daftar yang dikembalikan lewat `followed` tidak dipakai. Tidak jelas milik siapa, jadi tidak dilepas.
            let mut followed = null_mut();
            let subscription = owned(subscribe(null(), CFRetained::as_ptr(&channels).as_ptr(), &mut followed, 0, null()))?;
            Some(Source {
                sample: private(LIBRARY, c"IOReportCreateSamples")?,
                between: private(LIBRARY, c"IOReportCreateSamplesDelta")?,
                name: private(LIBRARY, c"IOReportChannelGetChannelName")?,
                count: private(LIBRARY, c"IOReportStateGetCount")?,
                state: private(LIBRARY, c"IOReportStateGetNameForIndex")?,
                spent: private(LIBRARY, c"IOReportStateGetResidency")?,
                subscription,
                channels,
                steps,
            })
        }
    }
    /// Kecepatan tiap tingkat dan lama inti ini berjalan di sana. Tingkat tidur tidak punya kecepatan.
    fn running(&self, core: &CFDictionary) -> Vec<(f64, f64)> {
        unsafe {
            let Some(name) = (self.name)(core).as_ref().map(ToString::to_string) else { return vec![] };
            let steps = if name.contains("ECPU") { &self.steps[0] } else { &self.steps[1] };
            let all = (0..(self.count)(core).clamp(0, 64)).filter_map(|i| {
                let state = (self.state)(core, i).as_ref()?.to_string();
                (!["IDLE", "DOWN", "OFF"].contains(&state.as_str())).then(|| (self.spent)(core, i).max(0) as f64)
            });
            steps.iter().copied().zip(all).collect()
        }
    }
}

/// Bacaan berurutan dari catatan itu.
pub struct Cores {
    source: &'static Source,
    last: Option<CFRetained<CFDictionary>>,
}
impl Cores {
    /// Langganannya hanya dibuat sekali selama KCG Notch berjalan.
    pub fn open() -> Option<Cores> {
        static SOURCE: OnceLock<Option<Source>> = OnceLock::new();
        SOURCE.get_or_init(Source::open).as_ref().map(|source| Cores { source, last: None })
    }
    /// Kecepatan rata-rata semua inti selama bekerja, sejak bacaan sebelumnya; None pada bacaan pertama.
    pub fn read(&mut self) -> Option<f64> {
        let s = self.source;
        unsafe {
            let now = owned((s.sample)(&*s.subscription, CFRetained::as_ptr(&s.channels).as_ptr(), null()))?;
            let before = self.last.replace(now.clone())?;
            let spent = owned((s.between)(&*before, &*now, null()))?;
            let all = get::<CFArray>(dict(&spent), "IOReportChannels")?;
            average(all.cast_unchecked::<CFDictionary>().iter().flat_map(|c| s.running(&c)))
        }
    }
}

/// Mengambil alih hasil yang harus dilepas pemanggilnya.
unsafe fn owned<T: objc2_core_foundation::Type>(found: *mut T) -> Option<CFRetained<T>> {
    NonNull::new(found).map(|f| unsafe { CFRetained::from_raw(f) })
}
fn average(all: impl Iterator<Item = (f64, f64)>) -> Option<f64> {
    let (sum, time) = all.fold((0.0, 0.0), |(sum, time), (speed, spent)| (sum + speed * spent, time + spent));
    (time > 0.0).then(|| sum / time)
}

/// Daftar kecepatan dari pengatur daya prosesornya; None di Mac Intel.
fn steps() -> Option<[Vec<f64>; 2]> {
    let all = Entry::all(c"AppleARMIODevice");
    let about = all.iter().filter_map(Entry::about).find(|a| found(dict(a), "voltage-states5-sram").is_some())?;
    Some([found(dict(&about), "voltage-states1-sram").unwrap_or_default(), found(dict(&about), "voltage-states5-sram")?])
}
fn found(d: &Dict, key: &str) -> Option<Vec<f64>> {
    Some(speeds(&get::<CFData>(d, key)?.to_vec())).filter(|s| !s.is_empty())
}
/// Pasangan kecepatan dan tegangan, masing-masing empat byte. Kecepatannya dalam Hz sampai seri M3, dan dalam kHz sesudahnya.
fn speeds(table: &[u8]) -> Vec<f64> {
    table.chunks_exact(8).map(|p| f64::from(u32::from_le_bytes([p[0], p[1], p[2], p[3]]))).map(|f| if f >= 1e8 { f / 1e9 } else { f / 1e6 }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kecepatan_rata_rata_selama_bekerja() {
        let table: Vec<u8> = [600_000_000u32, 781, 3_228_000_000, 1000, 4_512_000, 1100].iter().flat_map(|n| n.to_le_bytes()).collect();
        assert_eq!(speeds(&table), [0.6, 3.228, 4.512]);
        assert_eq!(average([(1.0, 30.0), (3.0, 10.0)].into_iter()), Some(1.5));
        assert_eq!(average([(1.0, 0.0)].into_iter()), None, "semua intinya tidur");
    }
}
