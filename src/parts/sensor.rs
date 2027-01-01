//! Suhu, GPU, kipas, jaringan, dan disk untuk semua tampilan, beserta riwayat satu menitnya.
//!
//! Sensornya hanya dibaca selama ada yang menampilkannya, di thread latar. Tampilan memanggil `want` (suhu, GPU, kipas)
//! atau `want_details` (jaringan, disk) setiap kali menggambar, lalu membaca angkanya:
//! `if let Some(s) = a.part::<Sensors>() { s.want(); s.hardware().temperature }`.
//! Tiga detik setelah panggilan terakhir, threadnya selesai dan semua sensornya dilepas. Jadi yang hanya menggambar
//! saat ada perubahan, misalnya bar atas, memanggilnya tiap detik dari `Part::second`, dan membandingkan `version`.
use super::Part;
use crate::{
    app::{Alert, App},
    clock::unix_ms,
    core::hardware::{HardwareState, LoadHistory},
    lang::t,
    news::{Link, News},
    options::{Editor, Rows},
    win::{
        fans::{self, Service, Setup},
        sensors::{self, HardwareSensors, NetworkSpeed},
        system::Stats,
    },
};
use std::{
    any::Any,
    cell::Cell,
    sync::mpsc::{Receiver, Sender, channel},
};

/// Kartu grafis dan kipas terbanyak yang ditampilkan.
pub const MOST_GPUS: usize = 2;
pub const MOST_FANS: usize = 4;
/// Selama ini, dalam detik, permintaan sebuah tampilan berlaku.
const KEEP: u8 = 3;
const FAN: &str = "\u{E9F5}";
/// Jeda sebelum ajakan membaca kipas dicoba lagi.
const LATER: f64 = 20_000.0;

/// Yang diminta dari thread latar.
struct Ask {
    /// Sensornya masih dipakai; selain itu dilepas.
    keep: bool,
    sensors: bool,
    network: bool,
    disk: bool,
    battery: bool,
}
#[derive(Default)]
struct Found {
    hardware: Option<HardwareState>,
    network: Option<(f64, f64)>,
    disk: Option<Option<(f64, f64)>>,
}
/// Pembaca kipasnya selesai dipasang atau dihapus.
struct Changed {
    on: bool,
    done: Setup,
    /// Dari ajakan, jadi hasilnya dikabarkan di notch.
    invited: bool,
}

#[derive(Default)]
pub struct Sensors {
    hardware: HardwareState,
    network: Option<(f64, f64)>,
    disk: Option<(f64, f64)>,
    /// Satu menit terakhir. Yang berasal dari sensor hanya terisi selama ada tampilan yang memintanya.
    pub cpu_past: LoadHistory,
    pub memory_past: LoadHistory,
    pub temperature_past: LoadHistory,
    pub gpu_temperature_past: LoadHistory,
    pub gpu_past: [LoadHistory; MOST_GPUS],
    pub fan_past: [LoadHistory; MOST_FANS],
    /// Suhu tertinggi sejak HanzDeck dibuka.
    pub hottest: Option<i32>,
    pub hottest_gpu: Option<i32>,
    /// Bertambah setiap ada bacaan baru, supaya pemakainya tahu kapan harus menggambar ulang.
    pub version: u64,
    wanted: Cell<u8>,
    details: Cell<u8>,
    /// Baru saja diminta, jadi dibaca sekarang juga.
    fresh: Cell<bool>,
    to: Option<Sender<Ask>>,
    busy: bool,
    read_at: Option<f64>,
    disk_at: Option<f64>,
    sampled: bool,
    /// Pembaca kipas: bisa dipasang di laptop ini, dan yang sudah terpasang.
    fans: Option<(bool, Option<Service>)>,
    changing: bool,
    invite: Option<f64>,
}

