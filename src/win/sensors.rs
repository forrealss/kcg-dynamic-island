//! Suhu, GPU, kecepatan prosesor, jaringan, dan beban tiap proses, dari sumber yang juga dipakai Task Manager.
//! Tidak perlu driver tambahan atau izin administrator. Dipakai dari satu thread latar saja, dan dilepas saat dibuang.
use crate::core::hardware::{GpuState, HardwareState, ProcessUse};
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_BUFFER_OVERFLOW, HANDLE, NO_ERROR},
        NetworkManagement::{
            IpHelper::*,
            Ndis::{IfOperStatusUp, NET_LUID_LH},
        },
        Networking::WinSock::AF_UNSPEC,
        Storage::FileSystem::{FILE_VER_GET_LOCALISED, GetDiskFreeSpaceExW, GetFileVersionInfoExW, GetFileVersionInfoSizeExW, VerQueryValueW},
        System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

#[link(name = "gdi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn D3DKMTEnumAdapters2(list: *mut AdapterList) -> i32;
    fn D3DKMTQueryAdapterInfo(query: *mut AdapterQuery) -> i32;
    fn D3DKMTQueryStatistics(query: *mut u64) -> i32;
    fn D3DKMTCloseAdapter(adapter: *const u32) -> i32;
}
#[link(name = "pdh", kind = "raw-dylib")]
unsafe extern "system" {
    fn PdhOpenQueryW(source: PCWSTR, user: usize, query: *mut isize) -> u32;
    fn PdhAddEnglishCounterW(query: isize, path: PCWSTR, user: usize, counter: *mut isize) -> u32;
    fn PdhCollectQueryData(query: isize) -> u32;
    fn PdhGetFormattedCounterArrayW(counter: isize, format: u32, size: *mut u32, count: *mut u32, items: *mut CounterItem) -> u32;
    fn PdhCloseQuery(query: isize) -> u32;
}
#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQuerySystemInformation(kind: i32, room: *mut c_void, size: u32, needed: *mut u32) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo {
    handle: u32,
    low: u32,
    high: i32,
    sources: u32,
    precise: i32,
}
#[repr(C)]
struct AdapterList {
    count: u32,
    all: *mut AdapterInfo,
}
#[repr(C)]
struct AdapterQuery {
    adapter: u32,
    kind: i32,
    data: *mut c_void,
    size: u32,
}
#[repr(C)]
#[derive(Default)]
struct Performance {
    physical: u32,
    /// Frekuensi dan lebar pita memori.
    memory: [u64; 5],
    fan_rpm: u32,
    /// Daya dalam sepersepuluh persen, suhu dalam sepersepuluh derajat Celsius.
    power: u32,
    temperature: u32,
    state: u8,
}
#[repr(C)]
struct CounterItem {
    name: PCWSTR,
    status: u32,
    value: f64,
}

const QUERY_REGISTRY: i32 = 8;
const QUERY_TYPE: i32 = 15;
const QUERY_PERFORMANCE: i32 = 62;
const STAT_ADAPTER: u32 = 0;
const STAT_NODE: u32 = 5;
// Ukuran dan letak bagian D3DKMT_QUERYSTATISTICS pada Windows 64-bit, dalam kelipatan delapan byte.
const STAT_SIZE: usize = 0x328 / 8;
const STAT_RESULT: usize = 24 / 8;
const STAT_QUERY: usize = 0x320 / 8;

// ---------------------------------------------------------------- penghitung kinerja Windows

struct Query(isize);

impl Query {
    fn open() -> Query {
        let mut q = 0;
        let ok = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut q) } == 0;
        Query(if ok { q } else { 0 })
    }
    /// 0 bila penghitungnya tidak ada.
    fn add(&self, path: PCWSTR) -> isize {
        let mut counter = 0;
        if self.0 != 0 && unsafe { PdhAddEnglishCounterW(self.0, path, 0, &mut counter) } == 0 { counter } else { 0 }
    }
    fn collect(&self) -> bool {
        self.0 != 0 && unsafe { PdhCollectQueryData(self.0) } == 0
    }
}
impl Drop for Query {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { PdhCloseQuery(self.0) };
        }
    }
}

