//! Pilihan jendela di atas ikon yang ditunjuk, seperti di taskbar Windows.
use super::window::{Tile, Window};
use crate::{
    app::App,
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Surface, Txt},
    motion::{Anim, Ease},
    lang::t,
    parts::{
        dock_icons::{self, Icon},
        flyout::{Asked, TIP_WAIT, scroll_bar},
        pictures::Pictures,
        running::Running,
    },
    settings::DockKind,
    theme::Theme,
    ui::BAR,
    win::{
        appwindows::{self, AppWindow},
        icons,
        layer::{Layer, Level},
        window::Pane,
    },
};
use std::sync::Arc;

const PICTURE: (f32, f32) = (192.0, 112.0);
const CARD: f32 = PICTURE.0 + 16.0;
const CARD_TALL: f32 = PICTURE.1 + 41.0;
const ROW: (f32, f32) = (330.0, 34.0);
/// Jarak isi dari tepi panelnya termasuk garisnya, dan jarak panelnya dari Dock dan tepi layar.
const INSIDE: f32 = 7.0;
const SIDE: f32 = 8.0;
const MOST_ROWS: usize = 12;

/// Layar dan ikonnya.
type At = (String, u64);

#[derive(Default)]
pub struct Peek {
    layer: Option<Layer>,
    next: Option<At>,
    shown: Option<At>,
    /// Kapan `next` berlaku.
    wait: Option<f64>,
    windows: Vec<AppWindow>,
    active: isize,
    /// Alamat, nama, ikon pilihan, dan berkas program aplikasinya, untuk ikonnya.
    app: [String; 4],
    rows: bool,
    scroll: f32,
    theme: Option<Theme>,
    k: f32,
    /// Letak dan ukuran panelnya di layar, dalam piksel.
    place: (i32, i32, i32, i32),
    mouse: Option<(f32, f32)>,
    asked: Asked,
    down: Option<(isize, bool)>,
    alpha: Option<Anim>,
    slide: Option<Anim>,
    seen: u64,
    stale: bool,
}

