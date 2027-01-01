//! Isi setiap jenis widget, untuk halaman Hari ini dan jendela widget di desktop.
//!
//! `paint` mengisi seluruh kartu `r`; latar dan sudut kartunya digambar pemanggil. Tombol di dalamnya dicatat di `ui` seperti biasa,
//! jadi klik untuk membuka halamannya (`page_of`) dicatat pemanggil lebih dulu. Cuaca diambil lewat `App::ensure_weather`.
use super::{
    calendar::{Calendar, color as calendar_color},
    sensor::Sensors,
    today::{Power, Today},
    water::Drink,
};
use crate::{
    Act, Page,
    app::App,
    clock::{DAY, date, day_of, local, unix_ms},
    core::{
        agenda::month_days,
        hardware::HardwareState,
        culture::{big_clock, capital, clock, day_text, habits, left, plain_day, short_day},
        moon::Moon,
        tasks::{Group, Task},
        timers,
        water::volume,
        weather::{Report, Sky, degrees},
        zones,
    },
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Txt},
    lang::{f, t},
    news::{Link, News},
    settings::{Place, Shortcut, Widget, WidgetKind, WidgetSize, WorshipMode},
    theme::{Color, RED, WHITE, rgb},
    ui::Ui,
    win::{icons, media},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// Yang tampil utuh di halaman Hari ini tanpa perlu diatur dulu.
pub const FOR_NOTCH: [WidgetKind; 11] = {
    use WidgetKind::*;
    [Weather, Prayer, WorldClock, Moon, Water, Tasks, Battery, System, Timer, Date, Music]
};

pub fn name(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Overview => "Jam dan baterai",
        WidgetKind::Clock => "Jam besar",
        WidgetKind::Date => "Tanggal",
        WidgetKind::Weather => "Cuaca",
        WidgetKind::Water => "Air minum",
        WidgetKind::Prayer => "Waktu ibadah",
        WidgetKind::Music => "Musik",
        WidgetKind::Tasks => "Tugas",
        WidgetKind::Note => "Catatan",
        WidgetKind::Battery => "Baterai",
        WidgetKind::Gallery => "Galeri foto",
        WidgetKind::Calendar => "Kalender",
        WidgetKind::Timer => "Timer",
        WidgetKind::System => "Sistem",
        WidgetKind::WorldClock => "Jam dunia",
        WidgetKind::Moon => "Fase bulan",
        WidgetKind::Shortcuts => "Pintasan",
    }
}

/// Halaman notch yang dibuka saat widgetnya diklik.
pub fn page_of(kind: WidgetKind) -> Option<Page> {
    Some(match kind {
        WidgetKind::Overview => Page::Home,
        WidgetKind::Clock | WidgetKind::Timer => Page::Timer,
        WidgetKind::Date | WidgetKind::Calendar => Page::Calendar,
        WidgetKind::Weather => Page::Weather,
        WidgetKind::Water => Page::Water,
        WidgetKind::Prayer => Page::Prayer,
        WidgetKind::Music => Page::Music,
        WidgetKind::Tasks => Page::Tasks,
        WidgetKind::Battery | WidgetKind::System => Page::System,
        WidgetKind::Note | WidgetKind::Gallery | WidgetKind::WorldClock | WidgetKind::Moon | WidgetKind::Shortcuts => return None,
    })
}

/// Lebar dan tinggi kartunya; selalu pas dengan kelipatan grid, jadi yang bersebelahan berjarak sama.
#[allow(dead_code)] // untuk jendela widget di desktop
pub fn extent(size: WidgetSize) -> (f32, f32) {
    const SHORT: f32 = 168.0;
    const LONG: f32 = 344.0;
    match size {
        WidgetSize::Small => (SHORT, SHORT),
        WidgetSize::Wide => (LONG, SHORT),
        WidgetSize::Tall => (SHORT, LONG),
        WidgetSize::Large => (LONG, LONG),
    }
}

/// Ukuran yang tersedia; yang pertama adalah bawaannya.
#[allow(dead_code)] // untuk jendela widget di desktop
pub fn sizes(kind: WidgetKind) -> &'static [WidgetSize] {
    use WidgetSize::*;
    match kind {
        WidgetKind::Clock => &[Wide, Large],
        WidgetKind::Overview => &[Wide, Small],
        WidgetKind::Weather | WidgetKind::Tasks | WidgetKind::Calendar => &[Small, Wide, Large],
        WidgetKind::Note | WidgetKind::Gallery => &[Small, Wide, Tall, Large],
        _ => &[Small, Wide],
    }
}

/// Menggambar satu widget. `w` setelannya, bila ada: kota, folder foto, catatan, atau pintasannya.
pub fn paint(a: &App, ui: &mut Ui, kind: WidgetKind, size: WidgetSize, w: Option<&Widget>, r: Rect) {
    let small = size == WidgetSize::Small;
    let inner = r.inset(18.0, 16.0);
    match kind {
        WidgetKind::Overview => overview(a, ui, inner, small),
        WidgetKind::Clock => big(ui, r.inset(4.0, 4.0), size == WidgetSize::Large),
        WidgetKind::Date => today(a, ui, inner, small),
        WidgetKind::Weather => weather(a, ui, inner, size),
        WidgetKind::Water => water(a, ui, if small { r.inset(14.0, 14.0) } else { inner }, small),
        WidgetKind::Prayer => prayer(a, ui, inner, small),
        WidgetKind::Music => music(a, ui, if small { r.inset(16.0, 16.0) } else { inner }, small),
        WidgetKind::Tasks => tasks(a, ui, r, size),
        WidgetKind::Note => note(a, ui, w, rect(r.x + 14.0, r.y + 12.0, r.w - 26.0, r.h - 24.0)),
        WidgetKind::Battery => battery(a, ui, inner, small),
        WidgetKind::Gallery => gallery(a, ui, w, r),
        WidgetKind::Calendar => calendar(a, ui, r, size),
        WidgetKind::Timer => timer(a, ui, inner, small),
        WidgetKind::System => system(a, ui, inner, small),
        WidgetKind::WorldClock => world(ui, w, r, small),
        WidgetKind::Moon => moon(ui, inner, small),
        WidgetKind::Shortcuts => shortcuts(a, ui, w, r.inset(10.0, 10.0), if small { 2 } else { 4 }),
    }
}

// ---------------------------------------------------------------- perkakas

/// Satu baris teks di dalam tumpukan.
struct Row {
    text: String,
    style: Txt,
    /// Tinggi barisnya, dan jarak di atasnya.
    tall: f32,
    gap: f32,
}