/// Proses yang sedang menyandikan video dengan GPU, misalnya untuk membagikan layar.
pub struct Encoders(Query, isize);
impl Encoders {
    pub fn new() -> Encoders {
        let q = Query::open();
        let engines = q.add(w!(r"\GPU Engine(*engtype_VideoEncode)\Utilization Percentage"));
        Encoders(q, engines)
    }
    /// Dihitung sejak pembacaan sebelumnya, jadi yang pertama selalu kosong.
    pub fn read(&mut self) -> Vec<u32> {
        if self.1 == 0 || !self.0.collect() {
            return vec![];
        }
        values(self.1).into_iter().filter(|v| v.1 > 0.1).filter_map(|v| v.0.split('_').nth(1)?.parse().ok()).collect()
    }
}

/// Nama dan angka tiap bagian sebuah penghitung.
fn values(counter: isize) -> Vec<(String, f64)> {
    // Pecahan, tanpa batas 100%: prosesor yang sedang ngebut melewatinya.
    const FORMAT: u32 = 0x200 | 0x8000;
    let (mut size, mut count) = (0, 0);
    if counter == 0 {
        return vec![];
    }
    unsafe {
        PdhGetFormattedCounterArrayW(counter, FORMAT, &mut size, &mut count, std::ptr::null_mut());
        let mut room = vec![0u64; size.div_ceil(8) as usize];
        if size == 0 || PdhGetFormattedCounterArrayW(counter, FORMAT, &mut size, &mut count, room.as_mut_ptr().cast()) != 0 {
            return vec![];
        }
        let all = std::slice::from_raw_parts(room.as_ptr().cast::<CounterItem>(), count as usize);
        all.iter().filter(|i| i.status <= 1).map(|i| (if i.name.is_null() { String::new() } else { i.name.to_string().unwrap_or_default() }, i.value)).collect()
    }
}

// ---------------------------------------------------------------- GPU, suhu, dan kecepatan prosesor

struct Adapter {
    handle: u32,
    luid: (u32, i32),
    name: String,
    discrete: bool,
    running: Vec<i64>,
    at: Option<Instant>,
}

pub struct HardwareSensors {
    adapters: Vec<Adapter>,
    query: Query,
    zones: isize,
    speed: isize,
    base: isize,
    memory: isize,
}

impl HardwareSensors {
    /// Membuka sensornya. Memakan lebih dari seperempat detik.
    pub fn open() -> HardwareSensors {
        let query = Query::open();
        let mut s = HardwareSensors {
            adapters: adapters(),
            zones: query.add(w!(r"\Thermal Zone Information(*)\High Precision Temperature")),
            speed: query.add(w!(r"\Processor Information(_Total)\% Processor Performance")),
            base: query.add(w!(r"\Processor Information(_Total)\Processor Frequency")),
            memory: query.add(w!(r"\GPU Adapter Memory(*)\Dedicated Usage")),
            query,
        };
        // Beban dan kecepatan dihitung dari selisih dua bacaan, jadi yang pertama hanya patokan.
        for a in &mut s.adapters {
            a.load();
        }
        s.query.collect();
        std::thread::sleep(Duration::from_millis(250));
        s
    }
    pub fn read(&mut self, on_battery: bool) -> HardwareState {
        self.query.collect();
        let memory = values(self.memory);
        let first = |counter| values(counter).first().map(|v| v.1).filter(|v| *v > 0.0);
        let zones: Vec<f64> = values(self.zones).into_iter().map(|v| v.1).collect();
        HardwareState {
            temperature: HardwareState::hottest(&zones),
            cpu_ghz: first(self.speed).zip(first(self.base)).map(|(performance, nominal)| performance * nominal / 100_000.0),
            gpus: self.adapters.iter_mut().map(|a| a.read(&memory, on_battery)).collect(),
            own_fans: vec![],
        }
    }
}

