//! Menu klik kanan, dengan anak menu. Dibuka fitur lain lewat `App::open_menu`.
use super::{Call, Part};
use crate::{
    app::App,
    geom::rect,
    theme::rgb,
    win::{
        layer::{Layer, Level},
        window::{self, Pane},
    },
};
use std::any::Any;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Default)]
pub struct Item {
    pub label: String,
    pub icon: &'static str,
    pub call: Option<Call>,
    /// Tanda centang di kiri.
    pub on: bool,
    pub off: bool,
    pub danger: bool,
    pub sub: Vec<Item>,
    /// Butuh klik kedua dalam tiga detik, untuk yang menutup pekerjaan pengguna.
    pub confirm: bool,
    line: bool,
}

#[allow(dead_code)]
impl Item {
    pub fn new(icon: &'static str, label: impl Into<String>, call: Call) -> Item {
        Item { label: label.into(), icon, call: Some(call), ..Default::default() }
    }
    /// Pilihan bertanda centang.
    pub fn pick(label: impl Into<String>, on: bool, call: Call) -> Item {
        Item { on, ..Item::new("", label, call) }
    }
    pub fn group(icon: &'static str, label: impl Into<String>, sub: Vec<Item>) -> Item {
        Item { label: label.into(), icon, sub, ..Default::default() }
    }
    /// Teks yang tidak bisa dipilih.
    pub fn title(label: impl Into<String>) -> Item {
        Item { label: label.into(), off: true, ..Default::default() }
    }
    pub fn line() -> Item {
        Item { line: true, ..Default::default() }
    }
    pub fn enabled(self, on: bool) -> Item {
        Item { off: !on, ..self }
    }
    pub fn twice(self) -> Item {
        Item { confirm: true, ..self }
    }
    pub fn red(self) -> Item {
        Item { danger: true, ..self }
    }
    fn tall(&self) -> f32 {
        if self.line { 9.0 } else { 32.0 }
    }
}

struct Panel {
    layer: Layer,
    items: Vec<Item>,
    /// Letak dan ukurannya di layar, dalam piksel, termasuk ruang bayangan.
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    over: Option<usize>,
}

#[derive(Default)]
pub struct Menu {
    panels: Vec<Panel>,
    k: f32,
    held: bool,
    opened: f64,
    /// Pilihan yang menunggu klik kedua: panel, baris, dan waktunya.
    armed: Option<(usize, usize, f64)>,
}

const EDGE: f32 = 10.0;

