//! Salat, Cuaca, dan pemilihan kotanya.
use crate::{
    Act,
    app::App,
    clock::{DAY, date, day_of, offset, unix_ms},
    core::{
        culture::{capital, clock, left, short_day},
        prayer,
        weather::{Sky, degrees},
    },
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t as tr},
    parts::marks,
    settings::{PrayerStyle, WorshipMode},
    theme::{Color, WHITE, rgb, rgba},
    ui::Ui,
};

pub fn prayer(a: &App, ui: &mut Ui, r: Rect) {
    let (now, off) = (unix_ms() / 1000, a.place_offset());
    let custom = a.set.worship == WorshipMode::Custom;
    if custom && a.set.custom_times.is_empty() {
        return blank(ui, rect(r.x, r.y + 6.0, r.w, r.h - 20.0), ("Jadwal ibadah masih kosong", "Isi waktunya di Pengaturan, bagian Ibadah."), "Buka Pengaturan", Act::Settings);
    }
    if !custom && a.set.place.is_none() {
        return blank(ui, rect(r.x, r.y + 6.0, r.w, r.h - 20.0), ("Pilih kota untuk jadwal salat", "Waktunya dihitung di komputer ini, tanpa internet."), "Pilih kota", Act::Part("kota", "salat", 0));
    };
    let Some(x) = a.worship() else {
        return blank(ui, rect(r.x, r.y + 6.0, r.w, r.h - 20.0), ("Jadwal tidak tersedia di lintang ini", "Waktunya dihitung di komputer ini, tanpa internet."), "Pilih kota", Act::Part("kota", "salat", 0));
    };
    let mut r = rect(r.x + 24.0, r.y + 6.0, r.w - 48.0, r.h - 20.0);
    let sky = r.cut_top(112.0);
    let hour = |t: i64| (t + off).rem_euclid(DAY) as f32 / 3600.0;
    let next = &x.times[x.next];
    let (title, rest) = (format!("{}  {}", tr(&next.name), clock(next.at + off)), next.at - now);
    if a.set.prayer_style == PrayerStyle::Ring {
        let ring = rect(sky.x + 10.0, sky.y + 3.0, 106.0, 106.0);
        ui.g.ring(ring, (now - x.before) as f32 / (next.at - x.before).max(1) as f32, ui.th.accent, ui.th.track);
        let text = if rest >= 3600 { format!("{}:{:02}", rest / 3600, rest / 60 % 60) } else { format!("{:02}:{:02}", rest / 60, rest % 60) };
        ui.text(&text, ring, ui.strong(20.0).center().digits());
        ui.text(&title, rect(ring.right() + 24.0, sky.cy() - 24.3, 400.0, 29.3), ui.strong(22.0));
        ui.text(&f("{0} lagi", &[&left(rest)]), rect(ring.right() + 24.0, sky.cy() + 7.0, 400.0, 17.3), ui.dim(13.0));
    } else {
        let at = |name: &str, other: f32| x.times.iter().find(|t| !custom && t.name == name).map_or(other, |t| hour(t.at));
        dome(ui, sky, hour(now), at("Terbit", 6.0), at("Magrib", 18.0), &x.times.iter().enumerate().filter(|(_, t)| t.alerts).map(|(i, t)| (hour(t.at), i == x.next)).collect::<Vec<_>>());
        ui.text(&title, rect(sky.x + 18.0, sky.y + 14.0, 400.0, 25.3), Txt::new(19.0, WHITE).bold());
        ui.text(&f("{0} lagi", &[&left(rest)]), rect(sky.x + 18.0, sky.y + 40.3, 400.0, 17.3), Txt::new(13.0, WHITE));
    }

    let foot = r.cut_bottom(FOOT);
    r.cut_top(10.0);
    r.cut_bottom(6.0);
    let wide = r.w / x.times.len() as f32;
    for (i, t) in x.times.iter().enumerate() {
        let c = rect(r.x + i as f32 * wide, r.y, wide, r.h);
        if i == x.next {
            ui.g.fill(c, 12.0, ui.th.soft);
        }
        ui.text(&tr(&t.name), rect(c.x, c.cy() - 20.0, wide, 16.6), ui.dim(12.5).center());
        let quiet = t.at <= now || !t.alerts;
        ui.text(&clock(t.at + off), rect(c.x, c.cy() - 1.3, wide, 21.3), Txt { color: if quiet { ui.th.dim } else { ui.th.fg }, ..ui.strong(16.0) }.center());
    }
    let day = day_of(x.times[0].at + off);
    let soon = if x.tomorrow { tr("Besok") + "  ·  " } else { String::new() };
    let text = match &a.set.place {
        Some(p) if !custom => format!("{soon}{}  ·  {}  ·  {}", p.name, tr(prayer::method_name(a.set.prayer_method)), prayer::hijri(day, a.set.hijri_correction as i64)),
        _ => soon + &tr("Jadwal kustom"),
    };
    ui.text(&text, rect(foot.x + 10.0, foot.y, foot.w - 110.0, foot.h), ui.dim(12.5));
    if !custom {
        change(ui, foot, Act::Part("kota", "salat", 0));
    }
}

