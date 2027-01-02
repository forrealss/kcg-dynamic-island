//! Panel samping: satu halaman di jendelanya sendiri, misalnya Pusat Kontrol atau Kalender di bawah bar atas.
//! Isinya digambar dan diklik dengan kode yang sama dengan notch; selama itu keadaan papannya ditukar.
use super::*;
use crate::{
    parts::flyout::{Asked, TipLook},
    settings::ControlSize,
    win::{
        appwindows,
        layer::{Layer, Level},
        window::Pane,
    },
};

/// Jarak panel dari tepi layar dan dari bar.
const EDGE: f32 = 10.0;
const BELOW: f32 = 8.0;
/// Tinggi baris navigasi notch yang tidak ada di sini, ruang di atas isi beserta garis tepinya, dan pegangannya.
const NAV: f32 = HEADER;
const HEAD: f32 = 13.0;
const GRIP: f32 = 20.0;
const ENOUGH: f32 = 70.0;

/// Yang berbeda antara notch dan jendela lain yang isinya digambar dengan `Ui`: apa yang terakhir digambar, mouse, dan kolom yang diketik.
#[derive(Default)]
pub struct Board {
    hits: Vec<Hit>,
    scrolled: Vec<Scrolled>,
    rights: Vec<Hit>,
    fields_at: Vec<crate::ui::Drawn>,
    scrolls: HashMap<ScrollId, f32>,
    mouse: Option<(f32, f32)>,
    pressed: Option<Act>,
    drag: Option<Drag>,
    bar: Option<(ScrollId, f32)>,
    focus: Option<FieldId>,
    asked: Asked,
    tip: Option<TipLook>,
}

pub struct Shade {
    layer: Layer,
    page: Page,
    monitor: Monitor,
    /// Tinggi bar di atasnya dan titik yang diikuti, dalam satuan tanpa skala dari sudut kiri atas layar.
    top: f32,
    anchor: Option<f32>,
    open: bool,
    before: isize,
    slide: Anim,
    /// Geseran selama ditarik mouse; menggantikan `slide`.
    pulled: Option<f32>,
    grab: Option<i32>,
    board: Board,
    /// Letak jendelanya dan ukuran kartunya.
    x: i32,
    y: i32,
    card: (f32, f32),
    zoom: f32,
    stale: bool,
    second: f64,
}

impl Shade {
    fn shown(&self, now: f64) -> f32 {
        let tall = self.card.1 + BELOW;
        self.pulled.map_or(self.slide.at(now), |p| (p / tall).clamp(0.0, 1.0))
    }
}

impl Board {
    /// Menaruh mouse di titik jendela ini, untuk memotret yang hanya muncul saat ditunjuk.
    #[cfg(test)]
    pub fn aim(&mut self, x: f32, y: f32) {
        self.mouse = Some((x, y));
    }
    pub fn over(&self) -> bool {
        self.mouse.is_some()
    }
    /// Ada tombol atau bagian lain yang bisa ditekan.
    pub fn has_hits(&self) -> bool {
        !self.hits.is_empty()
    }
    pub fn set_focus(&mut self, id: Option<FieldId>) {
        self.focus = id;
    }
    /// Rupa petunjuk kecil di jendela ini, bila bukan seperti di notch.
    pub fn set_tip(&mut self, look: TipLook) {
        self.tip = Some(look);
    }
    pub fn scrolled_to(&self, id: ScrollId) -> f32 {
        self.scrolls.get(&id).copied().unwrap_or(0.0)
    }
    /// Ada yang bisa diklik di titik ini (piksel jendela).
    pub fn hits_at(&self, (z, ox, oy): View, x: i32, y: i32) -> bool {
        let m = ((x as f32 - ox) / z, (y as f32 - oy) / z);
        self.hits.iter().any(|h| h.area.has(m))
    }
    /// Yang akan dijalankan bila titik ini diklik (piksel jendela).
    pub fn act_at(&self, (z, ox, oy): View, x: i32, y: i32) -> Option<Act> {
        let m = ((x as f32 - ox) / z, (y as f32 - oy) / z);
        self.hits.iter().rev().find(|h| h.area.has(m)).map(|h| h.act.clone())
    }
    /// Tekanan yang sedang berlangsung tidak lagi menjadi klik, misalnya karena menjadi seretan.
    pub fn let_go(&mut self) {
        self.pressed = None;
    }
    pub fn scroll_to(&mut self, id: ScrollId, at: f32) {
        self.scrolls.insert(id, at);
    }
}