fn row(text: impl Into<String>, style: Txt) -> Row {
    Row { text: text.into(), tall: style.size * 1.33, style, gap: 0.0 }
}
/// Angka besar dengan tinggi baris yang rapat.
fn digits(text: impl Into<String>, style: Txt) -> Row {
    Row { tall: (style.size * 1.08).round(), ..row(text, style) }
}
impl Row {
    fn gap(self, gap: f32) -> Row {
        Row { gap, ..self }
    }
    /// Turun baris bila tidak muat, sampai setinggi `most`.
    fn wrapped(self, ui: &Ui, w: f32, most: f32) -> Row {
        let style = self.style.wrap().top();
        Row { tall: ui.g.measure(&self.text, style, w).1.min(most), style, ..self }
    }
}
fn height(rows: &[Row]) -> f32 {
    rows.iter().map(|r| r.tall + r.gap).sum()
}
/// Menulis baris-barisnya mulai dari `y` dan mengembalikan tepi bawahnya.
fn write(ui: &Ui, x: f32, mut y: f32, w: f32, rows: &[Row]) -> f32 {
    for r in rows {
        y += r.gap;
        let area = rect(x, y, w, r.tall);
        if r.style.wrap { ui.g.paragraph(&r.text, area, r.style) } else { ui.text(&r.text, area, r.style) }
        y += r.tall;
    }
    y
}
/// Di tengah daerahnya, tegak lurus.
fn middle(ui: &Ui, r: Rect, rows: &[Row]) -> f32 {
    write(ui, r.x, r.cy() - height(rows) / 2.0, r.w, rows)
}
/// Kalimat penjelas saat belum ada isi.
fn hint(ui: &Ui, r: Rect, text: &str) {
    middle(ui, r, &[row(text, ui.dim(13.0)).wrapped(ui, r.w, r.h)]);
}
/// Jam besar; AM/PM ditulis kecil di belakangnya supaya angkanya tetap menonjol. Mengembalikan tepi kanannya.
fn time(ui: &Ui, x: f32, y: f32, at: i64, style: Txt) -> f32 {
    let ((text, half), tall) = (big_clock(at), (style.size * 1.08).round());
    let w = ui.g.width(&text, style);
    ui.text(&text, rect(x, y, w + 2.0, tall), style);
    if half.is_empty() {
        return x + w;
    }
    let small = Txt { size: (style.size * 0.36).max(10.0), ..style };
    let gap = small.size * 0.3;
    let wide = ui.g.width(&half, small);
    // Garis dasarnya sama dengan angkanya.
    ui.text(&half, rect(x + w + gap, y + (style.size - small.size) * 0.34, wide + 2.0, tall), small);
    x + w + gap + wide
}
fn time_width(ui: &Ui, at: i64, style: Txt) -> f32 {
    let (text, half) = big_clock(at);
    let small = Txt { size: (style.size * 0.36).max(10.0), ..style };
    ui.g.width(&text, style) + if half.is_empty() { 0.0 } else { small.size * 0.3 + ui.g.width(&half, small) }
}
/// Bilah tipis berisi nilai 0 sampai 1.
fn bar(ui: &Ui, r: Rect, value: f32, c: Color) {
    ui.g.fill(r, r.h / 2.0, ui.th.track);
    let w = value.clamp(0.0, 1.0) * r.w;
    if w > 0.5 {
        ui.g.fill(rect(r.x, r.y, w.max(r.h), r.h), r.h / 2.0, c);
    }
}
fn number(n: f64) -> String {
    let text = format!("{n:.2}");
    text.trim_end_matches('0').trim_end_matches('.').replace('.', &habits().decimal.to_string())
}

// ---------------------------------------------------------------- waktu

fn overview(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let (now, s) = (local(), &a.stats);
    let big = ui.strong(if small { 46.0 } else { 58.0 });
    let tall = (big.size * 1.08).round();
    let state = |small: bool| match s.battery {
        None => t("Tanpa baterai"),
        Some(p) if small => f(if s.plugged { "{0}% mengisi daya" } else { "Baterai {0}%" }, &[&p]),
        _ if s.plugged => t("mengisi"),
        _ => t("baterai"),
    };
    if small {
        time(ui, r.x - 2.0, r.y, now, big);
        write(ui, r.x, r.y + tall + 2.0, r.w, &[row(plain_day(now, "ddd, d MMM"), ui.dim(14.5)).wrapped(ui, r.w, 40.0)]);
        return ui.text(&state(true), rect(r.x, r.bottom() - 16.6, r.w, 16.6), ui.dim(12.5));
    }
    let day = [row(plain_day(now, "dddd, d MMMM"), ui.dim(14.5)).wrapped(ui, 196.0, 40.0).gap(4.0)];
    let y = r.cy() - (tall + height(&day)) / 2.0;
    time(ui, r.x - 2.0, y, now, big);
    write(ui, r.x, y + tall, 196.0, &day);
    let ring = rect(r.right() - 96.0, r.cy() - 48.0, 96.0, 96.0);
    ui.g.ring(ring, s.battery.unwrap_or(0) as f32 / 100.0, if s.low() { RED } else { ui.th.accent }, ui.th.track);
    // Keterangannya dikecilkan bila tidak muat di dalam cincin.
    let (text, style) = (state(false), ui.dim(12.5));
    let size = 12.5 * (62.0 / ui.g.width(&text, style).max(1.0)).min(1.0);
    middle(ui, ring, &[row(s.battery.map_or("–".into(), |p| format!("{p}%")), ui.strong(22.0).center()), row(text, Txt { size, ..style }.center())]);
}

/// Jam besar langsung di atas wallpaper. Bayangannya yang menjaga keterbacaan, karena warna wallpapernya bisa apa saja.
fn big(ui: &mut Ui, r: Rect, large: bool) {
    let (now, most) = (local(), if large { 150.0f32 } else { 108.0 });
    let style = Txt::new(100.0, WHITE).bold();
    let k = (r.w / time_width(ui, now, style).max(1.0)).min(most / 108.0);
    let style = Txt { size: 100.0 * k, ..style };
    let day = Txt::new(17.0, WHITE).bold().center();
    let (tall, wide) = ((style.size * 1.08).round(), time_width(ui, now, style));
    let y = r.cy() - (tall + 22.6) / 2.0;
    let text = capital(&day_text(now, "dddd, d MMMM"));
    let draw = |ui: &Ui, dx: f32, dy: f32, c: Color| {
        time(ui, r.cx() - wide / 2.0 + dx, y + dy, now, Txt { color: c, ..style });
        ui.text(&text, rect(r.x + dx, y + tall + dy, r.w, 22.6), Txt { color: c, ..day });
    };
    for (radius, share) in [(7.0f32, 0.03), (4.5, 0.05), (2.2, 0.07)] {
        for i in 0..10 {
            let (sin, cos) = (i as f32 * std::f32::consts::TAU / 10.0).sin_cos();
            draw(ui, cos * radius, sin * radius, Color { r: 0.0, g: 0.0, b: 0.0, a: share });
        }
    }
    draw(ui, 0.0, 0.0, WHITE);
}

fn today(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let now = local();
    let accent = Txt { color: ui.th.accent_text, ..ui.strong(16.0) };
    let rows = [row(capital(&plain_day(now, "dddd")), accent), digits(date(day_of(now)).2.to_string(), ui.strong(74.0)).gap(-2.0), row(capital(&day_text(now, "MMMM yyyy")), ui.dim(14.0)).gap(-2.0)];
    let y = r.cy() - height(&rows) / 2.0;
    write(ui, r.x, y, if small { r.w } else { 124.0 }, &rows[..1]);
    write(ui, r.x - 4.0, y + rows[0].tall, r.w, &rows[1..2]);
    write(ui, r.x, y + rows[0].tall + rows[1].tall - 2.0, if small { r.w } else { 124.0 }, &rows[2..]);
    if !small {
        let side = rect(r.x + 140.0, r.y, r.w - 140.0, r.h);
        let all = plans(a, now);
        let tall = plans_height(ui, &all, 3, side.w);
        write_plans(ui, rect(side.x, side.cy() - tall / 2.0, side.w, tall), &all, 3, false);
    }
}