impl Menu {
    fn rows(items: &[Item]) -> impl Iterator<Item = (usize, f32, &Item)> {
        items.iter().enumerate().scan(EDGE + 6.0, |y, (i, item)| {
            let at = *y;
            *y += item.tall();
            Some((i, at, item))
        })
    }
    /// `side` adalah tepi kiri induknya untuk anak menu yang tidak muat di kanan.
    fn push(&mut self, a: &App, items: Vec<Item>, x: i32, y: i32, up: bool, side: Option<i32>) {
        let g = a.gfx();
        let long = |i: &Item| g.width(&if i.confirm { crate::lang::f("Klik lagi untuk {0}", &[&i.label]) } else { i.label.clone() }, crate::gfx::Txt::new(13.0, a.th.fg));
        let wide = items.iter().map(long).fold(120.0, f32::max).min(420.0) + 76.0 + EDGE * 2.0;
        let tall = items.iter().map(Item::tall).sum::<f32>() + 12.0 + EDGE * 2.0;
        let (w, h) = ((wide * self.k) as i32, (tall * self.k) as i32);
        let all = window::monitors();
        let m = all.iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).or(all.first());
        let (l, t, r, b) = m.map_or((0, 0, 1920, 1080), |m| (m.left, m.top, m.left + m.w, m.top + m.h));
        let edge = (EDGE * self.k) as i32;
        let (mut x, mut y) = (x - edge, if up { y - h + edge } else { y - edge });
        if x + w - edge > r {
            x = side.map_or(r - w, |s| s - w + edge * 2);
        }
        y = y.min(b - h).max(t);
        x = x.max(l - edge);
        if let Ok(layer) = Layer::new("Menu HanzDeck", Level::Top, false) {
            self.panels.push(Panel { layer, items, x, y, w, h, over: None });
            self.draw(a, self.panels.len() - 1);
            if let Some(p) = self.panels.last() {
                p.layer.show(true);
            }
        }
    }
    fn draw(&mut self, a: &App, at: usize) {
        let (k, Some(p)) = (self.k, self.panels.get_mut(at)) else { return };
        let Some(s) = p.layer.take(p.w, p.h) else { return };
        let (g, th) = (a.gfx(), a.th);
        if g.begin(&s).is_err() {
            return;
        }
        g.place(k, 0.0, 0.0);
        let r = rect(0.0, 0.0, p.w as f32 / k, p.h as f32 / k).inset(EDGE, EDGE);
        for i in 0..6 {
            let d = i as f32;
            g.frame(r.inset(-d, -d).moved(0.0, 1.0), 12.0 + d, crate::theme::BLACK.fade(0.10 - d * 0.016), 1.0);
        }
        g.fill(r, 12.0, th.panel.fade(1.0));
        g.frame(r.inset(0.5, 0.5), 12.0, th.track, 1.0);
        for (i, y, item) in Menu::rows(&p.items) {
            let b = rect(r.x + 5.0, y, r.w - 10.0, item.tall());
            if item.line {
                g.fill(rect(b.x + 8.0, b.cy() - 0.5, b.w - 16.0, 1.0), 0.0, th.track);
                continue;
            }
            let armed = self.armed.is_some_and(|x| (x.0, x.1) == (at, i));
            if armed {
                g.fill(b, 8.0, crate::theme::DEEP_RED);
            } else if p.over == Some(i) && !item.off {
                g.fill(b, 8.0, th.hover);
            }
            let c = if armed { crate::theme::WHITE } else if item.off { th.faint } else if item.danger { rgb(0xFF5A52) } else { th.fg };
            let icon = if item.on { "\u{E73E}" } else { item.icon };
            g.text(icon, rect(b.x + 8.0, b.y, 18.0, b.h), crate::gfx::Txt::icon(14.0, c).center());
            let label = if armed { crate::lang::f("Klik lagi untuk {0}", &[&crate::lang::inline(&item.label)]) } else { item.label.clone() };
            g.text(&label, rect(b.x + 34.0, b.y, b.w - 58.0, b.h), crate::gfx::Txt::new(13.0, c));
            if !item.sub.is_empty() {
                g.text("\u{E76C}", rect(b.right() - 22.0, b.y, 14.0, b.h), crate::gfx::Txt::icon(10.0, th.dim).center());
            }
        }
        if g.end().is_ok() {
            p.layer.present(s, p.x, p.y, 1.0);
        }
    }
    fn close(&mut self, a: &mut App, now: f64) {
        self.panels.clear();
        self.armed = None;
        if std::mem::take(&mut self.held) {
            a.release(now);
        }
    }
    fn at(&self, panel: usize, y: i32) -> Option<usize> {
        let y = y as f32 / self.k;
        Menu::rows(&self.panels[panel].items).find(|(_, top, i)| y >= *top && y < top + i.tall() && !i.line).map(|r| r.0)
    }
}

