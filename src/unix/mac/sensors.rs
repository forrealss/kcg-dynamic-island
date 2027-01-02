//! Suhu, kartu grafis, beban tiap proses, dan disk, dari sumber yang juga dipakai Activity Monitor.
//! Tidak perlu hak administrator, jadi proses milik sistemnya sendiri tidak ikut terbaca.
use super::{
    cfkit::{dict, get, number, private, text},
    ioreport::Cores,
    net,
    smc::{Sensor, Smc, code, matching},
    system::{busy, host},
};
use crate::core::hardware::{GpuState, HardwareState, ProcessUse};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFArray, CFData, CFDictionary, CFMutableDictionary, CFRetained, CFString};
use objc2_foundation::{NSBundle, NSFileManager, NSString};
use objc2_io_kit::*;
use std::{
    collections::HashMap,
    ffi::{CStr, c_char},
    ptr::{NonNull, null_mut},
    sync::OnceLock,
    time::Instant,
};

const GB: f64 = 1_073_741_824.0;

// ---------------------------------------------------------------- suhu, kipas, dan kartu grafis

pub struct HardwareSensors {
    smc: Option<Smc>,
    processor: Vec<Sensor>,
    /// Untuk kartu yang menyatu dengan prosesornya, lalu untuk yang tersendiri.
    graphics: [Vec<Sensor>; 2],
    fans: Vec<Sensor>,
    cores: Option<Cores>,
}
impl HardwareSensors {
    /// Membuka sensornya. Di Mac dengan prosesor Apple, ribuan kuncinya diperiksa satu per satu sekali saja.
    pub fn open() -> HardwareSensors {
        let (smc, cores) = if cfg!(test) { (None, None) } else { (Smc::open(), Cores::open()) };
        let mut all = HardwareSensors { smc, processor: vec![], graphics: Default::default(), fans: vec![], cores };
        // Kecepatannya dihitung dari selisih dua bacaan, jadi yang pertama hanya patokan.
        all.cores.as_mut().and_then(Cores::read);
        let Some(smc) = &all.smc else { return all };
        let first = |names: &[&[u8; 4]]| names.iter().filter_map(|n| smc.sensor(code(n))).find(|s| hottest(smc.read(s).into_iter().collect()).is_some()).into_iter().collect::<Vec<_>>();
        // Mac Intel memakai nama yang sama sejak lama.
        all.processor = first(&[b"TC0D", b"TC0E", b"TC0F", b"TCAD", b"TC0P", b"TC0H"]);
        all.graphics = [first(&[b"TCGC"]), first(&[b"TGDD", b"TG0D", b"TG0P"])];
        if all.processor.is_empty() {
            // Tp, Te, dan Tf inti prosesornya; Tg, dan di seri M3 juga Tf1 dan Tf2, kartu grafisnya.
            let drawing = |k: [u8; 4]| matches!(k, [b'T', b'g', ..] | [b'T', b'f', b'1' | b'2', _]);
            all.processor = smc.find(|k| matches!(k, [b'T', b'p' | b'e' | b'f', ..]) && !drawing(k));
            all.graphics = [smc.find(drawing), vec![]];
        }
        let count = smc.sensor(code(b"FNum")).and_then(|s| smc.read(&s)).unwrap_or(0.0).min(4.0) as u8;
        all.fans = (0..count).filter_map(|i| smc.sensor(code(&[b'F', b'0' + i, b'A', b'c']))).collect();
        all
    }
    fn values(&self, of: &[Sensor]) -> Vec<f64> {
        self.smc.iter().flat_map(|smc| of.iter().filter_map(|s| smc.read(s))).collect()
    }
    pub fn read(&mut self, _on_battery: bool) -> HardwareState {
        if cfg!(test) {
            return HardwareState::default();
        }
        let heat = [0, 1].map(|i| hottest(self.values(&self.graphics[i])));
        HardwareState {
            temperature: hottest(self.values(&self.processor)),
            cpu_ghz: self.cores.as_mut().and_then(Cores::read),
            gpus: autoreleasepool(|_| cards(heat)),
            own_fans: self.values(&self.fans).into_iter().map(|rpm| rpm.round() as i32).filter(|rpm| (0..=20_000).contains(rpm)).collect(),
        }
    }
}
/// Suhu inti yang nyaris terpanas. Yang paling panas dilewati bila sensornya banyak, karena kadang ada satu yang angkanya ngawur.
fn hottest(mut all: Vec<f64>) -> Option<i32> {
    all.retain(|t| (10.0..120.0).contains(t));
    all.sort_by(f64::total_cmp);
    all.get(all.len().saturating_sub(1) * 9 / 10).map(|t| t.round() as i32)
}