/// Skala isinya, lalu letak titik nolnya dalam piksel jendela.
pub type View = (f32, f32, f32);

impl App {
    /// Menggambar `draw` ke `surface` untuk jendela milik sebuah fitur, dan mencatat kliknya di `board`.
    pub fn draw_board(&mut self, board: &mut Board, view: View, surface: &Surface, th: Theme, draw: impl Fn(&App, &mut Ui)) {
        let paint = |a: &mut App| {
            let (g, (z, ox, oy)) = (&a.g, view);
            if g.begin(surface).is_err() {
                return None;
            }
            g.alpha.set(1.0);
            g.place(z, ox, oy);
            let mouse = a.mouse.filter(|_| a.drag.is_none()).map(|(x, y)| ((x - ox) / z, (y - oy) / z));
            let mut ui = Ui::new(g, th, mouse, a.pressed.clone(), &a.scrolls).rounded(z);
            draw(a, &mut ui);
            let (tip, out) = (ui.tip, (ui.hits, ui.scrolled, ui.fields, ui.rights));
            let _ = g.end();
            (a.hits, a.scrolled, a.fields_at, a.rights) = out;
            tip
        };
        let tip = self.on_board(board, view, |a| {
            let tip = paint(a);
            if a.g.resized.take() { paint(a) } else { tip }
        });
        let look = board.tip.unwrap_or(th.into());
        board.asked.tell(self, tip, look);
    }
    /// Seperti `draw_board`, tetapi hanya melukis ulang daerah `part` (piksel). Yang bisa diklik tidak berubah.
    pub fn draw_board_part(&mut self, board: &mut Board, view: View, surface: &Surface, part: Rect, th: Theme, draw: impl FnOnce(&App, &mut Ui)) {
        self.on_board(board, view, |a| {
            let (g, (z, ox, oy)) = (&a.g, view);
            if g.begin_part(surface, part).is_err() {
                return;
            }
            g.place(z, ox, oy);
            let mut ui = Ui::new(g, th, None, None, &a.scrolls).rounded(z);
            draw(a, &mut ui);
            let _ = g.end_part();
        });
    }
    /// Mengolah masukan jendela milik sebuah fitur: sorotan, klik, penggeser, gulir, dan ketikan.
    pub fn board_input(&mut self, board: &mut Board, view: View, layer: &Layer, pane: Pane) {
        if let Pane::Move(x, y) = pane {
            layer.track();
            let shape = self.on_board(board, view, |a| a.cursor_at(a.at(x as f32, y as f32)));
            window::cursor_over(layer.hwnd, shape);
        }
        self.board_pane(board, view, pane);
    }
    /// Seperti `board_input`, untuk jendela yang meminta sendiri kabar saat mouse meninggalkannya.
    pub fn board_pane(&mut self, board: &mut Board, view: View, pane: Pane) {
        if !matches!(pane, Pane::Move(..) | Pane::Leave) {
            self.hide_tip();
        }
        self.on_board(board, view, |a| {
            let input = match pane {
                Pane::Move(x, y) => return a.board_move(x, y),
                Pane::Leave => {
                    a.mouse = None;
                    return;
                }
                Pane::Down(x, y) | Pane::Double(x, y) => Input::Down(x, y),
                Pane::Up(x, y) => Input::Up(x, y),
                Pane::Right(x, y) => Input::Right(x, y),
                Pane::Wheel(by) => Input::Wheel(by),
                Pane::Key(k) => Input::Key(k),
                Pane::Char(c) => Input::Char(c),
                _ => return,
            };
            a.input(input);
        });
    }
    /// Menu klik kanan kolom ketik di jendela milik sebuah fitur. Tombol yang dipilih dikirim sebagai perintah `call`, untuk `board_clip`.
    pub fn board_edit_menu(&mut self, board: &mut Board, view: View, th: Theme, (x, y): (i32, i32), (name, what): (&'static str, &'static str)) {
        let copies = self.on_board(board, view, |a| {
            let m = a.at(x as f32, y as f32);
            a.hits.iter().rev().find(|h| h.area.has(m)).and_then(|h| if let Act::Focus(id) = h.act { Some(id) } else { None }).is_some_and(|id| a.aim_menu(id, m))
        });
        self.open_edit_menu(th, copies, move |a, k| a.order((name, what, k.0 as i64)));
    }
    /// Menyalin, memotong, atau menempel di kolom ketik jendela milik sebuah fitur.
    pub fn board_clip(&mut self, board: &mut Board, view: View, k: VIRTUAL_KEY) {
        self.on_board(board, view, |a| a.clip_field(k));
    }
    /// Bentuk kursor di titik ini, menurut yang terakhir digambar di sana.
    pub(super) fn cursor_at(&self, m: (f32, f32)) -> window::Shape {
        match self.hits.iter().rposition(|h| h.area.has(m)).map(|i| (i, &self.hits[i].act)) {
            Some((_, Act::Focus(_))) => window::Shape::Text,
            Some((_, Act::LyricAt(_)) | (0, Act::Dismiss)) => window::Shape::Hand,
            _ => window::Shape::Arrow,
        }
    }
    fn board_move(&mut self, x: i32, y: i32) {
        self.mouse = Some((x as f32, y as f32));
        let m = self.at(x as f32, y as f32);
        if self.bar.is_some() {
            self.drag_bar(m.1);
        } else if let Some(d) = &mut self.drag {
            d.value = Ui::slide_at(d.area, m.0);
            self.slid();
        } else if let (Some(Act::Focus(id)), true) = (self.pressed.clone(), self.focus.is_some()) {
            self.point(id, m, true);
        }
    }
    /// Menjalankan `f` seolah-olah jendela lain ini adalah notch-nya.
    pub fn on_board<T>(&mut self, board: &mut Board, view: View, f: impl FnOnce(&mut App) -> T) -> T {
        self.swap(board);
        let before = self.view.replace(view);
        let out = f(self);
        self.view = before;
        self.swap(board);
        out
    }
    fn swap(&mut self, b: &mut Board) {
        std::mem::swap(&mut self.hits, &mut b.hits);
        std::mem::swap(&mut self.scrolled, &mut b.scrolled);
        std::mem::swap(&mut self.rights, &mut b.rights);
        std::mem::swap(&mut self.fields_at, &mut b.fields_at);
        std::mem::swap(&mut self.scrolls, &mut b.scrolls);
        std::mem::swap(&mut self.mouse, &mut b.mouse);
        std::mem::swap(&mut self.pressed, &mut b.pressed);
        std::mem::swap(&mut self.drag, &mut b.drag);
        std::mem::swap(&mut self.bar, &mut b.bar);
        std::mem::swap(&mut self.focus, &mut b.focus);
    }
    /// Menjalankan `f` seolah-olah panel samping ini adalah notch-nya.
    fn hosted<T>(&mut self, s: &mut Shade, f: impl FnOnce(&mut App) -> T) -> T {
        let view = (s.zoom, (EDGE + 1.0) * s.monitor.dpi, (BELOW + HEAD) * s.monitor.dpi - NAV * s.zoom);
        let (wide, page) = (self.wide, self.page);
        (self.wide, self.page) = (self.shade_width(s.page), s.page);
        let out = self.on_board(&mut s.board, view, f);
        s.page = self.page;
        (self.wide, self.page) = (wide, page);
        out
    }
    /// Sedang menggambar atau mengolah klik untuk panel samping.
    pub(super) fn elsewhere(&self) -> bool {
        self.view.is_some()
    }
    fn shade_width(&self, page: Page) -> f32 {
        match page {
            Page::Control => {
                let unit = match self.set.control_size {
                    ControlSize::Small => 88.0,
                    ControlSize::Medium => 100.0,
                    ControlSize::Large => 112.0,
                };
                4.0 * unit + 3.0 * 8.0 + 32.0
            }
            _ => PANEL_WIDTH,
        }
    }
    pub fn shade_page(&self) -> Option<Page> {
        self.shade.as_ref().filter(|s| s.open).map(|s| s.page)
    }
    /// Ada panel samping yang terlihat di layar ini.
    /// Jendela panel samping yang sedang masuk lagi.
    pub fn leaving_shade(&self) -> Option<isize> {
        self.shade.as_ref().filter(|s| !s.open).map(|s| s.layer.id())
    }
    pub fn shade_on(&self, device: &str) -> bool {
        self.shade.as_ref().is_some_and(|s| s.monitor.device == device)
    }

