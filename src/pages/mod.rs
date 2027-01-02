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
pub use system::{home, home_height, home_spare};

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

/// Ruang tambahan di bawah isi halaman, supaya tepi bawah notch sejauh tepi kiri dan kanannya. Isinya sendiri sudah menyisakan
/// belasan; yang isinya ditaruh di tengah tidak butuh tambahan.
pub fn spare(a: &App) -> f32 {
    let filled = |yes: bool, more: f32| if yes { more } else { 0.0 };
    match a.page {
        _ if a.show_all => 0.0,
        Page::Home => system::home_spare(a),
        Page::Control => if a.power_menu { 17.0 } else { 12.0 },
        Page::Music => filled(a.track.is_some(), 7.0),
        Page::Timer => 6.0,
        Page::Tasks => filled(!a.tasks.items.is_empty(), 10.0),
        Page::Notes => 0.0,
        Page::Prayer => filled(a.worship().is_some(), 6.0),
        Page::Weather => filled(a.weather.is_some(), 7.0),
        Page::System => filled(system::has_fans(a), 10.0),
        other => a.page_part(other).map_or(0.0, |p| p.spare(a)),
    }
}

/// Semua halaman sebagai ubin, saat ikonnya tidak muat di baris navigasi.
fn all_pages(a: &App, ui: &mut Ui, r: Rect) {
    let tiles: Vec<_> = a.shown_pages().iter().filter_map(|p| Page::NAV.into_iter().find(|n| n.0 == *p)).map(|(page, name, icon)| (page, t(name), icon)).collect();
    let names: Vec<_> = tiles.iter().map(|(_, name, _)| ui.caption(name, 12.5, 88.0)).collect();
    // Bila ada nama dua baris, semua ubin memakai tinggi yang sama supaya ikonnya tetap sejajar.
    let least = if names.iter().any(|n| n.0.wrap) { 59.0 } else { 0.0 };
    for (i, ((page, name, icon), (style, tall, wide))) in tiles.into_iter().zip(names).enumerate() {
        let b = rect(28.0 + (i % 7) as f32 * 92.0, r.y + 8.0 + (i / 7) as f32 * 72.0, 92.0, 72.0);
        let share = ui.press(b, Act::Nav(page));
        let top = b.cy() - (29.0 + tall).max(least) / 2.0;
        ui.glyph(icon, rect(b.x, top, b.w, 20.0), 20.0, ui.th.fg.fade(share));
        ui.text(&name, rect(b.cx() - wide / 2.0, top + 29.0, wide, tall), Txt { color: ui.th.fg.fade(share), ..style });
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

/// Lebar satu tab yang hanya berisi ikon.
const TAB: f32 = 33.0;
/// Ukuran baris navigasi: lebar semua tabnya, tempat yang tersedia untuknya, letak tab yang sedang dibuka, dan lebar namanya.
pub struct Nav {
    pub whole: f32,
    pub room: f32,
    pub tab: (f32, f32),
    label: f32,
    bell: bool,
    more: bool,
}
pub fn nav(a: &App) -> Nav {
    let pages = a.shown_pages();
    let at = pages.iter().position(|p| *p == a.page);
    let name = Page::NAV.iter().find(|n| n.0 == a.page).map_or("", |n| n.1);
    let label = if at.is_some() { a.gfx().measure(&t(name), Txt::new(13.0, ORANGE).bold(), 1e4).0 + 7.0 } else { 0.0 };
    let whole = pages.len() as f32 * TAB + label;
    // Lonceng selama ada pengingat yang belum sempat dilihat, dan tombol semua halaman bila ikonnya tidak muat.
    let bell = a.missed() > 0 && a.page != Page::Notifications;
    let room = PANEL_WIDTH - 48.0 - if bell { 3.0 } else { 2.0 } * 34.0;
    let more = a.show_all || whole > room;
    let from = at.unwrap_or(0) as f32 * TAB;
    Nav { whole, room: if more { room - 34.0 } else { room }, tab: (from, from + TAB + label), label, bell, more }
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
    ui.icon_button(gear, "\u{E713}", 15.0, ui.th.fg, &t("Pengaturan KCG Notch"), Act::Settings, true);
    let size = nav(a);
    if size.bell {
        let bell = row.cut_right(34.0);
        ui.icon_button(bell, "\u{EA8F}", 15.0, ui.th.fg, &f("{0} pengingat terlewat", &[&a.missed()]), Act::Nav(Page::Notifications), true);
        ui.g.dot(bell.cx() + 6.5, bell.cy() - 6.5, 3.5, ui.th.accent);
    }
    let pinned = a.pinned();
    ui.icon_button(pin, if pinned { "\u{E77A}" } else { "\u{E718}" }, 15.0, ui.th.fg, &t(if pinned { "Lepas sematan" } else { "Sematkan tetap terbuka" }), Act::Pin, true);

    let tabs: Vec<_> = a.shown_pages().iter().filter_map(|p| Page::NAV.into_iter().find(|n| n.0 == *p)).collect();
    if size.more {
        let more = row.cut_right(34.0);
        ui.icon_button(more, "\u{E80A}", 15.0, ui.th.fg, &t("Semua halaman"), Act::AllPages(!a.show_all), true);
    }
    row.cut_right(8.0);
    let most = (size.whole - size.room).max(0.0);
    let at = ui.scrolls.get(&ScrollId::Nav).copied().unwrap_or(0.0).min(most);
    ui.scrolled.push(Scrolled { area: row, id: ScrollId::Nav, most, bar: 0.0 });
    let first = ui.hits.len();
    let g = ui.g;
    let draw = |_: &Gfx| {
        let mut x = row.x - at;
        for (page, name, icon) in tabs {
            let (chosen, name) = (page == a.page, t(name));
            let tab = rect(x, row.y, TAB + if chosen { size.label } else { 0.0 }, 30.0);
            let (over, accent) = (ui.over(tab), ui.th.accent);
            if chosen {
                ui.g.fill(tab, 14.0, accent.fade(0.16));
                ui.g.frame(tab.inset(0.5, 0.5), 13.5, accent.fade(0.32), 1.0);
            } else if over {
                ui.g.fill(tab, 14.0, accent.fade(0.09));
            }
            let c = if chosen || over { ui.th.fg } else { ui.th.dim };
            let look = if chosen { Txt::icon(15.0, c).bold() } else { Txt::icon(15.0, c) };
            ui.g.text(icon, rect(x + 9.0, row.y - 0.8, 15.0, 30.0), look);
            if chosen {
                ui.text(&name, rect(x + 31.0, row.y, size.label, 30.0), Txt::new(13.0, c).bold());
            } else {
                ui.tip(tab.cross(&row), &name, true);
            }
            ui.hit(tab, Act::Nav(page));
            x = tab.right();
        }
        // Yang tergulir keluar barisnya tidak bisa diklik.
        for h in &mut ui.hits[first..] {
            h.area = h.area.cross(&row);
        }
    };
    // Ikon yang terpotong di tepi memudar, sebagai tanda baris ini bisa digulir.
    let (left, right) = (at > 1.0, at < most - 1.0);
    if left || right {
        let (edge, clear) = ((34.0 / row.w).min(0.4), |faded: bool| if faded { 0.0 } else { 1.0 });
        g.mask_across(row, &[(0.0, clear(left)), (edge, 1.0), (1.0 - edge, 1.0), (1.0, clear(right))], draw);
    } else {
        g.clip(row);
        draw(g);
        g.unclip();
    }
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
    let body = if a.text.is_empty() { 0.0 } else { g.measure(&a.text, BODY, PANEL_WIDTH - 90.0 - wide).1.min(36.0) + 2.0 };
    (14.0 + 20.0 + body + 14.0f32 + if a.actions.is_empty() { 0.0 } else { 39.3 }).max(76.0).max(tall + 28.0).ceil()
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
    let (x, w) = (badge.right() + 14.0, r.w - badge.right() - 72.0);
    if line {
        let text = if a.text.is_empty() { a.title.clone() } else { format!("{}  ·  {}", a.title, a.text) };
        ui.text(&text, rect(x, 0.0, w, r.h), ui.strong(15.0));
    } else {
        let body = if a.text.is_empty() { 0.0 } else { ui.g.measure(&a.text, BODY, w).1.min(36.0) + 2.0 };
        let below = if a.actions.is_empty() { 0.0 } else { 39.3 };
        let top = (r.h - 20.0 - body - below) / 2.0;
        let mut at = x;
        for (i, (label, _)) in a.actions.iter().enumerate() {
            let style = if i == 0 { ui.strong(13.0) } else { ui.plain(13.0) };
            let b = rect(at, top + 20.0 + body + 10.0, ui.g.width(label, style) + 24.0, 29.3);
            if i == 0 { ui.primary_button(b, label, Act::Answer(i)) } else { ui.soft_button(b, label, Act::Answer(i), true) }
            at = b.right() + 8.0;
        }
        ui.text(&a.title, rect(x, top, w, 20.0), ui.strong(15.0));
        ui.text(&a.text, rect(x, top + 22.0, w, body), Txt { color: ui.th.dim, ..BODY });
    }
    ui.icon_button(rect(r.w - 48.0, if line { r.cy() - 15.0 } else { 14.0 }, 34.0, 30.0), "\u{E711}", 12.0, ui.th.fg, &t("Tutup"), Act::Dismiss, true);
}

/// Bilah kecil di bawah setelah sesuatu dihapus.
/// Petunjuk di dekat mouse, tetap di dalam panelnya.
pub fn tip(ui: &Ui, text: &str, (x, y): (f32, f32), panel: Rect) {
    let t = ui.plain(12.0).wrap().top();
    let (w, h) = ui.g.measure(text, t, 420.0);
    let (w, h) = (w + 22.1, h + 14.0);
    let top = if y + 22.0 + h > panel.h - 6.0 { (y - h - 8.0).max(6.0) } else { y + 22.0 };
    let b = rect(x.min(panel.w - w - 10.0).max(10.0), top, w, h);
    ui.g.fill(b, 8.0, ui.th.panel);
    ui.g.frame(b.inset(0.5, 0.5), 8.0, ui.th.track, 1.0);
    ui.text(text, b.inset(11.0, 7.0), t);
}

pub fn undo(ui: &mut Ui, text: &str, r: Rect) {
    let button = t("Urungkan");
    let (word, wide) = (ui.g.fitted(text, ui.plain(13.0), 280.0), ui.g.width(&button, ui.plain(13.0)) + 28.0);
    let bar = r.center(word + wide + 32.0, r.h);
    ui.g.fill(bar, 12.0, ui.th.panel);
    ui.g.frame(bar.inset(0.5, 0.5), 12.0, ui.th.track, 1.0);
    ui.text(text, rect(bar.x + 15.0, bar.y, word, bar.h), ui.plain(13.0));
    ui.soft_button(rect(bar.right() - 5.0 - wide, bar.y + 5.0, wide, 31.3), &button, Act::Undo, true);
}

pub fn volume_icon(v: f32) -> &'static str {
    match v {
        v if v <= 0.0 => "\u{E992}",
        v if v < 0.34 => "\u{E993}",
        v if v < 0.67 => "\u{E994}",
        _ => "\u{E995}",
    }
}