/// Layanan di kernel, yang dilepas sendiri setelah dipakai.
pub(super) struct Entry(io_registry_entry_t);
impl Drop for Entry {
    fn drop(&mut self) {
        IOObjectRelease(self.0);
    }
}
impl Entry {
    /// Semua layanan dari kelas ini atau turunannya.
    pub(super) fn all(class: &CStr) -> Vec<Entry> {
        let mut list = 0;
        let ok = unsafe { IOServiceGetMatchingServices(0, matching(class), &mut list) } == 0;
        if ok { Entry::take(list) } else { vec![] }
    }
    fn take(list: io_iterator_t) -> Vec<Entry> {
        let list = Entry(list);
        std::iter::from_fn(|| Some(IOIteratorNext(list.0)).filter(|e| *e != 0)).map(Entry).collect()
    }
    fn children(&self) -> Vec<Entry> {
        let mut list = 0;
        let ok = unsafe { IORegistryEntryGetChildIterator(self.0, &mut plane(), &mut list) } == 0;
        if ok { Entry::take(list) } else { vec![] }
    }
    pub(super) fn about(&self) -> Option<CFRetained<CFDictionary>> {
        let mut found = null_mut::<CFMutableDictionary>();
        let ok = unsafe { IORegistryEntryCreateCFProperties(self.0, &mut found, None, 0) } == 0;
        // Hasilnya milik yang meminta, jadi dilepas di sini.
        NonNull::new(found).filter(|_| ok).map(|d| unsafe { CFRetained::from_raw(d.cast()) })
    }
    /// Nama kartunya. Di Mac Intel, namanya tertulis di perangkat PCI di atasnya, sebagai byte yang diakhiri nol.
    fn model(&self) -> String {
        let found = unsafe { IORegistryEntrySearchCFProperty(self.0, &mut plane(), Some(&CFString::from_static_str("model")), None, kIORegistryIterateRecursively | kIORegistryIterateParents) };
        let Some(found) = found else { return "GPU".into() };
        let bytes = found.downcast_ref::<CFData>().map(|d| d.to_vec()).unwrap_or_default();
        let plain = || String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or_default()).trim().to_owned();
        found.downcast_ref::<CFString>().map_or_else(plain, |t| t.to_string())
    }
}
/// Nama bidang "IOService" dalam ruang 128 huruf yang diminta IOKit.
fn plane() -> [c_char; 128] {
    let mut name = [0; 128];
    name.iter_mut().zip(b"IOService").for_each(|(to, from)| *to = *from as c_char);
    name
}

/// Kartu yang tersendiri lebih dulu. `heat` suhu dari SMC untuk yang menyatu dan yang tersendiri, bila kartunya tidak melapor sendiri.
fn cards(heat: [Option<i32>; 2]) -> Vec<GpuState> {
    let mut all: Vec<GpuState> = Entry::all(c"IOAccelerator")
        .iter()
        .filter_map(|e| {
            let about = e.about()?;
            let now = get::<CFDictionary>(dict(&about), "PerformanceStatistics")?;
            let of = |keys: &[&str]| keys.iter().find_map(|k| number(dict(&now), k));
            let name = text(dict(&about), "model").unwrap_or_else(|| e.model());
            let (used, discrete) = (of(&["In use system memory", "vramUsedBytes", "inUseVidMemoryBytes"]), GpuState::looks_discrete(&name));
            Some(GpuState {
                discrete,
                name,
                load: of(&["Device Utilization %", "GPU Activity(%)"]).map(|l| l.clamp(0.0, 100.0).round() as i32),
                temperature: of(&["Temperature(C)"]).map(|t| t as i32).filter(|t| (10..120).contains(t)).or(heat[usize::from(discrete)]),
                fan_rpm: of(&["Fan Speed(RPM)"]).map(|f| f as i32).filter(|f| (1..20_000).contains(f)),
                memory_gb: used.filter(|u| *u > 0.0).map(|u| u / GB),
            })
        })
        .collect();
    all.sort_by_key(|g| !g.discrete);
    all
}

