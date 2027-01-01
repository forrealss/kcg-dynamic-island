//! Bacaan sensor, riwayat satu menit, dan beban tiap aplikasi. None berarti tidak disediakan perangkatnya, bukan nol.
use crate::{
    lang::{self, t},
    settings::IdleSlot,
};
use std::collections::HashMap;

/// Satu kartu grafis.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct GpuState {
    pub name: String,
    /// Kartu tersendiri, bukan yang menyatu dengan prosesor.
    pub discrete: bool,
    pub load: Option<i32>,
    pub temperature: Option<i32>,
    pub fan_rpm: Option<i32>,
    pub memory_gb: Option<f64>,
}

/// Membuang setiap `part` dari teks tanpa membedakan huruf besar.
fn without(text: &str, part: &str) -> String {
    let (lower, part) = (text.to_ascii_lowercase(), part.to_ascii_lowercase());
    let (mut out, mut from) = (String::new(), 0);
    while let Some(at) = lower[from..].find(&part) {
        out.push_str(&text[from..from + at]);
        from += at + part.len();
    }
    out + &text[from..]
}

impl GpuState {
    /// Komputer meja tidak memberi tahu jenis kartunya, jadi ditebak dari namanya.
    pub fn looks_discrete(name: &str) -> bool {
        let name = name.replace("(TM)", "").replace("(R)", "").to_lowercase();
        ["nvidia", "geforce", "radeon rx", "radeon pro", "arc a", "arc b"].iter().any(|n| name.contains(n))
    }
    /// Nama tanpa merek dan embel-embel: "NVIDIA GeForce RTX 4050 Laptop GPU" menjadi "RTX 4050".
    pub fn short_name(&self) -> String {
        let brief = ["NVIDIA ", "GeForce ", "AMD ", "Intel(R) ", "(TM)", "(R)", " Laptop GPU", " Graphics", " Series"].iter().fold(self.name.clone(), |n, part| without(&n, part));
        let brief = brief.trim();
        if brief.is_empty() { self.name.clone() } else { brief.to_owned() }
    }
}

/// Jawaban layanan pembaca kipas: putaran satu sampai empat kipas, lalu suhu prosesor. Contohnya "4200 4500 74".
#[derive(Clone, PartialEq, Debug)]
pub struct FanReading {
    pub fans: Vec<i32>,
    pub temperature: Option<i32>,
}

impl FanReading {
    pub fn parse(text: &str) -> Option<FanReading> {
        let all: Option<Vec<i32>> = text.split_whitespace().map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit()))).collect();
        let mut fans = all?;
        let heat = fans.pop()?;
        // Nol berarti kipasnya sedang diam, jadi tetap angka yang sah.
        let sane = (1..=4).contains(&fans.len()) && fans.iter().all(|rpm| *rpm <= 20_000) && heat < 130;
        sane.then_some(FanReading { fans, temperature: Some(heat).filter(|h| *h > 0) })
    }
}

/// Bacaan sensor komputer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct HardwareState {
    /// Suhu dari sensor bawaan komputernya, biasanya di dekat prosesor.
    pub temperature: Option<i32>,
    /// Kecepatan prosesor saat ini.
    pub cpu_ghz: Option<f64>,
    /// Kartu tersendiri lebih dulu.
    pub gpus: Vec<GpuState>,
    /// Kipas dari layanan pembacanya; kosong bila tidak ada.
    pub own_fans: Vec<i32>,
}