/// Langit menurut jam, dengan lintasan matahari dan titik tiap waktu salat.
fn dome(ui: &Ui, r: Rect, now: f32, rise: f32, set: f32, marks: &[(f32, bool)]) {
    let near = |edge: f32| (1.0 - (now - edge).abs() / 1.1).clamp(0.0, 1.0);
    let base = if now > rise && now < set { (rgb(0x1B5AA6), rgb(0x4D92D4)) } else { (rgb(0x0C1230), rgb(0x232C5C)) };
    let k = near(rise).max(near(set));
    ui.g.fade_fill(r, 14.0, base.0.mix(rgb(0x2A2C63), k), base.1.mix(rgb(0xB8665A), k));
    let horizon = r.y + r.h * 0.76;
    let at = |t: f32| {
        let long = (set - rise).max(1.0);
        let up = if t >= rise && t <= set {
            (std::f32::consts::PI * (t - rise) / long).sin()
        } else {
            -(std::f32::consts::PI * (if t > set { t - set } else { t + 24.0 - set }) / (24.0 - long)).sin() * 0.28
        };
        (r.x + t / 24.0 * r.w, horizon - up * r.h * 0.56)
    };
    ui.g.clip(r);
    ui.g.line((r.x, horizon), (r.right(), horizon), rgba(0xFFFFFF, 0x40), 1.0);
    ui.g.curve(&(0..=96).map(|i| at(i as f32 / 4.0)).collect::<Vec<_>>(), rgba(0xFFFFFF, 0x5C), 1.5);
    for (t, next) in marks {
        let (x, y) = at(*t);
        ui.g.dot(x, y, if *next { 4.0 } else { 3.0 }, rgba(0xFFFFFF, if *next { 0xFF } else { 0xA6 }));
    }
    let (x, y) = at(now);
    let body: Color = if now >= rise && now <= set { rgb(0xFFD166) } else { rgb(0xE4E8F7) };
    ui.g.dot(x, y, 15.0, body.fade(0.22));
    ui.g.dot(x, y, 8.0, body);
    ui.g.unclip();
}

