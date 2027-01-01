//! Salat, Cuaca, dan pemilihan kotanya.
use crate::{
    Act, Field, FieldId, ScrollId,
    app::App,
    clock::{DAY, DAYS, date, day_of, hm, left, offset, unix_ms, weekday},
    core::{prayer, weather::degrees},
    geom::{Rect, rect},
    gfx::Txt,
    pages::{CITY, system::sky_icon},
    settings::{PrayerStyle, WorshipMode},
    theme::{Color, WHITE, rgb, rgba},
    ui::Ui,
};

pub fn prayer(a: &App, ui: &mut Ui, r: Rect) {
    let (now, off) = (unix_ms() / 1000, a.place_offset());
    let custom = a.set.worship == WorshipMode::Custom;
    if custom && a.set.custom_times.is_empty() {
        let y = ui.empty(r, "Jadwal ibadah masih kosong", "Isi waktunya di Pengaturan, bagian Ibadah.", 46.0);
        return ui.primary_button(rect(r.cx() - 75.0, y + 14.0, 150.0, 32.0), "Buka Pengaturan", Act::Settings);
    }
    if !custom && a.set.place.is_none() {
        let y = ui.empty(r, "Pilih kota untuk jadwal salat", "Waktunya dihitung di komputer ini, tanpa internet.", 46.0);
        return ui.primary_button(rect(r.cx() - 55.0, y + 14.0, 110.0, 32.0), "Pilih kota", Act::PickCity(true));
    };
    let Some(x) = a.worship() else {
        ui.empty(r, "Jadwal tidak tersedia di lintang ini", "Matahari tidak terbit atau tidak terbenam di sana hari ini.", 0.0);
        return;
    };
    let mut r = rect(r.x + 24.0, r.y + 4.0, r.w - 48.0, r.h - 18.0);
    let sky = r.cut_top(112.0);
    let hour = |t: i64| (t + off).rem_euclid(DAY) as f32 / 3600.0;
    let next = &x.times[x.next];
    let (title, rest) = (format!("{}  {}", next.name, hm(next.at + off)), next.at - now);
    if a.set.prayer_style == PrayerStyle::Ring {
        let ring = rect(sky.x + 10.0, sky.y + 3.0, 106.0, 106.0);
        ui.g.ring(ring, (now - x.before) as f32 / (next.at - x.before).max(1) as f32, ui.th.accent, ui.th.track);
        let text = if rest >= 3600 { format!("{}:{:02}", rest / 3600, rest / 60 % 60) } else { format!("{:02}:{:02}", rest / 60, rest % 60) };
        ui.text(&text, ring, ui.strong(20.0).center());
        ui.text(&title, rect(ring.right() + 24.0, sky.cy() - 24.0, 400.0, 30.0), ui.strong(22.0));
        ui.text(&format!("{} lagi", left(rest)), rect(ring.right() + 24.0, sky.cy() + 8.0, 400.0, 18.0), ui.dim(13.0));
    } else {
        let at = |name: &str, other: f32| x.times.iter().find(|t| !custom && t.name == name).map_or(other, |t| hour(t.at));
        dome(ui, sky, hour(now), at("Terbit", 6.0), at("Magrib", 18.0), &x.times.iter().enumerate().filter(|(_, t)| t.alerts).map(|(i, t)| (hour(t.at), i == x.next)).collect::<Vec<_>>());
        ui.text(&title, rect(sky.x + 18.0, sky.y + 12.0, 300.0, 26.0), Txt::new(19.0, WHITE).bold());
        ui.text(&format!("{} lagi", left(rest)), rect(sky.x + 18.0, sky.y + 38.0, 300.0, 18.0), Txt::new(13.0, WHITE));
    }

    let foot = r.cut_bottom(28.0);
    r.cut_top(10.0);
    r.cut_bottom(6.0);
    let wide = r.w / x.times.len() as f32;
    for (i, t) in x.times.iter().enumerate() {
        let c = rect(r.x + i as f32 * wide, r.y, wide, r.h);
        if i == x.next {
            ui.g.fill(c, 12.0, ui.th.soft);
        }
        ui.text(&t.name, rect(c.x, c.cy() - 20.0, wide, 18.0), ui.dim(12.5).center());
        let quiet = t.at <= now || !t.alerts;
        ui.text(&hm(t.at + off), rect(c.x, c.cy() - 1.0, wide, 22.0), Txt { color: if quiet { ui.th.dim } else { ui.th.fg }, ..ui.strong(16.0) }.center());
    }
    let day = day_of(x.times[0].at + off);
    let soon = if x.tomorrow { "Besok  ·  " } else { "" };
    let text = match &a.set.place {
        Some(p) if !custom => format!("{soon}{}  ·  {}  ·  {}", p.name, prayer::method_name(a.set.prayer_method), prayer::hijri(day, a.set.hijri_correction as i64)),
        _ => format!("{soon}Jadwal kustom"),
    };
    ui.text(&text, rect(foot.x + 10.0, foot.y, foot.w - 110.0, foot.h), ui.dim(12.5));
    if !custom {
        ui.icon_text(rect(foot.right() - 92.0, foot.y, 92.0, 28.0), "Ganti kota", Act::PickCity(true));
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
            ("Cuaca di mana?", "Pilih kota, lalu prakiraannya muncul di sini.", "Pilih kota", Act::PickCity(true))
        } else if a.weather_busy {
            ui.empty(r, "Mengambil cuaca", "Sebentar.", 0.0);
            return;
        } else {
            ("Cuaca belum bisa diambil", "Periksa koneksi internet, lalu coba lagi.", "Coba lagi", Act::Refresh)
        };
        let y = ui.empty(r, title, note, 46.0);
        return ui.primary_button(rect(r.cx() - 55.0, y + 14.0, 110.0, 32.0), label, act);
    };
    let degrees = |t: f64| degrees(t, a.set.fahrenheit);
    let now = unix_ms() / 1000;
    let there = now + w.offset;
    let mut r = rect(r.x + 24.0, r.y + 4.0, r.w - 48.0, r.h - 18.0);
    let foot = r.cut_bottom(28.0);
    let mut top = r.cut_top(118.0);
    let main = top.cut_left(248.0);
    ui.glyph(sky_icon(w.sky, w.day), rect(main.x + 10.0, main.y + 2.0, 58.0, 58.0), 42.0, ui.th.accent_text);
    ui.text(&degrees(w.temp), rect(main.x + 82.0, main.y, 160.0, 62.0), Txt { weight: 600, ..ui.plain(54.0) });
    ui.text(w.sky.name(), rect(main.x + 12.0, main.y + 62.0, 230.0, 20.0), ui.strong(15.0));
    ui.text(&format!("Terasa {}, kelembapan {}%", degrees(w.feels), w.humidity), rect(main.x + 12.0, main.y + 82.0, 236.0, 17.0), ui.dim(12.5));
    ui.text(&format!("Angin {:.0} km/jam", w.wind), rect(main.x + 12.0, main.y + 99.0, 236.0, 17.0), ui.dim(12.5));

    let hours: Vec<_> = w.hours.iter().filter(|h| h.at > there - 3600).take(7).collect();
    let wide = top.w / 7.0;
    for (i, h) in hours.iter().enumerate() {
        let c = rect(top.x + i as f32 * wide, top.y + 6.0, wide, 100.0);
        small(ui, c, &if i == 0 { "Kini".into() } else { hm(h.at) }, sky_icon(h.sky, h.day), &degrees(h.temp), h.rain);
    }
    r.cut_top(8.0);
    r.cut_bottom(6.0);
    let days: Vec<_> = w.days.iter().filter(|d| day_of(d.at) >= day_of(there)).collect();
    let wide = r.w / days.len().max(1) as f32;
    for (i, d) in days.iter().enumerate() {
        let c = rect(r.x + i as f32 * wide + 2.0, r.y, wide - 4.0, r.h);
        ui.g.fill(c, 12.0, ui.th.soft);
        let n = day_of(d.at);
        let name = if n == day_of(there) { "Hari ini".into() } else { format!("{} {}", &DAYS[weekday(n)][..3], date(n).2) };
        small(ui, rect(c.x, c.cy() - 45.0, c.w, 90.0), &name, sky_icon(d.sky, true), &format!("{}  {}", degrees(d.most), degrees(d.least)), d.rain);
    }
    let at = hm(w.at + offset());
    let name = a.weather_city().map_or("", |p| &p.name);
    let text = if now - w.at > 7200 { format!("{name}  ·  data pukul {at}, belum bisa diperbarui") } else { format!("{name}  ·  Open-Meteo, pukul {at}") };
    ui.text(&text, rect(foot.x + 12.0, foot.y, foot.w - 110.0, foot.h), ui.dim(12.5));
    ui.icon_text(rect(foot.right() - 92.0, foot.y, 92.0, 28.0), "Ganti kota", Act::PickCity(true));
}