// ---------------------------------------------------------------- proses dan inti prosesor

/// Nomor proses dan waktu dimulainya, karena nomornya dipakai ulang.
type ProcessId = (i32, u64);

/// Beban tiap proses dan tiap inti prosesor. Hanya proses milik pengguna ini yang boleh dibaca tanpa hak administrator.
#[derive(Default)]
pub struct ProcessLoad {
    known: HashMap<ProcessId, (String, String)>,
    times: HashMap<ProcessId, u64>,
    graphics: HashMap<i32, f64>,
    at: Option<Instant>,
    cores: Vec<[u32; 4]>,
}
impl ProcessLoad {
    /// Beban sejak panggilan sebelumnya. Pada panggilan pertama hanya memorinya yang sudah diketahui.
    pub fn read(&mut self, gpu: bool) -> Vec<ProcessUse> {
        if cfg!(test) {
            return vec![];
        }
        let now = Instant::now();
        let seconds = self.at.replace(now).map_or(0.0, |before| now.duration_since(before).as_secs_f64());
        // Waktu proses dihitung per inti, sedangkan persennya dari seluruh prosesor.
        let whole = seconds * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let drawn = if gpu { autoreleasepool(|_| drawing()) } else { HashMap::new() };
        let share = |used: f64, of: f64| if of > 0.0 { (used / of * 100.0).clamp(0.0, 100.0) } else { 0.0 };
        let (mut all, mut times) = (vec![], HashMap::with_capacity(self.times.len()));
        for id in processes() {
            let mut u = unsafe { std::mem::zeroed::<libc::rusage_info_v2>() };
            if unsafe { libc::proc_pid_rusage(id, libc::RUSAGE_INFO_V2, (&raw mut u).cast()) } != 0 {
                continue;
            }
            let (key, time) = ((id, u.ri_proc_start_abstime), u.ri_user_time + u.ri_system_time);
            let (name, path) = self.known.entry(key).or_insert_with(|| identify(id)).clone();
            let cpu = self.times.get(&key).map_or(0.0, |before| share(time.saturating_sub(*before) as f64 * tick(), whole));
            let gpu = drawn.get(&id).zip(self.graphics.get(&id)).map_or(0.0, |(now, before)| share(now - before, seconds));
            times.insert(key, time);
            all.push(ProcessUse { name, path, cpu, memory: u.ri_phys_footprint as i64, gpu });
        }
        self.known.retain(|k, _| times.contains_key(k));
        (self.times, self.graphics) = (times, drawn);
        all
    }
    /// Persen beban tiap inti sejak panggilan sebelumnya; kosong pada panggilan pertama.
    pub fn cores(&mut self) -> Vec<f64> {
        let now = if cfg!(test) { vec![] } else { cores() };
        let before = std::mem::replace(&mut self.cores, now);
        if before.len() != self.cores.len() {
            return vec![];
        }
        self.cores.iter().zip(before).map(|(n, b)| busy(b, *n).unwrap_or(0.0)).collect()
    }
}

