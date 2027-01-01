//! Daftar pilihan di dalam Pusat Kontrol: jaringan Wi-Fi, perangkat Bluetooth, perangkat suara, dan proyeksi.
//! Dengan ini tidak perlu membuka Pengaturan Windows.
use super::Part;
use crate::{
    Act, FieldId, Page, ScrollId,
    app::App,
    geom::{Rect, rect},
    lang::{f, t},
    settings::ControlModule,
    ui::Ui,
    win::{
        bluetooth::{Device, Nearby},
        outputs::{self, Output},
        project, shell,
        wifi::{self, Access, Network},
    },
};
use std::{any::Any, sync::mpsc::Sender};

const HEAD: f32 = 44.0;
const ROW: f32 = 44.0;
const PASSWORD: FieldId = FieldId::Part("daftar.sandi");

/// Kabar dari thread latar.
enum Seen {
    Wifi(Access, Vec<Network>),
    Joined(String, bool, bool),
    Left,
    Nearby,
    Pin(String, bool),
    Paired(bool),
    Outputs(Vec<Output>, String),
    Refused,
    Project(Option<u32>, bool),
    Audio(Device, usize),
}

#[derive(Default)]
pub struct Links {
    pub shown: Option<ControlModule>,
    ticks: u32,
    problem: String,
    networks: Vec<Network>,
    access: Option<Access>,
    /// Jaringan yang barisnya sedang dibuka; benar bila menunggu kata sandi.
    open: Option<(String, bool)>,
    joining: String,
    nearby: Option<Nearby>,
    devices: Vec<Device>,
    busy: String,
    pin: Option<(String, bool)>,
    answer: Option<Sender<bool>>,
    outputs: Vec<Output>,
    current: String,
    project: Option<u32>,
}

fn act(what: &'static str, n: usize) -> Act {
    Act::Part("daftar", what, n as i64)
}
fn send(a: &App, work: impl FnOnce() -> Seen + Send + 'static) {
    if cfg!(test) {
        return;
    }
    let link = a.link();
    std::thread::spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        link.send(crate::news::News::Part("daftar", Box::new(work())));
    });
}

const PROJECTS: [(u32, &str, &str); 4] = [(1, "\u{E7F8}", "Layar komputer saja"), (2, "\u{E8C8}", "Gandakan"), (4, "\u{E740}", "Perluas"), (8, "\u{E7F4}", "Layar kedua saja")];

