//! Deretan ikon sistem, nama aplikasi, dan jam; dipakai di bar atas dan di ujung Dock.
//!
//! Pemiliknya menyimpan sebuah `Strip` untuk tiap deretan:
//! - `set` menentukan isi dan tingginya, `arrange` menyusunnya dari keadaan terbaru dan mengabarkan bila perlu digambar ulang.
//!   Panggil `arrange` setiap kali `Status::version` atau `Running::version` berubah.
//! - `width` lebarnya, `paint` menggambarnya, dan `input` mengolah mouse, termasuk membuka panel dan menunya.
//!
//! Selama deretannya tampil, pemiliknya memanggil `App::use_status(nama, true)` supaya jaringan dan kecepatannya dipantau.
use super::{
    Part,
    calls::{self, Calls, Sign},
    dock_icons,
    flyout::{Beside, Sheet},
    links::Links,
    load, marks,
    running::Running,
    sensor::Sensors,
};
use crate::{
    Act, Page,
    app::{Alert, App, Hud},
    clock,
    core::{culture, hardware::{HardwareState, speed_text}, weather::{Sky, degrees}},
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
    lang::{f, t},
    pages::volume_icon,
    settings::{BarItem, ControlModule, StartLogo},
    theme::{BLACK, Color, GREEN, RED, Theme, WHITE},
    win::{
        appmenus::{self, Entry},
        apps, appwindows,
        icons, keyboards, live,
        net::{self, Net},
        outputs::{self, Output},
        places, tray,
        window::{Monitor, Pane},
    },
};
use std::sync::{Arc, Mutex};

/// Yang dipantau bersama untuk semua deretan.
#[derive(Default)]
pub struct Status {
    users: Vec<&'static str>,
    pub net: Net,
    /// Byte per detik yang diterima dan dikirim; hanya diukur selama ada yang memintanya lewat `want_speed`.
    pub speed: Option<(f64, f64)>,
    /// Berubah setiap kali ada isi deretan yang mungkin berubah.
    pub version: u64,
    meter: net::Speed,
    wants_speed: u8,
    /// Suhu, GPU, atau kipas tampil di salah satu deretan; dihitung mundur tiap detik.
    wants_sensors: u8,
    sensed: u64,
    signal_at: f64,
    watching: bool,
    seen: String,
}

impl App {
    /// Mulai atau berhenti memantau keadaan untuk deretan ini; `who` nama pemakainya.
    pub fn use_status(&mut self, who: &'static str, on: bool) {
        let link = self.link();
        let Some(s) = self.part_mut::<Status>() else { return };
        s.users.retain(|u| *u != who);
        if on {
            s.users.push(who);
        }
        if on && !s.watching && !cfg!(test) {
            s.watching = true;
            net::watch(link, |a, now| {
                if let Some(s) = a.part_mut::<Status>() {
                    (s.net, s.version) = (now, s.version + 1);
                }
                a.read_radios();
            });
        }
    }
    /// Dipanggil setiap kali kecepatan internetnya digambar.
    pub fn want_speed(&mut self) {
        if let Some(s) = self.part_mut::<Status>() {
            s.wants_speed = 3;
        }
    }
    /// Dipanggil setiap kali suhu, GPU, atau kipasnya disusun.
    fn want_sensors(&mut self) {
        if let Some(s) = self.part_mut::<Status>() {
            s.wants_sensors = 5;
        }
    }
}

impl Part for Status {
    fn name(&self) -> &'static str {
        "status"
    }
    fn second(&mut self, a: &mut App, now: f64) {
        if self.users.is_empty() {
            return;
        }
        if self.wants_speed > 0 {
            self.wants_speed -= 1;
            self.speed = self.meter.sample().or(self.speed);
            self.version += 1;
        }
        if self.wants_sensors > 0 {
            self.wants_sensors -= 1;
            let version = a.part::<Sensors>().map_or(0, |s| {
                s.want();
                s.version
            });
            // Menjelang habis, deretannya disusun lagi; yang masih memerlukannya akan memintanya lagi.
            if version != self.sensed || self.wants_sensors == 1 {
                (self.sensed, self.version) = (version, self.version + 1);
            }
        }
        // Kekuatan sinyal tidak dikabarkan Windows, jadi dibaca ulang tiap beberapa detik.
        if self.net.wifi && now > self.signal_at + 10_000.0 {
            self.signal_at = now;
            a.background(net::read, |a, now| {
                if let Some(s) = a.part_mut::<Status>()
                    && (s.net.online, &s.net.name) == (now.online, &now.name)
                    && s.net.bars != now.bars
                {
                    (s.net, s.version) = (now, s.version + 1);
                }
            });
        }
    }
    fn step(&mut self, a: &mut App, _now: f64) {
        if self.users.is_empty() {
            return;
        }
        let (s, local) = (&a.set, clock::local());
        let time = if s.bar_seconds { local } else { local / 60 };
        let sky = a.weather.as_ref().map(|w| (w.sky, w.day, w.temp.round()));
        let now = format!("{time}|{:?}{}|{:?}{:?}|{:?}|{sky:?}|{}{}{:?}{}{}", a.volume, a.muted, a.wifi, a.bluetooth, a.stats, s.bar_date, s.bar_battery_percent, s.clock, s.start_image, s.fahrenheit);
        if now != self.seen {
            (self.seen, self.version) = (now, self.version + 1);
        }
    }
}