pub fn weather(a: &App, ui: &mut Ui, r: Rect) {
    let Some(w) = &a.weather else {
        let (title, note, label, act) = if a.weather_city().is_none() {
            ("Cuaca di mana?", "Pilih kota, lalu prakiraannya muncul di sini.", "Pilih kota", Act::Part("kota", "cuaca", 0))
        } else if a.weather_busy {
            ui.empty(rect(r.x, r.y + 4.0, r.w, r.h - 18.0), &tr("Mengambil cuaca"), &tr("Sebentar."), 0.0);
            return;
        } else {
            ("Cuaca belum bisa diambil", "Periksa koneksi internet, lalu coba lagi.", "Coba lagi", Act::Refresh)
        };
        return blank(ui, rect(r.x, r.y + 4.0, r.w, r.h - 18.0), (title, note), label, act);
    };
    let degrees = |t: f64| degrees(t, a.set.fahrenheit);
    let now = unix_ms() / 1000;
    let there = now + w.offset;
    let mut r = rect(r.x + 24.0, r.y + 4.0, r.w - 48.0, r.h - 18.0);
    let foot = r.cut_bottom(FOOT);
    let mut top = r.cut_top(118.2);
    let main = top.cut_left(248.0);
    marks::weather(ui.g, rect(main.x + 10.0, main.y + 2.0, 58.0, 58.0), w.sky, w.day, ui.th.light);
    ui.text(&degrees(w.temp), rect(main.x + 82.0, main.y, 166.0, 62.0), Txt::clock(58.0, 62.0, ui.th.fg));
    ui.text(&tr(w.sky.describe(w.day)), rect(main.x + 12.0, main.y + 64.0, 236.0, 20.0), ui.strong(15.0));
    ui.text(&f("Terasa {0}, kelembapan {1}%", &[&degrees(w.feels), &w.humidity]), rect(main.x + 12.0, main.y + 85.0, 236.0, 16.6), ui.dim(12.5));
    ui.text(&f("Angin {0} km/jam", &[&w.wind.round_ties_even()]), rect(main.x + 12.0, main.y + 101.6, 236.0, 16.6), ui.dim(12.5));

    let hours: Vec<_> = w.hours.iter().filter(|h| h.at > there - 3600).take(7).collect();
    let wide = top.w / 7.0;
    for (i, h) in hours.iter().enumerate() {
        let c = rect(top.x + i as f32 * wide, top.cy() - CELL / 2.0, wide, CELL);
        small(ui, c, &if i == 0 { tr("Kini") } else { clock(h.at) }, (h.sky, h.day), &degrees(h.temp), h.rain);
    }
    r.cut_top(12.0);
    r.cut_bottom(6.0);
    let days: Vec<_> = w.days.iter().filter(|d| day_of(d.at) >= day_of(there)).collect();
    let wide = r.w / days.len().max(1) as f32;
    for (i, d) in days.iter().enumerate() {
        let c = rect(r.x + i as f32 * wide + 2.0, r.y, wide - 4.0, r.h);
        ui.g.fill(c, 12.0, ui.th.soft);
        let n = day_of(d.at);
        let name = if n == day_of(there) { tr("Hari ini") } else { format!("{} {}", capital(&short_day(d.at)), date(n).2) };
        small(ui, rect(c.x, c.cy() - CELL / 2.0, c.w, CELL), &name, (d.sky, true), &format!("{}  {}", degrees(d.most), degrees(d.least)), d.rain);
    }
    let at = clock(w.at + offset());
    let name = a.weather_city().map_or("", |p| &p.name);
    let text = if now - w.at > 7200 { f("{0}  ·  data pukul {1}, belum bisa diperbarui", &[&name, &at]) } else { f("{0}  ·  Open-Meteo, pukul {1}", &[&name, &at]) };
    ui.text(&text, rect(foot.x + 12.0, foot.y, foot.w - 110.0, foot.h), ui.dim(12.5));
    change(ui, foot, Act::Part("kota", "cuaca", 0));
}

/// Tinggi baris keterangan di bawah, dan satu kolom prakiraan.
const FOOT: f32 = 24.6;
const CELL: f32 = 84.2;

/// Halaman yang belum bisa menampilkan apa-apa, dengan satu tombol untuk melanjutkan.
fn blank(ui: &mut Ui, r: Rect, (title, note): (&str, &str), label: &str, act: Act) {
    let y = ui.empty(r, &tr(title), &tr(note), 59.3);
    ui.primary_mid(r.cx(), y + 14.0, &tr(label), act);
}
fn change(ui: &mut Ui, foot: Rect, act: Act) {
    let label = tr("Ganti kota");
    let w = ui.g.width(&label, ui.plain(12.5)) + 20.0;
    ui.icon_text(rect(foot.right() - w, foot.y, w, foot.h), &label, act);
}
fn small(ui: &mut Ui, r: Rect, title: &str, (sky, day): (Sky, bool), temp: &str, rain: i64) {
    ui.text(title, rect(r.x, r.y, r.w, 16.0), ui.dim(12.0).center());
    marks::weather(ui.g, rect(r.cx() - 13.0, r.y + 21.0, 26.0, 26.0), sky, day, ui.th.light);
    let tip = tr(sky.describe(day));
    ui.tip(r, if rain >= 10 { f("{0}, kemungkinan hujan {1}", &[&tip, &format!("{rain}%")]) } else { tip }, false);
    ui.text(temp, rect(r.x, r.y + 51.0, r.w, 18.0), ui.strong(13.5).center());
    if rain >= 10 {
        ui.text(&format!("{rain}%"), rect(r.x, r.y + 69.0, r.w, 15.3), ui.dim(11.5).center());
    }
}