impl Sensors {
    /// Dipanggil tampilan yang memperlihatkan suhu, kipas, atau GPU, setiap kali menggambar.
    pub fn want(&self) {
        if self.wanted.replace(KEEP) == 0 {
            self.fresh.set(true);
        }
    }
    /// Dipanggil tampilan yang memperlihatkan jaringan atau disk, setiap kali menggambar.
    #[allow(dead_code)]
    pub fn want_details(&self) {
        if self.details.replace(KEEP) == 0 {
            self.fresh.set(true);
        }
    }
    /// Suhu, kipas, dan GPU dari bacaan terakhir.
    pub fn hardware(&self) -> &HardwareState {
        &self.hardware
    }
    /// Kecepatan unduh dan unggah dalam byte per detik; None bila belum terukur.
    #[allow(dead_code)]
    pub fn network(&self) -> Option<(f64, f64)> {
        self.network
    }
    /// Yang terpakai dan seluruhnya di disk tempat Windows berada, dalam GB.
    #[allow(dead_code)]
    pub fn disk(&self) -> Option<(f64, f64)> {
        self.disk
    }

    fn ask(&mut self, a: &App, now: f64) {
        if self.busy || cfg!(test) {
            return;
        }
        let (keep, network) = (self.wanted.get() > 0, self.details.get() > 0);
        if !keep && !network {
            self.to = None;
            return;
        }
        let old = |at: Option<f64>, ms: f64| at.is_none_or(|at| now - at >= ms);
        let ask = Ask { keep, sensors: keep && old(self.read_at, 1500.0), network, disk: network && old(self.disk_at, 60_000.0), battery: !a.stats.plugged };
        if !ask.sensors && !ask.network {
            return;
        }
        let to = self.to.get_or_insert_with(|| {
            let ((to, asks), link) = (channel(), a.link());
            std::thread::spawn(move || work(asks, link));
            to
        });
        self.busy = to.send(ask).is_ok();
    }
    fn remember(&mut self, at: i64, s: &Stats) {
        let none = HardwareState::default();
        let h = if self.wanted.get() > 0 || self.sampled { &self.hardware } else { &none };
        let value = |v: Option<i32>| v.map(|v| v as f32);
        let (heat, fans) = (h.main_heat(), h.fans());
        self.cpu_past.add(at, s.cpu.map(f32::from));
        self.memory_past.add(at, Some(s.ram as f32));
        self.temperature_past.add(at, value(h.temperature));
        self.gpu_temperature_past.add(at, value(heat));
        for (i, past) in self.gpu_past.iter_mut().enumerate() {
            past.add(at, value(h.gpus.get(i).and_then(|g| g.load)));
        }
        for (i, past) in self.fan_past.iter_mut().enumerate() {
            past.add(at, value(fans.get(i).copied()));
        }
        (self.hottest, self.hottest_gpu) = (self.hottest.max(h.temperature), self.hottest_gpu.max(heat));
    }

    // ---------------------------------------------------------------- pembaca putaran kipas

    fn fans(&mut self) -> (bool, Option<Service>) {
        // Foto tampilannya tidak boleh bergantung pada laptopnya.
        *self.fans.get_or_insert_with(|| if cfg!(test) { (true, None) } else { (fans::offered(), fans::installed()) })
    }
    /// Memasang atau menghapus pembacanya. Windows meminta izin administrator, lalu hasilnya datang ke `heard`.
    fn change(&mut self, a: &App, on: bool, invited: bool) {
        if self.changing || !own_data(a) || cfg!(test) {
            return;
        }
        self.changing = true;
        let link = a.link();
        std::thread::spawn(move || {
            let done = fans::set(on);
            link.send(News::Part("sensor", Box::new(Changed { on, done, invited })));
        });
    }
    /// Menunggu saat yang tenang: pengenalan dan turnya selesai, notch terlihat, dan pengguna tidak sedang layar penuh atau dalam mode tenang.
    fn consider(&mut self, a: &mut App, now: f64) {
        let next = *self.invite.get_or_insert(now + LATER);
        if now < next || cfg!(test) {
            return;
        }
        (self.invite, self.fans) = (Some(now + LATER), None);
        if a.set.fan_invited || !own_data(a) || !matches!(self.fans(), (true, None)) {
            self.invite = Some(f64::MAX);
        } else if !a.introducing() && !a.hidden() && !a.fullscreen() && !a.hushed() {
            self.invite = Some(f64::MAX);
            self.offer(a, now);
        }
    }
    /// Tanpa ajakan ini, pilihannya hanya ditemukan oleh yang membuka Pengaturan. Muncul sekali saja.
    pub fn offer(&mut self, a: &mut App, now: f64) {
        a.change(|s| s.fan_invited = true);
        let actions = vec![(t("Aktifkan"), ("sensor", "aktifkan", 0)), (t("Nanti"), ("sensor", "nanti", 0))];
        a.announce(Alert { actions, persistent: true, ..Alert::new(FAN, t("Tampilkan putaran kipas laptop?"), t("Windows meminta izin administrator sekali. Bisa juga nanti di Pengaturan, bagian Umum.")) }, now);
    }
}