/// Lama satu hitungan jam kernel dalam detik; di prosesor Apple bukan satu nanodetik.
fn tick() -> f64 {
    static TICK: OnceLock<f64> = OnceLock::new();
    unsafe extern "C" {
        /// Mengisi pembilang dan penyebutnya.
        fn mach_timebase_info(nanoseconds: *mut [u32; 2]) -> i32;
    }
    *TICK.get_or_init(|| {
        let mut t = [1, 1];
        unsafe { mach_timebase_info(&mut t) };
        f64::from(t[0]) / f64::from(t[1].max(1)) / 1e9
    })
}
fn processes() -> Vec<i32> {
    // Beberapa proses bisa saja baru dimulai di antara dua panggilan.
    let mut all = vec![0i32; unsafe { libc::proc_listallpids(null_mut(), 0) }.max(0) as usize + 64];
    let count = unsafe { libc::proc_listallpids(all.as_mut_ptr().cast(), (all.len() * 4) as i32) };
    all.truncate(count.max(0) as usize);
    all.retain(|id| *id > 0);
    all
}
fn path_of(process: i32) -> Option<String> {
    let mut room = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let long = unsafe { libc::proc_pidpath(process, room.as_mut_ptr().cast(), room.len() as u32) };
    room.get(..usize::try_from(long).ok()?).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned())
}
/// Nama dan program yang mewakili proses ini. Satu aplikasi bisa terdiri dari puluhan proses pembantu, yang semuanya diwakili
/// program utama aplikasinya, sama seperti alamat program di daftar jendela.
fn identify(process: i32) -> (String, String) {
    let Some(path) = path_of(process) else {
        let mut room = [0u8; 128];
        let long = unsafe { libc::proc_name(process, room.as_mut_ptr().cast(), 128) };
        return (String::from_utf8_lossy(room.get(..long.max(0) as usize).unwrap_or_default()).into_owned(), String::new());
    };
    if process == std::process::id() as i32 {
        // Ditulis persis seperti yang dikenal programnya sendiri, supaya tidak ditawarkan untuk ditutup dari sini.
        return ("KCG Notch".into(), std::env::current_exe().map_or(path, |p| p.to_string_lossy().into_owned()));
    }
    // Halaman web di Safari dan jendela buka berkas dijalankan proses milik macOS atas nama aplikasinya.
    let lent = || (path.starts_with("/System/") || path.contains(".xpc/")).then(|| path_of(behind(process)?)).flatten();
    let name = |p: &str| p.rsplit('/').next().unwrap_or_default().to_owned();
    let Some(app) = bundle(&path).map(str::to_owned).or_else(|| bundle(&lent()?).map(str::to_owned)) else { return (name(&path), path) };
    let program = autoreleasepool(|_| NSBundle::bundleWithPath(&NSString::from_str(&app))?.executablePath().map(|p| p.to_string()));
    (name(&app).trim_end_matches(".app").to_owned(), program.unwrap_or(app))
}
/// Proses yang bertanggung jawab atas proses ini, seperti yang dipakai Activity Monitor.
fn behind(process: i32) -> Option<i32> {
    static ASK: OnceLock<Option<unsafe extern "C" fn(i32) -> i32>> = OnceLock::new();
    let ask = ASK.get_or_init(|| unsafe { private(c"/usr/lib/libSystem.B.dylib", c"responsibility_get_pid_responsible_for_pid") });
    Some(unsafe { (*ask)?(process) }).filter(|p| *p > 0 && *p != process)
}
/// Aplikasi terluar yang memuat berkas ini, misalnya /Applications/Safari.app. Aplikasi lengkap yang dititipkan di folder
/// Applications aplikasi lain, misalnya Simulator di dalam Xcode, tetap berdiri sendiri.
fn bundle(path: &str) -> Option<&str> {
    let from = path.rfind("/Applications/").unwrap_or(0);
    let end = from + path[from..].find(".app/")? + 4;
    Some(&path[..end])
}

/// Waktu kartu grafis yang sudah dipakai tiap proses, dalam detik. Hanya dicatat penggerak kartu grafis Apple.
fn drawing() -> HashMap<i32, f64> {
    let mut all = HashMap::new();
    for client in Entry::all(c"IOAccelerator").iter().flat_map(Entry::children) {
        let Some(about) = client.about() else { continue };
        let Some(process) = text(dict(&about), "IOUserClientCreator").and_then(|t| creator(&t)) else { continue };
        let used = get::<CFArray>(dict(&about), "AppUsage");
        let used = used.iter().flat_map(|u| unsafe { u.cast_unchecked::<CFDictionary>() }.iter()).filter_map(|u| number(dict(&u), "accumulatedGPUTime"));
        *all.entry(process).or_default() += used.sum::<f64>() / 1e9;
    }
    all
}
/// Nomor proses dari "pid 372, WindowServer".
fn creator(text: &str) -> Option<i32> {
    text.strip_prefix("pid ")?.split(',').next()?.trim().parse().ok()
}