pub fn name(item: BarItem) -> &'static str {
    match item {
        BarItem::Logo => "Menu Mulai",
        BarItem::AppName => "Nama dan menu aplikasi",
        BarItem::Search => "Cari",
        BarItem::Assistant => "Tanya AI",
        BarItem::Weather => "Cuaca",
        BarItem::Cpu => "CPU",
        BarItem::Ram => "RAM",
        BarItem::Network => "Kecepatan internet",
        BarItem::Tray => "Ikon tersembunyi",
        BarItem::Language => "Bahasa input",
        BarItem::Bluetooth => "Bluetooth",
        BarItem::Wifi => "Wi-Fi",
        BarItem::Volume => "Volume",
        BarItem::Battery => "Baterai",
        BarItem::Notifications => "Notifikasi",
        BarItem::Control => "Pusat Kontrol",
        BarItem::Temperature => "Suhu",
        BarItem::Gpu => "GPU",
        BarItem::Fan => "Kipas",
        BarItem::Clock => "Jam",
    }
}
/// Halaman Pengaturan Windows untuk menu klik kanannya.
fn windows_page(item: BarItem) -> &'static str {
    match item {
        BarItem::Wifi => "ms-settings:network",
        BarItem::Bluetooth => "ms-settings:bluetooth",
        BarItem::Volume => "ms-settings:sound",
        BarItem::Battery => "ms-settings:batterysaver",
        BarItem::Language => "ms-settings:regionlanguage",
        BarItem::Clock => "ms-settings:dateandtime",
        _ => "",
    }
}
fn percent(v: impl std::fmt::Display) -> String {
    format!("{v}%")
}
fn clock_text(a: &App, now: i64) -> String {
    let (time, half) = culture::big_clock(now);
    let mut text = if a.set.bar_date { culture::capital(&culture::day_text(now, "ddd d MMM")) + "  " } else { String::new() };
    text += &time;
    if a.set.bar_seconds {
        text += &format!("{}{:02}", if crate::lang::code() == "id" { '.' } else { ':' }, now.rem_euclid(60));
    }
    if half.is_empty() { text } else { format!("{text} {half}") }
}

#[derive(Clone, PartialEq, Debug)]
enum Mark {
    Glyph(String, f32),
    /// Teks, gayanya, dan lebar tetapnya bila ada.
    Text(String, Ink, Option<f32>),
    Gap(f32),
    Logo(StartLogo),
    Sky(Sky, bool),
    /// Ikon sebuah aplikasi, dan apakah sudah siap digambar.
    App(String, bool),
    /// Kotak berisi, tanda untuk menghentikan.
    Square,
}

/// Gaya teks di deretannya.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Ink {
    /// Nama aplikasi dan menunya.
    Name,
    Menu,
    /// Angka di sebelah ikon, dengan atau tanpa lebar angka yang tetap.
    Number,
    Plain,
    Language,
    Clock,
}
impl Ink {
    fn style(self, c: Color) -> Txt {
        let t = Txt::new(if matches!(self, Ink::Name | Ink::Menu | Ink::Clock) { 13.0 } else { 12.5 }, c);
        let t = if matches!(self, Ink::Name | Ink::Language | Ink::Clock) { t.bold() } else { t };
        if matches!(self, Ink::Number | Ink::Clock) { t.digits() } else { t }
    }
}

/// Tanda mic, kamera, dan panggilan. Hijau berarti sedang dipakai; mic yang dimatikan tanpa alas, dan tercoret merah.
fn signs(a: &App) -> Vec<Cell> {
    let Some(c) = a.part::<Calls>() else { return vec![] };
    let app = |path: &str| Mark::App(path.to_owned(), icons::get(&a.link(), live::PART, path, 32).is_some());
    let glyph = |g: &str| Mark::Glyph(g.into(), 14.0);
    c.signs().into_iter().map(|s| {
        let muted = s == Sign::Mic && c.silent();
        let marks = match s {
            Sign::Share => vec![Mark::Square],
            Sign::Call => vec![app(c.now.call.as_ref().map_or("", |w| &w.path)), Mark::Gap(5.0), glyph("\u{E778}")],
            Sign::Camera => vec![glyph("\u{E714}")],
            Sign::Mic => vec![glyph(if muted { "\u{F781}" } else { "\u{E720}" })],
        };
        let pill = match s {
            Sign::Share => Some(RED),
            Sign::Mic if muted => None,
            _ => Some(GREEN),
        };
        Cell { item: BarItem::Control, menu: None, marks, tip: c.tip(s), alarm: muted, faded: c.waits(s), sign: Some(s), pill, x: 0.0, w: 0.0 }
    }).collect()
}

/// Satu tombol di deretannya.
#[derive(Clone, PartialEq, Debug)]
struct Cell {
    item: BarItem,
    /// Menu klasik aplikasi aktif, dan urutannya di jendelanya.
    menu: Option<(usize, Entry)>,
    marks: Vec<Mark>,
    tip: String,
    alarm: bool,
    faded: bool,
    /// Tanda mic, kamera, atau panggilan, dan warna alasnya. Isi bar biasa tidak punya keduanya.
    sign: Option<Sign>,
    pill: Option<Color>,
    x: f32,
    w: f32,
}

/// Tempat deretannya di layar saat ini.
#[derive(Clone)]
pub struct Here {
    pub monitor: Monitor,
    /// Sudut kiri atas deretannya di layar, dalam piksel.
    pub left: i32,
    pub top: i32,
    pub theme: Theme,
    /// Tinggi bar, tempat panelnya turun; tidak dipakai di Dock.
    pub bar: f32,
}

