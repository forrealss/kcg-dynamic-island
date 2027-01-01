//! Halaman di dalam notch. Masing-masing hanya membaca keadaan aplikasi dan mencatat perintah lewat klik.
use crate::{
    Act, Page, ScrollId,
    app::{Alert, App, Badge, HEADER},
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Txt},
    lang::{f, t},
    notch::PANEL_WIDTH,
    settings::AlertStyle,
    theme::ORANGE,
    ui::{Scrolled, Ui},
    win::icons,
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

/// Halaman yang digambar langsung di sini; sisanya milik fitur di `parts`.
pub fn core_page(p: Page) -> bool {
    matches!(p, Page::Home | Page::Control | Page::Music | Page::Timer | Page::Tasks | Page::Notes | Page::Prayer | Page::Weather | Page::System)
}

pub fn height(a: &App) -> f32 {
    if a.show_all {
        return 78.0 + 74.0 * a.shown_pages().len().div_ceil(7) as f32;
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
        Page::System => system::height(a),
        other => a.page_part(other).map_or(208.0, |p| p.height(a)),
    }
}

/// Semua halaman sebagai ubin, saat ikonnya tidak muat di baris navigasi.
fn all_pages(a: &App, ui: &mut Ui, r: Rect) {
    for (i, (page, name, icon)) in a.shown_pages().iter().filter_map(|p| Page::NAV.into_iter().find(|n| n.0 == *p)).enumerate() {
        let b = rect(28.0 + (i % 7) as f32 * 92.0, r.y + 8.0 + (i / 7) as f32 * 74.0, 92.0, 72.0);
        ui.row(b, page == a.page, Act::Nav(page));
        ui.glyph(icon, rect(b.x, b.y + 12.0, b.w, 22.0), 20.0, ui.th.fg);
        ui.text(&t(name), rect(b.x + 2.0, b.y + 42.0, b.w - 4.0, 18.0), ui.plain(12.5).center());
    }
}

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    if a.show_all {
        return all_pages(a, ui, r);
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
        other => {
            if let Some(p) = a.page_part(other) {
                p.paint(a, ui, r);
            }
        }
    }
}

/// Baris navigasi: ikon tiap halaman, dengan nama pada yang sedang dibuka.
pub fn header(a: &App, ui: &mut Ui) {
    let mut row = rect(20.0, 15.0, PANEL_WIDTH - 40.0, 30.0);
    let gear = row.cut_right(34.0);
    let pin = row.cut_right(34.0);
    let show = !a.set.nav_on_hover || ui.over(rect(0.0, 0.0, PANEL_WIDTH, HEADER));
    if !show {
        let name = Page::NAV.iter().find(|n| n.0 == a.page).map_or(String::new(), |n| t(n.1));
        return ui.text(&name, rect(32.0, 15.0, 400.0, 30.0), ui.strong(17.0));
    }
    ui.icon_button(gear, "\u{E713}", 15.0, ui.th.fg, Act::Settings, true);
    ui.tip(gear, t("Pengaturan HanzDeck"), false);
    // Lonceng selama ada pengingat yang belum sempat dilihat.
    if a.missed() > 0 && a.page != Page::Notifications {
        let bell = row.cut_right(34.0);
        ui.icon_button(bell, "\u{EA8F}", 15.0, ui.th.fg, Act::Nav(Page::Notifications), true);
        ui.g.dot(bell.cx() + 6.5, bell.cy() - 6.5, 3.5, ui.th.accent);
        ui.tip(bell, f("{0} pengingat terlewat", &[&a.missed()]), false);
    }
    let pinned = a.pinned();
    ui.icon_button(pin, if pinned { "\u{E77A}" } else { "\u{E718}" }, 15.0, if pinned { ui.th.accent_text } else { ui.th.fg }, Act::Pin, true);
    ui.tip(pin, t(if pinned { "Lepas sematan" } else { "Sematkan tetap terbuka" }), false);

    let tabs: Vec<_> = a.shown_pages().iter().filter_map(|p| Page::NAV.into_iter().find(|n| n.0 == *p)).collect();
    let chosen_label = tabs.iter().find(|n| n.0 == a.page).map_or(0.0, |n| ui.g.width(&t(n.1), ui.plain(13.0)) + 7.0);
    let whole = tabs.len() as f32 * 34.0 + chosen_label;
    if whole > row.w - 8.0 || a.show_all {
        let more = row.cut_right(34.0);
        ui.icon_button(more, "\u{E80A}", 15.0, if a.show_all { ui.th.accent_text } else { ui.th.fg }, Act::AllPages(!a.show_all), true);
        ui.tip(more, t("Semua halaman"), false);
        row.cut_right(6.0);
    }
    let most = (whole - row.w).max(0.0);
    let at = ui.scrolls.get(&ScrollId::Nav).copied().unwrap_or(0.0).min(most);
    ui.scrolled.push(Scrolled { area: row, id: ScrollId::Nav, most });
    ui.g.clip(row);
    let first = ui.hits.len();
    let mut x = row.x - at;
    for (page, name, icon) in tabs {
        let (chosen, name) = (page == a.page && !a.show_all, t(name));
        let name = name.as_str();
        let label = if chosen { chosen_label } else { 0.0 };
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
        } else {
            ui.tip(tab.cross(&row), name, true);
        }
        ui.hit(tab, Act::Nav(page));
        x = tab.right();
    }
    // Yang tergulir keluar barisnya tidak bisa diklik.
    for h in &mut ui.hits[first..] {
        h.area = h.area.cross(&row);
    }
    ui.g.unclip();
}

const BODY: Txt = Txt { wrap: true, top: true, ..Txt::new(13.0, ORANGE) };