impl Peek {
    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }
    pub fn is_on(&self, device: &str) -> bool {
        self.shown.as_ref().is_some_and(|s| s.0 == device)
    }

    /// Ikon yang sedang ditunjuk berganti; None bila mouse tidak di atas ikon mana pun.
    pub fn hover(&mut self, device: &str, tile: Option<&Tile>, now: f64) {
        self.next = tile.filter(|t| t.kind() == DockKind::App && !t.leaving && !t.windows().is_empty()).map(|t| (device.to_owned(), t.id));
        // Dibuka setelah mouse berhenti sebentar, dan ditutup agak lambat supaya mouse sempat menyeberang ke panelnya.
        self.wait = (self.next != self.shown).then_some(now + if tile.is_none() { 320.0 } else if self.shown.is_none() { 380.0 } else { 110.0 });
    }
    pub fn close_on(&mut self, a: &App, device: &str) {
        if self.is_on(device) {
            self.close(a);
        }
    }
    pub fn close(&mut self, a: &App) {
        (self.wait, self.next) = (None, None);
        if self.shown.take().is_some() {
            let now = a.now();
            if let (Some(alpha), Some(slide)) = (&mut self.alpha, &mut self.slide) {
                alpha.go(now, 0.0, a.ms(110.0), Ease::Smooth);
                slide.go(now, SIDE, a.ms(110.0), Ease::Smooth);
            }
            (self.down, self.stale) = (None, true);
        }
    }

    fn open(&mut self, a: &mut App, all: &mut [Window], at: At) {
        let Some(w) = all.iter_mut().find(|w| w.device() == at.0) else { return };
        let Some(tile) = w.tile(at.1).cloned() else { return };
        if self.layer.is_none() {
            self.layer = Layer::new("Dock", Level::Top, false).ok();
        }
        let (now, fresh) = (a.now(), self.alpha.is_none_or(|x| x.at(a.now()) <= 0.0));
        let (target, custom) = tile.target();
        self.app = [target.into(), tile.title(a), custom.into(), tile.running.as_ref().map(|r| r.app.path.clone()).unwrap_or_default()];
        (self.shown, self.theme, self.k, self.scroll) = (Some(at), Some(w.theme), w.monitor.dpi, 0.0);
        self.build(a, w, &tile);
        let (mut alpha, mut slide) = (self.alpha.unwrap_or(Anim::still(0.0)), self.slide.unwrap_or(Anim::still(SIDE)));
        alpha.go(now, 1.0, a.ms(130.0), Ease::Smooth);
        slide.go(now, 0.0, a.ms(170.0), Ease::Smooth);
        (self.alpha, self.slide) = (Some(alpha), Some(slide));
        self.paint(a, now);
        if let Some(l) = self.layer.as_ref().filter(|_| fresh) {
            l.show(true);
        }
        w.hide_name(a);
        self.take_pictures(a, &[]);
    }
    /// Memotret jendela yang tampil, kecuali yang sudah tampil sebelumnya.
    fn take_pictures(&self, a: &mut App, but: &[isize]) {
        if !self.rows {
            self.windows.iter().filter(|w| !but.contains(&w.hwnd)).for_each(|w| a.take_picture(w.hwnd));
        }
    }
    fn build(&mut self, a: &App, w: &Window, tile: &Tile) {
        self.active = a.part::<Running>().map_or(0, Running::active);
        // Urutannya tetap walau jendela lain maju ke depan.
        self.windows = tile.windows().to_vec();
        self.windows.sort_by_key(|w| w.hwnd);
        // Bila gambarnya tidak muat berjajar, cukup judulnya.
        self.rows = self.windows.len() as f32 * CARD + (INSIDE - 1.0) * 2.0 + SIDE * 4.0 > w.wide() as f32;
        let (wide, tall) = self.size();
        let (x, y) = w.above(tile.id, wide as f64, tall as f64, SIDE as f64);
        self.place = (x, y, (wide * self.k).ceil() as i32, (tall * self.k).ceil() as i32);
        self.stale = true;
    }
    fn size(&self) -> (f32, f32) {
        let n = self.windows.len();
        // Batang gulirnya di kanan barisnya.
        let bar = if n > MOST_ROWS { BAR } else { 0.0 };
        if self.rows { (ROW.0 + bar + 2.0 * INSIDE, n.min(MOST_ROWS) as f32 * ROW.1 + 2.0 * INSIDE) } else { (n as f32 * CARD + 2.0 * INSIDE, CARD_TALL + 2.0 * INSIDE) }
    }
    /// Jendela aplikasinya dibuka, ditutup, atau berganti judul selagi panelnya terbuka.
    pub fn renew(&mut self, a: &mut App, all: &[Window]) {
        let Some(at) = self.shown.clone() else { return };
        let found = all.iter().find(|w| w.device() == at.0).and_then(|w| Some((w, w.tile(at.1).filter(|t| !t.leaving && !t.windows().is_empty())?)));
        let Some((w, tile)) = found else { return self.close(a) };
        let before: Vec<isize> = if self.rows { vec![] } else { self.windows.iter().map(|w| w.hwnd).collect() };
        self.build(a, w, tile);
        self.take_pictures(a, &before);
    }

    pub fn wake(&self, now: f64) -> Option<f64> {
        let moving = self.stale || self.alpha.is_some_and(|x| x.moving(now)) || self.slide.is_some_and(|x| x.moving(now));
        self.wait.into_iter().chain(moving.then_some(now + 15.0)).reduce(f64::min)
    }
    pub fn step(&mut self, a: &mut App, all: &mut [Window], now: f64) {
        if self.wait.is_some_and(|t| now >= t) {
            self.wait = None;
            match self.next.clone() {
                Some(at) => self.open(a, all, at),
                None if self.mouse.is_none() => {
                    let device = self.shown.as_ref().map(|s| s.0.clone());
                    self.close(a);
                    // Dock yang disembunyikan boleh turun lagi.
                    all.iter_mut().filter(|w| Some(w.device()) == device.as_deref()).for_each(Window::wake);
                }
                None => {}
            }
        }
        let version = a.part::<Pictures>().map_or(0, |p| p.version);
        self.stale |= std::mem::replace(&mut self.seen, version) != version && self.is_open();
        let Some(alpha) = self.alpha else { return };
        if self.stale || alpha.moving(now) || self.slide.is_some_and(|x| x.moving(now)) {
            self.paint(a, now);
            self.stale = alpha.moving(now) || self.slide.is_some_and(|x| x.moving(now));
        } else if self.shown.is_none() && alpha.at(now) <= 0.0 {
            // Selesai menutup: jendelanya dilepas, jadi tidak menahan memori.
            *self = Peek { seen: self.seen, next: self.next.take(), wait: self.wait, ..Default::default() };
        }
    }
    pub fn touch(&mut self) {
        self.stale |= self.is_open();
    }

    // ------------------------------------------------------------ menggambar dan mouse

    /// Kotak tiap jendela, dan tombol tutupnya.
    fn cells(&self) -> Vec<(Rect, Rect)> {
        (0..self.windows.len())
            .map(|i| {
                let i = i as f32;
                if self.rows {
                    let r = rect(INSIDE, INSIDE + i * ROW.1 - self.scroll, ROW.0, ROW.1);
                    (r, rect(r.right() - 29.0, r.cy() - 13.0, 26.0, 26.0))
                } else {
                    let r = rect(INSIDE + i * CARD, INSIDE, CARD, CARD_TALL);
                    (r, rect(r.right() - 29.0, r.y + 3.0, 26.0, 26.0))
                }
            })
            .collect()
    }
    fn icon(&self, a: &App) -> Option<Arc<Picture>> {
        let [target, name, custom, path] = &self.app;
        match dock_icons::look(a, target, name, custom, 80) {
            Icon::Ready(p) => Some(p),
            Icon::None if !path.is_empty() => dock_icons::dock_icon(a, path, "", "", 80),
            _ => None,
        }
    }
    fn draw(&self, a: &App, g: &Gfx, th: &Theme) {
        let (wide, tall) = self.size();
        let panel = rect(0.0, 0.0, wide, tall);
        g.framed(panel, 14.0, th.panel, th.track);
        let icon = self.icon(a);
        g.clip(panel.inset(INSIDE, INSIDE));
        for (w, (r, close)) in self.windows.iter().zip(self.cells()) {
            let over = self.mouse.filter(|m| r.has(*m));
            let (on_close, down) = (over.is_some_and(|m| close.has(m)), self.down.filter(|d| d.0 == w.hwnd));
            g.alpha.set(if down == Some((w.hwnd, false)) && over.is_some() && !on_close { 0.7 } else { 1.0 });
            if w.hwnd == self.active {
                g.fill(r, 10.0, th.soft);
            }
            if over.is_some() && !on_close {
                g.fill(r, 10.0, th.hover);
            }
            let line = if self.rows { rect(r.x + 8.0, r.y, r.w - 16.0, r.h) } else { rect(r.x + 8.0, r.y + 5.0, r.w - 16.0, 22.0) };
            if let Some(p) = &icon {
                g.picture(p, icons::inside(p, rect(line.x, line.cy() - 8.0, 16.0, 16.0)), 0.0);
            }
            let title = Txt::new(12.5, th.fg).top();
            g.text(&w.title, g.middle(rect(line.x + 23.0, line.y, line.w - 47.0, line.h), line.w - 47.0, g.snap(title.tall())), title);
            if !self.rows {
                let holder = rect(line.x, line.bottom() + 6.0, PICTURE.0, PICTURE.1);
                match a.part::<Pictures>().and_then(|p| p.of(w.hwnd)) {
                    Some(p) => {
                        let fit = (holder.w / p.w as f32).min(holder.h / p.h as f32);
                        let r = g.middle(holder, (p.w as f32 * fit).round(), (p.h as f32 * fit).round());
                        g.picture(&g.shrunk(&p, r), r, 6.0);
                    }
                    // Belum pernah terlihat sejak KCG Notch berjalan, misalnya jendela yang sudah diperkecil sejak awal.
                    None => {
                        g.fill(holder, 6.0, th.soft);
                        if let Some(p) = &icon {
                            g.picture(p, icons::inside(p, holder.center(40.0, 40.0)), 0.0);
                        }
                    }
                }
            }
            g.alpha.set(1.0);
            if over.is_some() {
                let share = if down == Some((w.hwnd, true)) && on_close { 0.7 } else { 1.0 };
                if on_close {
                    g.fill(close, 10.0, th.hover.fade(share));
                }
                g.text("\u{E8BB}", g.middle(close, 11.0, 11.0), Txt::icon(11.0, th.fg.fade(share)));
            }
        }
        g.unclip();
        let (most, view) = (self.most(), tall - 2.0 * INSIDE);
        if most > 0.0 {
            scroll_bar(g, th, rect(wide - INSIDE - BAR, INSIDE, BAR, view), self.scroll, view + most);
        }
    }
    /// Sejauh ini daftarnya bisa digulir.
    fn most(&self) -> f32 {
        if self.rows { self.windows.len().saturating_sub(MOST_ROWS) as f32 * ROW.1 } else { 0.0 }
    }
    fn surface(&self, a: &App, s: &Surface) {
        let (g, Some(th)) = (a.gfx(), self.theme) else { return };
        if g.begin(s).is_ok() {
            g.place(self.k, 0.0, 0.0);
            g.grid.set(self.k);
            self.draw(a, g, &th);
            let _ = g.end();
        }
    }
    /// Petunjuk tombol tutup yang sedang ditunjuk.
    fn tip(&self) -> Option<(Rect, String, f64)> {
        let m = self.mouse?;
        self.cells().into_iter().find(|c| c.1.has(m)).map(|c| (c.1, t("Tutup jendela ini"), TIP_WAIT))
    }
    fn paint(&mut self, a: &App, now: f64) {
        if let Some(th) = self.theme {
            let tip = self.tip();
            self.asked.tell(a, tip, th);
        }
        let (x, y, w, h) = self.place;
        let Some(s) = self.layer.as_mut().and_then(|l| l.take(w, h)) else { return };
        self.surface(a, &s);
        let (alpha, slide) = (self.alpha.map_or(1.0, |x| x.at(now)), self.slide.map_or(0.0, |x| x.at(now)));
        if let Some(l) = &mut self.layer {
            l.present(s, x, y + (slide * self.k) as i32, alpha);
        }
    }

    fn find(&self, m: (f32, f32)) -> Option<(isize, bool)> {
        let (_, tall) = self.size();
        if m.1 < INSIDE || m.1 >= tall - INSIDE {
            return None;
        }
        self.cells().iter().zip(&self.windows).find(|c| c.0.0.has(m)).map(|((_, close), w)| (w.hwnd, close.has(m)))
    }
    /// Masukan jendela ini; salah bila bukan miliknya.
    pub fn input(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(layer) = self.layer.as_ref().filter(|l| l.id() == id) else { return false };
        let at = |x: i32, y: i32| (x as f32 / self.k, y as f32 / self.k);
        match pane {
            Pane::Move(x, y) => {
                layer.track();
                self.mouse = Some(at(x, y));
                if self.is_open() {
                    (self.next, self.wait) = (self.shown.clone(), None);
                }
            }
            Pane::Leave => {
                self.mouse = None;
                if let Some((device, _)) = self.shown.clone() {
                    self.hover(&device, None, now);
                }
            }
            Pane::Down(x, y) | Pane::Double(x, y) if self.is_open() => self.down = self.find(at(x, y)),
            Pane::Up(x, y) => {
                let (down, up) = (self.down.take(), self.find(at(x, y)));
                match down.filter(|d| Some(*d) == up) {
                    Some((hwnd, true)) => drop(a.close_windows(&[hwnd])),
                    Some((hwnd, false)) => {
                        self.close(a);
                        if !cfg!(test) {
                            appwindows::activate(hwnd);
                        }
                    }
                    None => {}
                }
            }
            Pane::Wheel(by) => self.scroll = (self.scroll - by * 48.0).clamp(0.0, self.most()),
            _ => return true,
        }
        self.stale = true;
        true
    }
}

#[cfg(test)]
impl Peek {
    /// Gambar pilihan jendela untuk ikon ini.
    pub fn photo(&mut self, a: &mut App, all: &mut [Window], id: u64, mouse: Option<(f32, f32)>) -> Option<Surface> {
        let device = all.first()?.device().to_owned();
        self.open(a, all, (device, id));
        self.mouse = mouse;
        let s = Surface::new(self.place.2, self.place.3).ok()?;
        self.surface(a, &s);
        Some(s)
    }
    pub fn shown_windows(&self) -> Vec<isize> {
        self.windows.iter().map(|w| w.hwnd).collect()
    }
    pub fn layer_id(&self) -> Option<isize> {
        self.layer.as_ref().map(Layer::id)
    }
}