impl Links {
    /// Tinggi tetap, supaya panelnya tidak naik turun selagi isinya berdatangan.
    pub fn tall(&self) -> Option<f32> {
        self.shown.map(|m| HEAD + ROW * if matches!(m, ControlModule::Wifi | ControlModule::Bluetooth) { 7.0 } else { 5.0 })
    }
    fn title(&self) -> (String, &'static str) {
        match self.shown {
            Some(ControlModule::Wifi) => ("Wi-Fi".into(), "ms-settings:network-wifi"),
            Some(ControlModule::Bluetooth) => ("Bluetooth".into(), "ms-settings:bluetooth"),
            Some(ControlModule::Sound) => (t("Suara"), "ms-settings:sound"),
            _ => (t("Proyeksi"), "ms-settings:display"),
        }
    }
    fn start(&mut self, a: &mut App, module: ControlModule) {
        self.stop(a);
        (self.shown, self.ticks) = (Some(module), 0);
        self.tick(a);
        if module == ControlModule::Bluetooth {
            self.search(a);
        }
    }
    fn stop(&mut self, a: &mut App) {
        if let Some(to) = self.answer.take() {
            let _ = to.send(false);
        }
        a.set_field(PASSWORD, "");
        *self = Links { networks: std::mem::take(&mut self.networks), outputs: std::mem::take(&mut self.outputs), ..Default::default() };
    }
    fn search(&mut self, a: &App) {
        self.nearby = None;
        if a.bluetooth != Some(false) && !cfg!(test) {
            let link = a.link();
            self.nearby = Nearby::start(move || link.send(crate::news::News::Part("daftar", Box::new(Seen::Nearby)))).ok();
        }
    }
    /// Setiap detik selama tampil.
    fn tick(&mut self, a: &App) {
        match self.shown {
            Some(ControlModule::Wifi) if a.wifi != Some(false) => {
                // Pencarian baru tiap sepuluh detik; hasilnya dibaca tiap dua detik.
                let scan = self.ticks % 10 == 0;
                if self.ticks % 2 == 0 {
                    send(a, move || {
                        if scan {
                            wifi::scan();
                        }
                        let (access, all) = wifi::read();
                        Seen::Wifi(access, all)
                    });
                }
            }
            Some(ControlModule::Sound) => send(a, || {
                let (all, now) = outputs::outputs();
                Seen::Outputs(all, now)
            }),
            Some(ControlModule::Project) if self.ticks == 0 => send(a, || Seen::Project(project::read(), true)),
            _ => {}
        }
        self.ticks += 1;
    }
    fn join(&mut self, a: &mut App, n: Network, password: String) {
        (self.joining, self.open, self.problem) = (n.name.clone(), None, String::new());
        a.set_field(PASSWORD, "");
        a.blur(false);
        send(a, move || {
            let ok = wifi::connect(&n, &password);
            Seen::Joined(n.name.clone(), ok, n.lock.needs_password())
        });
    }
    fn choose_network(&mut self, a: &mut App, n: Network) {
        if !self.joining.is_empty() {
            return;
        }
        self.problem.clear();
        a.set_field(PASSWORD, "");
        if self.open.as_ref().is_some_and(|o| o.0 == n.name) {
            self.open = None;
        } else if n.lock == wifi::Lock::Other && !n.known() {
            shell::open("ms-settings:network-wifi");
        } else if n.connected {
            self.open = Some((n.name, false));
        } else if !n.known() && n.lock.needs_password() {
            self.open = Some((n.name, true));
            a.focus_on(PASSWORD);
        } else {
            self.join(a, n, String::new());
        }
    }
    fn choose_device(&mut self, a: &mut App, d: Device) {
        if !self.busy.is_empty() {
            return;
        }
        self.problem.clear();
        // Mouse, keyboard, dan ponsel yang memulai sambungannya, bukan komputer.
        if d.paired && !d.audio {
            if !d.connected {
                send(a, move || {
                    let n = outputs::count(&d.address());
                    Seen::Audio(d, n)
                });
            }
            return;
        }
        self.link(a, d);
    }
    fn link(&mut self, a: &App, d: Device) {
        let Some(nearby) = &self.nearby else { return };
        self.busy = d.id.clone();
        let (link, pin) = (a.link(), a.link());
        let done = move |ok| link.send(crate::news::News::Part("daftar", Box::new(Seen::Paired(ok))));
        if d.paired {
            nearby.connect(&d, done);
        } else {
            self.answer = Some(nearby.pair(&d.id, move |code, ask| pin.send(crate::news::News::Part("daftar", Box::new(Seen::Pin(code, ask)))), done));
        }
    }