    /// Membuka halaman ini di panel samping, atau menutupnya bila sudah terbuka.
    /// `top` tinggi bar di layar itu dan `x` titik yang diikuti, tanpa skala.
    pub fn toggle_shade(&mut self, page: Page, m: &Monitor, top: f32, x: Option<f32>, now: f64) {
        if self.shade_page() == Some(page) {
            return self.close_shade(true, now);
        }
        self.pull_shade(page, m, top, x, 0.0, now);
        if let Some(s) = &mut self.shade {
            s.open = true;
            let from = s.shown(now);
            s.pulled = None;
            s.slide = Anim::still(from);
            s.slide.go(now, 1.0, 320.0, Ease::Smooth);
            // Dengan fokus di sini, klik di mana pun di luarnya menutup panel ini.
            s.layer.focus();
        }
    }
    /// Panel mengikuti mouse yang menarik bar ke bawah sejauh `down`.
    pub fn pull_shade(&mut self, page: Page, m: &Monitor, top: f32, x: Option<f32>, down: f32, now: f64) {
        let same = self.shade.as_ref().is_some_and(|s| s.page == page && s.monitor.device == m.device);
        if !same {
            self.drop_shade(now);
            let Ok(layer) = Layer::new("Panel KCG Notch", Level::Top, true) else { return };
            let mut s = Shade {
                layer,
                page,
                monitor: m.clone(),
                top,
                anchor: x,
                open: false,
                before: window::foreground().0 as isize,
                slide: Anim::still(0.0),
                pulled: None,
                grab: None,
                board: Board::default(),
                x: 0,
                y: 0,
                card: (0.0, 0.0),
                zoom: 1.0,
                stale: true,
                second: now,
            };
            self.hosted(&mut s, |a| a.entered(now));
            self.shade = Some(s);
        }
        if let Some(s) = &mut self.shade
            && !s.open
        {
            (s.pulled, s.stale, s.anchor) = (Some(down), true, x);
        }
        self.paint_shade(now);
        if let Some(s) = self.shade.as_ref().filter(|_| !same) {
            s.layer.show(true);
        }
    }
    /// Tarikannya dilepas: terbuka penuh bila sudah cukup jauh, selain itu masuk lagi.
    pub fn let_go_shade(&mut self, down: f32, now: f64) {
        let Some(s) = self.shade.as_mut().filter(|s| !s.open) else { return };
        let (page, m, top, x) = (s.page, s.monitor.clone(), s.top, s.anchor);
        if down >= ENOUGH {
            self.toggle_shade(page, &m, top, x, now);
        } else {
            self.leave_shade(now);
        }
    }
    /// `back` berarti fokus kembali ke jendela yang tadi dipakai.
    pub fn close_shade(&mut self, back: bool, now: f64) {
        let Some(s) = self.shade.as_mut().filter(|s| s.open) else { return };
        s.open = false;
        if back {
            appwindows::hand_back(s.before);
        }
        self.leave_shade(now);
    }
    fn leave_shade(&mut self, now: f64) {
        if let Some(s) = &mut self.shade {
            let from = s.shown(now);
            s.pulled = None;
            s.slide = Anim::still(from);
            s.slide.go(now, 0.0, 200.0, Ease::Smooth);
        }
    }
    fn drop_shade(&mut self, now: f64) {
        if let Some(mut s) = self.shade.take() {
            self.hosted(&mut s, |a| {
                a.focus = None;
                a.power_menu = false;
                let page = a.page;
                a.on_page(page, |p, a| p.closed(a, now));
            });
        }
    }
    pub(super) fn shade_moving(&self, now: f64) -> bool {
        self.shade.as_ref().is_some_and(|s| s.slide.moving(now) || s.stale)
    }