/// Salinan uji dengan folder data sendiri tidak boleh mengubah laptopnya.
fn own_data(a: &App) -> bool {
    a.store().0 == crate::default_folder()
}

/// Hasilnya dalam kalimat untuk pengguna.
fn outcome(on: bool, done: Setup) -> String {
    t(match done {
        Setup::Done if on => "Putaran kipas sudah terbaca. Tambahkan Kipas di Bar atas untuk melihatnya di sana.",
        Setup::Done => "Pembaca putaran kipas sudah dihapus.",
        Setup::Refused => "Izin administrator tidak diberikan.",
        Setup::NoFans => "Laptop ini tidak menyediakan putaran kipasnya.",
        Setup::Failed => "Pembaca putaran kipas tidak bisa diubah. Coba lagi.",
    })
}

/// Baris di Pengaturan, bagian Umum.
pub fn rows(r: &mut Rows, a: &App) {
    r.head("Putaran kipas");
    let Some(s) = a.part::<Sensors>() else { return };
    let (offered, service) = s.fans.unwrap_or((true, None));
    if !offered {
        return r.note("Belum didukung di komputer ini. Untuk sekarang, putaran kipas hanya bisa dibaca di sebagian laptop Lenovo, Acer, dan ASUS.");
    }
    let (on, other) = (service.is_some(), service == Some(Service::Other));
    r.item("Baca putaran kipas (RPM)", Editor::Turn { on, enabled: !s.changing && !other && (own_data(a) || cfg!(test)), call: ("sensor", "kipas", i64::from(!on)) });
    r.note("Laptop hanya membuka putaran kipas untuk administrator, jadi HanzDeck memasang pembaca kecil terpisah. Pembaca ini hanya membaca, dan Windows meminta izin sekali saja.");
    if other {
        r.note("Pembacanya sudah dipasang oleh HanzDeck versi sebelumnya dan dipakai bersama. Untuk menghapusnya, buka Pengaturan di versi itu.");
    }
}

/// Sensornya dibuka saat pertama kali diminta, dan dilepas begitu tidak dipakai lagi.
fn work(asks: Receiver<Ask>, link: Link) {
    let (mut sensors, mut network) = (None, None);
    while let Ok(ask) = asks.recv() {
        let mut found = Found::default();
        if !ask.keep {
            sensors = None;
        }
        if ask.network { found.network = network.get_or_insert_with(NetworkSpeed::open).sample() } else { network = None }
        if ask.disk {
            found.disk = Some(sensors::disk());
        }
        if ask.sensors {
            let mut h = sensors.get_or_insert_with(HardwareSensors::open).read(ask.battery);
            // Suhu dari firmware laptop diukur di prosesornya, lebih tepat daripada sensor papan induk.
            if let Some(f) = fans::read() {
                (h.own_fans, h.temperature) = (f.fans, f.temperature.or(h.temperature));
            }
            found.hardware = Some(h);
        }
        link.send(News::Part("sensor", Box::new(found)));
    }
}