    /// Satu baris: ikon, nama, keterangan, dan tanda di kanan.
    fn line(ui: &mut Ui, r: Rect, icon: &str, title: &str, detail: &str, side: &str, on: bool, act: Act) {
        if on {
            ui.g.fill(r, 8.0, ui.th.soft);
        }
        ui.row(r, false, act);
        ui.glyph(icon, rect(r.x + 10.0, r.y, 24.0, r.h), 17.0, if on { ui.th.accent_text } else { ui.th.fg });
        let text = rect(r.x + 46.0, r.y, r.w - if side.is_empty() { 56.0 } else { 82.0 }, r.h);
        if detail.is_empty() {
            ui.text(title, text, ui.plain(14.0));
        } else {
            ui.text(title, rect(text.x, r.cy() - 19.0, text.w, 20.0), ui.plain(14.0));
            ui.text(detail, rect(text.x, r.cy() + 1.0, text.w, 16.0), ui.dim(12.0));
        }
        if !side.is_empty() {
            ui.glyph(side, rect(r.right() - 30.0, r.y, 16.0, r.h), 13.0, ui.th.fg);
        }
    }
    /// Keterangan di bawah daftar, dengan tombol bila ada yang bisa dilakukan.
    fn say(ui: &mut Ui, r: Rect, y: f32, text: &str, button: Option<(String, Act)>) -> f32 {
        if text.is_empty() {
            return y;
        }
        let style = ui.dim(12.5).wrap().top();
        let tall = ui.g.measure(text, style, r.w - 16.0).1;
        ui.text(text, rect(r.x + 4.0, y + 6.0, r.w - 16.0, tall), style);
        let mut y = y + 16.0 + tall;
        if let Some((label, act)) = button {
            let b = rect(r.x + 4.0, y, ui.g.width(&label, ui.strong(13.0)) + 28.0, 32.0);
            ui.soft_button(b, &label, act, true);
            y = b.bottom() + 6.0;
        }
        y
    }
    fn paint_wifi(&self, a: &App, ui: &mut Ui, r: Rect) -> f32 {
        let (off, mut y) = (a.wifi == Some(false), r.y);
        if !off {
            for (i, n) in self.networks.iter().enumerate() {
                let detail = if n.name == self.joining {
                    t("Menyambungkan…")
                } else if n.connected {
                    t("Tersambung")
                } else if n.known() {
                    t("Tersimpan")
                } else if n.lock.free() {
                    t("Tanpa kata sandi")
                } else if n.lock == wifi::Lock::Other {
                    t("Masuk lewat Pengaturan Windows")
                } else {
                    t("Butuh kata sandi")
                };
                let icon = ["\u{E872}", "\u{E873}", "\u{E874}", "\u{E701}"][n.bars() as usize];
                Links::line(ui, rect(r.x, y, r.w, ROW), icon, &n.name, &detail, if n.lock.free() { "" } else { "\u{E72E}" }, n.connected, act("jaringan", i));
                y += ROW;
                match &self.open {
                    Some((name, true)) if *name == n.name => {
                        let go = t("Sambungkan");
                        let wide = ui.g.width(&go, ui.strong(13.0)) + 28.0;
                        a.paint_field(ui, rect(r.x + 46.0, y + 2.0, r.w - 62.0 - wide, 34.0), PASSWORD, &f("Kata sandi untuk {0}", &[&n.name]), false);
                        let b = rect(r.right() - wide - 8.0, y + 2.0, wide, 34.0);
                        if wifi::is_password(a.field(PASSWORD)) { ui.primary_button(b, &go, act("sambung", i)) } else { ui.soft_button(b, &go, act("sambung", i), false) }
                        y += 44.0;
                    }
                    Some((name, false)) if *name == n.name => {
                        let label = t("Putuskan");
                        ui.soft_button(rect(r.x + 46.0, y + 2.0, ui.g.width(&label, ui.strong(13.0)) + 28.0, 32.0), &label, act("putus", i), true);
                        y += 42.0;
                    }
                    _ => {}
                }
            }
        }
        let (text, button) = if off {
            (t("Wi-Fi sedang mati."), Some((t("Nyalakan"), Act::Wifi(true))))
        } else if self.access == Some(Access::NoPermission) {
            (t("Windows butuh izin lokasi untuk menampilkan jaringan Wi-Fi."), Some((t("Buka izin lokasi"), Act::Open("ms-settings:privacy-location"))))
        } else if self.access == Some(Access::NoDevice) {
            (t("Tidak tersedia di perangkat ini sekarang"), None)
        } else if !self.problem.is_empty() {
            (self.problem.clone(), None)
        } else if self.networks.is_empty() {
            (t("Belum ada jaringan yang ditemukan."), None)
        } else {
            (String::new(), None)
        };
        Links::say(ui, r, y, &text, button)
    }
    fn paint_bluetooth(&self, a: &App, ui: &mut Ui, r: Rect) -> f32 {
        let (off, searching, mut y) = (a.bluetooth == Some(false), self.searching(), r.y);
        if !off {
            for (i, d) in self.devices.iter().enumerate() {
                let detail = match (d.id == self.busy, d.paired) {
                    (true, true) => "Menyambungkan…",
                    (true, false) => "Menyandingkan…",
                    _ if d.connected => "Tersambung",
                    (_, true) => "Tersimpan",
                    _ => "Perangkat baru",
                };
                Links::line(ui, rect(r.x, y, r.w, ROW), if d.audio { "\u{E7F6}" } else { "\u{E702}" }, &d.name, &t(detail), "", d.connected, act("perangkat", i));
                y += ROW;
                if let (Some((pin, asks)), true) = (&self.pin, d.id == self.busy) {
                    let text = if *asks { f("Apakah angka ini sama di perangkatnya? {0}", &[pin]) } else { f("Ketik angka ini di perangkatnya: {0}", &[pin]) };
                    let style = ui.plain(13.0).wrap().top();
                    let tall = ui.g.measure(&text, style, r.w - 54.0).1;
                    ui.text(&text, rect(r.x + 46.0, y + 2.0, r.w - 54.0, tall), style);
                    y += tall + 10.0;
                    if *asks {
                        let (yes, no) = (t("Sama"), t("Tidak sama"));
                        let b = rect(r.x + 46.0, y - 2.0, ui.g.width(&yes, ui.strong(13.0)) + 28.0, 32.0);
                        ui.primary_button(b, &yes, act("jawab", 1));
                        ui.soft_button(rect(b.right() + 8.0, b.y, ui.g.width(&no, ui.strong(13.0)) + 28.0, 32.0), &no, act("jawab", 0), true);
                        y += 40.0;
                    }
                }
            }
        }
        let (text, button) = if off {
            (t("Bluetooth sedang mati."), Some((t("Nyalakan"), act("nyala", 0))))
        } else if !self.problem.is_empty() {
            (self.problem.clone(), None)
        } else if searching {
            (if self.devices.is_empty() { t("Belum ada perangkat yang ditemukan. Nyalakan mode penyandingannya.") } else { String::new() }, None)
        } else {
            (t("Perangkat baru tidak muncul? Nyalakan mode penyandingannya."), Some((t("Cari lagi"), act("cari", 0))))
        };
        Links::say(ui, r, y, &text, button)
    }
    fn searching(&self) -> bool {
        self.nearby.as_ref().is_some_and(|n| n.searching()) || cfg!(test)
    }
    pub fn paint_list(&self, a: &App, ui: &mut Ui, r: Rect, side: f32) {
        let Some(module) = self.shown else { return };
        let (title, settings) = self.title();
        let head = rect(side, r.y + 4.0, r.w - 2.0 * side, HEAD - 4.0);
        let fg = ui.th.fg;
        ui.icon_button(rect(head.x - 8.0, head.y + 3.0, 34.0, 34.0), "\u{E72B}", 15.0, fg, &t("Kembali"), act("kembali", 0), true);
        ui.text(&title, rect(head.x + 30.0, head.y, 260.0, head.h), ui.strong(15.0));
        ui.icon_button(rect(head.right() - 34.0, head.y + 3.0, 34.0, 34.0), "\u{E713}", 15.0, fg, &f("Pengaturan {0}", &[&title]), Act::Open(settings), true);
        let busy = match module {
            ControlModule::Wifi => a.wifi != Some(false) && self.joining.is_empty() && self.ticks < 6 && !matches!(self.access, Some(Access::NoPermission | Access::NoDevice)),
            ControlModule::Bluetooth => a.bluetooth != Some(false) && self.searching(),
            _ => false,
        };
        if busy {
            ui.text(&t("Mencari…"), rect(head.right() - 190.0, head.y, 150.0, head.h), ui.dim(12.0).right());
        }
        let list = rect(head.x, head.bottom(), head.w, self.tall().unwrap_or(0.0) - HEAD);
        ui.scroll(list, ScrollId::Part("daftar"), |ui, r| {
            let mut y = r.y;
            match module {
                ControlModule::Wifi => y = self.paint_wifi(a, ui, r),
                ControlModule::Bluetooth => y = self.paint_bluetooth(a, ui, r),
                ControlModule::Sound => {
                    for (i, o) in self.outputs.iter().enumerate() {
                        let on = o.id == self.current;
                        Links::line(ui, rect(r.x, y, r.w, ROW), if o.headset { "\u{E7F6}" } else { "\u{E7F5}" }, &o.name, "", if on { "\u{E73E}" } else { "" }, on, act("suara", i));
                        y += ROW;
                    }
                    let text = if !self.problem.is_empty() { self.problem.clone() } else if self.outputs.is_empty() { t("Tidak ada perangkat suara") } else { String::new() };
                    y = Links::say(ui, r, y, &text, None);
                }
                _ => {
                    for (i, (mode, icon, label)) in PROJECTS.into_iter().enumerate() {
                        let on = self.project == Some(mode);
                        Links::line(ui, rect(r.x, y, r.w, ROW), icon, &t(label), "", if on { "\u{E73E}" } else { "" }, on, act("proyeksi", i));
                        y += ROW;
                    }
                    y = Links::say(ui, r, y, &self.problem, None);
                }
            }
            y - r.y
        });
    }
}

