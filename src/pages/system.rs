//! Beranda dan Sistem.
use crate::{
    Act, Page,
    app::App,
    clock,
    core::media::Track,
    geom::{Rect, rect},
    gfx::{Picture, Txt},
    lang::t,
    parts::shelf::Shelf,
    settings::{self, Shortcut},
    theme::RED,
    ui::Ui,
    win::icons,
};

/// Baris bawah pada isi ringkas: salinan terakhir, dan pintasan kecil bila tempatnya sedang dipakai lagu.
fn has_foot(a: &App) -> bool {
    !a.set.home_wide && (a.set.clipboard_enabled || a.track.is_some())
}
pub fn home_height(a: &App) -> f32 {
    if !a.set.home_wide {
        return if has_foot(a) { 248.0 } else { 208.0 };
    }
    let strip = if a.set.shortcuts.is_empty() { 0.0 } else { 62.0 };
    strip + if a.track.is_some() { 236.0 } else { 208.0 }
}

/// Lihat `pages::spare`.
pub fn home_spare(a: &App) -> f32 {
    if has_foot(a) { 8.0 } else { 0.0 }
}

/// Ikon asli aplikasi atau berkasnya; None untuk pintasan yang sudah punya gambar sendiri dan alamat web.
fn own_icon(a: &App, s: &Shortcut) -> Option<std::sync::Arc<Picture>> {
    if s.glyph.is_some() || settings::is_web(&s.target) { None } else { icons::get(&a.link(), "beranda", &s.target, 64) }
}
fn glyph(s: &Shortcut) -> &str {
    s.glyph.as_deref().unwrap_or(if settings::is_web(&s.target) { "\u{E774}" } else { "\u{E8A7}" })
}
/// Lebar dan tinggi satu pintasan: ikon di atas namanya.
const TILE: (f32, f32) = (78.0, 68.0);
fn shortcut(a: &App, ui: &mut Ui, x: f32, y: f32, s: &Shortcut) {
    let r = rect(x, y, TILE.0, TILE.1);
    let fg = ui.th.fg.fade(ui.press(r, Act::Launch(s.target.clone())));
    if s.glyph.is_none() {
        ui.tip(r, s.target.replace(crate::win::apps::FOLDER, ""), false);
    }
    match own_icon(a, s) {
        Some(p) => ui.g.picture(&p, icons::inside(&p, rect(r.cx() - 13.0, r.y + 10.0, 26.0, 26.0)), 0.0),
        None => ui.glyph(glyph(s), rect(r.x, r.y + 10.0, r.w, 21.0), 21.0, fg),
    }
    ui.text(&t(&s.name), rect(r.x + 4.0, r.y + 42.0, r.w - 8.0, 16.0), Txt::new(12.0, fg).center());
}

pub fn home(a: &App, ui: &mut Ui, r: Rect) {
    let local = clock::local();
    let (wide, song) = (a.set.home_wide, a.track.as_ref());
    let mut r = rect(r.x + 34.0, r.y, r.w - 58.0, r.h - 12.0);
    if has_foot(a) {
        let row = r.cut_bottom(44.0);
        foot(a, ui, rect(row.x - 12.0, row.y, row.w + 14.0, 42.0));
    } else if wide && !a.set.shortcuts.is_empty() {
        let row = r.cut_bottom(68.0);
        let n = a.set.shortcuts.len().min(9);
        let step = ((row.w + 24.0) / n as f32).min(TILE.0);
        for (i, s) in a.set.shortcuts.iter().take(n).enumerate() {
            shortcut(a, ui, row.x - 12.0 + step * i as f32, row.y, s);
        }
    }
    let (time, date) = (clock::hm(local), clock::long_date(local));
    let big = Txt::clock(58.0, 62.0, ui.th.fg);
    let w = ui.g.width(&time, big).max(ui.g.width(&date, ui.dim(15.0)) + 3.0);
    ui.text(&time, rect(r.x, r.cy() - 43.0, w + 1.0, 62.0), big);
    ui.text(&date, rect(r.x + 3.0, r.cy() + 23.0, w, 20.0), ui.dim(15.0));
    r.cut_left(w + 28.0);

    if wide {
        let w = r.w.min(400.0);
        clips(a, ui, rect(r.x + (r.w - w) / 2.0, r.y, w, r.h));
    } else if let Some(t) = song {
        // Rata kanan menurut lebar isinya.
        let most = r.w.min(320.0) - 86.0;
        let w = 86.0 + ui.g.fitted(&t.title, ui.strong(15.0), most).max(ui.g.fitted(&t.artist, ui.dim(13.0), most)).max(93.0);
        player(a, ui, t, rect(r.right() - w, r.cy() - 36.0, w, 72.0));
    } else {
        for s in a.set.shortcuts.iter().take(4).rev() {
            let b = r.cut_right(TILE.0);
            shortcut(a, ui, b.x, b.cy() - TILE.1 / 2.0, s);
        }
    }
}