    /// Dipanggil setiap putaran; `stale` bila ada yang berubah di notch atau datanya.
    pub(super) fn tend_shade(&mut self, stale: bool, now: f64) {
        let Some(s) = &mut self.shade else { return };
        if !s.open && s.pulled.is_none() && !s.slide.moving(now) {
            return self.drop_shade(now);
        }
        let second = now - s.second >= 1000.0;
        if second {
            s.second = now;
        }
        if stale || second || s.stale || s.slide.moving(now) {
            self.paint_shade(now);
        }
    }
    fn paint_shade(&mut self, now: f64) {
        let Some(mut s) = self.shade.take() else { return };
        let dpi = s.monitor.dpi;
        let (wide, tall) = self.hosted(&mut s, |a| (a.wide, pages::height(a) - NAV));
        let screen = s.monitor.w as f32 / dpi;
        let scale = (if self.set.compact_notch { 0.94f32 } else { 1.0 }).min((screen - 2.0 * EDGE - 2.0).max(1.0) / wide);
        s.zoom = scale * dpi;
        s.card = ((wide * scale).ceil() + 2.0, HEAD + (tall * scale * dpi).round() / dpi + GRIP + 1.0);
        let (w, h) = (s.card.0 + 2.0 * EDGE, s.card.1 + BELOW + EDGE);
        let left = (s.anchor.unwrap_or(screen) - w / 2.0).clamp(0.0, (screen - w).max(0.0));
        (s.x, s.y) = (s.monitor.left + (left * dpi).round() as i32, s.monitor.roof + (s.top * dpi).round() as i32);
        let moving = s.slide.moving(now) || s.pulled.is_some();
        if let Some(surface) = s.layer.take((w * dpi).ceil() as i32, (h * dpi).ceil() as i32) {
            let shift = (s.shown(now) - 1.0) * (s.card.1 + BELOW);
            let card = rect(EDGE, BELOW, s.card.0, s.card.1);
            let tip = self.hosted(&mut s, |a| {
                let tip = a.draw_shade(&surface, card, shift, dpi);
                if a.g.resized.take() { a.draw_shade(&surface, card, shift, dpi) } else { tip }
            });
            let tip = tip.unwrap_or_default();
            s.board.asked.tell(self, tip, self.th);
            s.layer.present(surface, s.x, s.y, 1.0);
        }
        s.stale = moving;
        self.shade = Some(s);
    }
    fn draw_shade(&mut self, surface: &Surface, card: Rect, shift: f32, dpi: f32) -> crate::gfx::Result<Option<(Rect, String, f64)>> {
        let g = &self.g;
        g.begin(surface)?;
        g.alpha.set(1.0);
        g.place(dpi, 0.0, shift * dpi);
        g.framed(card, 20.0, self.th.panel, self.th.track);
        let (z, ox, oy) = self.view.unwrap_or((dpi, 0.0, 0.0));
        let mut mouse = self.mouse.filter(|_| self.drag.is_none()).map(|(x, y)| ((x - ox) / z, (y - oy) / z));
        if shift != 0.0 {
            mouse = None;
        }
        g.place(z, ox, oy + shift * dpi);
        let mut ui = Ui::new(g, self.th, mouse, self.pressed.clone(), &self.scrolls).rounded(dpi);
        let tall = pages::height(self);
        pages::paint(self, &mut ui, rect(0.0, NAV, self.wide, tall - NAV));
        let (tip, out) = (ui.tip, (ui.hits, ui.scrolled, ui.fields, ui.rights));
        g.place(dpi, 0.0, shift * dpi);
        g.fill(rect(card.cx() - 20.0, card.bottom() - GRIP / 2.0 - 3.0, 40.0, 4.0), 2.0, self.th.faint);
        g.end()?;
        (self.hits, self.scrolled, self.fields_at, self.rights) = out;
        Ok(tip)
    }

