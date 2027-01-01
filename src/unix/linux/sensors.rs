//! Suhu, kipas, kartu grafis, beban tiap proses, jaringan, dan disk, dari /proc dan /sys. Tidak perlu hak khusus.
use super::{
    entries, net,
    system::{text, times},
    tools,
};
use crate::core::hardware::{GpuState, HardwareState, ProcessUse};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::BufRead,
    path::{Path, PathBuf},
    process::Child,
    sync::{Arc, Mutex},
    thread::{sleep, spawn},
    time::{Duration, Instant},
};

const GB: f64 = 1_073_741_824.0;

fn number(path: impl AsRef<Path>) -> Option<i64> {
    text(path)?.parse().ok()
}
fn inside(folder: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    all
}
fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

// ---------------------------------------------------------------- suhu, kipas, dan kecepatan prosesor

pub struct HardwareSensors {
    heat: Option<PathBuf>,
    fans: Vec<PathBuf>,
    cards: Vec<Card>,
    nvidia: Option<Nvidia>,
    /// Nama kartu NVIDIA dari bacaan terakhir, untuk saat kartunya tidur.
    named: Vec<String>,
}
impl HardwareSensors {
    pub fn open() -> HardwareSensors {
        let (mut heat, mut fans) = (None, vec![]);
        for folder in inside("/sys/class/hwmon") {
            let kind = text(folder.join("name")).unwrap_or_default();
            if matches!(kind.as_str(), "coretemp" | "k10temp" | "zenpower" | "cpu_thermal") {
                heat.get_or_insert(folder.join("temp1_input"));
            }
            // Kipas kartu grafis dilaporkan bersama kartunya.
            if !matches!(kind.as_str(), "amdgpu" | "radeon" | "nouveau" | "xe" | "i915") {
                fans.extend((1..=8).map(|i| folder.join(format!("fan{i}_input"))).filter(|f| f.exists()));
            }
        }
        // Tanpa penggerak khusus prosesornya, papan induk biasanya masih melaporkan suhunya.
        let zones = || inside("/sys/class/thermal");
        let zone = |want: &str| zones().into_iter().find(|z| text(z.join("type")).as_deref() == Some(want)).map(|z| z.join("temp"));
        let mut s = HardwareSensors { heat: heat.or_else(|| zone("x86_pkg_temp")).or_else(|| zone("acpitz")), fans, cards: cards(), nvidia: None, named: vec![] };
        s.follow(false);
        // Jawaban pertamanya butuh waktu, sedangkan susunan panelnya ditentukan dari bacaan pertama.
        let start = Instant::now();
        while s.nvidia.as_ref().is_some_and(|n| n.read().is_empty()) && start.elapsed() < Duration::from_millis(1500) {
            sleep(Duration::from_millis(50));
        }
        s
    }
    pub fn read(&mut self, on_battery: bool) -> HardwareState {
        let mut gpus: Vec<GpuState> = self.cards.iter().map(Card::read).collect();
        gpus.extend(self.follow(on_battery));
        gpus.sort_by_key(|g| !g.discrete);
        let mut fans: Vec<i32> = self.fans.iter().filter_map(number).filter(|r| (0..=20_000).contains(r)).map(|r| r as i32).collect();
        // Colokan kipas yang kosong di papan induk selalu melaporkan nol.
        if fans.iter().any(|r| *r > 0) {
            fans.retain(|r| *r > 0);
        }
        fans.truncate(4);
        let temperature = self.heat.as_ref().and_then(number).filter(|t| (1..130_000).contains(t)).map(|t| (t as f64 / 1000.0).round() as i32);
        HardwareState { temperature, cpu_ghz: speed(), gpus, own_fans: fans }
    }
    /// Bacaan kartu NVIDIA. Menanyai kartu yang sedang tidur akan membangunkannya, jadi yang tidur cukup dilaporkan menganggur.
    fn follow(&mut self, on_battery: bool) -> Vec<GpuState> {
        let Some(asleep) = nvidia_asleep() else { return vec![] };
        if asleep || on_battery {
            self.nvidia = None;
            let names = self.named.iter().map(String::as_str).chain(if self.named.is_empty() { Some("NVIDIA") } else { None });
            return if asleep { names.map(|n| GpuState { name: n.into(), discrete: true, load: Some(0), ..Default::default() }).collect() } else { vec![] };
        }
        if self.nvidia.is_none() {
            self.nvidia = Nvidia::start();
        }
        let now = self.nvidia.as_ref().map(Nvidia::read).unwrap_or_default();
        if !now.is_empty() {
            self.named = now.iter().map(|g| g.name.clone()).collect();
        }
        now
    }
}
/// Inti yang paling cepat saat ini.
fn speed() -> Option<f64> {
    let listed = fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| megahertz(&t));
    listed.or_else(|| inside("/sys/devices/system/cpu").iter().filter_map(|c| number(c.join("cpufreq/scaling_cur_freq"))).max().map(|k| k as f64 / 1000.0)).map(|m| m / 1000.0)
}
fn megahertz(text: &str) -> Option<f64> {
    text.lines().filter_map(|l| l.strip_prefix("cpu MHz")?.split(':').nth(1)?.trim().parse::<f64>().ok()).reduce(f64::max)
}