impl Adapter {
    fn read(&mut self, memory: &[(String, f64)], on_battery: bool) -> GpuState {
        let load = self.load();
        let key = format!("luid_0x{:08x}_0x{:08x}", self.luid.1, self.luid.0);
        let used: f64 = memory.iter().filter(|m| m.0.to_ascii_lowercase().starts_with(&key)).map(|m| m.1).sum();
        let mut state = GpuState { name: self.name.clone(), discrete: self.discrete, load, memory_gb: (used > 0.0).then_some(used / 1_073_741_824.0), ..Default::default() };
        // Menanyakan sensor bisa membangunkan GPU yang sedang tidur, padahal di baterai itu boros.
        let mut perf = Performance::default();
        if !(on_battery && self.discrete && load.unwrap_or(0) == 0) && ask(self.handle, QUERY_PERFORMANCE, &mut perf) {
            state.temperature = (1..1300).contains(&perf.temperature).then(|| (perf.temperature as f64 / 10.0).round_ties_even() as i32);
            state.fan_rpm = (1..20_000).contains(&perf.fan_rpm).then_some(perf.fan_rpm as i32);
        }
        state
    }
    /// Mesin GPU yang paling sibuk, seperti angka utama di Task Manager. None pada bacaan pertama.
    fn load(&mut self) -> Option<i32> {
        let (now, mut most) = (Instant::now(), 0);
        for (i, before) in self.running.iter_mut().enumerate() {
            if let Some(d) = statistics(self.luid, STAT_NODE, i as u32) {
                let running = d[STAT_RESULT] as i64;
                most = most.max(running - std::mem::replace(before, running));
            }
        }
        let seconds = now.duration_since(self.at.replace(now)?).as_secs_f64();
        Some((most as f64 / 1e7 / seconds.max(0.001) * 100.0).clamp(0.0, 100.0).round_ties_even() as i32)
    }
}
impl Drop for Adapter {
    fn drop(&mut self) {
        unsafe { D3DKMTCloseAdapter(&self.handle) };
    }
}

fn ask<T>(adapter: u32, kind: i32, data: &mut T) -> bool {
    let mut q = AdapterQuery { adapter, kind, data: (data as *mut T).cast(), size: size_of::<T>() as u32 };
    unsafe { D3DKMTQueryAdapterInfo(&mut q) == 0 }
}

fn statistics((low, high): (u32, i32), kind: u32, node: u32) -> Option<[u64; STAT_SIZE]> {
    let mut d = [0u64; STAT_SIZE];
    (d[0], d[1], d[STAT_QUERY]) = (kind as u64 | (low as u64) << 32, high as u32 as u64, node as u64);
    (unsafe { D3DKMTQueryStatistics(d.as_mut_ptr()) } == 0).then_some(d)
}

/// Kartu grafis yang benar-benar menggambar, yang tersendiri lebih dulu.
fn adapters() -> Vec<Adapter> {
    let mut list = AdapterList { count: 0, all: std::ptr::null_mut() };
    let mut infos = vec![];
    unsafe {
        if D3DKMTEnumAdapters2(&mut list) != 0 || list.count == 0 {
            return vec![];
        }
        infos.resize(list.count as usize, AdapterInfo::default());
        list.all = infos.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut list) != 0 {
            return vec![];
        }
    }
    let mut found: Vec<Adapter> = vec![];
    for i in infos.iter().take(list.count as usize) {
        let (mut kind, mut text) = (0u32, [0u16; 4 * 260]);
        ask(i.handle, QUERY_TYPE, &mut kind);
        let named = ask(i.handle, QUERY_REGISTRY, &mut text);
        let name = if named { String::from_utf16_lossy(text[..260].split(|c| *c == 0).next().unwrap_or_default()).trim().to_owned() } else { String::new() };
        let luid = (i.low, i.high);
        let nodes = statistics(luid, STAT_ADAPTER, 0).map_or(0, |d| (d[STAT_RESULT] >> 32) as usize);
        // Dibuat dulu supaya pegangannya selalu dilepas, juga bila kartunya dilewati.
        let a = Adapter { handle: i.handle, luid, discrete: kind & 16 != 0 || GpuState::looks_discrete(&name), name, running: vec![0; nodes.min(64)], at: None };
        let (renders, software) = (kind & 1 != 0, kind & 4 != 0);
        // Satu kartu bisa terdaftar lebih dari sekali, misalnya untuk layar virtual.
        if renders && !software && !a.name.is_empty() && (1..=64).contains(&nodes) && found.iter().all(|f| f.name != a.name) {
            found.push(a);
        }
    }
    found.sort_by_key(|a| !a.discrete);
    found
}

// ---------------------------------------------------------------- proses dan inti prosesor

const PROCESSES: i32 = 5;
const PROCESSOR_TIMES: i32 = 8;
const TOO_SMALL: i32 = 0xC000_0004u32 as i32;

/// Nomor proses dan waktu dibuatnya, karena nomornya dipakai ulang.
type ProcessId = (u32, i64);

/// Beban tiap proses dan tiap inti prosesor. Dibaca sekaligus dari Windows, jadi tidak perlu membuka proses satu per satu.
#[derive(Default)]
pub struct ProcessLoad {
    known: HashMap<ProcessId, (String, String)>,
    times: HashMap<ProcessId, i64>,
    at: Option<Instant>,
    cores: Vec<(i64, i64)>,
    graphics: Option<(Query, isize)>,
    room: Vec<u64>,
}