    /// Masukan untuk jendela panel samping; salah bila bukan miliknya.
    pub(super) fn shade_input(&mut self, id: isize, pane: Pane, now: f64) -> bool {
        if self.shade.as_ref().is_none_or(|s| s.layer.id() != id) {
            return false;
        }
        let Some(mut s) = self.shade.take() else { return false };
        let dpi = s.monitor.dpi;
        let on_grip = |y: i32| y as f32 / dpi > BELOW + s.card.1 - GRIP;
        let mut leave = None;
        match pane {
            Pane::Down(_, y) if on_grip(y) => s.grab = Some(y),
            Pane::Move(_, y) if s.grab.is_some() => {
                let down = s.grab.map_or(0.0, |g| (y - g) as f32 / dpi);
                s.pulled = Some(s.card.1 + BELOW + down.min(0.0));
            }
            Pane::Up(_, y) if s.grab.is_some() => {
                let moved = s.grab.take().map_or(0.0, |g| (y - g) as f32 / dpi);
                // Diketuk atau didorong ke atas: tutup. Hanya tersentuh sedikit: kembali.
                if moved.abs() < 5.0 || moved < -ENOUGH {
                    leave = Some(true);
                } else {
                    s.slide = Anim::still(s.shown(now));
                    s.pulled = None;
                    s.slide.go(now, 1.0, 320.0, Ease::Smooth);
                }
            }
            Pane::Key(k) if k == VK_ESCAPE.0 && s.board.focus.is_none() && !self.power_menu => leave = Some(true),
            Pane::Move(x, y) => {
                s.layer.track();
                let grip = on_grip(y);
                let shape = self.hosted(&mut s, |a| {
                    a.board_move(x, y);
                    a.cursor_at(a.at(x as f32, y as f32))
                });
                window::cursor_over(s.layer.hwnd, if grip { window::Shape::Hand } else { shape });
            }
            Pane::Leave => s.board.mouse = None,
            Pane::Close => leave = Some(true),
            pane => {
                let input = match pane {
                    Pane::Down(x, y) | Pane::Double(x, y) => Some(Input::Down(x, y)),
                    Pane::Up(x, y) => Some(Input::Up(x, y)),
                    Pane::Right(x, y) => Some(Input::Right(x, y)),
                    Pane::Wheel(by) => Some(Input::Wheel(by)),
                    Pane::Key(k) if k == VK_ESCAPE.0 && self.power_menu => {
                        self.power_menu = false;
                        None
                    }
                    Pane::Key(k) => Some(Input::Key(k)),
                    Pane::Char(c) => Some(Input::Char(c)),
                    _ => None,
                };
                if let Some(i) = input {
                    self.hosted(&mut s, |a| a.input(i));
                }
            }
        }
        s.stale = true;
        // Perintahnya bisa saja sudah membuka panel lain.
        if self.shade.is_none() {
            self.shade = Some(s);
        }
        if let Some(back) = leave {
            self.close_shade(back, now);
        }
        true
    }
    /// Pindah ke jendela lain menutup panelnya.
    pub(super) fn shade_left(&mut self, hwnd: isize, now: f64) {
        if self.shade.as_ref().is_some_and(|s| s.open && s.layer.id() != hwnd) {
            self.close_shade(false, now);
        }
    }