impl Part for Links {
    fn name(&self) -> &'static str {
        "daftar"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let i = n.max(0) as usize;
        match what {
            "wifi" => self.start(a, ControlModule::Wifi),
            "bluetooth" => self.start(a, ControlModule::Bluetooth),
            "suara-pilih" => self.start(a, ControlModule::Sound),
            "proyeksi-pilih" => self.start(a, ControlModule::Project),
            "kembali" => {
                a.blur(false);
                self.stop(a);
            }
            "jaringan" => {
                if let Some(n) = self.networks.get(i).cloned() {
                    self.choose_network(a, n);
                }
            }
            "sambung" => self.submit(a, PASSWORD, now),
            "putus" => {
                self.open = None;
                send(a, || {
                    wifi::disconnect();
                    Seen::Left
                });
            }
            "perangkat" => {
                if let Some(d) = self.devices.get(i).cloned() {
                    self.choose_device(a, d);
                }
            }
            "jawab" => {
                if let Some(to) = &self.answer {
                    let _ = to.send(n == 1);
                }
                self.pin = None;
            }
            "nyala" => {
                a.change_radio(crate::win::radio::Change::Bluetooth(true));
                self.ticks = 0;
            }
            "cari" => self.search(a),
            "suara" => {
                if let Some(o) = self.outputs.get(i).cloned() {
                    self.problem.clear();
                    send(a, move || {
                        if outputs::choose(&o.id) {
                            let (all, now) = outputs::outputs();
                            Seen::Outputs(all, now)
                        } else {
                            Seen::Refused
                        }
                    });
                }
            }
            "proyeksi" => {
                if let Some(p) = PROJECTS.get(i) {
                    let mode = p.0;
                    send(a, move || {
                        let ok = project::set(mode);
                        Seen::Project(project::read(), ok)
                    });
                }
            }
            _ => {}
        }
    }
    fn submit(&mut self, a: &mut App, _field: FieldId, _now: f64) {
        let password = a.field(PASSWORD).to_owned();
        let Some((name, true)) = &self.open else { return };
        if let (true, Some(n)) = (wifi::is_password(&password), self.networks.iter().find(|n| n.name == *name).cloned()) {
            self.join(a, n, password);
        }
    }
    fn second(&mut self, a: &mut App, now: f64) {
        if self.shown.is_none() {
            return;
        }
        // Halamannya sudah ditinggalkan.
        if !a.is_open(Page::Control) {
            return self.act(a, "kembali", 0, now);
        }
        // Bluetooth baru saja dinyalakan dari sini.
        if self.shown == Some(ControlModule::Bluetooth) && a.bluetooth == Some(true) && self.nearby.is_none() {
            self.search(a);
        }
        self.tick(a);
        a.refresh();
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        let Ok(seen) = news.downcast::<Seen>() else { return };
        if self.shown.is_none() {
            return;
        }
        match *seen {
            Seen::Wifi(access, mut all) => {
                // Kekuatan sinyal dibulatkan supaya barisnya tidak terus bertukar tempat.
                all.sort_by_cached_key(|n| (!n.connected, !n.known(), std::cmp::Reverse(n.signal / 25), n.name.to_lowercase()));
                (self.access, self.networks) = (Some(access), all);
            }
            Seen::Joined(name, ok, locked) => {
                self.joining.clear();
                if !ok {
                    self.problem = if locked { f("Tidak bisa tersambung ke {0}. Periksa kata sandinya.", &[&name]) } else { f("Tidak bisa tersambung ke {0}.", &[&name]) };
                    if locked {
                        self.open = Some((name, true));
                        a.focus_on(PASSWORD);
                    }
                }
                self.ticks = 0;
                a.read_radios();
            }
            Seen::Left => {
                self.ticks = 0;
                a.read_radios();
            }
            Seen::Nearby => self.devices = self.nearby.as_ref().map(|n| n.devices()).unwrap_or_default(),
            Seen::Pin(code, asks) => self.pin = Some((code, asks)),
            Seen::Paired(ok) => {
                let d = self.devices.iter().find(|d| d.id == self.busy);
                if let (false, Some(d)) = (ok, d) {
                    self.problem = if d.paired {
                        f("Tidak bisa tersambung ke {0}. Pastikan perangkatnya menyala dan dekat.", &[&d.name])
                    } else {
                        f("{0} tidak bisa disandingkan. Nyalakan mode penyandingannya, lalu coba lagi.", &[&d.name])
                    };
                }
                (self.busy, self.pin, self.answer) = (String::new(), None, None);
            }
            Seen::Audio(d, n) => {
                if n > 0 {
                    self.link(a, d);
                } else {
                    self.problem = f("Nyalakan {0}, nanti tersambung sendiri.", &[&d.name]);
                }
            }
            Seen::Outputs(all, now) => (self.outputs, self.current) = (all, now),
            Seen::Refused => self.problem = f("Windows menolak mengubah {0}", &[&t("Suara")]),
            Seen::Project(now, ok) => {
                self.project = now;
                self.problem = if ok { String::new() } else { t("Layar kedua tidak ditemukan.") };
            }
        }
    }
    fn quit(&mut self, a: &mut App) {
        self.stop(a);
    }
}