/// Acara dan tugas hari ini yang belum lewat: judul dan jamnya.
fn plans(a: &App, now: i64) -> Vec<(String, String)> {
    let day = day_of(now);
    let mut all: Vec<(i64, String, String)> = vec![];
    if let Some(c) = a.part::<Calendar>() {
        all.extend(c.on(day).filter(|e| e.all_day || e.end > now).map(|e| if e.all_day { (0, e.title.clone(), t("Seharian")) } else { (e.start, e.title.clone(), clock(e.start)) }));
    }
    for task in a.tasks.between(day, day + 1).into_iter().filter(|t| t.done.is_none() && t.on(day)) {
        let time = task.time_on(day);
        all.push(if time.is_empty() { (0, task.title.clone(), t("Seharian")) } else { (task.when().unwrap_or(0), task.title.clone(), time) });
    }
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| (x.1, x.2)).collect()
}
fn plans_height(ui: &Ui, all: &[(String, String)], most: usize, w: f32) -> f32 {
    if all.is_empty() {
        return ui.g.measure(&t("Tidak ada acara lagi hari ini"), ui.dim(13.0).wrap(), w).1;
    }
    let n = all.len().min(most) as f32;
    n * 34.6 + (n - 1.0) * 7.0 + if all.len() > most { 22.0 } else { 0.0 }
}
/// `one_line`: jamnya di kiri judul, bukan di bawahnya.
fn write_plans(ui: &Ui, r: Rect, all: &[(String, String)], most: usize, one_line: bool) {
    if all.is_empty() {
        write(ui, r.x, r.y, r.w, &[row(t("Tidak ada acara lagi hari ini"), ui.dim(13.0)).wrapped(ui, r.w, 60.0)]);
        return;
    }
    let mut y = r.y;
    for (title, time) in all.iter().take(most) {
        if one_line {
            ui.text(time, rect(r.x, y, 74.0, 23.0), ui.dim(13.0));
            ui.text(title, rect(r.x + 74.0, y, r.w - 74.0, 23.0), ui.plain(14.0));
            y += 23.0;
        } else {
            y = write(ui, r.x, y, r.w, &[row(title, ui.plain(14.0)), row(time, ui.dim(12.0))]) + 7.0;
        }
    }
    if all.len() > most && !one_line {
        let style = ui.plain(12.0);
        ui.text(&f("{0} lainnya", &[&(all.len() - most)]), rect(r.x, y - 1.0, r.w, 16.0), Txt { color: style.color.fade(0.7), ..style });
    }
}

/// Kota bawaan jam dunia.
fn cities() -> Vec<Place> {
    [("Tokyo", 35.68, 139.69, "Asia/Tokyo"), ("Makkah", 21.42, 39.83, "Asia/Riyadh"), ("London", 51.51, -0.13, "Europe/London"), ("New York", 40.71, -74.01, "America/New_York")]
        .map(|(name, lat, lon, zone)| Place { name: name.into(), lat, lon, zone: zone.into(), elevation: 0.0, region: String::new() })
        .to_vec()
}
/// Jam di sebuah kota, dan bedanya dengan di sini.
fn there(city: &Place, unix: i64) -> (i64, String) {
    let here = zones::local(unix) - unix;
    let offset = zones::find(&city.zone).map_or(here, |z| z.offset(unix));
    let hours = (offset - here) as f64 / 3600.0;
    let day = match day_of(unix + offset) - day_of(unix + here) {
        1 => t("besok"),
        -1 => t("kemarin"),
        _ => String::new(),
    };
    let gap = if hours == 0.0 { t("sama dengan di sini") } else { f(if hours > 0.0 { "+{0} jam" } else { "{0} jam" }, &[&number(hours)]) };
    (unix + offset, if day.is_empty() { gap } else { format!("{gap}, {day}") })
}
fn world(ui: &mut Ui, w: Option<&Widget>, r: Rect, small: bool) {
    let unix = unix_ms() / 1000;
    let all = w.map(|w| w.cities.clone()).filter(|c| !c.is_empty()).unwrap_or_else(cities);
    if small {
        let r = r.inset(18.0, 16.0);
        let (at, note) = there(&all[0], unix);
        let big = ui.strong(46.0);
        let y = r.cy() - (21.3 + 58.0 + 17.3) / 2.0;
        write(ui, r.x, y, r.w, &[row(t(&all[0].name), ui.strong(16.0))]);
        time(ui, r.x - 2.0, y + 25.3, at, big);
        write(ui, r.x, y + 79.3, r.w, &[row(note, ui.dim(13.0))]);
        return;
    }
    let r = r.inset(18.0, 10.0);
    let n = all.len().min(4);
    let tall = r.h / n as f32;
    for (i, city) in all.iter().take(4).enumerate() {
        let line = rect(r.x, r.y + i as f32 * tall, r.w, tall);
        let (at, note) = there(city, unix);
        let (name, bold, big) = (t(&city.name), ui.strong(14.5), ui.strong(21.0));
        let wide = (ui.g.width(&name, bold) + 1.0).min(130.0);
        let clock = time_width(ui, at, big);
        ui.text(&name, rect(line.x, line.y, wide, line.h), bold);
        ui.text(&note, rect(line.x + wide + 10.0, line.y + 1.0, line.w - wide - 20.0 - clock, line.h), ui.dim(12.5));
        time(ui, line.right() - clock, line.cy() - 11.5, at, big);
    }
}

fn timer(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let (s, unix) = (&a.timers, unix_ms());
    let pomodoro = !s.timer.active() && s.pomodoro.clock.active();
    let watch = !s.timer.active() && !pomodoro && s.stopwatch.active();
    let clock = if pomodoro { &s.pomodoro.clock } else { &s.timer };
    let running = if watch { s.stopwatch.running() } else { clock.running() };
    let name = if pomodoro { t(s.pomodoro.phase.name()) } else { t(if watch { "Stopwatch" } else { "Timer" }) };
    let text = if watch { timers::clock(s.stopwatch.elapsed(unix)) } else { timers::countdown(if clock.active() { clock.remaining(unix) } else { clock.length }) };
    let main = rect(r.x, r.y, if small { r.w } else { 188.0 }, r.h);
    ui.text(&name, rect(main.x, main.y, main.w, 17.3), ui.dim(13.0));
    let big = digits(text.clone(), ui.strong(if text.len() > 5 { 34.0 } else { 46.0 }));
    ui.text(&text, rect(main.x - 2.0, main.cy() - 25.0, main.w + 2.0, 50.0), big.style);
    let b = rect(main.x - 2.0, main.bottom() - 30.0, 34.0, 30.0);
    ui.g.fill(b, 10.0, ui.th.soft);
    super::kit::icon(ui, b, if running { "\u{E769}" } else { "\u{E768}" }, 15.0, &t(if running { "Jeda" } else { "Mulai" }), Act::Part("hariini", "jalan", 0), true);
    super::kit::icon(ui, b.moved(40.0, 0.0), "\u{E72C}", 15.0, &t("Ulang dari awal"), Act::Part("hariini", "ulang", 0), watch || clock.active());
    if !small {
        let side = rect(r.x + 204.0, r.cy() - 53.5, r.w - 204.0, 107.0);
        for (i, minutes) in [5, 10, 25].into_iter().enumerate() {
            ui.soft_button(rect(side.x, side.y + i as f32 * 38.0, side.w, 31.0), &f("{0} menit", &[&minutes]), Act::Part("hariini", "menit", minutes), true);
        }
    }
}

// ---------------------------------------------------------------- harian