pub struct Strip {
    part: &'static str,
    above: bool,
    /// Piksel tiap satuan di bar atas, yang letak isinya dibulatkan ke piksel; 0 di Dock, karena ikon di sebelahnya bergerak halus.
    pub grid: f32,
    /// Tanda mic, kamera, dan panggilan tampil di ujung kirinya.
    pub signs: bool,
    /// Lebar yang tersedia; 0 berarti tidak dibatasi.
    pub room: f32,
    items: Vec<BarItem>,
    /// Tinggi barisnya, dan tinggi tombol di tengahnya.
    tall: f32,
    button: f32,
    cells: Vec<Cell>,
    over: Option<usize>,
    down: Option<usize>,
    press: Option<(f32, f32)>,
    pulling: bool,
}

impl Strip {
    /// `part` nama fitur pemiliknya. `above` berarti panelnya muncul ke atas, untuk Dock; selain itu turun dari bar atas.
    pub fn new(part: &'static str, above: bool) -> Strip {
        Strip { part, above, grid: 0.0, signs: false, room: 0.0, items: vec![], tall: 0.0, button: 0.0, cells: vec![], over: None, down: None, press: None, pulling: false }
    }
    /// `height` tinggi untuk tombolnya, di tengah baris setinggi `tall`.
    pub fn set(&mut self, items: Vec<BarItem>, height: f32, tall: f32) {
        (self.items, self.button, self.tall) = (items, height - 4.0, tall);
    }
    pub fn set_height(&mut self, height: f32, tall: f32) {
        (self.button, self.tall) = (height - 4.0, tall);
    }
    pub fn width(&self) -> f32 {
        self.cells.last().map_or(0.0, |c| c.x + c.w)
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Menyusun isinya dari keadaan terbaru; benar bila ada yang berubah.
    pub fn arrange(&mut self, a: &mut App) -> bool {
        let mut cells = if self.signs { signs(a) } else { vec![] };
        for item in self.items.clone() {
            self.add(a, item, &mut cells);
        }
        let (g, mut x) = (a.gfx(), 0.0);
        for c in &mut cells {
            let inside: f32 = c.marks.iter().map(|m| self.measure(g, m)).sum();
            c.w = (inside + 14.0).max(if c.menu.is_some() { 0.0 } else { 30.0 });
        }
        // Yang tidak muat terpotong di kiri, tempat tanda mic dan panggilan. Jadi ikon biasa di sebelahnya yang mengalah.
        while self.room > 0.0 && cells.first().is_some_and(|c| c.sign.is_some()) && cells.iter().map(|c| c.w).sum::<f32>() > self.room {
            let Some(i) = cells.iter().position(|c| c.sign.is_none()) else { break };
            cells.remove(i);
        }
        for c in &mut cells {
            c.x = x;
            x += c.w;
        }
        if cells == self.cells {
            return false;
        }
        self.cells = cells;
        let n = self.cells.len();
        (self.over, self.down) = (self.over.filter(|i| *i < n), self.down.filter(|i| *i < n));
        true
    }

    fn add(&self, a: &mut App, item: BarItem, out: &mut Vec<Cell>) {
        let plain = |marks: Vec<Mark>, tip: String| Cell { item, menu: None, marks, tip, alarm: false, faded: false, sign: None, pill: None, x: 0.0, w: 0.0 };
        let icon = |glyph: &str, tip: String| plain(vec![Mark::Glyph(glyph.into(), 15.0)], tip);
        let number = |glyph: &str, text: Option<String>, width: f32, tip: String, alarm: bool| {
            text.map(|text| Cell { alarm, ..plain(vec![Mark::Glyph(glyph.into(), 13.0), Mark::Gap(5.0), Mark::Text(text, Ink::Number, Some(width))], tip) })
        };
        let own = t(name(item));
        if matches!(item, BarItem::Temperature | BarItem::Gpu | BarItem::Fan) {
            a.want_sensors();
        }
        let status = a.part::<Status>();
        let hardware = a.part::<Sensors>().map(|s| s.hardware().clone()).unwrap_or_default();
        let cell = match item {
            BarItem::Logo => Some(plain(vec![Mark::Logo(a.set.start_logo)], String::new())),
            BarItem::AppName => return self.add_app(a, out),
            BarItem::Search => Some(icon("\u{E721}", own)),
            BarItem::Assistant => Some(icon("\u{E8F2}", own)),
            BarItem::Notifications => Some(icon("\u{EA8F}", own)),
            BarItem::Control => Some(icon("\u{E9E9}", own)),
            BarItem::Tray => Some(icon(if self.above { "\u{E70E}" } else { "\u{E70D}" }, own)),
            BarItem::Wifi => {
                let n = status.map(|s| s.net.clone()).unwrap_or_default();
                let glyph = match (n.wifi, n.bars) {
                    (true, Some(0 | 1)) => "\u{E872}",
                    (true, Some(2)) => "\u{E873}",
                    (true, Some(3)) => "\u{E874}",
                    (true, Some(_)) => "\u{E701}",
                    _ if n.online => "\u{E839}",
                    _ => "\u{EB55}",
                };
                Some(icon(glyph, if n.online { n.name } else { t("Tidak tersambung") }))
            }
            BarItem::Bluetooth => a.bluetooth.map(|on| Cell { faded: !on, ..icon("\u{E702}", t(if on { "Bluetooth aktif" } else { "Bluetooth mati" })) }),
            BarItem::Volume => {
                let tip = a.volume.map_or_else(|| t("Tidak ada perangkat suara"), |v| f("Volume {0}%", &[&(v * 100.0).round()]));
                Some(icon(if a.muted { "\u{E74F}" } else { volume_icon(a.volume.unwrap_or(0.0)) }, tip))
            }
            BarItem::Battery => a.stats.battery.map(|p| {
                let step = (p as f32 / 10.0).round_ties_even() as u32;
                let glyph = match (a.stats.plugged, step) {
                    (true, 9) => 0xE83E,
                    (true, 10) => 0xEA93,
                    (true, n) => 0xE85A + n,
                    (false, 10) => 0xE83F,
                    (false, n) => 0xE850 + n,
                };
                let mut marks = vec![Mark::Glyph(char::from_u32(glyph).map(String::from).unwrap_or_default(), 17.0)];
                if a.set.bar_battery_percent {
                    marks.extend([Mark::Gap(5.0), Mark::Text(percent(p), Ink::Plain, None)]);
                }
                let tip = f("Baterai {0}%", &[&p]) + &if a.stats.plugged { format!("  ·  {}", t("Terhubung listrik")) } else { String::new() };
                Cell { alarm: a.stats.low(), ..plain(marks, tip) }
            }),
            // Dengan satu bahasa saja tidak ada yang perlu ditunjukkan.
            BarItem::Language if keyboards::count() > 1 => {
                let active = a.part::<Running>().map_or(0, Running::active);
                let last = self.cells.iter().find(|c| c.item == item).and_then(|c| if let Some(Mark::Text(text, ..)) = c.marks.first() { Some(text.clone()) } else { None });
                let now = keyboards::current(active).map(|k| k.short).or(last).or_else(|| keyboards::all().first().map(|k| k.short.clone()));
                now.map(|now| plain(vec![Mark::Text(now, Ink::Language, None)], own))
            }
            BarItem::Language => None,
            BarItem::Weather => {
                a.ensure_weather(false);
                a.weather.as_ref().map(|w| plain(vec![Mark::Sky(w.sky, w.day), Mark::Gap(5.0), Mark::Text(degrees(w.temp, a.set.fahrenheit), Ink::Plain, None)], own))
            }
            BarItem::Clock => {
                let now = clock::local();
                Some(plain(vec![Mark::Text(clock_text(a, now), Ink::Clock, None)], culture::day_text(now, "dddd, d MMMM yyyy")))
            }
            BarItem::Cpu => number("\u{E950}", a.stats.cpu.map(percent), 30.0, own, false),
            BarItem::Ram => number("\u{E964}", Some(percent(a.stats.ram)), 30.0, own, false),
            BarItem::Temperature => {
                let heat = hardware.temperature;
                number("\u{E9CA}", heat.map(|v| format!("{v}°")), 26.0, t("Suhu dari sensor bawaan komputer"), HardwareState::is_hot(heat))
            }
            BarItem::Gpu => {
                let all = &hardware.gpus;
                let text = all.first().map(|g| [g.load.map(percent), g.temperature.map(|v| format!("{v}°"))].into_iter().flatten().collect::<Vec<_>>().join("  "));
                number("\u{E7FC}", text, 60.0, all.iter().map(|g| g.name.clone()).collect::<Vec<_>>().join("\n"), HardwareState::is_hot(hardware.main_heat()))
            }
            BarItem::Fan => {
                let all = hardware.fans();
                let tip = all.iter().enumerate().map(|(i, rpm)| format!("{} {}: {rpm} RPM", t("Kipas"), i + 1)).collect::<Vec<_>>().join("\n");
                number("\u{E9F5}", all.iter().max().map(|rpm| format!("{rpm} RPM")), 58.0, tip, false)
            }
            BarItem::Network => {
                let speed = status.and_then(|s| s.speed);
                a.want_speed();
                number("\u{E896}", speed.map(|s| speed_text(Some(s.0))), 56.0, own, false)
            }
        };
        out.extend(cell);
    }
    /// Nama aplikasi aktif, lalu menu klasiknya.
    fn add_app(&self, a: &App, out: &mut Vec<Cell>) {
        let Some(r) = a.part::<Running>() else { return };
        let active = r.active();
        let title = if active == 0 { t("Desktop") } else { r.of(active).map(|x| x.app.name.clone()).unwrap_or_default() };
        let cell = |menu, text: String, bold| Cell { item: BarItem::AppName, menu, marks: vec![Mark::Text(text, if bold { Ink::Name } else { Ink::Menu }, None)], tip: String::new(), alarm: false, faded: false, sign: None, pill: None, x: 0.0, w: 0.0 };
        if !title.is_empty() {
            out.push(cell(None, title, true));
        }
        if active != 0 {
            let top = appmenus::top(active).into_iter().filter(|m| m.submenu != 0 && !m.separator).take(9);
            out.extend(top.enumerate().map(|(i, m)| cell(Some((i, m.clone())), m.text, false)));
        }
    }

    /// Letak tombol ke-`i`, dihitung dari sudut kiri atas deretannya.
    fn area(&self, i: usize) -> Rect {
        let c = &self.cells[i];
        rect(c.x, (self.tall - self.button) / 2.0, c.w, self.button)
    }
    fn snap(&self, v: f32) -> f32 {
        if self.grid > 0.0 { (v * self.grid).round_ties_even() / self.grid } else { v }
    }
    fn measure(&self, g: &Gfx, m: &Mark) -> f32 {
        match m {
            Mark::Glyph(_, size) => *size,
            Mark::Text(_, _, Some(w)) => *w,
            Mark::Text(text, ink, None) => {
                let w = g.measure(text, ink.style(RED), 10_000.0).0;
                self.snap(if *ink == Ink::Name { w.min(200.0) } else { w })
            }
            Mark::Gap(w) => *w,
            Mark::Logo(_) => 20.0,
            Mark::Sky(..) => 17.0,
            Mark::App(..) => 16.0,
            Mark::Square => 10.0,
        }
    }
    pub fn paint(&self, a: &App, g: &Gfx, th: &Theme, x: f32, y: f32) {
        for (i, c) in self.cells.iter().enumerate() {
            let r = self.area(i).moved(x, y);
            let share = g.alpha.get();
            if self.over == Some(i) {
                if self.down == Some(i) {
                    g.alpha.set(share * 0.7);
                }
                g.fill(r, 7.0, th.hover);
            }
            if let Some(pill) = c.pill {
                // Telepon yang ditunjuk memerah, karena menekannya mengakhiri panggilan.
                let (p, over) = (r.inset(1.5, (r.h - 22.0).max(0.0) / 2.0), self.over == Some(i) && !c.faded);
                g.fill(p, p.h / 2.0, if over && c.sign == Some(Sign::Call) { RED } else { pill }.fade(if c.faded { 0.45 } else if over { 0.85 } else { 1.0 }));
            }
            // Di atas hijau terang tulisannya hitam, di atas merah putih.
            let on = c.pill.map(|p| if p == GREEN && !(self.over == Some(i) && c.sign == Some(Sign::Call)) { BLACK } else { WHITE });
            let inside: f32 = c.marks.iter().map(|m| self.measure(g, m)).sum();
            let ink = if c.alarm { RED } else { th.fg }.fade(if c.faded { 0.45 } else { 1.0 });
            let mut at = r.x + self.snap(7.0 + (r.w - 14.0 - inside) / 2.0);
            // Isinya sejajar di tengah yang paling tinggi, dan deretannya di tengah tombolnya.
            let tall = c.marks.iter().map(|m| self.snap(height(m))).fold(0.0, f32::max);
            let top = r.y + self.snap((r.h - tall) / 2.0);
            for m in &c.marks {
                let (w, h) = (self.measure(g, m), self.snap(height(m)));
                let area = rect(at, top + self.snap((tall - h) / 2.0), w, h);
                match m {
                    // Hanya angkanya yang memerah; baterai sebaliknya, ikonnya.
                    Mark::Glyph(text, size) => g.text(text, area, Txt::icon(*size, if let Some(on) = on { on } else if c.item == BarItem::Battery || c.sign.is_some() { ink } else { th.fg.fade(if c.faded { 0.45 } else { 1.0 }) }).top()),
                    Mark::Text(text, style, _) => g.text(text, rect(area.x, area.y, w + 2.0, h), style.style(if c.item == BarItem::Battery { th.fg } else { ink }).top()),
                    Mark::Gap(_) => {}
                    Mark::Logo(logo) => {
                        let image = (*logo == StartLogo::Image).then(|| dock_icons::file(a, &a.set.start_image, 40)).flatten();
                        marks::start_logo(g, *logo, image.as_deref(), area.inset(1.0, 1.0), th.fg);
                    }
                    Mark::Sky(sky, day) => marks::weather(g, area, *sky, *day, th.light),
                    Mark::App(path, _) => match icons::get(&a.link(), live::PART, path, 32) {
                        Some(p) => g.picture(&p, area, 3.0),
                        None => g.text("\u{E717}", area.inset(1.0, 1.0), Txt::icon(14.0, on.unwrap_or(th.fg)).top()),
                    },
                    Mark::Square => g.fill(area, 2.0, on.unwrap_or(RED)),
                }
                at += w;
            }
            g.alpha.set(share);
        }
    }

    fn find(&self, (x, y): (f32, f32)) -> Option<usize> {
        (y >= 0.0 && y < self.tall).then(|| self.cells.iter().position(|c| x >= c.x && x < c.x + c.w)).flatten()
    }
    /// Letak tombolnya di layar, dalam piksel.
    fn on_screen(&self, here: &Here, i: usize) -> (i32, i32, i32, i32) {
        let (r, k) = (self.area(i), here.monitor.dpi);
        (here.left + (r.x * k) as i32, here.top + (r.y * k) as i32, (r.w * k) as i32, (r.h * k) as i32)
    }
    fn beside(&self, here: &Here, i: usize) -> Beside {
        Beside { part: self.part, monitor: here.monitor.clone(), area: self.on_screen(here, i), above: self.above, corner: false, theme: here.theme }
    }
    /// Titik tengah tombolnya dari kiri layar, tanpa skala.
    fn middle(&self, here: &Here, i: usize) -> f32 {
        let s = self.on_screen(here, i);
        (s.0 + s.2 / 2 - here.monitor.left) as f32 / here.monitor.dpi
    }

    /// Mengolah masukan di deretannya; `at` letak mouse dari sudut kiri atasnya, tanpa skala. Benar bila perlu digambar ulang.
    pub fn input(&mut self, a: &mut App, here: &Here, pane: Pane, at: (f32, f32), now: f64) -> bool {
        let found = self.find(at);
        match pane {
            Pane::Move(..) => {
                if self.pull(a, here, at, now) {
                    return true;
                }
                let over = found.filter(|i| self.down.is_none_or(|d| d == *i));
                if over == self.over {
                    return false;
                }
                self.over = over;
                match over {
                    Some(i) => a.show_tip(&self.cells[i].tip.clone(), self.beside(here, i)),
                    None => a.hide_tip(),
                }
                true
            }
            Pane::Leave => {
                a.hide_tip();
                std::mem::take(&mut self.over).is_some()
            }
            Pane::Down(..) | Pane::Double(..) => {
                a.hide_tip();
                self.over = found;
                // Klik pertama di luar panel yang terbuka hanya menutupnya.
                if a.flyout_open() {
                    a.close_flyout(true);
                    return true;
                }
                if a.close_load() {
                    return true;
                }
                (self.down, self.press) = (found, Some(at));
                true
            }
            Pane::Up(..) => {
                let (down, from) = (self.down.take(), self.press.take());
                if std::mem::take(&mut self.pulling) {
                    a.let_go_shade(at.1 - from.map_or(0.0, |f| f.1), now);
                } else if let Some(i) = down.filter(|d| Some(*d) == found) {
                    self.click(a, here, i, now);
                }
                true
            }
            Pane::Right(..) => {
                if let Some(i) = found {
                    self.menu(a, here, i);
                }
                true
            }
            Pane::Wheel(by) => {
                let Some(i) = found.filter(|i| self.cells[*i].sign.is_none()) else { return false };
                match self.cells[i].item {
                    // Roda mouse langsung mengubah volume, seperti di taskbar.
                    BarItem::Volume => a.set_volume(a.volume.unwrap_or(0.0) + if by > 0.0 { 0.02 } else { -0.02 }),
                    BarItem::Control | BarItem::Wifi | BarItem::Bluetooth if !self.above => {
                        if by > 0.0 {
                            a.close_shade(false, now);
                        } else if a.shade_page() != Some(Page::Control) {
                            a.toggle_shade(Page::Control, &here.monitor, here.bar, Some(self.middle(here, i)), now);
                        }
                    }
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }

    /// Ikonnya ditarik ke bawah seperti di ponsel: Pusat Kontrol mengikuti mouse.
    fn pull(&mut self, a: &mut App, here: &Here, at: (f32, f32), now: f64) -> bool {
        let Some(from) = self.press.filter(|_| !self.above) else { return false };
        let (dx, dy) = (at.0 - from.0, at.1 - from.1);
        if !self.pulling && (dy < 8.0 || dy < dx.abs() || a.shade_page() == Some(Page::Control)) {
            return false;
        }
        if !std::mem::replace(&mut self.pulling, true) {
            a.close_shade(false, now);
        }
        // Yang ditarik tidak ikut dihitung sebagai klik.
        self.down = None;
        let x = here.left as f32 / here.monitor.dpi - here.monitor.left as f32 / here.monitor.dpi + from.0;
        a.pull_shade(Page::Control, &here.monitor, here.bar, Some(x), dy.max(0.0), now);
        true
    }

    fn click(&mut self, a: &mut App, here: &Here, i: usize, now: f64) {
        let c = self.cells[i].clone();
        if let Some(sign) = c.sign {
            a.close_shade(false, now);
            return match sign {
                Sign::Share => a.order((live::PART, "berhenti", 0)),
                Sign::Call => a.order((live::PART, "akhiri", 0)),
                Sign::Mic => a.order((live::PART, "mic", 0)),
                Sign::Camera => a.open_flyout(self.beside(here, i), 300.0, calls::sheet),
            };
        }
        use BarItem::*;
        if !self.above && !matches!(c.item, Control | Wifi | Bluetooth | Assistant | Notifications | Clock | Weather) {
            a.close_shade(false, now);
        }
        match c.item {
            Logo | Search => a.toggle_spotlight(),
            AppName => match c.menu {
                Some((at, entry)) => {
                    let active = a.part::<Running>().map_or(0, Running::active);
                    a.open_flyout(self.beside(here, i), 280.0, move |_, s| classic(s, active, &entry, at));
                }
                None => self.window_menu(a, here, i),
            },
            Assistant => self.show(a, here, i, Page::Chat, now),
            Notifications => self.show(a, here, i, Page::Notifications, now),
            Weather => self.show(a, here, i, Page::Weather, now),
            Clock => self.show(a, here, i, Page::Calendar, now),
            Control => self.control(a, here, i, None, now),
            Wifi => self.control(a, here, i, Some(ControlModule::Wifi), now),
            Bluetooth => self.control(a, here, i, Some(ControlModule::Bluetooth), now),
            Tray => open_tray(a, self.on_screen(here, i), self.above),
            Volume => self.volume(a, here, i),
            Battery => self.battery(a, here, i),
            Language => {
                let window = a.part::<Running>().map_or(0, Running::active);
                a.open_flyout(self.beside(here, i), 260.0, move |_, s| {
                    let now = keyboards::current(window).map(|k| k.layout);
                    s.title(t("Bahasa input"));
                    for k in keyboards::all() {
                        s.item(if Some(k.layout) == now { "\u{E73E}" } else { "" }, k.name, move |_| keyboards::choose(window, k.layout));
                    }
                });
            }
            Network => self.network(a, here, i),
            Cpu | Ram | Temperature | Gpu | Fan => load::open_load(a, c.item, &here.monitor, self.on_screen(here, i), self.above, now),
        }
    }
    /// Di bar atas panelnya turun di bawah ikonnya; dari Dock halamannya dibuka di notch.
    fn show(&self, a: &mut App, here: &Here, i: usize, page: Page, now: f64) {
        if self.above {
            a.open_page(page, now);
        } else {
            a.toggle_shade(page, &here.monitor, here.bar, Some(self.middle(here, i)), now);
        }
    }
    /// `list` langsung membuka daftarnya, misalnya jaringan Wi-Fi.
    fn control(&self, a: &mut App, here: &Here, i: usize, list: Option<ControlModule>, now: f64) {
        if self.above {
            return a.open_page(Page::Control, now);
        }
        let fill = |a: &mut App| {
            a.order(("daftar", match list {
                Some(ControlModule::Wifi) => "wifi",
                Some(ControlModule::Bluetooth) => "bluetooth",
                _ => "kembali",
            }, 0));
        };
        let (open, shown) = (a.shade_page() == Some(Page::Control), a.part::<Links>().and_then(|l| l.shown));
        // Diklik dari daftar lain: isinya saja yang berganti.
        if open && shown != list {
            return fill(a);
        }
        a.toggle_shade(Page::Control, &here.monitor, here.bar, Some(self.middle(here, i)), now);
        if !open {
            fill(a);
        }
    }

    fn menu(&self, a: &mut App, here: &Here, i: usize) {
        if self.cells[i].sign.is_some() {
            return a.open_flyout(self.beside(here, i), 300.0, calls::sheet);
        }
        let (item, above, me, place) = (self.cells[i].item, self.above, self.middle(here, i), here.clone());
        a.open_flyout(self.beside(here, i), 248.0, move |_, s| {
            s.title(t(name(item)));
            let page = windows_page(item);
            if !page.is_empty() {
                s.item("\u{E713}", t("Pengaturan Windows"), move |_| apps::open(page, ""));
            }
            if item == BarItem::Clock {
                let place = place.clone();
                s.item("\u{E787}", t("Buka kalender"), move |a| {
                    let now = a.now();
                    if above { a.open_page(Page::Calendar, now) } else { a.toggle_shade(Page::Calendar, &place.monitor, place.bar, Some(me), now) }
                });
            }
            if !above {
                s.item("\u{ED1A}", t("Sembunyikan dari bar"), move |a| {
                    a.change(|s| {
                        s.bar_left.retain(|x| *x != item);
                        s.bar_right.retain(|x| *x != item);
                    });
                });
            }
            s.item("\u{E713}", t(if above { "Pengaturan Dock" } else { "Pengaturan bar atas" }), move |a| a.open_options(Some(if above { "Dock" } else { "Bar atas" })));
        });
    }

    fn network(&self, a: &mut App, here: &Here, i: usize) {
        a.open_flyout(self.beside(here, i), 272.0, |a, s| {
            s.title(t("Kecepatan internet"));
            a.soon(App::want_speed);
            let status = a.part::<Status>();
            let text = match status.filter(|s| s.net.online) {
                Some(x) => format!("{}\n\n↓  {}   {}\n↑  {}   {}", x.net.name, t("Unduh"), speed_text(x.speed.map(|s| s.0)), t("Unggah"), speed_text(x.speed.map(|s| s.1))),
                None => t("Tidak tersambung"),
            };
            s.note(text);
            s.line();
            s.item("\u{E713}", t("Pengaturan Windows"), |_| apps::open("ms-settings:network", ""));
        });
    }

    fn battery(&self, a: &mut App, here: &Here, i: usize) {
        a.open_flyout(self.beside(here, i), 286.0, |a, s| {
            let p = a.stats;
            let Some(percent) = p.battery else { return };
            s.title(f("Baterai {0}%", &[&percent]));
            s.meter(percent as f32 / 100.0, if p.low() { RED } else { crate::theme::hex(&a.set.accent) });
            s.note(format!("{}   ·   {}", t(if p.plugged { "Terhubung listrik" } else { "Memakai baterai" }), t(if p.saver { "Hemat daya aktif" } else { "Hemat daya mati" })));
            if let (false, Some(left)) = (p.plugged, p.minutes_left) {
                s.note(f("Perkiraan sisa waktu {0}", &[&format!("{} {} {} {}", left / 60, t("jam"), left % 60, t("mnt"))]));
            }
            s.line();
            s.item("\u{E713}", format!("{}  ·  {}", t("Daya"), t("Pengaturan Windows")), |_| apps::open("ms-settings:powersleep", ""));
        });
    }

    fn volume(&self, a: &mut App, here: &Here, i: usize) {
        let found: Arc<Mutex<Devices>> = Arc::default();
        #[cfg(test)]
        found.lock().unwrap().sample();
        let to = found.clone();
        a.background(outputs::outputs, move |a, (all, now)| {
            if let Ok(mut d) = to.lock() {
                (d.all, d.now) = (Some(all), now);
            }
            a.touch_flyout();
        });
        a.open_flyout(self.beside(here, i), 320.0, move |a, s| {
            s.title(t("Volume"));
            s.slider(a.volume.unwrap_or(0.0), App::set_volume);
            s.item(if a.muted { "\u{E995}" } else { "\u{E74F}" }, t(if a.muted { "Bunyikan" } else { "Senyapkan" }), |a| a.act(Act::Mute));
            s.line();
            s.title(t("Pilih perangkat suara"));
            let Ok(d) = found.lock() else { return };
            let all = d.all.as_deref().unwrap_or_default();
            s.list(204.0, |s| {
                for o in all {
                    let (on, id, found) = (o.id == d.now, o.id.clone(), found.clone());
                    let row = s.keep(if o.headset { "\u{E7F6}" } else { "\u{E7F5}" }, &o.name, move |a| choose_output(a, id.clone(), on, found.clone()));
                    if on {
                        row.on(true).hint("✓");
                    }
                }
            });
            if !d.problem.is_empty() {
                s.note(&d.problem);
            } else if d.all.is_none() {
                s.note("…");
            } else if all.is_empty() {
                s.note(t("Tidak ada perangkat suara"));
            }
            s.line();
            s.item("\u{E713}", t("Pengaturan Windows"), |_| apps::open("ms-settings:sound", ""));
        });
    }

    fn window_menu(&self, a: &mut App, here: &Here, i: usize) {
        let now = a.part::<Running>().and_then(|r| r.of(r.active()).map(|x| (r.active(), x.clone())));
        let Some((active, running)) = now else {
            return a.open_flyout(self.beside(here, i), 264.0, |_, s| {
                s.title(t("Desktop"));
                s.item("\u{E8FC}", t("Tampilkan desktop"), |_| places::toggle_desktop());
                s.item("\u{E8B7}", t("Buka File Explorer"), |_| apps::open("explorer.exe", ""));
            });
        };
        a.open_flyout(self.beside(here, i), 264.0, move |_, s| {
            let target = running.app.target.clone();
            s.title(&running.app.name);
            s.item("\u{E78B}", t("Jendela baru"), move |_| apps::open(&target, ""));
            s.line();
            let (maximized, above) = (appwindows::maximized(active), appwindows::topmost(active));
            s.item("\u{E921}", t("Perkecil"), move |_| appwindows::minimize(active));
            s.item(if maximized { "\u{E923}" } else { "\u{E922}" }, t(if maximized { "Kembalikan ukuran" } else { "Maksimalkan" }), move |_| appwindows::maximize(active));
            s.item("\u{E90C}", t("Setengah kiri"), move |_| appwindows::snap(active, true));
            s.item("\u{E90D}", t("Setengah kanan"), move |_| appwindows::snap(active, false));
            s.item(if above { "\u{E77A}" } else { "\u{E718}" }, t(if above { "Berhenti selalu di atas" } else { "Selalu di atas" }), move |_| appwindows::set_topmost(active, !above));
            if running.windows.len() > 1 {
                s.line();
                for w in running.windows.iter().take(8) {
                    let hwnd = w.hwnd;
                    s.item(if hwnd == active { "\u{E73E}" } else { "" }, &w.title, move |_| appwindows::activate(hwnd));
                }
            }
            s.line();
            s.item("\u{E8BB}", t("Tutup jendela"), move |a| {
                a.close_windows(&[active]);
            });
        });
    }
}

#[cfg(test)]
impl Strip {
    pub fn sign_at(&self, s: Sign) -> Option<(f32, f32)> {
        let i = self.cells.iter().position(|c| c.sign == Some(s))?;
        Some((self.area(i).cx(), self.area(i).cy()))
    }
    /// Titik tengah ikon ini, dihitung dari sudut kiri atas deretannya.
    pub fn middle_of(&self, item: BarItem) -> Option<(f32, f32)> {
        let i = self.cells.iter().position(|c| c.item == item && c.sign.is_none())?;
        Some((self.area(i).cx(), self.area(i).cy()))
    }
}

fn height(m: &Mark) -> f32 {
    match m {
        Mark::Glyph(_, size) => *size,
        Mark::Text(_, ink, _) => ink.style(RED).tall(),
        Mark::Gap(_) => 0.0,
        Mark::Logo(_) => 20.0,
        Mark::Sky(..) => 17.0,
        Mark::App(..) => 16.0,
        Mark::Square => 10.0,
    }
}

/// Isi menu klasik aplikasi lain; submenunya dibuka di panel yang sama.
fn classic(s: &mut Sheet, window: isize, parent: &Entry, position: usize) {
    s.title(&parent.text);
    for (i, e) in appmenus::open(window, parent.submenu, position).into_iter().enumerate() {
        if e.separator {
            s.line();
            continue;
        }
        let (enabled, keys, command) = (e.enabled, e.shortcut.clone(), e.command);
        let row = if e.submenu != 0 {
            s.sub("\u{E76C}", e.text.clone(), move |_, s| classic(s, window, &e, i))
        } else {
            s.item(if e.checked { "\u{E73E}" } else { "" }, e.text, move |a| {
                appwindows::activate(window);
                a.obeyed(appmenus::run(window, command));
            })
        };
        row.enabled(enabled).hint(keys);
    }
}

/// Perangkat suara di panel volume, selama panelnya terbuka.
#[derive(Default)]
struct Devices {
    all: Option<Vec<Output>>,
    now: String,
    busy: bool,
    problem: String,
}
fn choose_output(a: &mut App, id: String, on: bool, found: Arc<Mutex<Devices>>) {
    if on {
        return a.close_flyout(true);
    }
    let Ok(mut d) = found.lock() else { return };
    if std::mem::replace(&mut d.busy, true) {
        return;
    }
    drop(d);
    a.background(move || outputs::choose(&id), move |a, ok| {
        if ok {
            return a.close_flyout(true);
        }
        if let Ok(mut d) = found.lock() {
            (d.busy, d.problem) = (false, f("Windows menolak mengubah {0}", &[&t("Suara")]));
        }
        a.touch_flyout();
    });
}

/// Membuka panel ikon tersembunyi milik Windows di dekat ikon yang diklik.
fn open_tray(a: &mut App, area: (i32, i32, i32, i32), above: bool) {
    a.background(move || tray::open(area, above, !above), |a, ok| {
        if !ok {
            let now = a.now();
            let text = t("Windows tidak menampilkan panelnya. Tampilkan taskbar sebentar dari Pengaturan Dock.");
            a.announce(Alert { logged: false, ..Alert::new("\u{E7BA}", t("Ikon tersembunyi tidak bisa dibuka"), text) }, now);
        }
    });
}

impl App {
    /// Windows tidak mengizinkan aplikasi biasa memerintah aplikasi yang berjalan sebagai administrator; pengguna diberi tahu alasannya.
    pub fn obeyed(&mut self, obeyed: bool) -> bool {
        if !obeyed {
            let now = self.now();
            self.show_hud(Hud { warn: true, ..Hud::text("\u{E72E}", t("Aplikasi ini berjalan sebagai administrator")) }, now);
        }
        obeyed
    }
    /// Menutup jendela aplikasi lain, seperti menekan tombol silangnya.
    pub fn close_windows(&mut self, windows: &[isize]) -> bool {
        let all = windows.iter().fold(true, |all, w| (cfg!(test) || appwindows::close(*w)) && all);
        self.obeyed(all)
    }
}

#[cfg(test)]
impl Devices {
    fn sample(&mut self) {
        let o = |id: &str, name: &str, headset| Output { id: id.into(), name: name.into(), headset };
        (self.all, self.now) = (Some(vec![o("a", "Speaker", false), o("b", "Headset Bluetooth", true)]), "b".into());
    }
}