impl ProcessLoad {
    /// Beban sejak panggilan sebelumnya. Pada panggilan pertama hanya memorinya yang sudah diketahui.
    pub fn read(&mut self, gpu: bool) -> Vec<ProcessUse> {
        let graphics = if gpu { self.graphics() } else { HashMap::new() };
        self.room.resize(self.room.len().max(1 << 17), 0);
        loop {
            let mut needed = 0;
            match unsafe { NtQuerySystemInformation(PROCESSES, self.room.as_mut_ptr().cast(), (self.room.len() * 8) as u32, &mut needed) } {
                0 => break,
                TOO_SMALL if self.room.len() < 1 << 23 => self.room.resize((self.room.len() * 2).max(needed as usize / 8 + (1 << 13)), 0),
                _ => return vec![],
            }
        }
        let now = Instant::now();
        // Waktu proses dihitung per inti, sedangkan persennya dari seluruh prosesor.
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let whole = self.at.replace(now).map_or(0.0, |before| now.duration_since(before).as_secs_f64() * 1e7 * cores);
        let (mut all, mut times) = (vec![], HashMap::with_capacity(self.times.len()));
        let start = self.room.as_ptr().cast::<u8>();
        let mut at = 0;
        loop {
            // Letaknya menurut SYSTEM_PROCESS_INFORMATION pada Windows 64-bit.
            let (next, id, created, time, memory) = unsafe {
                let p = start.add(at);
                let long = |offset| p.add(offset).cast::<i64>().read();
                (p.cast::<u32>().read(), long(80) as u32, long(32), long(40) + long(48), long(8))
            };
            // 0 adalah waktu menganggur.
            if id != 0 {
                let key = (id, created);
                times.insert(key, time);
                let (name, path) = self.known.entry(key).or_insert_with(|| {
                    let text = unsafe {
                        let p = start.add(at);
                        let (length, text) = (p.add(56).cast::<u16>().read() as usize / 2, p.add(64).cast::<*const u16>().read());
                        if length == 0 || text.is_null() { "System".to_owned() } else { String::from_utf16_lossy(std::slice::from_raw_parts(text, length)) }
                    };
                    (text, path_of(id))
                });
                let cpu = self.times.get(&key).filter(|_| whole > 0.0).map_or(0.0, |before| ((time - before) as f64 / whole * 100.0).clamp(0.0, 100.0));
                all.push(ProcessUse { name: name.clone(), path: path.clone(), cpu, memory, gpu: graphics.get(&id).copied().unwrap_or(0.0) });
            }
            if next == 0 {
                break;
            }
            at += next as usize;
        }
        self.known.retain(|k, _| times.contains_key(k));
        self.times = times;
        all
    }

    /// Persen beban tiap inti sejak panggilan sebelumnya; kosong pada panggilan pertama.
    pub fn cores(&mut self) -> Vec<f64> {
        let (mut room, mut used) = ([0i64; 64 * 6], 0);
        let count = std::thread::available_parallelism().map_or(1, |n| n.get()).min(64);
        if unsafe { NtQuerySystemInformation(PROCESSOR_TIMES, room.as_mut_ptr().cast(), (count * 48) as u32, &mut used) } != 0 {
            return vec![];
        }
        // Waktu kernel sudah termasuk waktu menganggur.
        let now: Vec<(i64, i64)> = room.chunks_exact(6).take(used as usize / 48).map(|c| (c[0], c[1] + c[2])).collect();
        let before = std::mem::replace(&mut self.cores, now);
        if before.len() != self.cores.len() {
            return vec![];
        }
        let share = |(idle, total): (i64, i64)| if total <= 0 { 0.0 } else { (100.0 * (total - idle) as f64 / total as f64).clamp(0.0, 100.0) };
        self.cores.iter().zip(before).map(|(n, b)| share((n.0 - b.0, n.1 - b.1))).collect()
    }

    /// Beban GPU per proses, dari penghitung yang sama dengan Task Manager: mesin yang paling sibuk.
    fn graphics(&mut self) -> HashMap<u32, f64> {
        let (query, engines) = self.graphics.get_or_insert_with(|| {
            let q = Query::open();
            let engines = q.add(w!(r"\GPU Engine(*)\Utilization Percentage"));
            (q, engines)
        });
        let mut found = HashMap::new();
        if *engines == 0 || !query.collect() {
            return found;
        }
        for (name, value) in values(*engines) {
            // Contohnya "pid_1234_luid_0x0_0xE5A1_phys_0_eng_0_engtype_3D".
            if let Some(id) = name.split('_').nth(1).and_then(|n| n.parse().ok()) {
                let most: &mut f64 = found.entry(id).or_default();
                *most = most.max(value);
            }
        }
        found
    }
}