    /// Gambar panel samping untuk halaman ini, untuk memeriksa tampilannya.
    #[cfg(test)]
    pub fn shade_photo(&mut self, page: Page) -> Option<Surface> {
        self.shade_photo_on(page, &Monitor { device: "uji".into(), w: 1920, h: 1080, dpi: 1.5, ..Default::default() })
    }
    #[cfg(test)]
    pub fn shade_photo_on(&mut self, page: Page, m: &Monitor) -> Option<Surface> {
        self.pull_shade(page, m, 32.0, None, 0.0, 0.0);
        let mut s = self.shade.take()?;
        let (w, h, k) = (s.card.0 + 2.0 * EDGE, s.card.1 + BELOW + EDGE, m.dpi);
        let surface = Surface::new((w * k).ceil() as i32, (h * k).ceil() as i32).ok()?;
        let card = rect(EDGE, BELOW, s.card.0, s.card.1);
        self.hosted(&mut s, |a| a.draw_shade(&surface, card, 0.0, k)).ok()?;
        Some(surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_samping_tidak_mengganggu_notch() {
        let folder = std::env::temp_dir().join(format!("kcgnotch-samping-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let mut a = App::quiet(folder).unwrap();
        let m = Monitor { device: "uji".into(), w: 1920, h: 1080, dpi: 1.5, ..Default::default() };
        let notch = a.page;
        a.pull_shade(Page::Control, &m, 32.0, Some(1200.0), 0.0, 0.0);
        let s = a.shade.as_mut().unwrap();
        s.open = true;
        let id = s.layer.id();
        // Empat kolom, jadi ubinnya lebih sempit dari notch dan semuanya ada di dalam kartunya.
        assert!(s.card.0 < 480.0 && s.board.hits.len() > 5);
        let tile = s.board.hits.iter().find(|h| h.act == Act::Quiet(true)).unwrap().area;
        let (z, ox, oy) = (s.zoom, (EDGE + 1.0) * 1.5, (BELOW + HEAD) * 1.5 - NAV * s.zoom);
        let (x, y) = ((tile.cx() * z + ox) as i32, (tile.cy() * z + oy) as i32);
        assert!(x > 0 && (x as f32) < s.card.0 * 1.5 + 30.0);
        for pane in [Pane::Move(x, y), Pane::Down(x, y), Pane::Up(x, y)] {
            assert!(a.shade_input(id, pane, 10.0));
        }
        assert!(a.set.quiet_mode, "kliknya sampai ke ubin yang benar");
        assert!(a.page == notch && !a.ctl.open && a.hits.is_empty() && a.view.is_none() && a.wide == PANEL_WIDTH);
        assert!(a.is_open(Page::Control) && !a.is_open(notch));
        // Mendorong pegangannya ke atas menutup panelnya.
        let grip = ((BELOW + a.shade.as_ref().unwrap().card.1 - 8.0) * 1.5) as i32;
        for pane in [Pane::Down(300, grip), Pane::Move(300, grip - 200), Pane::Up(300, grip - 200)] {
            a.shade_input(id, pane, 20.0);
        }
        assert!(a.shade_page().is_none());
        a.tend_shade(false, 9e9);
        assert!(a.shade.is_none());
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