impl Part for Sensors {
    fn name(&self) -> &'static str {
        "sensor"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        match what {
            "kipas" => self.change(a, n != 0, false),
            "aktifkan" => self.change(a, true, true),
            _ => {}
        }
    }
    fn second(&mut self, a: &mut App, now: f64) {
        self.ask(a, now);
        self.remember(unix_ms(), &a.stats);
        for left in [&self.wanted, &self.details] {
            left.set(left.get().saturating_sub(1));
        }
        // Layanannya juga bisa dihapus dari Pengaturan Windows selagi jendela Pengaturan terbuka.
        if a.options.is_some() {
            self.fans = None;
        }
        self.fans();
        self.consider(a, now);
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.fresh.take() {
            self.ask(a, now);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.fresh.get().then_some(now)
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        match news.downcast::<Found>() {
            Ok(found) => {
                self.busy = false;
                if let Some(h) = found.hardware {
                    (self.hardware, self.read_at) = (h, Some(now));
                }
                if let Some(d) = found.disk {
                    (self.disk, self.disk_at) = (d, Some(now));
                }
                self.network = found.network.or(self.network);
                self.version += 1;
            }
            Err(news) => {
                let Ok(c) = news.downcast::<Changed>() else { return };
                (self.changing, self.fans) = (false, None);
                self.fans();
                let text = outcome(c.on, c.done);
                if c.invited { a.announce(Alert::new(FAN, t("Putaran kipas"), text), now) } else { a.say(text, None) }
            }
        }
    }
    fn quit(&mut self, _a: &mut App) {
        self.to = None;
    }
}