fn player(a: &App, ui: &mut Ui, song: &Track, mut r: Rect) {
    let cover = r.cut_left(72.0);
    ui.g.fill(cover, 12.0, ui.th.soft);
    match &a.cover {
        Some((pic, _)) => ui.g.picture(pic, cover, 12.0),
        None => ui.glyph("\u{E8D6}", cover, 24.0, ui.th.faint),
    }
    ui.hit(cover, Act::Nav(Page::Music));
    r.cut_left(14.0);
    ui.text(&song.title, rect(r.x, r.y + 0.9, r.w, 20.0), ui.strong(15.0));
    ui.text(&song.artist, rect(r.x, r.y + 20.9, r.w, 17.3), ui.dim(13.0));
    let (y, fg) = (r.y + 41.1, ui.th.fg);
    ui.icon_button(rect(r.x - 9.0, y, 34.0, 30.0), "\u{E892}", 15.0, fg, &t("Lagu sebelumnya"), Act::Previous, song.can_previous);
    ui.icon_button(rect(r.x + 25.0, y, 34.0, 30.0), if song.playing { "\u{E769}" } else { "\u{E768}" }, 15.0, fg, &t(if song.playing { "Jeda" } else { "Putar" }), Act::Toggle, true);
    ui.icon_button(rect(r.x + 59.0, y, 34.0, 30.0), "\u{E893}", 15.0, fg, &t("Lagu berikutnya"), Act::Next, song.can_next);
}

/// Isi lengkap: yang terakhir disalin. Saat ada lagu, salinannya pindah ke bawah lagu itu dan cukup dua.
fn clips(a: &App, ui: &mut Ui, r: Rect) {
    const ROW: f32 = 38.0;
    let Some(shelf) = a.part::<Shelf>() else { return };
    let all: Vec<_> = shelf.history.items.iter().take(if a.track.is_some() { 2 } else { 3 }).collect();
    let nothing = (t("Teks yang Anda salin akan muncul di sini."), Txt { color: ui.th.faint, ..ui.dim(13.0) }.wrap().top());
    let below = if all.is_empty() { 6.0 + ui.g.measure(&nothing.0, nothing.1, r.w).1 } else { all.len() as f32 * ROW };
    let mut r = rect(r.x, r.cy() - (if a.track.is_some() { 80.0 } else { 22.0 } + below) / 2.0, r.w, r.h);
    match &a.track {
        Some(song) => player(a, ui, song, Rect { h: 72.0, ..r.cut_top(80.0) }),
        None => ui.text(&t("Terakhir disalin"), rect(r.x, r.cut_top(22.0).y, r.w, 17.3), ui.dim(13.0)),
    }
    for c in &all {
        let row = r.cut_top(ROW);
        shelf.paint_clip(ui, c, rect(row.x - 10.0, row.y, row.w + 10.0, ROW), true);
    }
    if all.is_empty() {
        ui.text(&nothing.0, rect(r.x, r.y + 6.0, r.w, 60.0), nothing.1);
    }
}