/// Ikon cuaca yang digambar sendiri, pada bidang 24 x 24.
pub fn sky(ui: &Ui, r: Rect, sky: Sky, day: bool) {
    const CLOUD: &str = "M6.8,19 A4.6,4.6 0 0 1 6.4,9.85 A6.2,6.2 0 0 1 18.2,9.2 A4.95,4.95 0 0 1 17.6,19 Z";
    const MOON: &str = "M15,3.6 A9,9 0 1 0 20.6,14.8 A7.3,7.3 0 0 1 15,3.6 Z";
    const BOLT: &str = "M13.2,13.2 L9.2,18.6 L11.9,18.6 L10.8,23.2 L15.2,17 L12.5,17 L14,13.2 Z";
    const SUN: Color = rgb(0xFFB340);
    const RAIN: Color = rgb(0x4DA3FF);
    let (g, k) = (ui.g, r.w.min(r.h) / 24.0);
    let cloud = if ui.th.light { rgb(0x9299A8) } else { rgb(0xD5D8E0) };
    let at = |x: f32, y: f32| (r.x + x * k, r.y + y * k);
    let part = |d: &str, x: f32, y: f32, scale: f32, c: Color| g.shape(d, r.x + x * k, r.y + y * k, scale * k, c);
    let sun = |x: f32, y: f32, radius: f32| {
        let c = at(x, y);
        g.dot(c.0, c.1, radius * k, SUN);
        for i in 0..8 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let (from, to) = (radius * 1.55, radius * 2.05);
            g.line(at(x + from * cos, y + from * sin), at(x + to * cos, y + to * sin), SUN, radius * 0.38 * k);
        }
    };
    let line = |a: (f32, f32), b: (f32, f32), c: Color| g.line(at(a.0, a.1), at(b.0, b.1), c, 1.7 * k);
    match sky {
        Sky::Clear if day => sun(12.0, 12.0, 4.8),
        Sky::Clear => part(MOON, 0.0, 0.0, 1.0, cloud),
        Sky::Partly => {
            if day { sun(16.4, 8.0, 3.7) } else { part(MOON, 9.5, -1.5, 0.62, cloud) }
            part(CLOUD, 0.0, 5.2, 0.82, cloud);
        }
        Sky::Cloudy => part(CLOUD, 0.0, 0.0, 1.0, cloud),
        _ => {
            part(CLOUD, 0.0, if sky == Sky::Storm { -3.4 } else { -2.6 }, 1.0, cloud);
            match sky {
                Sky::Storm => part(BOLT, 0.0, 0.0, 1.0, SUN),
                Sky::Snow => [(7.5, 19.8), (12.0, 21.6), (16.5, 19.8)].into_iter().map(|p| at(p.0, p.1)).for_each(|p| g.dot(p.0, p.1, 1.2 * k, cloud)),
                Sky::Fog => {
                    line((5.5, 19.3), (18.5, 19.3), cloud);
                    line((8.0, 22.3), (16.0, 22.3), cloud);
                }
                Sky::Drizzle => [9.5, 14.5].into_iter().for_each(|x| line((x, 19.0), (x - 0.8, 21.0), RAIN)),
                _ => [8.2, 12.6, 17.0].into_iter().for_each(|x| line((x, 18.9), (x - 1.5, 22.6), RAIN)),
            }
        }
    }
}
fn describe(sky: Sky, day: bool) -> String {
    t(if sky == Sky::Clear && !day { "Langit cerah" } else { sky.name() })
}

fn weather(a: &App, ui: &mut Ui, r: Rect, size: WidgetSize) {
    let Some(w) = &a.weather else {
        return hint(ui, r, &t(if a.weather_city().is_none() { "Klik untuk memilih kota." } else if a.weather_busy { "Mengambil cuaca" } else { "Cuaca belum bisa diambil" }));
    };
    let deg = |x: f64| degrees(x, a.set.fahrenheit);
    let place = a.weather_city().map_or(String::new(), |p| p.name.clone());
    let (big, condition) = (ui.strong(44.0), describe(w.sky, w.day));
    if size == WidgetSize::Small {
        sky(ui, rect(r.right() - 40.0, r.y, 40.0, 40.0), w.sky, w.day);
        ui.text(&deg(w.temp), rect(r.x - 2.0, r.y - 4.0, r.w - 38.0, 48.0), big);
        let rows = [row(condition, ui.strong(14.0)).wrapped(ui, r.w, 40.0), row(place, ui.dim(12.5))];
        write(ui, r.x, r.bottom() - height(&rows), r.w, &rows);
        return;
    }
    sky(ui, rect(r.x, r.y + 2.0, 40.0, 40.0), w.sky, w.day);
    let wide = ui.g.width(&deg(w.temp), big);
    ui.text(&deg(w.temp), rect(r.x + 52.0, r.y - 4.0, wide + 2.0, 48.0), big);
    let x = r.x + 52.0 + wide + 14.0;
    middle(ui, rect(x, r.y, (r.right() - x).min(170.0), 44.0), &[row(condition, ui.strong(14.0)), row(place, ui.dim(12.5))]);
    let y = hours(ui, w, r, &deg);
    if size == WidgetSize::Large {
        days(ui, w, rect(r.x, y + 12.0, r.w, r.bottom() - y - 12.0), &deg);
    }
}
/// Enam jam berikutnya; mengembalikan tepi bawahnya.
fn hours(ui: &mut Ui, w: &Report, r: Rect, deg: &dyn Fn(f64) -> String) -> f32 {
    let there = unix_ms() / 1000 + w.offset;
    for (i, h) in w.hours.iter().filter(|h| h.at > there - 3600).skip(1).take(6).enumerate() {
        let c = rect(r.x - 6.0 + i as f32 * 52.0, r.y + 50.0, 52.0, 84.3);
        ui.text(&clock(h.at), rect(c.x, c.y, c.w, 16.0), ui.dim(12.0).center());
        sky(ui, rect(c.cx() - 13.0, c.y + 21.0, 26.0, 26.0), h.sky, h.day);
        ui.text(&deg(h.temp), rect(c.x, c.y + 51.0, c.w, 18.0), ui.strong(13.5).center());
        ui.tip(c, describe(h.sky, h.day), false);
    }
    r.y + 134.3
}
fn days(ui: &Ui, w: &Report, r: Rect, deg: &dyn Fn(f64) -> String) {
    let today = day_of(unix_ms() / 1000 + w.offset);
    for (i, d) in w.days.iter().filter(|d| day_of(d.at) > today).take(5).enumerate() {
        let mut line = rect(r.x, r.y + i as f32 * 32.0, r.w, 32.0);
        ui.text(&format!("{}  {}", deg(d.most), deg(d.least)), line.cut_right(76.0), ui.strong(13.5).right());
        if d.rain >= 10 {
            ui.text(&format!("{}%", d.rain), line.cut_right(44.0), ui.dim(12.5).right());
        }
        sky(ui, line.cut_left(20.0).center(20.0, 20.0), d.sky, true);
        line.cut_left(10.0);
        ui.text(&capital(&plain_day(d.at, "dddd")), line, ui.plain(13.5));
    }
}

fn water(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let s = &a.set;
    let (total, share) = a.part::<Drink>().map_or((0, 0.0), |d| (d.total(), d.progress(s)));
    let side = if small { 108.0 } else { 124.0 };
    let ring = rect(r.x, if small { r.y } else { r.cy() - side / 2.0 }, side, side);
    ui.g.ring(ring, share, ui.th.accent, ui.th.track);
    middle(ui, ring, &[row(volume(total), ui.strong(20.0).center()), row(f("dari {0}", &[&volume(s.water_goal)]), ui.dim(12.5).center())]);
    let (add, label) = (Act::Part("air", "tambah", s.water_glass as i64), f("Tambah {0}", &[&volume(s.water_glass)]));
    if small {
        let b = rect(r.right() - 36.0, r.bottom() - 36.0, 38.0, 38.0);
        ui.g.fill(b, 10.0, ui.th.soft);
        return super::kit::icon(ui, b, "\u{E710}", 15.0, &label, add, true);
    }
    let x = r.x + 144.0;
    let left = if total >= s.water_goal { t("Target hari ini tercapai") } else { f("Kurang {0} lagi", &[&volume(s.water_goal - total)]) };
    let rows = [row(left, ui.strong(16.0)).wrapped(ui, r.right() - x, 66.0)];
    let y = write(ui, x, r.cy() - (height(&rows) + 45.0) / 2.0, r.right() - x, &rows) + 14.0;
    let end = super::kit::primary(ui, x, y, &format!("+ {}", volume(s.water_glass)), add);
    super::kit::icon(ui, rect(end + 6.0, y + 0.5, 34.0, 30.0), "\u{E7A7}", 15.0, &t("Batalkan catatan terakhir"), Act::Part("air", "batal", 0), total > 0);
}