#[cfg(test)]
impl Sensors {
    /// Bacaan karangan: beban naik, suhu menyusul, lalu kipasnya mengejar.
    pub fn sample(&mut self) {
        use crate::core::hardware::{GpuState, SECONDS};
        let gpu = |name: &str, discrete, load, heat, memory| GpuState { name: name.into(), discrete, load: Some(load), temperature: Some(heat), fan_rpm: None, memory_gb: Some(memory) };
        self.hardware = HardwareState {
            temperature: Some(68),
            cpu_ghz: Some(3.9),
            gpus: vec![gpu("NVIDIA GeForce RTX 4050 Laptop GPU", true, 42, 61, 2.1), gpu("AMD Radeon 780M Graphics", false, 7, 58, 0.4)],
            own_fans: vec![4200, 4500],
        };
        (self.sampled, self.network, self.disk) = (true, Some((3.4e6, 212e3)), Some((412.0, 1000.0)));
        let (start, rise) = (unix_ms() - SECONDS as i64 * 1000, |i: f32, from: f32, by: f32, middle: f32, pace: f32| from + by / (1.0 + ((middle - i) / pace).exp()));
        for n in 0..=SECONDS as i64 {
            let (at, i) = (start + n * 1000, n as f32);
            let (busy, wave) = (rise(i, 18.0, 55.0, 25.0, 4.0), (i * 1.3).sin() * 5.0 + (i * 0.45).sin() * 4.0);
            self.cpu_past.add(at, Some(busy + wave));
            self.memory_past.add(at, Some(48.0 + i / 20.0));
            self.temperature_past.add(at, Some(rise(i, 58.0, 26.0, 32.0, 5.0)));
            self.gpu_temperature_past.add(at, Some(rise(i, 50.0, 15.0, 36.0, 6.0)));
            self.gpu_past[0].add(at, Some((busy * 0.8 - wave).clamp(0.0, 100.0)));
            self.gpu_past[1].add(at, Some(8.0 + wave / 2.0));
            self.fan_past[0].add(at, Some(rise(i, 2300.0, 1900.0, 40.0, 4.0)));
            self.fan_past[1].add(at, Some(rise(i, 2500.0, 2000.0, 40.0, 4.0)));
        }
        (self.hottest, self.hottest_gpu) = (Some(84), Some(65));
    }
    /// Mengganti bacaannya, untuk memotret keadaan lain.
    pub fn with_hardware(&mut self, change: impl FnOnce(&mut HardwareState)) {
        change(&mut self.hardware);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> App {
        let folder = std::env::temp_dir().join(format!("hanzdeck-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        App::quiet(folder).unwrap()
    }

    #[test]
    fn permintaan_berlaku_tiga_detik() {
        let mut a = app("sensor");
        a.with_part("sensor", |p, a| {
            let s = (p as &mut dyn Any).downcast_mut::<Sensors>().unwrap();
            assert!(s.wake(a, 5.0).is_none());
            s.want();
            assert_eq!(s.wake(a, 5.0), Some(5.0), "permintaan pertama dibaca sekarang juga");
            s.step(a, 5.0);
            s.want();
            assert!(s.wake(a, 6.0).is_none(), "selama masih berlaku, tidak perlu dibangunkan lagi");
            s.hardware.temperature = Some(70);
            for left in [3, 2, 1, 0] {
                assert_eq!(s.wanted.get(), left);
                s.remember(unix_ms(), &Stats::default());
                // Angka terakhirnya tetap ada, tetapi riwayatnya berhenti begitu tidak ada yang meminta.
                assert_eq!(s.temperature_past.values.last().copied().flatten(), (left > 0).then_some(70.0));
                s.second(a, 7.0);
            }
            assert_eq!((s.hottest, s.hardware().temperature, s.hottest_gpu), (Some(70), Some(70), None));
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn halaman_sistem_lebih_tinggi_bila_kipasnya_terbaca() {
        let mut a = app("sistem");
        a.page = crate::Page::System;
        assert_eq!(crate::pages::height(&a), 214.0);
        a.part_mut::<Sensors>().unwrap().sample();
        assert_eq!(crate::pages::height(&a), 236.0);
        let _ = std::fs::remove_dir_all(a.folder());
    }

    /// Hanya membaca sensor laptop ini: `cargo test sensor_laptop -- --ignored --nocapture`.
    #[test]
    #[ignore = "membaca sensor laptop ini lewat thread latarnya"]
    fn sensor_laptop_lewat_thread_latar() {
        let ((to, asks), (send, news)) = (channel(), channel());
        let link = Link::new(send, windows::Win32::Foundation::HWND::default());
        let thread = std::thread::spawn(move || work(asks, link));
        let mut ask = |keep, sensors, network, disk| {
            to.send(Ask { keep, sensors, network, disk, battery: false }).unwrap();
            match news.recv_timeout(std::time::Duration::from_secs(8)) {
                Ok(News::Part("sensor", found)) => *found.downcast::<Found>().unwrap(),
                _ => panic!("tidak ada jawaban"),
            }
        };
        let first = ask(true, true, true, true);
        assert!(first.hardware.is_some_and(|h| h.cpu_ghz.is_some() && !h.gpus.is_empty()) && first.network.is_none() && first.disk.flatten().is_some());
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let second = ask(false, false, true, false);
        assert!(second.hardware.is_none() && second.disk.is_none());
        drop(to);
        thread.join().unwrap();
    }

    #[test]
    fn ajakan_kipas_muncul_sekali_dan_tidak_memasang_apa_pun_sendiri() {
        let mut a = app("ajakan");
        a.with_part("sensor", |p, a| (p as &mut dyn Any).downcast_mut::<Sensors>().unwrap().offer(a, 0.0));
        let alert = a.alert.as_ref().unwrap();
        assert!(a.set.fan_invited && alert.actions.iter().map(|x| x.1).eq([("sensor", "aktifkan", 0), ("sensor", "nanti", 0)]));
        // Di tes dan di salinan dengan folder data sendiri, tombolnya tidak pernah memanggil Windows.
        for call in [("sensor", "aktifkan", 0), ("sensor", "nanti", 0), ("sensor", "kipas", 1)] {
            a.order(call);
            assert!(!a.part::<Sensors>().unwrap().changing);
        }
        assert!(!own_data(&a) && outcome(true, Setup::Done) != outcome(false, Setup::Done));
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