impl HardwareState {
    /// Kartu yang diperlihatkan di tempat sempit. Selalu yang sama, supaya angkanya tidak melompat di antara dua kartu.
    pub fn main(&self) -> Option<&GpuState> {
        self.gpus.first()
    }
    pub fn main_heat(&self) -> Option<i32> {
        self.main().and_then(|g| g.temperature)
    }
    /// Putaran setiap kipas; kosong bila tidak bisa dibaca.
    pub fn fans(&self) -> Vec<i32> {
        if self.own_fans.is_empty() { self.gpus.iter().filter_map(|g| g.fan_rpm).collect() } else { self.own_fans.clone() }
    }
    /// Kipas yang berputar paling cepat.
    pub fn fan_rpm(&self) -> Option<i32> {
        self.fans().into_iter().max()
    }
    /// Mendekati batas aman laptop dan kartu grafis pada umumnya.
    pub fn is_hot(temperature: Option<i32>) -> bool {
        temperature.is_some_and(|t| t >= 95)
    }
    /// Laptop yang sedang bekerja wajar di 60 sampai 80 derajat, jadi baru disebut hangat setelahnya.
    pub fn heat_of(temperature: i32) -> Heat {
        match temperature {
            95.. => Heat::Hot,
            80.. => Heat::Warm,
            _ => Heat::Normal,
        }
    }
    /// Suhu terpanas dari sensor papan induk, dalam sepersepuluh Kelvin.
    pub fn hottest(zones: &[f64]) -> Option<i32> {
        // Papan induk tanpa sensor sungguhan selalu melaporkan salah satu angka ini.
        const FAKE: [f64; 5] = [2731.0, 2732.0, 2982.0, 3010.0, 3011.0];
        let most = zones.iter().copied().filter(|z| *z > 2832.0 && *z < 3932.0 && !FAKE.contains(z)).fold(0.0, f64::max);
        (most > 0.0).then(|| (most / 10.0 - 273.15).round_ties_even() as i32)
    }
    /// Isi slot notch tertutup; kosong bila tidak tersedia.
    pub fn slot(&self, slot: IdleSlot) -> String {
        match slot {
            IdleSlot::Temperature => degrees(self.temperature).unwrap_or_default(),
            IdleSlot::Gpu => self.main().and_then(|g| g.load).map_or(String::new(), |l| format!("GPU {l}%")),
            IdleSlot::GpuTemperature => self.main_heat().map_or(String::new(), |t| format!("GPU {t}°")),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Heat {
    #[default]
    Normal,
    Warm,
    Hot,
}

/// Lamanya riwayat, dalam detik.
pub const SECONDS: usize = 60;
// Satu detik yang terlewat karena komputer sibuk disambung; lebih dari ini berarti memang tidak ada datanya, misalnya setelah tidur.
const BRIDGE: usize = 3;

/// Angka tiap detik selama satu menit terakhir, untuk grafik kecil. Yang terbaru di ujung.
#[derive(Clone, Debug)]
pub struct LoadHistory {
    /// Indeks 0 adalah satu menit lalu; None berarti tidak ada datanya.
    pub values: [Option<f32>; SECONDS + 1],
    last: i64,
}

impl Default for LoadHistory {
    fn default() -> Self {
        LoadHistory { values: [None; SECONDS + 1], last: 0 }
    }
}

impl LoadHistory {
    /// `at` waktunya dalam milidetik.
    pub fn add(&mut self, at: i64, value: Option<f32>) {
        let second = at.div_euclid(1000);
        match usize::try_from(second - self.last) {
            Ok(0) => {}
            Ok(steps) if steps <= SECONDS => {
                self.values.rotate_left(steps);
                self.values[SECONDS + 1 - steps..].fill(if steps <= BRIDGE { value } else { None });
            }
            _ => self.values.fill(None),
        }
        (self.values[SECONDS], self.last) = (value, second);
    }
}

/// Beban satu proses.
#[derive(Clone, PartialEq, Debug)]
pub struct ProcessUse {
    pub name: String,
    /// Berkas programnya; kosong bila Windows menolak menunjukkannya.
    pub path: String,
    /// Persen dari seluruh prosesor.
    pub cpu: f64,
    /// Byte memori yang hanya dipakai proses ini, seperti di Task Manager.
    pub memory: i64,
    /// Persen mesin GPU yang paling sibuk.
    pub gpu: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AppRank {
    Cpu,
    Memory,
    Gpu,
    Heat,
}

/// Beban satu aplikasi: semua prosesnya dijumlahkan, karena satu browser saja bisa puluhan proses.
#[derive(Clone, PartialEq, Debug)]
pub struct AppUse {
    pub name: String,
    pub path: String,
    pub cpu: f64,
    pub memory: i64,
    pub gpu: f64,
}

// Bagian dari Windows sendiri; satu baris saja, karena namanya tidak berarti apa-apa bagi pengguna dan tidak bisa ditutup.
const PARTS: [&str; 22] = [
    "System", "Registry", "Secure System", "Memory Compression", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "LsaIso.exe",
    "svchost.exe", "fontdrvhost.exe", "dwm.exe", "sihost.exe", "RuntimeBroker.exe", "taskhostw.exe", "ctfmon.exe", "conhost.exe", "WmiPrvSE.exe", "spoolsv.exe", "audiodg.exe",
];

impl AppUse {
    pub const WINDOWS: &str = "Windows";

    pub fn key(&self) -> &str {
        if self.path.is_empty() { &self.name } else { &self.path }
    }
    pub fn by(&self, rank: AppRank) -> f64 {
        match rank {
            AppRank::Cpu => self.cpu,
            AppRank::Memory => self.memory as f64,
            AppRank::Gpu => self.gpu,
            AppRank::Heat => self.cpu + self.gpu,
        }
    }
    pub fn group(processes: impl IntoIterator<Item = ProcessUse>) -> Vec<AppUse> {
        let (mut all, mut places): (Vec<AppUse>, HashMap<String, usize>) = Default::default();
        for p in processes {
            let part = PARTS.iter().any(|x| x.eq_ignore_ascii_case(&p.name));
            let key = if part { String::new() } else if p.path.is_empty() { p.name.to_lowercase() } else { p.path.to_lowercase() };
            if let Some(a) = places.get(&key).and_then(|i| all.get_mut(*i)) {
                (a.cpu, a.memory, a.gpu) = (a.cpu + p.cpu, a.memory + p.memory, a.gpu + p.gpu);
                continue;
            }
            places.insert(key, all.len());
            let (name, path) = if part { (AppUse::WINDOWS.to_owned(), String::new()) } else { (short(&p.name), p.path) };
            all.push(AppUse { name, path, cpu: p.cpu, memory: p.memory, gpu: p.gpu });
        }
        for a in &mut all {
            (a.cpu, a.gpu) = (a.cpu.min(100.0), a.gpu.min(100.0));
        }
        all
    }
    /// Yang paling boros lebih dulu. Yang nyaris tidak memakai apa-apa tidak ikut, supaya daftarnya hanya berisi yang berarti.
    pub fn top(all: &[AppUse], rank: AppRank, most: usize) -> Vec<AppUse> {
        let least = if rank == AppRank::Memory { 10_000_000.0 } else { 0.5 };
        let mut found: Vec<&AppUse> = all.iter().filter(|a| a.by(rank) >= least).collect();
        found.sort_by(|a, b| b.by(rank).total_cmp(&a.by(rank)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        found.into_iter().take(most).cloned().collect()
    }
    /// Urutan untuk ditampilkan. Selama mouse di atas daftarnya, tidak ada baris yang berpindah, supaya tombol tutupnya tidak salah sasaran.
    /// None untuk baris yang aplikasinya sudah tidak ada.
    pub fn arrange(shown: &[String], all: &[AppUse], rank: AppRank, most: usize, hold: bool) -> Vec<Option<AppUse>> {
        if !hold || shown.is_empty() {
            return AppUse::top(all, rank, most).into_iter().map(Some).collect();
        }
        shown.iter().map(|key| all.iter().find(|a| a.key() == key).cloned()).collect()
    }
    /// Bebannya sebagai teks, menurut yang sedang ditanyakan.
    pub fn text(&self, rank: AppRank) -> String {
        match rank {
            AppRank::Memory if self.memory >= 1_000_000_000 => format!("{} {}", number(self.memory as f64 / 1_073_741_824.0, 1), t("GB")),
            AppRank::Memory => format!("{} {}", number(self.memory as f64 / 1_048_576.0, 0), t("MB")),
            AppRank::Heat => joined([(self.cpu >= 0.5).then(|| format!("CPU {}", share(self.cpu))), (self.gpu >= 0.5).then(|| format!("GPU {}", share(self.gpu)))]),
            AppRank::Gpu => share(self.gpu),
            AppRank::Cpu => share(self.cpu),
        }
    }
}

fn short(name: &str) -> String {
    if name.eq_ignore_ascii_case("MsMpEng.exe") {
        return "Microsoft Defender".into();
    }
    match name.len().checked_sub(4).filter(|n| name.is_char_boundary(*n) && name[*n..].eq_ignore_ascii_case(".exe")) {
        Some(n) => name[..n].to_owned(),
        None => name.to_owned(),
    }
}

// ---------------------------------------------------------------- angka sebagai teks

/// Pemisah pecahan dan pemisah ribuan menurut bahasa tampilan.
fn marks() -> (&'static str, &'static str) {
    match lang::code() {
        "en" | "ms" => (".", ","),
        "ru" => (",", "\u{A0}"),
        _ => (",", "."),
    }
}
/// Angka dengan `places` angka di belakang koma.
pub fn number(v: f64, places: i32) -> String {
    let k = 10f64.powi(places);
    format!("{:.*}", places as usize, (v * k).round() / k).replace('.', marks().0)
}
/// Angka bulat dengan pemisah ribuan, misalnya "4.200".
pub fn grouped(n: i32) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(marks().1);
        }
        out.push(c);
    }
    out
}
fn share(percent: f64) -> String {
    number(percent, i32::from(percent < 9.95)) + "%"
}
pub fn degrees(celsius: Option<i32>) -> Option<String> {
    celsius.map(|c| format!("{c}°"))
}
/// Kecepatan internet dari byte per detik; None berarti belum terukur.
#[allow(dead_code)]
pub fn speed_text(bytes: Option<f64>) -> String {
    match bytes {
        None => "…".into(),
        Some(b) if b >= 1e6 => format!("{} {}", number(b / 1e6, 1), t("MB/s")),
        Some(b) => format!("{} {}", (b / 1e3).round_ties_even(), t("KB/s")),
    }
}
/// Rincian yang ada saja, dipisah titik tengah.
pub fn joined<const N: usize>(parts: [Option<String>; N]) -> String {
    parts.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ·  ")
}

// ---------------------------------------------------------------- jawaban firmware laptop

const MOST_RPM: u32 = 20_000;

/// Daftar sensor kipas Acer yang ada: 2 untuk prosesor, 6 untuk GPU. None bila sensornya menolak.
pub fn acer_fans(supported: u64) -> Option<Vec<u32>> {
    let mask = acer_raw(supported)? >> 16;
    Some([2, 6].into_iter().filter(|id| mask & 1 << (id - 1) != 0).collect())
}
pub fn acer_value(answer: u64) -> Option<u32> {
    Some((acer_raw(answer)? & 0xFFFF) as u32)
}
// Delapan bit terbawah adalah status; selain nol berarti gagal.
fn acer_raw(answer: u64) -> Option<u64> {
    (answer & 0xFF == 0).then_some(answer >> 8)
}
/// Putarannya dalam ratusan. None bila kipasnya tidak ada.
pub fn asus_rpm(answer: u64) -> Option<u32> {
    (answer < 0xFFFF_FFFE && answer & 0x1_0000 != 0).then_some((answer & 0xFFFF) as u32 * 100).filter(|rpm| *rpm <= MOST_RPM)
}
/// Putaran tiap kipas lalu suhunya, bila angkanya masuk akal.
pub fn sane(values: Vec<u32>) -> Option<Vec<u32>> {
    values.split_last().is_some_and(|(_, fans)| !fans.is_empty() && fans.iter().all(|rpm| *rpm <= MOST_RPM)).then_some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str) -> GpuState {
        GpuState { name: name.into(), ..Default::default() }
    }

    #[test]
    fn nama_kartu_grafis() {
        for (name, brief, discrete) in [
            ("NVIDIA GeForce RTX 4050 Laptop GPU", "RTX 4050", true),
            ("AMD Radeon 780M Graphics", "Radeon 780M", false),
            ("AMD Radeon(TM) Graphics", "Radeon", false),
            ("AMD Radeon RX 7800 XT", "Radeon RX 7800 XT", true),
            ("Intel(R) UHD Graphics 770", "UHD 770", false),
            ("Intel(R) Arc(TM) A770 Graphics", "Arc A770", true),
        ] {
            assert_eq!((gpu(name).short_name().as_str(), GpuState::looks_discrete(name)), (brief, discrete), "{name}");
        }
        assert_eq!(gpu("(TM)").short_name(), "(TM)", "yang tinggal kosong memakai nama lengkapnya");
    }

    #[test]
    fn jawaban_pembaca_kipas() {
        let read = |text: &str| FanReading::parse(text).map(|r| (r.fans, r.temperature));
        assert_eq!(read("4200 4500 74\n"), Some((vec![4200, 4500], Some(74))));
        assert_eq!(read("0 0 0\n"), Some((vec![0, 0], None)), "kipas yang diam tetap angka yang sah");
        assert_eq!(read("3100 55\n"), Some((vec![3100], Some(55))));
        assert_eq!(read("3100 3200 2800 0\n"), Some((vec![3100, 3200, 2800], None)));
        for wrong in ["", "4200", "1 2 3 4 5 60", "4200 4500", "4200 -1 74", "65535 4500 74", "halo 4500 74", "+4200 4500 74", "4200 99999999999 74"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn jawaban_firmware() {
        // Kedua sensor Acer ada: bit 1 dan 5 di atas enam belas bit pertama, lalu delapan bit status.
        assert_eq!(acer_fans(0b10_0010 << 24), Some(vec![2, 6]));
        assert_eq!(acer_fans(0b10 << 24), Some(vec![2]));
        assert_eq!(acer_fans(0), Some(vec![]));
        assert_eq!(acer_fans(0b10 << 24 | 1), None, "statusnya gagal");
        assert_eq!((acer_value(4200 << 8), acer_value(4200 << 8 | 0xE1)), (Some(4200), None));
        assert_eq!((asus_rpm(0x1_0000 | 42), asus_rpm(0x1_0000)), (Some(4200), Some(0)));
        for none in [42, 0xFFFF_FFFE, 0xFFFF_FFFF, 0x1_0000 | 201] {
            assert_eq!(asus_rpm(none), None, "{none:#x}");
        }
        assert_eq!(sane(vec![4200, 20_000, 74]), Some(vec![4200, 20_000, 74]));
        assert!(sane(vec![4200, 20_001, 74]).is_none() && sane(vec![74]).is_none() && sane(vec![]).is_none());
    }

    #[test]
    fn kipas_laptop_didahulukan_dari_kipas_gpu() {
        let mut s = HardwareState { gpus: vec![GpuState { fan_rpm: Some(1800), ..gpu("A") }], ..Default::default() };
        assert_eq!(s.fan_rpm(), Some(1800));
        s.own_fans = vec![4200, 4500];
        assert_eq!(s.fan_rpm(), Some(4500));
        s.own_fans = vec![0, 0];
        assert_eq!(s.fan_rpm(), Some(0));
    }

    #[test]
    fn suhu_dari_sensor_terpanas_yang_sungguhan() {
        assert_eq!(HardwareState::hottest(&[3010.0, 3482.0, 3182.0]), Some(75));
        assert_eq!(HardwareState::hottest(&[3010.0]), None, "angka tetap dari papan induk tanpa sensor");
        assert_eq!(HardwareState::hottest(&[0.0, 2732.0, 9999.0]), None);
        assert_eq!(HardwareState::hottest(&[]), None);
    }

    #[test]
    fn yang_tidak_ada_tetap_tidak_ada() {
        let none = HardwareState::default();
        assert!(none.fan_rpm().is_none() && none.main().is_none() && none.slot(IdleSlot::Temperature).is_empty() && none.slot(IdleSlot::Gpu).is_empty());
        let two = HardwareState { temperature: Some(68), gpus: vec![GpuState { load: Some(0), ..gpu("A") }, GpuState { load: Some(90), temperature: Some(60), fan_rpm: Some(1800), memory_gb: Some(1.0), ..gpu("B") }], ..Default::default() };
        assert_eq!((two.main().unwrap().name.as_str(), two.fan_rpm()), ("A", Some(1800)));
        assert_eq!([IdleSlot::Temperature, IdleSlot::Gpu, IdleSlot::GpuTemperature, IdleSlot::Cpu].map(|s| two.slot(s)), ["68°", "GPU 0%", "", ""]);
        assert!(!HardwareState::is_hot(None) && HardwareState::is_hot(Some(95)));
        assert_eq!([68, 80, 94, 95].map(HardwareState::heat_of), [Heat::Normal, Heat::Warm, Heat::Warm, Heat::Hot]);
    }

    fn known(h: &LoadHistory) -> Vec<i32> {
        h.values.iter().flatten().map(|v| *v as i32).collect()
    }
    const START: i64 = 1_798_315_200_000;

    #[test]
    fn riwayat_menyimpan_satu_menit_terakhir() {
        let mut h = LoadHistory::default();
        (0..=90).for_each(|i| h.add(START + i * 1000, Some(i as f32)));
        assert_eq!((h.values.len(), h.values[0], h.values[SECONDS]), (SECONDS + 1, Some(30.0), Some(90.0)));
    }

    #[test]
    fn dua_bacaan_di_detik_yang_sama_hanya_satu_titik() {
        let mut h = LoadHistory::default();
        for (at, v) in [(0, 10.0), (1000, 20.0), (1600, 30.0)] {
            h.add(START + at, Some(v));
        }
        assert_eq!(known(&h), [10, 30]);
    }

    #[test]
    fn detik_yang_terlewat_disambung_tetapi_waktu_tidur_tidak() {
        let mut h = LoadHistory::default();
        h.add(START, Some(10.0));
        h.add(START + 2000, Some(20.0));
        assert_eq!(known(&h), [10, 20, 20]);
        h.add(START + 22_000, Some(30.0));
        assert_eq!((h.values[SECONDS - 1], known(&h)), (None, vec![10, 20, 20, 30]));
        h.add(START + 7_200_000, Some(40.0));
        assert_eq!(known(&h), [40]);
        h.add(START, Some(50.0));
        assert_eq!(known(&h), [50], "jam komputer dimundurkan");
    }

    fn process(name: &str, path: &str, cpu: f64, memory: i64, gpu: f64) -> ProcessUse {
        ProcessUse { name: name.into(), path: path.into(), cpu, memory, gpu }
    }
    fn app(name: &str, path: &str, cpu: f64, memory: i64, gpu: f64) -> AppUse {
        AppUse { name: name.into(), path: path.into(), cpu, memory, gpu }
    }

    #[test]
    fn proses_satu_aplikasi_dijumlahkan_dan_bagian_windows_menjadi_satu() {
        let apps = AppUse::group([
            process("chrome.exe", r"C:\Chrome\chrome.exe", 4.0, 300, 1.0),
            process("chrome.exe", r"c:\chrome\CHROME.exe", 6.0, 200, 2.0),
            process("svchost.exe", r"C:\Windows\System32\svchost.exe", 1.0, 50, 0.0),
            process("System", "", 2.0, 10, 0.0),
            process("MsMpEng.exe", "", 3.0, 90, 0.0),
        ]);
        assert_eq!(apps, [app("chrome", r"C:\Chrome\chrome.exe", 10.0, 500, 3.0), app("Windows", "", 3.0, 60, 0.0), app("Microsoft Defender", "", 3.0, 90, 0.0)]);
    }

    #[test]
    fn urutan_menurut_yang_ditanyakan() {
        let all = [app("C", "c", 0.1, 20_000_000, 0.0), app("B", "b", 5.0, 900_000_000, 60.0), app("A", "a", 40.0, 100_000_000, 0.0)];
        let top = |rank, most| AppUse::top(&all, rank, most).into_iter().map(|a| a.name).collect::<String>();
        assert_eq!((top(AppRank::Cpu, 5), top(AppRank::Memory, 5), top(AppRank::Gpu, 5), top(AppRank::Heat, 1)), ("AB".into(), "BAC".into(), "B".into(), "B".into()));
    }

    #[test]
    fn baris_tidak_berpindah_selama_mouse_di_atasnya() {
        let all = [app("A", "a", 1.0, 0, 0.0), app("B", "b", 9.0, 0, 0.0)];
        let shown = ["a".to_owned(), "hilang".to_owned()];
        let names = |hold| AppUse::arrange(&shown, &all, AppRank::Cpu, 5, hold).into_iter().map(|a| a.map(|a| a.name)).collect::<Vec<_>>();
        assert_eq!(names(true), [Some("A".to_owned()), None]);
        assert_eq!(names(false), [Some("B".to_owned()), Some("A".to_owned())]);
    }

    #[test]
    fn angka_sebagai_teks() {
        let a = app("A", "a", 31.4, 3_900_000_000, 9.96);
        assert_eq!([AppRank::Cpu, AppRank::Memory, AppRank::Gpu, AppRank::Heat].map(|r| a.text(r)), ["31%", "3,6 GB", "10%", "CPU 31%  ·  GPU 10%"]);
        let b = app("B", "b", 2.84, 96_000_000, 0.2);
        assert_eq!([AppRank::Cpu, AppRank::Memory, AppRank::Gpu, AppRank::Heat].map(|r| b.text(r)), ["2,8%", "92 MB", "0,2%", "CPU 2,8%"]);
        assert_eq!([None, Some(212e3), Some(999_600.0), Some(3.44e6)].map(speed_text), ["…", "212 KB/s", "1000 KB/s", "3,4 MB/s"]);
        assert_eq!([0, 950, 4200, 12_345].map(grouped), ["0", "950", "4.200", "12.345"]);
    }
}