fn prayer(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let Some(x) = a.worship() else {
        return hint(ui, r, &t(if a.set.worship == WorshipMode::Custom { "Jadwal belum diisi." } else { "Klik untuk memilih kota." }));
    };
    let (next, offset, now) = (&x.times[x.next], a.place_offset(), unix_ms() / 1000);
    let until = f("{0} lagi", &[&left(next.at - now)]);
    if small {
        let y = r.cy() - (21.3 + 58.0 + 17.3) / 2.0;
        write(ui, r.x, y, r.w, &[row(t(&next.name), ui.strong(16.0))]);
        let big = ui.strong(46.0);
        let size = 46.0 * (r.w / time_width(ui, next.at + offset, big)).min(1.0);
        time(ui, r.x - 2.0, y + 25.3, next.at + offset, Txt { size, ..big });
        write(ui, r.x, y + 79.3, r.w, &[row(until, ui.dim(13.0))]);
        return;
    }
    let y = r.cy() - (50.0 + 12.0 + 49.3) / 2.0;
    let big = ui.strong(34.0);
    let wide = time_width(ui, next.at + offset, big);
    time(ui, r.right() - wide, y + 6.0, next.at + offset, big);
    middle(ui, rect(r.x, y, r.w - wide - 10.0, 50.0), &[row(t(&next.name), ui.strong(16.0)), row(until, ui.dim(13.0))]);
    let all: Vec<_> = x.times.iter().filter(|t| t.alerts).take(6).collect();
    let cell = (r.w + 16.0) / all.len().max(1) as f32;
    for (i, at) in all.into_iter().enumerate() {
        let c = rect(r.x - 8.0 + i as f32 * cell, y + 62.0, cell, 49.3);
        if at.at == next.at {
            ui.g.fill(c, 10.0, ui.th.soft);
        }
        ui.text(&t(&at.name), rect(c.x + 2.0, c.y + 6.0, c.w - 4.0, 16.0), ui.dim(12.0).center());
        let style = ui.strong(14.5);
        let style = Txt { color: if at.at <= now { ui.th.dim } else { style.color }, ..style };
        ui.text(&clock(at.at + offset), rect(c.x, c.y + 23.0, c.w, 19.3), style.center());
    }
}

fn tasks(a: &App, ui: &mut Ui, r: Rect, size: WidgetSize) {
    let now = local();
    let mut open: Vec<&Task> = a.tasks.open().collect();
    open.sort_by_key(|t| Group::ALL.iter().position(|g| g.0 == t.group(now)));
    if size == WidgetSize::Small {
        let r = r.inset(18.0, 16.0);
        let (count, big) = (open.len().to_string(), ui.strong(44.0));
        let wide = ui.g.width(&count, big);
        ui.text(&count, rect(r.x - 1.0, r.y - 6.0, wide + 2.0, 48.0), big);
        ui.text(&t(if open.is_empty() { "semua beres" } else { "tugas" }), rect(r.x + 7.0 + wide, r.y - 1.0, r.w - wide - 7.0, 48.0), ui.dim(13.0));
        let rows: Vec<Row> = open.iter().take(3).map(|t| row(&t.title, ui.plain(13.0)).gap(3.0)).collect();
        write(ui, r.x, r.bottom() - height(&rows), r.w, &rows);
        return;
    }
    let r = rect(r.x + 18.0, r.y + 12.0, r.w - 32.0, r.h - 22.0);
    ui.text(&t("Tugas"), rect(r.x, r.y, r.w, 20.0), ui.strong(15.0));
    if open.is_empty() {
        write(ui, r.x, r.y + 30.0, r.w, &[row(t("Semua beres. Klik untuk menambah tugas."), ui.dim(13.0)).wrapped(ui, r.w, 60.0)]);
        return;
    }
    ui.text(&f("{0} belum selesai", &[&open.len()]), rect(r.x, r.y, r.w - 4.0, 20.0), ui.dim(12.5).right());
    for (i, task) in open.iter().take(if size == WidgetSize::Large { 9 } else { 3 }).enumerate() {
        let mut line = rect(r.x, r.y + 24.0 + i as f32 * 32.0, r.w, 32.0);
        ui.check(rect(line.x - 5.0, line.cy() - 14.0, 28.0, 28.0), false, Act::Done(task.id, true));
        line.cut_left(28.0);
        line.cut_right(4.0);
        let when = task.schedule(now);
        if !when.is_empty() {
            let w = (ui.g.width(&when, ui.dim(12.0)) + 1.0).min(130.0);
            ui.text(&when, line.cut_right(w), ui.dim(12.0));
            line.cut_right(10.0);
        }
        ui.text(&task.title, line, ui.plain(13.5));
    }
}

fn calendar(a: &App, ui: &mut Ui, r: Rect, size: WidgetSize) {
    let now = local();
    let all = plans(a, now);
    let head = |ui: &Ui, text: &str, x: f32, y: f32, w: f32| ui.text(text, rect(x, y, w, 20.0), ui.strong(15.0));
    let day = capital(&day_text(now, "ddd, d MMM"));
    match size {
        WidgetSize::Small => {
            let r = r.inset(18.0, 16.0);
            head(ui, &day, r.x, r.y, r.w);
            write_plans(ui, rect(r.x, r.y + 29.0, r.w, r.h - 29.0), &all, 2, false);
        }
        WidgetSize::Large => {
            let r = r.inset(18.0, 16.0);
            month(a, ui, rect(r.x, r.y, r.w, 206.0), now, 13.0);
            head(ui, &t("Hari ini"), r.x, r.y + 216.0, r.w);
            write_plans(ui, rect(r.x, r.y + 245.0, r.w, r.h - 245.0), &all, 3, true);
        }
        _ => {
            let r = rect(r.x + 18.0, r.y + 14.0, r.w - 30.0, r.h - 24.0);
            head(ui, &day, r.x, r.y, 140.0);
            write_plans(ui, rect(r.x, r.y + 29.0, 140.0, r.h - 29.0), &all, 2, false);
            month(a, ui, rect(r.x + 156.0, r.y, r.w - 156.0, r.h), now, 11.0);
        }
    }
}
/// Nama bulan dan tanggal-tanggalnya; pekan terakhir yang seluruhnya di bulan lain tidak ditulis.
fn month(a: &App, ui: &Ui, r: Rect, now: i64, size: f32) {
    let (today, own) = (day_of(now), date(day_of(now)).1);
    ui.text(&capital(&plain_day(now, "MMMM")), rect(r.x + 6.0, r.y, r.w - 6.0, 20.0), ui.strong(15.0));
    let all = month_days(today, super::calendar::first_day(&a.set));
    let weeks = if date(all[35]).1 == own { 6 } else { 5 };
    let grid = rect(r.x, r.y + 24.0, r.w, r.h - 24.0);
    let (wide, tall) = (grid.w / 7.0, grid.h / (weeks + 1) as f32);
    let cell = |i: usize, line: usize| rect(grid.x + i as f32 * wide, grid.y + line as f32 * tall, wide, tall);
    for (i, day) in all[..7].iter().enumerate() {
        ui.text(&capital(&short_day(day * DAY)), cell(i, 0), ui.faint(size - 1.0).center());
    }
    for (i, day) in all[..weeks * 7].iter().enumerate() {
        let (c, (_, m, d)) = (cell(i % 7, i / 7 + 1), date(*day));
        let style = if *day == today {
            ui.g.dot(c.cx(), c.cy(), (size + 9.0) / 2.0, ui.th.accent);
            Txt::new(size, ui.th.on_accent).bold()
        } else if m == own {
            ui.plain(size)
        } else {
            ui.faint(size)
        };
        ui.text(&d.to_string(), c, style.center());
    }
}

/// Isi catatannya; yang tidak muat memudar di bawah, bukan terpotong di tengah huruf.
fn note(a: &App, ui: &mut Ui, w: Option<&Widget>, r: Rect) {
    let text = w.and_then(|w| a.notes.find(w.note)).map_or("", |n| &n.text);
    if text.is_empty() {
        return ui.text(&t("Klik untuk menulis"), r, ui.faint(14.5).top());
    }
    let style = ui.plain(14.5).wrap().top();
    let more = ui.g.measure(text, style, r.w).1 > r.h + 2.0;
    let draw = |g: &Gfx| g.text(text, r, style);
    if more {
        ui.g.mask(r, &[(0.0, 1.0), (0.74, 1.0), (0.97, 0.0)], draw);
    } else {
        draw(ui.g);
    }
}