#[cfg(test)]
impl Links {
    /// Jaringan dan perangkat karangan.
    pub fn sample(&mut self, module: ControlModule) {
        let n = |name: &str, signal, lock, connected, known: bool| Network { name: name.into(), signal, lock, connected, profile: if known { name.into() } else { String::new() }, ..Default::default() };
        let d = |name: &str, paired, connected, audio| Device { id: name.into(), name: name.into(), paired, connected, can_pair: true, audio };
        use wifi::Lock::*;
        self.shown = Some(module);
        self.networks = vec![n("Rumah", 90, Wpa2, true, true), n("Kantor", 60, Wpa3, false, true), n("Kafe Senja", 55, Wpa2, false, false), n("Taman Kota", 30, Open, false, false), n("Kampus", 20, Other, false, false)];
        self.open = Some(("Kafe Senja".into(), true));
        self.devices = vec![d("Headphone biru", true, true, true), d("Mouse", true, false, false), d("Speaker dapur", false, false, true)];
        (self.busy, self.pin) = ("Speaker dapur".into(), Some(("482913".into(), true)));
        self.outputs = vec![Output { id: "a".into(), name: "Speaker (Realtek)".into(), headset: false }, Output { id: "b".into(), name: "Headphone biru".into(), headset: true }];
        (self.current, self.project) = ("b".into(), Some(4));
    }
}