// ---------------------------------------------------------------- kartu grafis

/// Kartu yang penggeraknya menulis bebannya sendiri, yaitu AMD. Penggerak Intel tidak membukanya untuk pengguna biasa.
struct Card {
    device: PathBuf,
    sensor: Option<PathBuf>,
    name: String,
    discrete: bool,
}
fn cards() -> Vec<Card> {
    let real = |p: &PathBuf| name_of(p).strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let open = |p: PathBuf| {
        let device = p.join("device");
        number(device.join("gpu_busy_percent"))?;
        let id = |what: &str| text(device.join(what)).map(|t| t.trim_start_matches("0x").to_owned()).unwrap_or_default();
        let name = text(device.join("product_name")).filter(|n| !n.is_empty()).or_else(|| listed(&id("vendor"), &id("device"))).unwrap_or_else(|| "AMD Radeon".into());
        // Yang menyatu dengan prosesor hanya meminjam sedikit memori.
        let discrete = GpuState::looks_discrete(&name) || number(device.join("mem_info_vram_total")).is_some_and(|m| m as f64 > 3.0 * GB);
        Some(Card { sensor: inside(device.join("hwmon")).into_iter().next(), name, discrete, device })
    };
    inside("/sys/class/drm").into_iter().filter(real).filter_map(open).collect()
}
impl Card {
    fn read(&self) -> GpuState {
        let sensor = |what: &str| self.sensor.as_ref().and_then(|s| number(s.join(what)));
        GpuState {
            name: self.name.clone(),
            discrete: self.discrete,
            load: number(self.device.join("gpu_busy_percent")).map(|l| l.clamp(0, 100) as i32),
            temperature: sensor("temp1_input").map(|t| (t / 1000) as i32),
            fan_rpm: sensor("fan1_input").map(|r| r as i32),
            memory_gb: number(self.device.join("mem_info_vram_used")).filter(|m| *m > 0).map(|m| m as f64 / GB),
        }
    }
}
/// Nama kartu dari daftar perangkat PCI milik sistemnya.
fn listed(vendor: &str, device: &str) -> Option<String> {
    let all = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"].iter().find_map(|f| fs::read(f).ok())?;
    in_list(&String::from_utf8_lossy(&all), vendor, device)
}
/// "	73ff  Navi 23 [Radeon RX 6600/6600 XT/6600M]" menjadi "Radeon RX 6600/6600 XT/6600M".
fn in_list(text: &str, vendor: &str, device: &str) -> Option<String> {
    let own = text.lines().skip_while(|l| !l.starts_with(vendor)).skip(1).take_while(|l| l.starts_with(['\t', '#']));
    let line = own.filter_map(|l| l.strip_prefix('\t')?.strip_prefix(device)).next()?.trim();
    Some(line.split_once('[').and_then(|l| l.1.split_once(']')).map_or(line, |n| n.0).to_owned()).filter(|n| !n.is_empty())
}