// ---------------------------------------------------------------- sistem dan media

fn battery(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let s = &a.stats;
    let percent = s.battery.map_or("–".into(), |p| format!("{p}%"));
    let state = t(if s.battery.is_none() { "Tanpa baterai" } else if s.plugged { "Mengisi daya" } else { "Memakai baterai" });
    if small {
        let ring = rect(r.cx() - 50.0, r.cy() - 62.7, 100.0, 100.0);
        ui.g.ring(ring, s.battery.unwrap_or(0) as f32 / 100.0, if s.low() { RED } else { ui.th.accent }, ui.th.track);
        ui.text(&percent, ring, ui.strong(24.0).center());
        return ui.text(&state, rect(r.x, ring.bottom() + 8.0, r.w, 17.3), ui.dim(13.0).center());
    }
    let rows = [digits(percent, ui.strong(46.0)), row(state, ui.dim(13.0)).wrapped(ui, 128.0, 40.0)];
    let y = r.cy() - height(&rows) / 2.0;
    write(ui, r.x - 2.0, y, 130.0, &rows[..1]);
    write(ui, r.x, y + rows[0].tall, 128.0, &rows[1..]);
    let empty = vec![];
    power_chart(ui, rect(r.x + 140.0, r.y, r.w - 140.0, r.h), a.part::<Today>().map_or(&empty, |t| t.power()), s.battery);
}
/// Garis baterai 24 jam terakhir; putus saat komputer atau HanzDeck tidak berjalan.
fn power_chart(ui: &mut Ui, r: Rect, points: &[Power], percent: Option<u8>) {
    const BREAK: i64 = 35 * 60;
    let (now, plot) = (local(), rect(r.x, r.y + 6.0, r.w, r.h - 24.0));
    for level in [0.0, 0.5, 1.0] {
        ui.g.fill(rect(plot.x, plot.y + plot.h * level, plot.w, 1.0), 0.0, ui.th.track);
    }
    ui.text(&t("24 jam lalu"), rect(r.x, r.bottom() - 15.0, r.w, 15.0), ui.dim(11.0));
    ui.text(&t("kini"), rect(r.x, r.bottom() - 15.0, r.w, 15.0), ui.dim(11.0).right());
    let mut runs: Vec<Vec<(f32, f32)>> = vec![];
    let mut last = None;
    for (at, percent) in points.iter().map(|p| (p.at, p.percent)).chain(percent.map(|p| (now, p))) {
        if last.is_none_or(|l| at - l > BREAK) {
            runs.push(vec![]);
        }
        last = Some(at);
        let x = (1.0 - (now - at) as f32 / DAY as f32).clamp(0.0, 1.0) * (plot.w - 4.0);
        if let Some(run) = runs.last_mut() {
            run.push((plot.x + x, plot.y + plot.h * (1.0 - percent as f32 / 100.0)));
        }
    }
    for run in runs.iter().filter(|r| r.len() > 1) {
        ui.g.curve(run, ui.th.accent, 2.0);
    }
    if let (Some((x, y)), true) = (runs.last().and_then(|r| r.last()), percent.is_some()) {
        ui.g.dot(*x, *y, 4.0, ui.th.accent);
    }
    ui.tip(r, t("Baterai selama HanzDeck berjalan dalam 24 jam terakhir"), false);
}

fn system(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let (s, none) = (&a.stats, Sensors::default());
    let u = a.part::<Sensors>().unwrap_or(&none);
    u.want();
    u.want_details();
    let heat = u.hardware();
    let gb = |n: f64, places: usize| format!("{n:.places$}").replace('.', &habits().decimal.to_string());
    let warm = |t: Option<i32>| (t.map_or(String::new(), |v| format!("{v}°")), HardwareState::is_hot(t));
    let disk = u.disk().map(|(used, all)| ((used / all * 100.0).round() as u8, format!("{}/{} {}", gb(used, 0), gb(all, 0), t("GB"))));
    let rows = [
        ("CPU", s.cpu, warm(heat.temperature)),
        ("GPU", heat.main().and_then(|g| g.load).map(|v| v.clamp(0, 100) as u8), warm(heat.main_heat())),
        // Di widget kecil, angkanya sendiri sudah cukup.
        ("RAM", (s.ram_total > 0.0).then_some(s.ram), (if small { String::new() } else { format!("{}/{} {}", gb(s.ram_used as f64, 1), gb(s.ram_total as f64, 0), t("GB")) }, false)),
        ("Disk", disk.as_ref().map(|d| d.0), (disk.filter(|_| !small).map_or(String::new(), |d| d.1), false)),
    ];
    const LINE: f32 = 26.0;
    let w = if small { r.w } else { 200.0 };
    let mut y = r.cy() - (rows.len() as f32 * (LINE + 8.0) - 8.0) / 2.0;
    for (name, percent, (detail, hot)) in rows {
        let wide = ui.g.width(name, ui.dim(13.0));
        ui.text(name, rect(r.x, y, wide + 2.0, 18.0), ui.dim(13.0));
        ui.text(&percent.map_or("…".into(), |p| format!("{p}%")), rect(r.x, y, w, 18.0), ui.strong(13.5).right());
        ui.text(&detail, rect(r.x + wide + 8.0, y, w - wide - 50.0, 18.0), ui.dim(12.0));
        let c = if hot || percent.is_some_and(|p| p >= 90) { RED } else { ui.th.accent };
        bar(ui, rect(r.x, y + 21.0, w, 5.0), percent.unwrap_or(0) as f32 / 100.0, c);
        y += LINE + 8.0;
    }
    if !small {
        let speed = |bytes: Option<f64>| match bytes {
            None => "…".into(),
            Some(b) if b >= 1e6 => format!("{} {}", gb(b / 1e6, 1), t("MB/s")),
            Some(b) => format!("{:.0} {}", (b / 1e3).round(), t("KB/s")),
        };
        let side = rect(r.x + 224.0, r.y, r.w - 224.0, r.h);
        middle(
            ui,
            side,
            &[
                row(t("Unduh"), ui.dim(12.5)),
                row(speed(u.network().map(|n| n.0)), ui.strong(15.0)),
                row(t("Unggah"), ui.dim(12.5)).gap(12.0),
                row(speed(u.network().map(|n| n.1)), ui.strong(15.0)),
            ],
        );
    }
}

fn music(a: &App, ui: &mut Ui, r: Rect, small: bool) {
    let Some(m) = &a.track else { return hint(ui, r, &t("Tidak ada lagu yang diputar")) };
    let side = if small { 62.0 } else { 132.0 };
    let art = rect(r.x, if small { r.y } else { r.cy() - side / 2.0 }, side, side);
    ui.g.fill(art, 12.0, ui.th.soft);
    match &a.cover {
        Some((pic, _)) => ui.g.picture(pic, art, 12.0),
        None => ui.glyph("\u{E8D6}", art, 22.0, ui.th.fg),
    }
    let play = |ui: &mut Ui, b: Rect| super::kit::icon(ui, b, if m.playing { "\u{E769}" } else { "\u{E768}" }, 15.0, &t(if m.playing { "Jeda" } else { "Putar" }), Act::Toggle, true);
    if small {
        play(ui, rect(r.right() - 34.0, r.y + 14.0, 34.0, 30.0));
        let rows = [row(&m.title, ui.strong(15.0)), row(&m.artist, ui.dim(13.0))];
        write(ui, r.x, r.bottom() - height(&rows), r.w, &rows);
        return;
    }
    let text = rect(art.right() + 18.0, r.y, r.right() - art.right() - 18.0, r.h);
    let rows = [row(&m.title, ui.strong(16.0)).wrapped(ui, text.w, 44.0), row(&m.artist, ui.dim(13.0)).gap(2.0)];
    let y = write(ui, text.x, text.cy() - (height(&rows) + 44.0) / 2.0, text.w, &rows) + 14.0;
    super::kit::icon(ui, rect(text.x - 8.0, y, 34.0, 30.0), "\u{E892}", 15.0, &t("Sebelumnya"), Act::Previous, m.can_previous);
    play(ui, rect(text.x + 30.0, y, 34.0, 30.0));
    super::kit::icon(ui, rect(text.x + 68.0, y, 34.0, 30.0), "\u{E893}", 15.0, &t("Berikutnya"), Act::Next, m.can_next);
}