pub fn path_of(process: u32) -> String {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return String::new() };
        let (mut text, mut length) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut length).is_ok();
        let _ = CloseHandle(handle);
        if ok { String::from_utf16_lossy(&text[..length as usize]) } else { String::new() }
    }
}

/// Nama yang ditulis pembuat programnya, misalnya "Google Chrome" untuk chrome.exe; kosong bila tidak ada.
pub fn describe(path: &str) -> String {
    let file = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeExW(FILE_VER_GET_LOCALISED, &file, &mut 0);
        let mut room = vec![0u32; size.div_ceil(4) as usize];
        if size == 0 || GetFileVersionInfoExW(FILE_VER_GET_LOCALISED, &file, None, size, room.as_mut_ptr().cast()).is_err() {
            return String::new();
        }
        let find = |what: &str| {
            let (mut at, mut length) = (std::ptr::null_mut(), 0);
            let ok = VerQueryValueW(room.as_ptr().cast(), &HSTRING::from(what), &mut at, &mut length).as_bool();
            (ok && !at.is_null() && length > 0).then_some((at, length as usize))
        };
        let own = find(r"\VarFileInfo\Translation").map(|(at, _)| at.cast::<[u16; 2]>().read_unaligned()).map(|[language, page]| format!("{language:04X}{page:04X}"));
        // Sebagian program salah menulis bahasanya sendiri, jadi dicoba juga yang lazim, seperti Explorer.
        own.as_deref()
            .into_iter()
            .chain(["040904B0", "040904E4", "04090000"])
            .find_map(|page| find(&format!(r"\StringFileInfo\{page}\FileDescription")))
            .map_or(String::new(), |(at, length)| String::from_utf16_lossy(std::slice::from_raw_parts(at.cast::<u16>(), length)).trim_end_matches('\0').trim().to_owned())
    }
}

// ---------------------------------------------------------------- jaringan dan disk

static MOVED: AtomicBool = AtomicBool::new(false);

extern "system" fn moved(_: *const c_void, _: *const MIB_UNICASTIPADDRESS_ROW, _: MIB_NOTIFICATION_TYPE) {
    MOVED.store(true, Ordering::Relaxed);
}

/// Kecepatan internet dalam byte per detik, dari penghitung kartu jaringan yang sedang dipakai.
pub struct NetworkSpeed {
    card: Option<NET_LUID_LH>,
    last: Option<(u64, u64, Instant)>,
    watch: HANDLE,
}

impl NetworkSpeed {
    pub fn open() -> NetworkSpeed {
        let mut watch = HANDLE::default();
        let _ = unsafe { NotifyUnicastIpAddressChange(AF_UNSPEC, Some(moved), None, 0, &mut watch) };
        NetworkSpeed { card: card(), last: None, watch }
    }
    /// Unduh dan unggah sejak panggilan sebelumnya; None pada panggilan pertama atau tanpa jaringan.
    pub fn sample(&mut self) -> Option<(f64, f64)> {
        if MOVED.swap(false, Ordering::Relaxed) {
            (self.card, self.last) = (card(), None);
        }
        let mut row = MIB_IF_ROW2 { InterfaceLuid: self.card?, ..Default::default() };
        if unsafe { GetIfEntry2(&mut row) } != NO_ERROR {
            MOVED.store(true, Ordering::Relaxed);
            return None;
        }
        let now = (row.InOctets, row.OutOctets, Instant::now());
        let before = self.last.replace(now)?;
        let seconds = now.2.duration_since(before.2).as_secs_f64();
        (seconds > 0.2).then(|| (now.0.saturating_sub(before.0) as f64 / seconds, now.1.saturating_sub(before.1) as f64 / seconds))
    }
}
impl Drop for NetworkSpeed {
    fn drop(&mut self) {
        if !self.watch.is_invalid() {
            let _ = unsafe { CancelMibChangeNotify2(self.watch) };
        }
    }
}