/// Semua kartu NVIDIA sedang tidur; None bila tidak ada kartunya.
fn nvidia_asleep() -> Option<bool> {
    let own = inside("/sys/bus/pci/devices").into_iter().filter(|d| text(d.join("vendor")).as_deref() == Some("0x10de") && text(d.join("class")).is_some_and(|c| c.starts_with("0x03")));
    own.map(|d| text(d.join("power/runtime_status")).as_deref() == Some("suspended")).reduce(|a, b| a && b).filter(|_| tools::has("nvidia-smi"))
}
/// Satu nvidia-smi yang terus berjalan: memulainya lagi setiap kali jauh lebih berat daripada pertanyaannya.
struct Nvidia {
    child: Child,
    last: Arc<Mutex<Vec<GpuState>>>,
}
impl Nvidia {
    fn start() -> Option<Nvidia> {
        let (child, out) = tools::follow("nvidia-smi", &["--query-gpu=index,name,utilization.gpu,temperature.gpu,memory.used", "--format=csv,noheader,nounits", "--loop=2"])?;
        let last = Arc::new(Mutex::new(vec![]));
        let to = last.clone();
        spawn(move || {
            for (i, g) in out.lines().map_while(Result::ok).filter_map(|l| nvidia(&l)) {
                if let Ok(mut all) = to.lock() {
                    if all.len() <= i {
                        all.resize(i + 1, GpuState::default());
                    }
                    all[i] = g;
                }
            }
        });
        Some(Nvidia { child, last })
    }
    fn read(&self) -> Vec<GpuState> {
        self.last.lock().map(|l| l.iter().filter(|g| !g.name.is_empty()).cloned().collect()).unwrap_or_default()
    }
}
impl Drop for Nvidia {
    fn drop(&mut self) {
        tools::stop(&mut self.child);
    }
}
/// "0, NVIDIA GeForce RTX 4050 Laptop GPU, 12, 51, 310". Yang tidak didukung ditulis "[N/A]".
fn nvidia(line: &str) -> Option<(usize, GpuState)> {
    let p: Vec<&str> = line.split(',').map(str::trim).collect();
    let [index, name, load, heat, memory] = p[..] else { return None };
    let name = if name.to_lowercase().starts_with("nvidia") { name.to_owned() } else { format!("NVIDIA {name}") };
    let state = GpuState { name, discrete: true, load: load.parse().ok(), temperature: heat.parse().ok(), fan_rpm: None, memory_gb: memory.parse::<f64>().ok().map(|m| m / 1024.0) };
    index.parse::<usize>().ok().filter(|i| *i < 16).map(|i| (i, state))
}

// ---------------------------------------------------------------- beban tiap proses

/// Nomor proses dan waktu dimulainya, karena nomornya dipakai ulang.
type Id = (u32, u64);

/// Beban tiap proses dan tiap inti prosesor.
#[derive(Default)]
pub struct ProcessLoad {
    known: HashMap<Id, (String, String)>,
    times: HashMap<Id, u64>,
    graphics: HashMap<Id, HashMap<String, u64>>,
    at: Option<Instant>,
    cores: Vec<(u64, u64)>,
}
struct Stat {
    name: String,
    kernel: bool,
    time: u64,
    started: u64,
}
/// Nama prosesnya ada di dalam kurung dan boleh memuat spasi atau kurung lagi, jadi dicari dari kurung terakhir.
fn parse(text: &str) -> Option<Stat> {
    let (open, close) = (text.find('(')?, text.rfind(')')?);
    let p: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
    let n = |i: usize| p.get(i).and_then(|v| v.parse::<u64>().ok());
    Some(Stat { name: text.get(open + 1..close)?.to_owned(), kernel: n(6)? & 0x0020_0000 != 0, time: n(11)? + n(12)?, started: n(19)? })
}