fn moon(ui: &mut Ui, r: Rect, small: bool) {
    let m = Moon::at(unix_ms() / 1000);
    let lit = f("{0}% terang", &[&((m.lit() * 100.0).round_ties_even() as i64)]);
    if small {
        let rows = [row(t(m.name()), ui.strong(15.0)).wrapped(ui, r.w, 40.0).gap(9.0), row(lit, ui.dim(12.5))];
        let y = r.cy() - (76.0 + height(&rows)) / 2.0;
        moon_face(ui.g, rect(r.x, y, 76.0, 76.0), m);
        write(ui, r.x, y + 76.0, r.w, &rows);
        return;
    }
    moon_face(ui.g, rect(r.x + 2.0, r.cy() - 56.0, 112.0, 112.0), m);
    let side = rect(r.x + 132.0, r.y, r.w - 132.0, r.h);
    let days = m.days_to_full();
    let mut rows = vec![row(t(m.name()), ui.strong(20.0)).wrapped(ui, side.w, 54.0)];
    if days == 0 {
        rows.push(row(t("Purnama malam ini"), ui.dim(13.5)).gap(4.0));
    } else {
        rows.push(row(lit, ui.dim(13.5)).gap(4.0));
        rows.push(row(f("Purnama {0} hari lagi", &[&days]), ui.dim(13.5)));
    }
    middle(ui, side, &rows);
}
/// Wajah bulan. Batas terangnya setengah elips; di belahan bumi utara bulan muda terang di sisi kanan.
fn moon_face(g: &Gfx, r: Rect, m: Moon) {
    let radius = r.w.min(r.h) / 2.0 - 1.0;
    let (x, y) = (r.cx(), r.cy());
    let across = (std::f64::consts::TAU * m.0).cos() as f32 * radius;
    let (grow, over) = (m.growing(), if across < 0.0 { -across } else { 0.0 });
    let lit = if grow { rect(x - over, y - radius, over + radius, 2.0 * radius) } else { rect(x - radius, y - radius, radius + over, 2.0 * radius) };
    g.ball(x, y, radius, lit, (0.38, 0.34), [(0.0, rgb(0xFFFCF0)), (0.7, rgb(0xE8E2CF)), (1.0, rgb(0xC9C2AE))]);
    for (dx, dy, size) in [(-0.32, -0.28, 0.2), (0.24, -0.42, 0.13), (0.34, 0.12, 0.22), (-0.12, 0.34, 0.16), (-0.52, 0.2, 0.1), (0.05, -0.05, 0.09)] {
        g.dot(x + dx * radius, y + dy * radius, size * radius, Color { a: 0.14, ..rgb(0x5A5440) });
    }
    // Sisi gelapnya digambar terakhir, jadi kawahnya hanya tampak di sisi yang terang.
    let (half, edge) = (u8::from(!grow), u8::from((across > 0.0) != grow));
    let e = across.abs().max(0.01);
    g.shape(&format!("M0,{n} A{radius},{radius} 0 0 {half} 0,{radius} A{e},{radius} 0 0 {edge} 0,{n} Z", n = -radius), x, y, 1.0, rgb(0x3A3D4A));
}

fn shortcuts(a: &App, ui: &mut Ui, w: Option<&Widget>, r: Rect, across: usize) {
    let own = w.map(|w| &w.items).filter(|i| !i.is_empty()).unwrap_or(&a.set.shortcuts);
    let all: Vec<&Shortcut> = own.iter().take(across * 2).collect();
    let (wide, tall) = (r.w / across as f32, r.h / if all.len() > across { 2.0 } else { 1.0 });
    for (i, s) in all.into_iter().enumerate() {
        let b = rect(r.x + (i % across) as f32 * wide, r.y + (i / across) as f32 * tall, wide, tall);
        if ui.over(b) {
            ui.g.fill(b, 10.0, ui.th.hover);
        }
        let icon = rect(b.cx() - 15.0, b.cy() - 25.0, 30.0, 30.0);
        match &s.glyph {
            Some(glyph) => ui.glyph(glyph, icon, 22.0, ui.th.fg),
            None => {
                if let Some(p) = icons::get(&a.link(), "widget", &s.target, 64) {
                    ui.g.picture(&p, icons::inside(&p, icon), 0.0);
                }
            }
        }
        ui.text(&t(&s.name), rect(b.x + 2.0, icon.bottom() + 5.0, b.w - 4.0, 15.3), ui.plain(11.5).center());
        ui.hit(b, Act::Launch(s.target.clone()));
    }
}

// ---------------------------------------------------------------- galeri

/// Foto dari satu folder untuk satu widget. Berkasnya dicari dan dibuka di latar, berganti tiap 30 detik.
#[derive(Default)]
struct Show {
    folder: String,
    files: Option<Vec<PathBuf>>,
    index: usize,
    now: Option<Arc<Picture>>,
    before: Option<Arc<Picture>>,
    changed: Option<Instant>,
    busy: bool,
}
static SHOWS: Mutex<Option<HashMap<String, Show>>> = Mutex::new(None);
const EVERY: Duration = Duration::from_secs(30);
/// Lama satu foto memudar menjadi berikutnya.
const FADE: f32 = 0.5;