/// Lebar dan tinggi lencana kartu; tangkapan layar tampil sesuai bentuknya.
fn badge_size(a: &Alert) -> (f32, f32) {
    match &a.image {
        Some(Badge::Shot(p)) => ((58.0 * p.w as f32 / p.h.max(1) as f32).clamp(44.0, 104.0), 58.0),
        _ => (44.0, 44.0),
    }
}

/// Tinggi peringatan; kartu dengan isi panjang memakai dua baris.
pub fn alert_height(g: &Gfx, a: &Alert, style: AlertStyle) -> f32 {
    if style == AlertStyle::Line && a.actions.is_empty() {
        return 58.0;
    }
    let (wide, tall) = badge_size(a);
    let body = if a.text.is_empty() { 0.0 } else { g.measure(&a.text, BODY, PANEL_WIDTH - 100.0 - wide).1.min(36.0) + 2.0 };
    (14.0 + 20.0 + body + 14.0f32 + if a.actions.is_empty() { 0.0 } else { 40.0 }).max(76.0).max(tall + 28.0).ceil()
}

pub fn alert(ui: &mut Ui, a: &Alert, image: Option<&Picture>, style: AlertStyle, r: Rect) {
    // Seluruh kartunya bisa diklik untuk menutup.
    if ui.over(r) && (a.click.is_some() || a.actions.is_empty()) {
        ui.g.fill(r, 24.0, ui.th.wash);
    }
    ui.hit(r, Act::Dismiss);
    let line = style == AlertStyle::Line && a.actions.is_empty();
    let (wide, tall) = if line { (30.0, 30.0) } else { badge_size(a) };
    let badge = rect(18.0, if line { r.cy() - tall / 2.0 } else { 14.0 }, wide, tall);
    ui.g.fill(badge, 12.0, ui.th.soft);
    match (&a.image, image) {
        (Some(Badge::Shot(_)), Some(p)) => ui.g.picture(p, badge, 12.0),
        (Some(Badge::App(_)), Some(p)) => {
            let side = if line { 20.0 } else { 28.0 };
            ui.g.picture(p, icons::inside(p, badge.center(side, side)), 0.0);
        }
        (Some(Badge::App(_)), None) => {}
        _ => ui.glyph(a.icon, badge, if line { 15.0 } else { 20.0 }, if a.warn { ORANGE } else { ui.th.accent }),
    }
    let (x, w) = (badge.right() + 14.0, r.w - badge.right() - 62.0);
    if line {
        let text = if a.text.is_empty() { a.title.clone() } else { format!("{}  ·  {}", a.title, a.text) };
        ui.text(&text, rect(x, 0.0, w, r.h), ui.strong(15.0));
    } else {
        let body = if a.text.is_empty() { 0.0 } else { ui.g.measure(&a.text, BODY, w).1.min(36.0) + 2.0 };
        let below = if a.actions.is_empty() { 0.0 } else { 40.0 };
        let top = (r.h - 20.0 - body - below) / 2.0;
        let mut at = x;
        for (i, (label, _)) in a.actions.iter().enumerate() {
            let b = rect(at, r.h - 46.0, ui.g.width(label, ui.strong(13.0)) + 26.0, 32.0);
            if i == 0 { ui.primary_button(b, label, Act::Answer(i)) } else { ui.soft_button(b, label, Act::Answer(i), true) }
            at = b.right() + 8.0;
        }
        ui.text(&a.title, rect(x, top, w, 20.0), ui.strong(15.0));
        ui.text(&a.text, rect(x, top + 22.0, w, body), Txt { color: ui.th.dim, ..BODY });
    }
    ui.icon_button(rect(r.w - 48.0, if line { r.cy() - 15.0 } else { 14.0 }, 34.0, 30.0), "\u{E711}", 12.0, ui.th.fg, Act::Dismiss, true);
}

/// Bilah kecil di bawah setelah sesuatu dihapus.
/// Petunjuk di dekat mouse, tetap di dalam panelnya.
pub fn tip(ui: &Ui, text: &str, (x, y): (f32, f32), panel: Rect) {
    let t = ui.plain(12.0).wrap().top();
    let (w, h) = ui.g.measure(text, t, 420.0);
    let (w, h) = (w.ceil() + 21.0, h.ceil() + 12.0);
    let top = if y + 22.0 + h > panel.h - 6.0 { (y - h - 8.0).max(6.0) } else { y + 22.0 };
    let b = rect(x.min(panel.w - w - 10.0).max(10.0), top, w, h);
    ui.g.fill(b, 8.0, ui.th.panel);
    ui.g.frame(b.inset(0.5, 0.5), 8.0, ui.th.track, 1.0);
    ui.text(text, b.inset(10.0, 6.0), t);
}

pub fn undo(ui: &mut Ui, text: &str, r: Rect) {
    let wide = (ui.g.width(text, ui.plain(13.0)) + 124.0).min(480.0);
    let bar = r.center(wide, 36.0);
    ui.g.fill(bar, 12.0, ui.th.surface);
    ui.g.fill(bar, 12.0, ui.th.track);
    ui.text(text, rect(bar.x + 14.0, bar.y, wide - 124.0, 36.0), ui.plain(13.0));
    ui.soft_button(rect(bar.right() - 98.0, bar.y + 3.0, 94.0, 30.0), &t("Urungkan"), Act::Undo, true);
}

pub fn volume_icon(v: f32) -> &'static str {
    match v {
        v if v <= 0.0 => "\u{E992}",
        v if v < 0.34 => "\u{E993}",
        v if v < 0.67 => "\u{E994}",
        _ => "\u{E995}",
    }
}
