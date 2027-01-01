//! Beranda dan Sistem.
use crate::{
    Act, Page,
    app::App,
    clock,
    core::weather::degrees,
    geom::{Rect, rect},
    gfx::Txt,
    settings::Shortcut,
    theme::RED,
    ui::Ui,
};

pub fn home_height(a: &App) -> f32 {
    if a.set.home_wide { 314.0 } else { 248.0 }
}

fn shortcut(ui: &mut Ui, r: Rect, s: &Shortcut) {
    let web = crate::settings::is_web(&s.target);
    ui.tile(r, s.glyph.as_deref().unwrap_or(if web { "\u{E774}" } else { "\u{E8A7}" }), &s.name, None, Act::Launch(s.target.clone()), true);
}

pub fn home(a: &App, ui: &mut Ui, r: Rect) {
    let local = clock::local();
    let mut r = rect(r.x + 24.0, r.y, r.w - 48.0, r.h - 14.0);
    let foot = r.cut_bottom(42.0);
    let strip = if a.set.home_wide { r.cut_bottom(66.0) } else { rect(0.0, 0.0, 0.0, 0.0) };
    let time = Txt { weight: 600, ..ui.plain(58.0) };
    ui.text(&clock::hm(local), rect(r.x + 10.0, r.cy() - 44.0, 220.0, 62.0), time);
    ui.text(&clock::long_date(local), rect(r.x + 13.0, r.cy() + 20.0, 260.0, 22.0), ui.dim(15.0));

    let mut side = r.cut_right(330.0);
    if let Some(t) = &a.track {
        let cover = rect(side.x, side.cy() - 36.0, 72.0, 72.0);
        ui.g.fill(cover, 12.0, ui.th.soft);
        match &a.cover {
            Some((pic, _)) => ui.g.picture(pic, cover, 12.0),
            None => ui.glyph("\u{E8D6}", cover, 24.0, ui.th.faint),
        }
        ui.hit(cover, Act::Nav(Page::Music));
        side.cut_left(86.0);
        ui.text(&t.title, rect(side.x, side.cy() - 36.0, side.w, 21.0), ui.strong(15.0));
        ui.text(&t.artist, rect(side.x, side.cy() - 15.0, side.w, 18.0), ui.dim(13.0));
        let y = side.cy() + 7.0;
        ui.icon_button(rect(side.x - 9.0, y, 34.0, 30.0), "\u{E892}", 15.0, ui.th.fg, Act::Previous, t.can_previous);
        ui.icon_button(rect(side.x + 25.0, y, 34.0, 30.0), if t.playing { "\u{E769}" } else { "\u{E768}" }, 15.0, ui.th.fg, Act::Toggle, true);
        ui.icon_button(rect(side.x + 59.0, y, 34.0, 30.0), "\u{E893}", 15.0, ui.th.fg, Act::Next, t.can_next);
    } else {
        let n = a.set.shortcuts.len().min(if a.set.home_wide { 0 } else { 4 });
        for s in a.set.shortcuts[..n].iter().rev() {
            let b = side.cut_right(if n > 3 { 82.0 } else { 92.0 });
            shortcut(ui, rect(b.x, b.cy() - 32.0, b.w - 8.0, 64.0), s);
        }
    }
    if a.set.home_wide {
        let mut x = strip.x;
        for s in a.set.shortcuts.iter().take(7) {
            shortcut(ui, rect(x, strip.y, 86.0, 58.0), s);
            x += 94.0;
        }
    }

    // Ringkasan hari ini; tiap bagian membuka halamannya.
    let left = a.tasks.left_today(local);
    let degrees = |t: f64| degrees(t, a.set.fahrenheit);
    let mut parts = vec![(Page::Tasks, "\u{E9D5}", if left == 0 { "Tidak ada tugas hari ini".into() } else { format!("{left} tugas hari ini") })];
    if let Some(x) = a.worship() {
        let t = &x.times[x.next];
        parts.push((Page::Prayer, "\u{E823}", format!("{} {}", t.name, clock::hm(t.at + a.place_offset()))));
    }
    if let Some(w) = &a.weather {
        parts.push((Page::Weather, sky_icon(w.sky, w.day), format!("{} {}", degrees(w.temp), w.sky.name())));
    }
    ui.g.fill(foot, 12.0, ui.th.wash);
    let wide = foot.w / parts.len() as f32;
    for (i, (page, icon, text)) in parts.into_iter().enumerate() {
        let cell = rect(foot.x + wide * i as f32, foot.y, wide, foot.h).inset(2.0, 2.0);
        ui.row(cell, false, Act::Nav(page));
        let t = ui.plain(13.0);
        let w = ui.g.width(&text, t).min(cell.w - 48.0);
        let x = cell.cx() - (w + 24.0) / 2.0;
        ui.glyph(icon, rect(x, cell.y, 16.0, cell.h), 14.0, ui.th.accent_text);
        ui.text(&text, rect(x + 24.0, cell.y, w + 1.0, cell.h), t);
    }
}

pub fn sky_icon(sky: crate::core::weather::Sky, day: bool) -> &'static str {
    use crate::core::weather::Sky::*;
    match sky {
        Clear if day => "\u{E706}",
        Clear => "\u{E708}",
        Drizzle | Rain | Storm => "\u{EB42}",
        Snow => "\u{E9CA}",
        _ => "\u{E753}",
    }
}

/// Satu baris lebih tinggi bila putaran kipasnya terbaca.
pub fn height(a: &App) -> f32 {
    if a.part::<crate::parts::sensor::Sensors>().is_some_and(|s| s.hardware().fan_rpm().is_some()) { 236.0 } else { 214.0 }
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
        let ring = rect(cell.cx() - 37.0, cell.y, 74.0, 74.0);
        ui.g.ring(ring, percent.unwrap_or(0) as f32 / 100.0, if alarm { RED } else { ui.th.accent }, ui.th.track);
        ui.text(&percent.map_or("–".into(), |p| format!("{p}%")), ring, ui.strong(18.0).center());
        ui.text(&name, rect(cell.x, cell.y + 83.0, wide, 17.0), ui.strong(13.0).center());
        ui.text(&detail, rect(cell.x, cell.y + 102.0, wide, 16.0), Txt { color: if alarm { RED } else { ui.th.dim }, ..ui.dim(12.0) }.center());
    }
}