fn shows<T>(f: impl FnOnce(&mut HashMap<String, Show>) -> T) -> T {
    let mut all = SHOWS.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_default())
}
/// Foto berikutnya, misalnya saat widgetnya diklik. Salah bila foldernya belum dipilih atau tidak berisi foto.
pub fn next_photo(link: &Link, w: &Widget, pixels: u32) -> bool {
    let (id, folder) = (w.id.clone(), w.folder.clone());
    let files = shows(|all| {
        let s = all.entry(id.clone()).or_default();
        if s.folder != folder {
            *s = Show { folder: folder.clone(), ..Default::default() };
        }
        if folder.is_empty() || s.files.as_ref().is_some_and(Vec::is_empty) {
            return None;
        }
        if std::mem::replace(&mut s.busy, true) {
            return Some(None);
        }
        s.changed = Some(Instant::now());
        Some(Some((s.files.take(), s.index)))
    });
    let Some(job) = files else { return false };
    let Some((files, mut index)) = job else { return true };
    let link = link.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let files = files.unwrap_or_else(|| photos(Path::new(&folder)));
        let mut picture = None;
        // Berkas rusak dilewati.
        for _ in 0..files.len().min(8) {
            picture = std::fs::read(&files[index % files.len()]).ok().and_then(|b| media::decode(&b, pixels).ok()).map(|(w, h, px)| Arc::new(icons::picture(w, h, px)));
            index += 1;
            if picture.is_some() {
                break;
            }
        }
        shows(|all| {
            if let Some(s) = all.get_mut(&id).filter(|s| s.folder == folder) {
                (s.busy, s.index, s.changed) = (false, index, Some(Instant::now()));
                if picture.is_some() {
                    (s.before, s.now) = (s.now.take(), picture);
                }
                s.files = Some(files);
            }
        });
        link.send(News::Part("widget", Box::new(icons::Ready)));
        unsafe { CoUninitialize() };
    });
    true
}
/// Melupakan foto milik widget yang dihapus.
#[allow(dead_code)] // untuk jendela widget di desktop
/// Foto yang sedang tampil, untuk tahu kapan kartunya perlu digambar lagi.
pub fn photo_now(id: &str) -> Option<u64> {
    shows(|all| all.get(id).and_then(|s| s.now.as_ref()).map(|p| p.id))
}
/// Fotonya sedang berganti.
pub fn fading(id: &str) -> bool {
    shows(|all| all.get(id).is_some_and(|s| s.now.is_some() && s.changed.is_some_and(|c| c.elapsed().as_secs_f32() < FADE + 0.05)))
}
pub fn forget_photos(id: &str) {
    shows(|all| all.remove(id));
}
/// Paling banyak 3000 foto sampai tiga tingkat di bawah foldernya, dalam urutan acak.
fn photos(folder: &Path) -> Vec<PathBuf> {
    const TYPES: [&str; 8] = ["jpg", "jpeg", "png", "bmp", "webp", "heic", "tif", "tiff"];
    let (mut found, mut left) = (vec![], vec![(folder.to_path_buf(), 0)]);
    while let Some((at, depth)) = left.pop() {
        for e in std::fs::read_dir(at).into_iter().flatten().flatten() {
            let Ok(kind) = e.file_type() else { continue };
            let path = e.path();
            if kind.is_dir() {
                if depth < 3 {
                    left.push((path, depth + 1));
                }
            } else if path.extension().is_some_and(|x| TYPES.iter().any(|t| x.eq_ignore_ascii_case(t))) {
                found.push(path);
                if found.len() == 3000 {
                    left.clear();
                    break;
                }
            }
        }
    }
    let mut seed = unix_ms() as u64 | 1;
    for i in (1..found.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        found.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    found
}
fn gallery(a: &App, ui: &mut Ui, w: Option<&Widget>, r: Rect) {
    let Some(w) = w.filter(|w| !w.folder.is_empty()) else { return hint(ui, r.inset(18.0, 18.0), &t("Klik untuk memilih folder foto.")) };
    let (now, before, changed, empty, due) = shows(|all| {
        let s = all.entry(w.id.clone()).or_default();
        let old = s.folder != w.folder || s.changed.is_none() || s.files.as_ref().is_some_and(|f| f.len() > 1) && s.changed.is_some_and(|c| c.elapsed() > EVERY);
        (s.now.clone(), s.before.clone(), s.changed, s.files.as_ref().is_some_and(|f| f.is_empty() || s.now.is_none()), old && !s.busy)
    });
    if due && !cfg!(test) {
        // Foto tegak yang memenuhi kotak lebar perlu lebih banyak piksel.
        next_photo(&a.link(), w, (r.w.max(r.h) * a.k() * 1.35) as u32);
    }
    match now {
        Some(pic) => {
            let share = changed.map_or(1.0, |c| (c.elapsed().as_secs_f32() / FADE).min(1.0));
            if let Some(old) = before.filter(|_| share < 1.0) {
                ui.g.picture(&old, r, 22.0);
            }
            let alpha = ui.g.alpha.get();
            ui.g.alpha.set(alpha * share);
            ui.g.picture(&pic, r, 22.0);
            ui.g.alpha.set(alpha);
        }
        None if empty => hint(ui, r.inset(18.0, 18.0), &t("Tidak ada foto di folder ini.")),
        None => {}
    }
}

/// Warna kalender asal sebuah acara, atau None bila kalendernya sudah tidak ada.
pub fn source_color(a: &App, source: &str) -> Option<Color> {
    a.set.calendars.iter().find(|c| c.id == source).map(|c| calendar_color(c, a.th.light))
}

/// Semua jenis widget dalam semua ukurannya, untuk diperiksa sekaligus.
#[cfg(test)]
pub fn sheet(a: &App) -> Option<crate::gfx::Surface> {
    const K: f32 = 1.25;
    const WIDE: f32 = 1780.0;
    let mut at: Vec<(WidgetKind, WidgetSize, Rect)> = vec![];
    let (mut x, mut y, mut tall) = (12.0, 12.0, 0.0f32);
    for kind in WidgetKind::ALL {
        for size in sizes(*kind) {
            let (w, h) = extent(*size);
            if x + w + 12.0 > WIDE {
                (x, y, tall) = (12.0, y + tall + 12.0, 0.0);
            }
            at.push((*kind, *size, rect(x, y, w, h)));
            (x, tall) = (x + w + 12.0, tall.max(h));
        }
    }
    let s = crate::gfx::Surface::new((WIDE * K) as i32, ((y + tall + 12.0) * K) as i32).ok()?;
    let g = a.gfx();
    g.begin(&s).ok()?;
    g.place(K, 0.0, 0.0);
    let none = HashMap::new();
    let mut ui = Ui::new(g, a.th, None, None, &none);
    for (kind, size, r) in at {
        if kind != WidgetKind::Clock {
            g.fill(r, 22.0, a.th.surface);
        }
        let w = Widget { id: format!("{kind:?}{size:?}"), kind, size, x: 0.0, y: 0.0, monitor: String::new(), color: String::new(), note: a.notes.items.first().map_or(0, |n| n.id), folder: String::new(), cities: vec![], items: vec![] };
        paint(a, &mut ui, kind, size, Some(&w), r);
    }
    g.end().ok()?;
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::days, lang};

    #[test]
    fn beda_jam_dengan_kota_lain() {
        let _bahasa = lang::only("id");
        let city = |zone: &str| Place { name: "x".into(), lat: 0.0, lon: 0.0, zone: zone.into(), elevation: 0.0, region: String::new() };
        let unix = days(2027, 1, 1) * DAY + 3 * 3600;
        let here = zones::local(unix) - unix;
        assert_eq!(there(&city("Bulan/Kawah"), unix), (unix + here, "sama dengan di sini".into()), "zona yang tidak dikenal dianggap sama");
        let (at, note) = there(&city("Asia/Kolkata"), unix);
        assert_eq!(at, unix + 19_800);
        let gap = (19_800 - here) as f64 / 3600.0;
        assert!(gap == 0.0 || note.starts_with(&format!("{}{} jam", if gap > 0.0 { "+" } else { "" }, number(gap))), "{note}");
        assert_eq!((number(5.5), number(-12.0), number(5.75)), ("5,5".into(), "-12".into(), "5,75".into()));
    }

    #[test]
    fn daftar_widget_untuk_notch() {
        assert!(FOR_NOTCH.iter().all(|k| sizes(*k).contains(&WidgetSize::Small)));
        for kind in WidgetKind::ALL {
            assert!(!name(*kind).is_empty() && !sizes(*kind).is_empty());
        }
        let read = |list: &str| crate::settings::Settings::read(&format!(r#"{{"TodayWidgets":{list}}}"#)).unwrap().today_widgets;
        assert_eq!(read(r#"["Moon","Gallery","Moon","Water"]"#), [WidgetKind::Moon, WidgetKind::Water]);
        assert_eq!(read(r#"["Gallery","Moon"]"#), [WidgetKind::Weather, WidgetKind::Prayer]);
    }

    #[test]
    fn foto_dicari_di_subfolder_dan_berganti_urutan() {
        let folder = std::env::temp_dir().join(format!("hanzdeck-galeri-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("dalam")).unwrap();
        for name in ["a.jpg", "b.PNG", "c.txt", "dalam/d.webp"] {
            std::fs::write(folder.join(name), b"x").unwrap();
        }
        let mut found: Vec<String> = photos(&folder).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        found.sort();
        assert_eq!(found, ["a.jpg", "b.PNG", "d.webp"]);
        let _ = std::fs::remove_dir_all(folder);
        assert!(photos(Path::new("tidak/ada")).is_empty());
    }
}