impl Part for Menu {
    fn name(&self) -> &'static str {
        "menu"
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.panels.is_empty() || now - self.opened < 120.0 {
            return;
        }
        if self.armed.is_some_and(|x| now - x.2 > 3000.0) {
            let at = self.armed.take().map_or(0, |x| x.0);
            self.draw(a, at);
        }
        let (x, y) = window::cursor();
        let inside = self.panels.iter().any(|p| x >= p.x && y >= p.y && x < p.x + p.w && y < p.y + p.h);
        let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| window::held_now(*k));
        if pressed && !inside || window::held_now(VK_ESCAPE) {
            self.close(a, now);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        (!self.panels.is_empty()).then_some(now + 30.0)
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(at) = self.panels.iter().position(|p| p.layer.id() == id) else { return false };
        match pane {
            Pane::Move(_, y) => {
                let over = self.at(at, y);
                self.panels[at].layer.track();
                if over != self.panels[at].over {
                    self.panels[at].over = over;
                    self.panels.truncate(at + 1);
                    if let Some((i, top)) = over.and_then(|o| Menu::rows(&self.panels[at].items).find(|r| r.0 == o).map(|r| (r.0, r.1))) {
                        let sub = self.panels[at].items[i].sub.clone();
                        if !sub.is_empty() {
                            let p = &self.panels[at];
                            let edge = (EDGE * self.k) as i32;
                            let (x, y, side) = (p.x + p.w - edge, p.y + ((top - 6.0) * self.k) as i32, p.x);
                            self.push(a, sub, x, y, false, Some(side));
                        }
                    }
                    self.draw(a, at);
                }
            }
            Pane::Leave if at + 1 == self.panels.len() => {
                self.panels[at].over = None;
                self.draw(a, at);
            }
            Pane::Up(_, y) | Pane::Right(_, y) => {
                let Some(n) = self.at(at, y) else { return true };
                let i = self.panels[at].items[n].clone();
                if let (Some(call), false) = (i.call, i.off) {
                    // Klik ganda bukan persetujuan: klik keduanya diabaikan.
                    let waited = now - self.armed.map_or(self.opened, |x| x.2) > 500.0;
                    if i.confirm && !(waited && self.armed.is_some_and(|x| (x.0, x.1) == (at, n))) {
                        if self.armed.is_none_or(|x| (x.0, x.1) != (at, n)) && waited {
                            self.armed = Some((at, n, now));
                            self.draw(a, at);
                        }
                        return true;
                    }
                    self.close(a, now);
                    a.order(call);
                }
            }
            _ => {}
        }
        true
    }
}

/// Pilihan daya, sama di Menu Mulai, Dock, dan tempat lain.
pub fn power_items() -> Vec<Item> {
    [("\u{E72E}", "Kunci"), ("\u{E708}", "Tidur"), ("\u{F3B1}", "Keluar akun"), ("\u{E777}", "Mulai ulang"), ("\u{E7E8}", "Matikan")]
        .into_iter()
        .enumerate()
        .map(|(i, (icon, label))| Item { confirm: i > 1, ..Item::new(icon, crate::lang::t(label), ("app", "daya", i as i64)) })
        .collect()
}

impl App {
    /// Membuka menu di titik layar ini (piksel); `up` berarti ke atas dari titiknya, misalnya untuk Dock.
    pub fn open_menu(&mut self, items: Vec<Item>, (x, y): (i32, i32), up: bool) {
        let now = self.now();
        self.with_part("menu", |p, a| {
            if let Some(m) = (p as &mut dyn Any).downcast_mut::<Menu>() {
                m.close(a, now);
                if items.is_empty() {
                    return;
                }
                m.k = window::monitors().iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).map_or(1.0, |m| m.dpi);
                m.opened = now;
                m.held = a.notch_open();
                if m.held {
                    a.hold(true, now);
                }
                m.push(a, items, x, y, up, None);
            }
        });
    }
    /// Gambar semua panel menu yang sedang terbuka.
    #[cfg(test)]
    pub fn menu_photos(&mut self) -> Vec<crate::gfx::Surface> {
        self.part_mut::<Menu>().map_or(vec![], |m| m.panels.iter_mut().filter_map(|p| p.layer.take(p.w, p.h)).collect())
    }
    pub fn menu_open(&self) -> bool {
        self.part::<Menu>().is_some_and(|m| !m.panels.is_empty())
    }
}