fn small(ui: &Ui, r: Rect, title: &str, icon: &str, temp: &str, rain: i64) {
    ui.text(title, rect(r.x, r.y, r.w, 17.0), ui.dim(12.0).center());
    ui.glyph(icon, rect(r.x, r.y + 20.0, r.w, 28.0), 20.0, ui.th.fg);
    ui.text(temp, rect(r.x, r.y + 52.0, r.w, 19.0), ui.strong(13.5).center());
    if rain >= 10 {
        ui.text(&format!("{rain}%"), rect(r.x, r.y + 71.0, r.w, 16.0), ui.dim(11.5).center());
    }
}

pub fn cities(a: &App, ui: &mut Ui, r: Rect) {
    ui.icon_button(rect(24.0, CITY.y + 5.0, 34.0, 30.0), "\u{E72B}", 15.0, ui.th.fg, Act::PickCity(false), true);
    let empty = Field::default();
    let f = a.fields.get(&FieldId::City).unwrap_or(&empty);
    ui.field(CITY, FieldId::City, f, "Cari kota, misalnya: Jakarta", a.focus == Some(FieldId::City), a.caret_on(), false);
    let list = rect(CITY.x, CITY.bottom() + 8.0, CITY.w, r.bottom() - CITY.bottom() - 20.0);
    let note = match &a.cities {
        _ if a.cities_offline => "Pencarian tidak bisa dijalankan. Periksa koneksi internet.",
        None => "Nama yang diketik dikirim ke Open-Meteo untuk mencari koordinatnya.",
        Some(c) if c.is_empty() => "Kota tidak ditemukan.",
        Some(found) => {
            ui.scroll(list, ScrollId::Cities, |ui, r| {
                for (i, p) in found.iter().enumerate() {
                    let row = rect(r.x, r.y + i as f32 * 36.0, r.w - 6.0, 35.0);
                    ui.row(row, false, Act::City(i));
                    let w = ui.g.width(&p.name, ui.plain(14.0)).min(260.0);
                    ui.text(&p.name, rect(row.x + 13.0, row.y, w + 2.0, row.h), ui.plain(14.0));
                    ui.text(&p.region, rect(row.x + 27.0 + w, row.y, row.w - w - 40.0, row.h), ui.dim(13.0));
                }
                found.len() as f32 * 36.0
            });
            return;
        }
    };
    ui.text(note, rect(list.x + 13.0, list.y + 4.0, list.w - 26.0, 20.0), ui.dim(13.0));
}