impl ProcessLoad {
    /// Beban sejak panggilan sebelumnya. Pada panggilan pertama hanya memorinya yang sudah diketahui.
    pub fn read(&mut self, gpu: bool) -> Vec<ProcessUse> {
        if cfg!(test) {
            return vec![];
        }
        let now = Instant::now();
        let seconds = self.at.replace(now).map_or(0.0, |before| now.duration_since(before).as_secs_f64());
        let (tick, page) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK).max(1) as f64, libc::sysconf(libc::_SC_PAGESIZE).max(1) as i64) };
        // Waktu proses dihitung per inti, sedangkan persennya dari seluruh prosesor.
        let whole = seconds * tick * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let (mut all, mut times, mut graphics) = (vec![], HashMap::with_capacity(self.times.len()), HashMap::new());
        for folder in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = folder.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let Some(s) = fs::read_to_string(folder.path().join("stat")).ok().and_then(|t| parse(&t)) else { continue };
            let id = (pid, s.started);
            times.insert(id, s.time);
            let cpu = self.times.get(&id).filter(|_| whole > 0.0).map_or(0.0, |before| (s.time.saturating_sub(*before) as f64 / whole * 100.0).clamp(0.0, 100.0));
            if s.kernel {
                // Semua pekerja kernel dijadikan satu, karena namanya tidak berarti apa-apa bagi pengguna.
                all.push(ProcessUse { name: "Linux".into(), path: String::new(), cpu, memory: 0, gpu: 0.0 });
                continue;
            }
            let (name, path) = self.known.entry(id).or_insert_with(|| {
                let path = program(pid);
                (if path.is_empty() { s.name } else { path.rsplit('/').next().unwrap_or(&path).to_owned() }, path)
            });
            let (name, path) = (name.clone(), path.clone());
            // Yang dipakai bersama proses lain tidak dihitung, supaya browser dengan puluhan proses tidak tampak berlipat ganda.
            let pages: Vec<i64> = text(folder.path().join("statm")).map(|t| t.split(' ').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
            let memory = if let [_, resident, shared, ..] = pages[..] { (resident - shared).max(0) * page } else { 0 };
            let mut load = 0.0;
            if gpu {
                let used = engines(pid);
                if let Some(before) = self.graphics.get(&id).filter(|_| seconds > 0.0) {
                    load = used.iter().map(|(k, v)| v.saturating_sub(before.get(k).copied().unwrap_or(*v)) as f64 / (seconds * 1e9) * 100.0).fold(0.0, f64::max).min(100.0);
                }
                if !used.is_empty() {
                    graphics.insert(id, used);
                }
            }
            all.push(ProcessUse { name, path, cpu, memory, gpu: load });
        }
        self.known.retain(|k, _| times.contains_key(k));
        (self.times, self.graphics) = (times, graphics);
        all
    }
    /// Persen beban tiap inti sejak panggilan sebelumnya; kosong pada panggilan pertama.
    pub fn cores(&mut self) -> Vec<f64> {
        if cfg!(test) {
            return vec![];
        }
        let text = fs::read_to_string("/proc/stat").unwrap_or_default();
        let now: Vec<(u64, u64)> = text.lines().filter(|l| l.strip_prefix("cpu").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))).take(64).filter_map(times).collect();
        let before = std::mem::replace(&mut self.cores, now);
        if before.len() != self.cores.len() {
            return vec![];
        }
        let share = |(n, b): (&(u64, u64), &(u64, u64))| {
            let (idle, total) = (n.0.saturating_sub(b.0), n.1.saturating_sub(b.1));
            if total == 0 { 0.0 } else { (100.0 * total.saturating_sub(idle) as f64 / total as f64).clamp(0.0, 100.0) }
        };
        self.cores.iter().zip(&before).map(share).collect()
    }
}
/// Berkas program sebuah proses. Untuk naskah seperti Python, naskahnya yang berarti, bukan penafsirnya. Kosong bila tidak diketahui.
pub(super) fn program(pid: u32) -> String {
    let real = fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_owned()).unwrap_or_default();
    let line = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let words: Vec<String> = line.split(|b| *b == 0).filter(|w| !w.is_empty()).take(4).map(|w| String::from_utf8_lossy(w).into_owned()).collect();
    chosen(&real, &words)
}
fn chosen(real: &str, words: &[String]) -> String {
    let name = real.rsplit('/').next().unwrap_or_default();
    let runs = ["python", "gjs", "gjs-console", "perl", "ruby", "node", "bash", "sh", "dash"].iter().any(|i| name.strip_prefix(i).is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit() || b == b'.')));
    let script = words.iter().skip(1).find(|w| !w.starts_with('-')).filter(|w| runs && w.starts_with('/'));
    // Milik pengguna lain tidak menunjukkan berkasnya, tetapi perintahnya tetap terbaca.
    let told = words.first().filter(|w| real.is_empty() && w.starts_with('/'));
    script.or(told).cloned().unwrap_or_else(|| real.to_owned())
}
/// Nanodetik kerja tiap mesin grafis untuk proses ini, yang ditulis kernel bagi setiap kartu yang dibukanya.
fn engines(pid: u32) -> HashMap<String, u64> {
    let (mut all, mut seen) = (HashMap::new(), HashSet::new());
    for fd in fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten() {
        if fs::read_link(fd.path()).is_ok_and(|l| l.starts_with("/dev/dri")) {
            let info = fs::read_to_string(format!("/proc/{pid}/fdinfo/{}", fd.file_name().to_string_lossy())).unwrap_or_default();
            add_engines(&info, &mut all, &mut seen);
        }
    }
    all
}
fn add_engines(info: &str, all: &mut HashMap<String, u64>, seen: &mut HashSet<String>) {
    let value = |name: &str| info.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':').map(str::trim)).unwrap_or_default();
    // Satu sambungan bisa dibuka lewat beberapa berkas; cukup dihitung sekali.
    if value("drm-client-id").is_empty() || !seen.insert(format!("{}/{}", value("drm-pdev"), value("drm-client-id"))) {
        return;
    }
    for (name, time) in info.lines().filter_map(|l| l.strip_prefix("drm-engine-")?.split_once(':')) {
        if let Some(n) = time.trim().strip_suffix(" ns").and_then(|n| n.trim().parse::<u64>().ok()) {
            *all.entry(format!("{}/{name}", value("drm-pdev"))).or_default() += n;
        }
    }
}