fn cores() -> Vec<[u32; 4]> {
    unsafe extern "C" {
        static mach_task_self_: libc::mach_port_t;
    }
    let (mut count, mut list, mut size) = (0, null_mut(), 0);
    unsafe {
        if libc::host_processor_info(host(), libc::PROCESSOR_CPU_LOAD_INFO, &mut count, &mut list, &mut size) != 0 || list.is_null() {
            return vec![];
        }
        let all = std::slice::from_raw_parts(list.cast::<u32>(), size as usize).chunks_exact(4).take(count as usize).map(|c| [c[0], c[1], c[2], c[3]]).collect();
        libc::vm_deallocate(mach_task_self_, list as usize, size as usize * 4);
        all
    }
}

/// Nama aplikasinya menurut bahasa macOS, misalnya "Kalkulator"; kosong untuk program tanpa kemasan aplikasi.
pub fn describe(path: &str) -> String {
    let Some(app) = bundle(path).filter(|_| !cfg!(test)) else { return String::new() };
    autoreleasepool(|_| {
        let name = NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(app)).to_string();
        // Akhirannya ikut tertulis bila pengguna memilih menampilkan semua akhiran berkas di Finder.
        name.strip_suffix(".app").map(str::to_owned).unwrap_or(name)
    })
}

// ---------------------------------------------------------------- jaringan dan disk

/// Kecepatan internet dalam byte per detik.
pub struct NetworkSpeed(net::Speed);
impl NetworkSpeed {
    pub fn open() -> NetworkSpeed {
        NetworkSpeed(net::Speed::default())
    }
    /// Unduh dan unggah sejak panggilan sebelumnya; None pada panggilan pertama atau tanpa jaringan.
    pub fn sample(&mut self) -> Option<(f64, f64)> {
        self.0.sample()
    }
}

/// Yang terpakai dan seluruhnya di disk sistemnya, dalam GB.
pub fn disk() -> Option<(f64, f64)> {
    let mut s = unsafe { std::mem::zeroed::<libc::statfs>() };
    if cfg!(test) || unsafe { libc::statfs(c"/".as_ptr(), &mut s) } != 0 {
        return None;
    }
    // Semua bagian disknya berbagi satu ruang, jadi sisanya sudah menghitung berkas pengguna juga.
    let (all, free) = (s.f_blocks as f64 * f64::from(s.f_bsize), s.f_bavail as f64 * f64::from(s.f_bsize));
    (all > 0.0).then_some(((all - free) / 1e9, all / 1e9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suhu_ngawur_tidak_menentukan() {
        assert_eq!(hottest(vec![]), None);
        assert_eq!(hottest(vec![0.0, -4.0, 129.0]), None);
        assert_eq!(hottest(vec![51.2]), Some(51));
        assert_eq!(hottest((0..20).map(|i| if i == 7 { 119.0 } else { 40.0 + f64::from(i) }).collect()), Some(58));
    }

    #[test]
    fn proses_pembantu_diwakili_aplikasinya() {
        let of = |p: &str| bundle(p).map(str::to_owned);
        assert_eq!(of("/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/1/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper").as_deref(), Some("/Applications/Google Chrome.app"));
        assert_eq!(of("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator").as_deref(), Some("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app"));
        assert_eq!(of("/Users/a/Unduhan/Coba.app/Contents/MacOS/coba").as_deref(), Some("/Users/a/Unduhan/Coba.app"));
        assert_eq!(of("/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder").as_deref(), Some("/System/Library/CoreServices/Finder.app"));
        assert_eq!(of("/usr/bin/perl"), None);
    }

    #[test]
    fn pemakai_kartu_grafis() {
        assert_eq!(creator("pid 372, WindowServer"), Some(372));
        assert_eq!((creator("WindowServer"), creator("pid x, y")), (None, None));
    }
}
