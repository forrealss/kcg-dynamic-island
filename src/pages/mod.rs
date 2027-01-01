//! Halaman di dalam notch. Masing-masing hanya membaca keadaan aplikasi dan mencatat perintah lewat klik.
use crate::{
    Act, Page,
    app::{Alert, App, HEADER},
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
    notch::PANEL_WIDTH,
    settings::AlertStyle,
    theme::ORANGE,
    ui::Ui,
};

pub mod control;
mod daily;
mod music;
mod sky;
mod system;
mod timer;

/// Letak kolom ketik, dipakai juga untuk menaruh kursor.
pub const TASK: Rect = rect(24.0, HEADER + 6.0, 652.0, 42.0);
pub const NOTE: Rect = rect(238.0, HEADER + 6.0, 438.0, 238.0);
pub const CITY: Rect = rect(68.0, HEADER + 4.0, 608.0, 40.0);

pub fn height(a: &App) -> f32 {
    if a.city && matches!(a.page, Page::Prayer | Page::Weather) {
        return 320.0;
    }
    match a.page {
        Page::Home => system::home_height(a),
        Page::Control => control::height(a),
        Page::Music => music::height(a),
        Page::Timer => 270.0,
        Page::Tasks => daily::tasks_height(a),
        Page::Notes => if a.notes.items.is_empty() { 232.0 } else { 344.0 },
        Page::Prayer => if a.worship().is_some() { 296.0 } else { 208.0 },
        Page::Weather => if a.weather.is_some() { 328.0 } else { 208.0 },
        Page::System => 214.0,
    }
}

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    if a.city && matches!(a.page, Page::Prayer | Page::Weather) {
        return sky::cities(a, ui, r);
    }
    match a.page {
        Page::Home => system::home(a, ui, r),
        Page::Control => control::paint(a, ui, r),
        Page::Music => music::paint(a, ui, r),
        Page::Timer => timer::paint(a, ui, r),
        Page::Tasks => daily::tasks(a, ui, r),
        Page::Notes => daily::notes(a, ui, r),
        Page::Prayer => sky::prayer(a, ui, r),
        Page::Weather => sky::weather(a, ui, r),
        Page::System => system::paint(a, ui, r),
    }
}

/// Baris navigasi: ikon tiap halaman, dengan nama pada yang sedang dibuka.
pub fn header(a: &App, ui: &mut Ui) {
    let mut row = rect(20.0, 15.0, PANEL_WIDTH - 40.0, 30.0);
    let gear = row.cut_right(34.0);
    let pin = row.cut_right(34.0);
    let show = !a.set.nav_on_hover || ui.over(rect(0.0, 0.0, PANEL_WIDTH, HEADER));
    if !show {
        let name = Page::NAV.iter().find(|n| n.0 == a.page).map_or("", |n| n.1);
        return ui.text(name, rect(32.0, 15.0, 400.0, 30.0), ui.strong(17.0));
    }
    ui.icon_button(gear, "\u{E713}", 15.0, ui.th.fg, Act::Settings, true);
    let pinned = a.pinned();
    ui.icon_button(pin, if pinned { "\u{E77A}" } else { "\u{E718}" }, 15.0, if pinned { ui.th.accent_text } else { ui.th.fg }, Act::Pin, true);

    let mut x = row.x;
    for (page, name, icon) in a.set.pages.iter().filter_map(|p| Page::NAV.into_iter().find(|n| n.0 == *p)) {
        let chosen = page == a.page;
        let label = if chosen { ui.g.width(name, ui.plain(13.0)) + 7.0 } else { 0.0 };
        let tab = rect(x, row.y, 34.0 + label, 30.0);
        let (over, accent) = (ui.over(tab), ui.th.accent);
        if chosen {
            ui.g.fill(tab, 14.0, accent.fade(0.16));
            ui.g.frame(tab.inset(0.5, 0.5), 14.0, accent.fade(0.32), 1.0);
        } else if over {
            ui.g.fill(tab, 14.0, accent.fade(0.09));
        }
        let c = if chosen { ui.th.accent_text } else if over { ui.th.fg } else { ui.th.dim };
        ui.glyph(icon, rect(x + 9.0, row.y, 16.0, 30.0), 15.0, c);
        if chosen {
            ui.text(name, rect(x + 32.0, row.y, label, 30.0), Txt::new(13.0, c));
        }
        ui.hit(tab, Act::Nav(page));
        x = tab.right();
    }
}

const BODY: Txt = Txt { wrap: true, top: true, ..Txt::new(13.0, ORANGE) };

/// Tinggi peringatan; kartu dengan isi panjang memakai dua baris.
pub fn alert_height(g: &Gfx, a: &Alert, style: AlertStyle) -> f32 {
    if style == AlertStyle::Line {
        return 58.0;
    }
    let body = if a.text.is_empty() { 0.0 } else { g.measure(&a.text, BODY, PANEL_WIDTH - 144.0).1.min(36.0) + 2.0 };
    (14.0 + 20.0 + body + 14.0f32).max(76.0).ceil()
}

pub fn alert(ui: &mut Ui, a: &Alert, style: AlertStyle, r: Rect) {
    // Seluruh kartunya bisa diklik untuk menutup.
    if ui.over(r) {
        ui.g.fill(r, 24.0, ui.th.wash);
    }
    ui.hit(r, Act::Dismiss);
    let line = style == AlertStyle::Line;
    let side = if line { 30.0 } else { 44.0 };
    let badge = rect(18.0, if line { r.cy() - side / 2.0 } else { 14.0 }, side, side);
    ui.g.fill(badge, 12.0, ui.th.soft);
    ui.glyph(a.icon, badge, if line { 15.0 } else { 20.0 }, if a.warn { ORANGE } else { ui.th.accent });
    let (x, w) = (badge.right() + 14.0, r.w - badge.right() - 62.0);
    if line {
        let text = if a.text.is_empty() { a.title.clone() } else { format!("{}  ·  {}", a.title, a.text) };
        ui.text(&text, rect(x, 0.0, w, r.h), ui.strong(15.0));
    } else {
        let body = if a.text.is_empty() { 0.0 } else { ui.g.measure(&a.text, BODY, w).1.min(36.0) + 2.0 };
        let top = (r.h - 20.0 - body) / 2.0;
        ui.text(&a.title, rect(x, top, w, 20.0), ui.strong(15.0));
        ui.text(&a.text, rect(x, top + 22.0, w, body), Txt { color: ui.th.dim, ..BODY });
    }
    ui.icon_button(rect(r.w - 48.0, if line { r.cy() - 15.0 } else { 14.0 }, 34.0, 30.0), "\u{E711}", 12.0, ui.th.fg, Act::Dismiss, true);
}

/// Bilah kecil di bawah setelah sesuatu dihapus.
pub fn undo(ui: &mut Ui, text: &str, r: Rect) {
    let wide = (ui.g.width(text, ui.plain(13.0)) + 124.0).min(480.0);
    let bar = r.center(wide, 36.0);
    ui.g.fill(bar, 12.0, ui.th.surface);
    ui.g.fill(bar, 12.0, ui.th.track);
    ui.text(text, rect(bar.x + 14.0, bar.y, wide - 124.0, 36.0), ui.plain(13.0));
    ui.soft_button(rect(bar.right() - 98.0, bar.y + 3.0, 94.0, 30.0), "Urungkan", Act::Undo, true);
}

pub fn volume_icon(v: f32) -> &'static str {
    match v {
        v if v <= 0.0 => "\u{E992}",
        v if v < 0.34 => "\u{E993}",
        v if v < 0.67 => "\u{E994}",
        _ => "\u{E995}",
    }
}