/// Kartu pertama yang tersambung dan punya jalan ke internet.
fn card() -> Option<NET_LUID_LH> {
    unsafe {
        let mut size = 16_384;
        let mut room = vec![];
        loop {
            room.resize((size as usize).div_ceil(8), 0u64);
            match GetAdaptersAddresses(AF_UNSPEC.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(room.as_mut_ptr().cast()), &mut size) {
                0 => break,
                e if e == ERROR_BUFFER_OVERFLOW.0 && size < 1 << 22 => {}
                _ => return None,
            }
        }
        let mut at = room.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while let Some(a) = at.as_ref() {
            if a.OperStatus == IfOperStatusUp && a.IfType != IF_TYPE_SOFTWARE_LOOPBACK && !a.FirstGatewayAddress.is_null() {
                return Some(a.Luid);
            }
            at = a.Next;
        }
        None
    }
}

/// Yang terpakai dan seluruhnya di disk tempat Windows berada, dalam GB.
pub fn disk() -> Option<(f64, f64)> {
    let root = format!("{}\\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    let (mut total, mut free) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), None, Some(&mut total), Some(&mut free)) }.ok()?;
    Some((total.saturating_sub(free) as f64 / 1e9, total as f64 / 1e9))
}

/// Hanya membaca sensor laptop ini: `cargo test sensor_laptop -- --ignored --nocapture`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::hardware::{AppRank, AppUse};
    use std::thread::sleep;

    #[test]
    #[ignore = "membaca sensor laptop ini"]
    fn sensor_laptop_ini() {
        let start = Instant::now();
        let mut s = HardwareSensors::open();
        println!("dibuka dalam {} ms", start.elapsed().as_millis());
        for _ in 0..3 {
            let start = Instant::now();
            let h = s.read(false);
            println!("{} ms: {h:?}", start.elapsed().as_millis());
            assert!(h.cpu_ghz.is_some_and(|g| (0.1..8.0).contains(&g)) && h.temperature.is_none_or(|t| (10..120).contains(&t)));
            assert!(!h.gpus.is_empty() && h.gpus.iter().all(|g| g.load.is_some_and(|l| (0..=100).contains(&l)) && g.temperature.is_none_or(|t| (10..120).contains(&t))));
            sleep(Duration::from_millis(600));
        }
    }

    #[test]
    #[ignore = "membaca beban proses di laptop ini; hanya jumlahnya yang dicetak"]
    fn sensor_laptop_proses() {
        let mut load = ProcessLoad::default();
        let (first, cores) = (load.read(true), load.cores());
        assert!(first.len() > 30 && first.iter().all(|p| p.cpu == 0.0) && cores.is_empty());
        sleep(Duration::from_millis(900));
        let start = Instant::now();
        let (second, cores) = (load.read(true), load.cores());
        let apps = AppUse::group(second.iter().cloned());
        let sum = second.iter().map(|p| p.cpu).sum::<f64>();
        println!("{} ms: {} proses, {} aplikasi, CPU {sum:.1}%, inti {}, memori {:.1} GB, berberkas {}", start.elapsed().as_millis(), second.len(), apps.len(), cores.len(), second.iter().map(|p| p.memory).sum::<i64>() as f64 / 1e9, second.iter().filter(|p| !p.path.is_empty()).count());
        assert!((0.0..=101.0).contains(&sum) && cores.len() == std::thread::available_parallelism().unwrap().get().min(64) && cores.iter().all(|c| (0.0..=100.0).contains(c)));
        let mine = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        assert!(second.iter().any(|p| p.path.to_lowercase() == mine && p.memory > 1_000_000) && !AppUse::top(&apps, AppRank::Memory, 5).is_empty());
        let names = [describe(r"C:\Windows\explorer.exe"), describe(r"C:\Windows\System32\notepad.exe"), describe(r"C:\tidak ada.exe")];
        println!("{names:?}");
        assert!(!names[0].is_empty() && names[2].is_empty());
    }

    #[test]
    #[ignore = "membaca penghitung jaringan dan disk laptop ini"]
    fn sensor_laptop_jaringan_dan_disk() {
        let mut n = NetworkSpeed::open();
        assert!(n.sample().is_none(), "bacaan pertama hanya patokan");
        sleep(Duration::from_millis(1000));
        let speed = n.sample();
        println!("ada kartu: {}, kecepatan: {speed:?}, disk: {:?}", n.card.is_some(), disk());
        assert!(n.card.is_none() == speed.is_none() && speed.is_none_or(|s| s.0 >= 0.0 && s.1 >= 0.0));
        assert!(disk().is_some_and(|(used, all)| used > 1.0 && used < all));
    }
}