/// Nama aplikasinya untuk pengguna, misalnya "Firefox" untuk /usr/lib/firefox/firefox; kosong bila tidak ada.
pub fn describe(path: &str) -> String {
    entries::get(&entries::of_program(path)).map(|e| e.name).unwrap_or_default()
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
    let of = |path: &str| {
        let path = std::ffi::CString::new(path).ok()?;
        let mut s = unsafe { std::mem::zeroed::<libc::statvfs>() };
        let (good, block) = (unsafe { libc::statvfs(path.as_ptr(), &mut s) } == 0, s.f_frsize as f64 / 1e9);
        good.then_some((s.f_blocks.saturating_sub(s.f_bfree) as f64 * block, s.f_blocks as f64 * block))
    };
    if cfg!(test) {
        return None;
    }
    // Di sistem yang akarnya hanya gambar baca-saja berukuran kecil, disk sesungguhnya ada di folder pengguna.
    of("/").filter(|d| d.1 > 8.0).or_else(|| of(&entries::home().to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proses_dari_berkas_stat() {
        let s = parse("1234 (Web (Content) x) S 1 1 1 0 -1 4194304 1 2 3 4 150 50 0 0 20 0 30 0 98765 1000 2000").unwrap();
        assert_eq!((s.name.as_str(), s.kernel, s.time, s.started), ("Web (Content) x", false, 200, 98765));
        assert!(parse("2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 7 0 0 20 0 1 0 5 0 0").unwrap().kernel);
        assert!(parse("rusak").is_none());
    }

    #[test]
    fn naskah_lebih_berarti_daripada_penafsirnya() {
        let w = |all: &[&str]| all.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(chosen("/usr/bin/python3.12", &w(&["/usr/bin/python3", "-s", "/usr/bin/gnome-tweaks"])), "/usr/bin/gnome-tweaks");
        assert_eq!(chosen("/usr/bin/python3.12", &w(&["python3", "-m", "http.server"])), "/usr/bin/python3.12");
        assert_eq!(chosen("/usr/lib/firefox/firefox", &w(&["firefox", "/a.html"])), "/usr/lib/firefox/firefox");
        assert_eq!([chosen("", &w(&["/usr/sbin/cupsd", "-l"])), chosen("", &w(&["sshd: x"]))], ["/usr/sbin/cupsd", ""]);
    }

    #[test]
    fn kartu_nvidia_dan_daftar_pci() {
        let (i, g) = nvidia("1, GeForce RTX 4050 Laptop GPU, 12, 51, 2048").unwrap();
        assert_eq!((i, g.name.as_str(), g.load, g.temperature, g.memory_gb), (1, "NVIDIA GeForce RTX 4050 Laptop GPU", Some(12), Some(51), Some(2.0)));
        assert_eq!(nvidia("0, NVIDIA T400, [N/A], 40, [N/A]").unwrap().1.load, None);
        assert!(nvidia("Failed to initialize NVML").is_none());
        let text = "# x\n1001  Lain\n\t73ff  Salah\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t73df  Navi 22 [Radeon RX 6700/6700 XT]\n\t\t1002 0000  Sub\n\t73ff  Navi 23 [Radeon RX 6600/6600 XT/6600M]\n10de  NVIDIA\n\t0001  X\n";
        assert_eq!(in_list(text, "1002", "73ff").as_deref(), Some("Radeon RX 6600/6600 XT/6600M"));
        assert_eq!([in_list(text, "1002", "0001"), in_list(text, "10de", "0001")], [None, Some("X".into())]);
    }

    #[test]
    fn mesin_grafis_dihitung_sekali_tiap_sambungan() {
        let info = "pos:\t0\ndrm-driver:\tamdgpu\ndrm-client-id:\t42\ndrm-pdev:\t0000:03:00.0\ndrm-engine-gfx:\t1000 ns\ndrm-engine-dec:\t5 ns\ndrm-memory-vram:\t10 KiB\n";
        let (mut all, mut seen) = Default::default();
        for text in [info, info, &info.replace("42", "43"), "pos:\t0\n"] {
            add_engines(text, &mut all, &mut seen);
        }
        assert_eq!(all, HashMap::from([("0000:03:00.0/gfx".into(), 2000), ("0000:03:00.0/dec".into(), 10)]));
    }

    #[test]
    fn kecepatan_inti_tercepat() {
        assert_eq!(megahertz("processor : 0\ncpu MHz\t\t: 1400.000\nx : 1\ncpu MHz\t\t: 4200.500\n"), Some(4200.5));
        assert_eq!(megahertz("Features : neon"), None);
    }
}