fn foot(a: &App, ui: &mut Ui, r: Rect) {
    ui.g.fill(r, 12.0, ui.th.wash);
    let mut r = r.inset(2.0, 2.0);
    if a.track.is_some() {
        r.cut_right(4.0);
        for s in a.set.shortcuts.iter().take(4).rev() {
            let (b, icon, fg) = (r.cut_right(36.0).center(36.0, 34.0), own_icon(a, s), ui.th.fg);
            ui.icon_button(b, if icon.is_some() { "" } else { glyph(s) }, 15.0, fg, &t(&s.name), Act::Launch(s.target.clone()), true);
            if let Some(p) = icon {
                ui.g.picture(&p, icons::inside(&p, b.center(18.0, 18.0)), 0.0);
            }
        }
        r.cut_right(6.0);
    }
    r.cut_left(13.0);
    ui.glyph("\u{E8C8}", r.cut_left(13.0), 13.0, ui.th.faint);
    match a.part::<Shelf>().and_then(|s| Some((s, s.history.items.first()?))) {
        Some((shelf, clip)) => shelf.paint_clip(ui, clip, r, true),
        None => ui.text(&t("Teks yang Anda salin akan muncul di sini."), rect(r.x + 10.0, r.y, r.w - 10.0, r.h), Txt { color: ui.th.faint, ..ui.dim(13.0) }),
    }
}

pub fn has_fans(a: &App) -> bool {
    a.part::<crate::parts::sensor::Sensors>().is_some_and(|s| s.hardware().fan_rpm().is_some())
}
/// Satu baris lebih tinggi bila putaran kipasnya terbaca.
pub fn height(a: &App) -> f32 {
    if has_fans(a) { 236.0 } else { 214.0 }
}

/// Beban dan suhu prosesor, kartu grafis, memori, dan baterai.
pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    use crate::{
        core::hardware::{HardwareState, degrees, grouped, joined, number},
        lang::t,
        parts::sensor::{MOST_GPUS, Sensors},
    };
    let Some(sensors) = a.part::<Sensors>() else { return };
    sensors.want();
    let (s, h, gb) = (&a.stats, sensors.hardware(), t("GB"));
    let detail = |heat, rest: Option<String>| joined([degrees(heat), rest]);
    let mut dials = vec![(s.cpu.map(i32::from), "CPU".to_owned(), detail(h.temperature, h.cpu_ghz.map(|g| format!("{} GHz", number(g, 1)))), HardwareState::is_hot(h.temperature))];
    for g in h.gpus.iter().take(MOST_GPUS) {
        dials.push((g.load, g.short_name(), detail(g.temperature, g.memory_gb.map(|m| format!("{} {gb}", number(m, 1)))), HardwareState::is_hot(g.temperature)));
    }
    dials.push((Some(s.ram as i32), "RAM".into(), format!("{}/{} {gb}", number(s.ram_used as f64, 1), number(s.ram_total as f64, 0)), false));
    if let Some(b) = s.battery {
        dials.push((Some(b as i32), t("Baterai"), t(if s.plugged { "Mengisi daya" } else { "Memakai baterai" }), s.low()));
    }

    let mut body = rect(r.x + 22.0, r.y, r.w - 44.0, r.h - 14.0);
    let fans = h.fans();
    if !fans.is_empty() {
        let all: Vec<String> = fans.iter().map(|rpm| format!("{} RPM", grouped(*rpm))).collect();
        ui.text(&format!("{}  {}", t("Kipas"), all.join("  ·  ")), body.cut_bottom(17.0), ui.dim(13.0).center());
        body.cut_bottom(4.0);
    }
    let (wide, top) = (body.w / dials.len() as f32, body.cy() - 59.0);
    for (i, (percent, name, detail, alarm)) in dials.into_iter().enumerate() {
        let cell = rect(body.x + wide * i as f32, top, wide, 118.0);
        if let Some(g) = i.checked_sub(1).and_then(|i| h.gpus.iter().take(MOST_GPUS).nth(i)) {
            ui.tip(cell, &g.name, false);
        }
        let ring = rect(cell.cx() - 37.0, cell.y, 74.0, 74.0);
        ui.g.ring(ring, percent.unwrap_or(0) as f32 / 100.0, if alarm { RED } else { ui.th.accent }, ui.th.track);
        ui.text(&percent.map_or("–".into(), |p| format!("{p}%")), ring, ui.strong(18.0).center());
        ui.text(&name, rect(cell.x, cell.y + 83.0, wide, 17.0), ui.strong(13.0).center());
        ui.text(&detail, rect(cell.x, cell.y + 102.0, wide, 16.0), Txt { color: if alarm { RED } else { ui.th.dim }, ..ui.dim(12.0) }.center());
    }
}
