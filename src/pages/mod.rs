//! Halaman di dalam notch. Masing-masing hanya membaca keadaan aplikasi dan mencatat perintah lewat klik.
use crate::{
    Act, Page,
    app::{Alert, App, HEADER},
    geom::{Rect, rect},
    gfx::Txt,
    notch::PANEL_WIDTH,
    ui::Ui,
};

mod control;
mod daily;
mod music;
mod options;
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
        Page::Home => 248.0,
        Page::Control => control::height(a),
        Page::Music => music::height(a),
        Page::Timer => 270.0,
        Page::Tasks => daily::tasks_height(a),
        Page::Notes => if a.notes.items.is_empty() { 232.0 } else { 344.0 },
        Page::Prayer => if a.set.place.is_some() { 296.0 } else { 208.0 },
        Page::Weather => if a.weather.is_some() { 328.0 } else { 208.0 },
        Page::System => 214.0,
        Page::Settings => 372.0,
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
        Page::Settings => options::paint(a, ui, r),
    }
}

/// Baris navigasi: ikon tiap halaman, dengan nama pada yang sedang dibuka.
pub fn header(a: &App, ui: &mut Ui) {
    let mut row = rect(20.0, 15.0, PANEL_WIDTH - 40.0, 30.0);
    let gear = row.cut_right(34.0);
    let pin = row.cut_right(34.0);
    ui.icon_button(gear, "\u{E713}", 15.0, if a.page == Page::Settings { ui.th.accent_text } else { ui.th.fg }, Act::Nav(if a.page == Page::Settings { a.set.last_page } else { Page::Settings }), true);
    let pinned = a.pinned();
    ui.icon_button(pin, if pinned { "\u{E77A}" } else { "\u{E718}" }, 15.0, if pinned { ui.th.accent_text } else { ui.th.fg }, Act::Pin, true);

    if a.page == Page::Settings {
        ui.text("Pengaturan", rect(34.0, 15.0, 300.0, 30.0), ui.strong(17.0));
        return;
    }
    let mut x = row.x;
    for (page, name, icon) in Page::NAV {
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

pub fn alert(ui: &mut Ui, a: &Alert, r: Rect) {
    let icon = rect(30.0, r.cy() - 24.0, 48.0, 48.0);
    ui.g.fill(icon, 14.0, ui.th.accent.fade(0.18));
    ui.glyph(a.icon, icon, 21.0, ui.th.accent_text);
    let text = rect(94.0, 0.0, r.w - 190.0, r.h);
    if a.text.is_empty() {
        ui.text(&a.title, text, ui.strong(18.0));
    } else {
        ui.text(&a.title, rect(text.x, r.cy() - 24.0, text.w, 26.0), ui.strong(18.0));
        ui.text(&a.text, rect(text.x, r.cy() + 3.0, text.w, 20.0), ui.dim(13.5));
    }
    ui.icon_button(rect(r.w - 64.0, r.cy() - 15.0, 34.0, 30.0), "\u{E8BB}", 12.0, ui.th.fg, Act::Dismiss, true);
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
